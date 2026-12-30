package dev.drosh.terminal.engine.render

import android.content.Context
import android.graphics.Typeface
import android.util.Log
import android.view.Surface
import dev.drosh.terminal.engine.ffi.FontBindings
import dev.drosh.terminal.engine.ffi.RendererBindings
import dev.drosh.terminal.engine.render.RenderCommand
import dev.drosh.terminal.engine.render.TerminalRenderLoop

/**
 * The terminal drawn by the Rust renderer.
 *
 * ## What it is
 *
 * A surface, a cell, a font size, an invalidation — with everything visual on
 * the other side of the JNI boundary.
 * This object holds no context, no atlas and no frame: it turns the surface's
 * commands into the eight calls [RendererBindings] has, and the render thread in
 * Rust draws.
 *
 * ## What it does not have yet
 *
 * The Rust path draws the surface, the cell backgrounds, the glyphs, the colour
 * glyphs, the cursor, the bell's flash and the sub-row scroll remainder. It does
 * not draw the pictures a program sends with the kitty graphics protocol, and it
 * does not tint a search match: the engine resolves the cell colours, and a
 * highlight is a tint the app adds on top. Those commands are accepted and
 * ignored here rather than refused.
 *
 * ## Why there is no thread here
 *
 * Every call below returns at once: [RendererBindings] posts to the render thread
 * and the drawing happens there. A second thread on this side would be a second
 * owner of the same window.
 */
class RenderLoop(context: Context) : TerminalRenderLoop {

    private val appContext = context.applicationContext

    /** Device pixels per logical pixel, for the renderer's hairlines. */
    private val density = context.resources.displayMetrics.density

    @Volatile
    override var focused: Boolean = true

    @Volatile
    override var typeface: Typeface? = null

    @Volatile
    override var onGridChange: ((columns: Int, rows: Int) -> Unit)? = null

    /** The picture's sub-row shift, as the last command left it. */
    override val scrollOffsetPx: Float
        get() = scrollOffset

    @Volatile
    private var failure: String? = null

    override val rendererFailure: String?
        get() = failure

    /** The renderer's handle, or zero when there is nothing to draw into. */
    @Volatile
    private var handle: Long = 0L

    @Volatile
    private var session: Long = 0L

    /** The picture's sub-row shift, in pixels. */
    @Volatile
    private var scrollOffset = 0f

    private var surface: Surface? = null
    private var width = 0
    private var height = 0
    private var cellWidth = 1f
    private var cellHeight = 1f
    private var cellReady = false

    /** The size glyphs are rasterised at. Zero until the host measures one. */
    private var fontPx = 0f
    private var appliedFontPx = 0f

    /** Ligature setting kept here so a renderer created after it is told. */
    private var ligatures: Boolean? = null

    private var background = 0
    private var transparent = false
    private var bellColour = 0

    /** The grid's shape as last reported, so a change is reported once. */
    private var columns = 0
    private var rows = 0

    override fun attach(session: Long) {
        if (this.session == session) return
        // Another session's frames are not this pane's picture, so the handle
        // goes. The window stays: this pane is still on screen, and a physical
        // surface is not re-sent when only the session behind it changes.
        release()
        this.session = session
        // A new session starts with no grid shape reported: the previous
        // session's columns do not describe it.
        columns = 0
        rows = 0
        scrollOffset = 0f
        create()
    }

    override fun start() {
        // Nothing to start: the Rust renderer's thread begins with its handle,
        // and the surface arrives as a command like any other.
        create()
    }

    override fun invalidate() {
        draw()
    }

    override fun invalidateFull() {
        // A selection swaps a cell's colours without the engine marking the row
        // dirty. The picture the renderer holds is out of date, so it is built
        // again from the cells the engine has now.
        val current = handle
        if (current != 0L) RendererBindings.repaint(current)
        draw()
    }

