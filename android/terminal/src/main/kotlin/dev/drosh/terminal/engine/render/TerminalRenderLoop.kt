package dev.drosh.terminal.engine.render

import android.graphics.Typeface

/**
 * The surface's view of whatever draws its frames.
 *
 * ## Why an interface
 *
 * The drawing itself is in Rust (`NativeRenderLoop`), and the surface talks to
 * it through this interface: a surface, a cell, a font size, an invalidation.
 * The interface is what keeps the 1,800-line view from knowing a JNI handle, and
 * a test's loop from needing a GL context.
 *
 * The interface holds only what the surface uses. A member the surface does not
 * call is a promise the native renderer would have to keep for nobody.
 */
interface TerminalRenderLoop {

    /** Whether the terminal has the focus: an unfocused one draws a hollow cursor. */
    var focused: Boolean

    /** The face the terminal is drawn in. Set before [start]. */
    var typeface: Typeface?

    /** Told the shape of the grid drawn, so the PTY can be resized to match. */
    var onGridChange: ((columns: Int, rows: Int) -> Unit)?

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
    fun post(command: RenderCommand)

    /** Stop drawing and release what the surface held. */
    fun stop()
}
