package dev.drosh.terminal.engine.native

import android.content.Context
import android.graphics.Typeface
import android.util.Log
import android.view.Surface
import dev.drosh.terminal.engine.render.RenderThread
import dev.drosh.terminal.engine.render.TerminalRenderLoop
import java.nio.ByteBuffer

/**
 * The terminal drawn by the Rust renderer.
 *
 * ## What it is
 *
 * The same contract as [RenderThread] — a surface, a cell, a font size, an
 * invalidation — with everything visual on the other side of the JNI boundary.
 * This object holds no context, no atlas and no frame: it turns the surface's
 * commands into the eight calls [NativeRenderer] has, and the render thread in
 * Rust draws.
 *
 * ## What it does not have yet
 *
 * The Rust path draws the surface, the cell backgrounds, the glyphs and the
 * cursor. It does not draw pictures, colour glyphs or the bell's flash, it does
 * not shape ligature runs, and it does not shift the picture by a sub-row
 * scroll remainder. Those commands are accepted and ignored here rather than
 * refused: a terminal that draws its text is more useful than one that refuses
 * to start because a feature is missing.
 *
 * ## Why there is no thread here
 *
 * Every call below returns at once: [NativeRenderer] posts to the render thread
 * and the drawing happens there. A second thread on this side would be a second
 * owner of the same window.
 */
class NativeRenderLoop(context: Context) : TerminalRenderLoop {

    private val appContext = context.applicationContext

    /** Device pixels per logical pixel, for the renderer's hairlines. */
    private val density = context.resources.displayMetrics.density

    @Volatile
    override var focused: Boolean = true

    @Volatile
    override var typeface: Typeface? = null

    /**
     * Never set: the Rust renderer reads the session's frame itself, so there is
     * no buffer for this side to fill.
     */
    @Volatile
    override var frameSource: ((ByteBuffer) -> Int)? = null

    /** Never set: the pictures are not drawn by the Rust path yet. */
    @Volatile
    override var imageSource: (() -> ByteArray?)? = null

    @Volatile
    override var onGridChange: ((columns: Int, rows: Int) -> Unit)? = null

    /**
     * Never called: this side does not see a frame, so it cannot describe one.
     * The renderer's own counters are in the Rust health record.
     */
    @Volatile
    override var onFrameShape: (
        (
            columns: Int,
            rows: Int,
            cells: Int,
            stepX: Float,
            stepY: Float,
            cursorColumn: Int,
            cursorRow: Int,
            cursorStyle: Int,
            cursorVisible: Boolean,
            cursorColor: Int,
            cellColours: String,
        ) -> Unit
    )? = null

    /** No sub-row shift: the Rust path draws on whole rows for now. */
    override val scrollOffsetPx: Float
        get() = 0f

    @Volatile
    private var failure: String? = null

    override val rendererFailure: String?
        get() = failure

    /** The renderer's handle, or zero when there is nothing to draw into. */
    @Volatile
    private var handle: Long = 0L

    @Volatile
    private var session: Long = 0L

    private var surface: Surface? = null
    private var width = 0
    private var height = 0
    private var cellWidth = 1f
    private var cellHeight = 1f

    /** The size glyphs are rasterised at. Zero until the host measures one. */
    private var fontPx = 0f

    private var background = 0
    private var transparent = false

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
        // The Rust renderer decides what changed from the engine's own dirty
        // rows; it has no "everything changed" switch on this side, and a
        // selection that the engine does not call dirty is the gap that costs.
        draw()
    }

    override fun post(command: RenderThread.Command) {
        when (command) {
            is RenderThread.Command.Surface -> {
                val next = command.surface
                if (next == null) {
                    // The window is gone. A new one arrives as a new Surface,
                    // and the renderer is made again for it.
                    release()
                } else {
                    if (next !== surface) {
                        release()
                    }
                    surface = next
                    width = command.width
                    height = command.height
                    create()
                    // The same Surface object with a new size (a rotation, an
                    // insets change) does not recreate the renderer, so the size
                    // has to be sent: the viewport follows the window, and a
                    // stale one clips the picture or leaves a band.
                    val current = handle
                    if (current != 0L) {
                        NativeRenderer.resize(current, width, height, density)
                    }
                }
                reportGrid()
            }

            is RenderThread.Command.Cell -> {
                cellWidth = command.width.coerceAtLeast(1f)
                cellHeight = command.height.coerceAtLeast(1f)
                if (command.fontPx > 0f) {
                    fontPx = command.fontPx
                    val current = handle
                    if (current != 0L) NativeRenderer.setFont(current, fontPx)
                }
                reportGrid()
                draw()
            }

            is RenderThread.Command.Background -> {
                background = command.argb
                applyPalette()
                draw()
            }

            is RenderThread.Command.TransparentBackground -> {
                transparent = command.transparent
                applyPalette()
                draw()
            }

            // Accepted and not drawn yet. The surface sends these because the
            // Kotlin renderer draws them; the Rust path does not, and dropping
            // them here keeps the two paths' call sites identical.
            is RenderThread.Command.ScrollOffset,
            is RenderThread.Command.Scroll,
            is RenderThread.Command.HighlightColour,
            is RenderThread.Command.HighlightAllColour,
            is RenderThread.Command.Bell,
            is RenderThread.Command.BellColour,
            is RenderThread.Command.Ligatures,
            RenderThread.Command.Clear,
            RenderThread.Command.Invalidate,
            -> draw()

            RenderThread.Command.Quit -> stop()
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
        if (width <= 0 || height <= 0) return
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
        if (!NativeFont.ensureInstalled(appContext)) {
            val reason = "the terminal's font could not be loaded"
            failure = reason
            Log.e(TAG, reason)
            return
        }
        val created = NativeRenderer.create(session, surface, width, height, density)
        if (created == 0L) {
            val reason = "the native renderer could not start"
            failure = reason
            Log.e(TAG, reason)
            return
        }
        handle = created
        failure = null
        if (fontPx > 0f) NativeRenderer.setFont(created, fontPx)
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
        if (current != 0L) NativeRenderer.destroy(current)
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
        NativeRenderer.setPalette(current, colour, 0)
    }

    private fun draw() {
        val current = handle
        if (current == 0L) return
        NativeRenderer.draw(current)
    }

    private companion object {
        const val TAG = "drosh-native"
    }
}