    override fun post(command: RenderCommand) {
        when (command) {
            is RenderCommand.Surface -> {
                val next = command.surface
                val current = handle
                if (next == null) {
                    // The window is gone, not the session: the context, the
                    // programs and the atlas stay. Rebuilding them for the next
                    // frame is the black rectangle a keyboard opening used to
                    // show.
                    surface = null
                    if (current != 0L) RendererBindings.surfaceLost(current)
                } else {
                    // The same window at a new size (a rotation, an insets
                    // change) is a resize; a new window is an attach. Rebuilding
                    // the EGL window surface for every size a keyboard animation
                    // reports is a black frame per step.
                    val sameWindow = next === surface
                    surface = next
                    width = command.width
                    height = command.height
                    if (current != 0L) {
                        if (sameWindow) {
                            // The viewport follows the window, and a stale one
                            // clips the picture or leaves a band. A resize
                            // clears the new buffers, so repaint at once: a
                            // draw with no dirty rows would leave the screen
                            // black until the child prints something.
                            RendererBindings.resize(current, width, height, density)
                            RendererBindings.repaint(current)
                        } else {
                            // A new window for the same renderer. EGL makes it
                            // current again, and the whole screen is drawn
                            // again: a fresh window holds whatever the last
                            // user of that buffer left in it, so a frame that
                            // only redrew the dirty rows would show black in
                            // the rest until the next keystroke.
                            RendererBindings.attach(current, next, width, height, density)
                            RendererBindings.repaint(current)
                        }
                    } else {
                        create()
                        val made = handle
                        if (made != 0L) RendererBindings.repaint(made)
                    }
                    reportGrid()
                    draw()
                }
            }

            is RenderCommand.Cell -> {
                val width = command.width.coerceAtLeast(1f)
                val height = command.height.coerceAtLeast(1f)
                val cellChanged = !cellReady ||
                    kotlin.math.abs(width - cellWidth) > 0.001f ||
                    kotlin.math.abs(height - cellHeight) > 0.001f
                cellWidth = width
                cellHeight = height
                cellReady = true
                val current = handle
                if (current != 0L && cellChanged) {
                    RendererBindings.setCell(current, cellWidth, cellHeight)
                }
                if (command.fontPx > 0f) {
                    fontPx = command.fontPx
                    if (current != 0L && kotlin.math.abs(fontPx - appliedFontPx) > 0.001f) {
                        appliedFontPx = fontPx
                        RendererBindings.setFont(current, fontPx)
                    }
                }
                // A live pinch changes the cell but not the grid: moving the
                // grid/PTY on every gesture step is the reflow stutter.
                if (command.reflow) reportGrid()
                draw()
            }

            is RenderCommand.Background -> {
                background = command.argb
                applyPalette()
                draw()
            }

            is RenderCommand.TransparentBackground -> {
                transparent = command.transparent
                applyPalette()
                draw()
            }

            is RenderCommand.Ligatures -> {
                ligatures = command.enabled
                val current = handle
                if (current != 0L) RendererBindings.setLigatures(current, command.enabled)
                draw()
            }

            is RenderCommand.ScrollOffset -> {
                // The engine's rows did not move; only the picture's shift did.
                // The renderer paints every row at the new offset, which is what
                // makes the drag follow the finger instead of a row at a time.
                scrollOffset = command.pixels
                val current = handle
                if (current != 0L) RendererBindings.setScroll(current, command.pixels)
                draw()
            }

            is RenderCommand.Bell -> {
                // The flash runs on the render thread's own clock: it fades by
                // itself, with no frame posted for each step.
                val current = handle
                if (current != 0L) RendererBindings.bell(current)
                draw()
            }

            is RenderCommand.BellColour -> {
                bellColour = command.argb
                val current = handle
                if (current != 0L) RendererBindings.setBellColour(current, command.argb)
            }

            // The tint a search match is drawn in is the app's, and the Rust
            // path draws the engine's resolved colours; the match's cells are
            // still marked, and the tint is not applied yet.
            is RenderCommand.HighlightColour,
            is RenderCommand.HighlightAllColour,

            // A scroll is the engine's own move and arrives as a new frame; a
            // clear, an invalidate and a selection change are all "paint what
            // the engine has now".
            is RenderCommand.Scroll,
            RenderCommand.Clear,
            RenderCommand.Invalidate,
            -> draw()

            RenderCommand.Quit -> stop()
        }
    }

    override fun stop() {
        release()
        surface = null
    }

    /**
     * Tell the host the grid's shape, if it changed.
     *
     * The engine's terminal and the PTY are resized from this answer, so a
     * frame drawn for a shape the engine does not have wraps its lines in the
     * wrong place. The Rust renderer derives its cell from the surface and the
     * grid the engine returns, so the two agree by construction once this is
     * right.
     */
    private fun reportGrid() {
        if (!cellReady || width <= 0 || height <= 0) return
        val nextColumns = (width / cellWidth).toInt().coerceAtLeast(1)
        val nextRows = (height / cellHeight).toInt().coerceAtLeast(1)
        if (nextColumns == columns && nextRows == rows) return
        columns = nextColumns
        rows = nextRows
        onGridChange?.invoke(nextColumns, nextRows)
    }

    /** The renderer, made once there is a session and a window for it. */
    private fun create() {
        if (handle != 0L) return
        val surface = surface ?: return
        if (session <= 0L || width <= 0 || height <= 0) return

        // The glyphs are the app's font. Without it the renderer would rasterise
        // nothing and draw an empty grid, so the install comes first and its
        // failure is named rather than shown as a blank screen.
        if (!FontBindings.ensureInstalled(appContext)) {
            val reason = "the terminal's font could not be loaded"
            failure = reason
            Log.e(TAG, reason)
            return
        }
        val created = RendererBindings.create(session, surface, width, height, density)
        if (created == 0L) {
            val reason = "the native renderer could not start"
            failure = reason
            Log.e(TAG, reason)
            return
        }
        handle = created
        failure = null
        appliedFontPx = 0f
        if (cellReady) RendererBindings.setCell(created, cellWidth, cellHeight)
        if (fontPx > 0f) {
            appliedFontPx = fontPx
            RendererBindings.setFont(created, fontPx)
        }
        ligatures?.let { RendererBindings.setLigatures(created, it) }
        if (bellColour != 0) RendererBindings.setBellColour(created, bellColour)
        applyPalette()
        reportGrid()
    }

    /**
     * Let go of the renderer and its render thread, keeping the window.
     *
     * The window is the view's, not the renderer's: a new session or a font
     * change replaces what is drawn, not where it is drawn. Only a Surface
     * command with a null surface ends the window.
     */
    private fun release() {
        val current = handle
        handle = 0L
        if (current != 0L) RendererBindings.destroy(current)
    }

    /**
     * The theme's colours, as the renderer's state.
     *
     * A transparent background is the same colour with no alpha: the surface
     * shader writes that alpha, and the window behind the terminal shows
     * through it.
     */
    private fun applyPalette() {
        val current = handle
        if (current == 0L) return
        val colour = if (transparent) background and 0x00FFFFFF else background
        // The foreground is the renderer's default ink; the frame's own cells
        // carry their resolved colours, so the surface only needs the ground.
        RendererBindings.setPalette(current, colour, 0)
    }

    private fun draw() {
        // Before the cell is measured there is no valid geometry to draw: a
        // default 1px cell would stretch the first frame across the surface.
        if (!cellReady) return
        val current = handle
        if (current == 0L) return
        RendererBindings.draw(current)
    }

    private companion object {
        const val TAG = "drosh-native"
    }
}
