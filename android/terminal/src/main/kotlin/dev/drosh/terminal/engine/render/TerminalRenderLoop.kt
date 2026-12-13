package dev.drosh.terminal.engine.render

import android.graphics.Typeface
import java.nio.ByteBuffer

/**
 * The surface's view of whatever draws its frames.
 *
 * ## Why an interface
 *
 * There are two renderers while the terminal is being moved into Rust: the
 * Kotlin loop ([RenderThread]) and the native one (`NativeRenderLoop`). The
 * surface talks to both the same way — a surface, a cell, a font size, an
 * invalidation — so the choice between them is one line in `TerminalSurface`
 * and not two copies of a 1,800-line view.
 *
 * The interface holds only what the surface uses. A member the surface does not
 * call is a promise the native renderer would have to keep for nobody.
 */
interface TerminalRenderLoop {

    /** Whether the terminal has the focus: an unfocused one draws a hollow cursor. */
    var focused: Boolean

    /** The face the terminal is drawn in. Set before [start]. */
    var typeface: Typeface?

    /** Where a frame's cells come from, for the Kotlin renderer. */
    var frameSource: ((ByteBuffer) -> Int)?

    /** The pictures a program drew, for the Kotlin renderer. */
    var imageSource: (() -> ByteArray?)?

    /** Told the grid's shape, so the engine's terminal and the PTY follow it. */
    var onGridChange: ((columns: Int, rows: Int) -> Unit)?

    /** Told the shape of every frame the loop is about to draw. */
    var onFrameShape: (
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
    )?

    /** The sub-line part of the scroll, in pixels, as the picture was drawn. */
    val scrollOffsetPx: Float

    /** Why nothing is being drawn, or null when the renderer drew. */
    val rendererFailure: String?

    /** The session whose frames are drawn. Zero when there is none. */
    fun attach(session: Long)

    /** Start drawing. Safe to call twice. */
    fun start()

    /** Ask for a frame. */
    fun invalidate()

    /** Ask for a frame in which every row is rebuilt. */
    fun invalidateFull()

    /** Post a change for the loop to apply. */
    fun post(command: RenderThread.Command)

    /** Stop drawing and release what the surface held. */
    fun stop()
}
