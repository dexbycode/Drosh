package dev.drosh.terminal.engine.render

/**
 * Something the render loop has to apply before the next frame.
 *
 * It used to live inside the Kotlin renderer's thread, which owned the only
 * loop that read it. The Rust renderer reads the same list now, and the thread
 * is gone: a command is what the surface says to whatever draws, so it stands
 * on its own.
 */
sealed interface RenderCommand {
    /** The window surface changed. Null when it went away. */
    data class Surface(
        val surface: android.view.Surface?,
        val width: Int,
        val height: Int,
    ) : RenderCommand

    /**
     * The font's cell size changed.
     *
     * `fontPx` is the size the glyphs are rasterised at, which is the font's
     * own size — not the cell's height, which is the line box and is about a
     * fifth taller. Rasterising at the cell height draws every glyph too
     * big for its cell.
     */
    data class Cell(
        val width: Float,
        val height: Float,
        val fontPx: Float,
        /**
         * True when the grid is laid out again at this cell.
         *
         * False for a live pinch: the cell changed and the grid did not,
         * so the text grows past the edge of the screen and the engine is
         * not resized on every step of the gesture.
         */
        val reflow: Boolean = true,
    ) : RenderCommand

    /** The sub-line scroll remainder, in pixels. */
    data class ScrollOffset(val pixels: Float) : RenderCommand

    /**
     * Move the viewport, and the pixel remainder that goes with it.
     *
     * The two belong together: the engine moves by whole rows and the
     * picture is shifted by the fraction between them. Applied in
     * separate frames, the row lands first and the remainder a frame
     * later — the content jumps a whole row and then shifts back, which
     * is what a scroll that pulls itself like a spring looks like.
     *
     * The engine may refuse the move (at the ends of the history it
     * clamps), so the remainder is computed against where the viewport
     * *actually* is once the move has been made.
     */
    data class Scroll(
        val session: Long,
        /** The absolute row to show, from the top of the scrollback. */
        val row: Int,
        /** The exact row the content's top is at. */
        val position: Float,
        /** True when the drag reached the live edge. */
        val toBottom: Boolean,
    ) : RenderCommand

    /** Redraw without changing anything — new output arrived. */
    data object Invalidate : RenderCommand

    /**
     * The colour a search match is drawn in, from the theme.
     */
    data class HighlightColour(val argb: Int) : RenderCommand

    /**
     * The colour the search's other matches are drawn in, from the theme.
     */
    data class HighlightAllColour(val argb: Int) : RenderCommand

    /**
     * A program rang the bell.
     *
     * The terminal flashes for a moment, and the loop keeps drawing while
     * it does: the flash is a moment long and the loop's idle wait is
     * half a second, so without this the flash would be a frame that
     * arrives when the flash is over.
     */
    data object Bell : RenderCommand

    /**
     * The colour the bell's wash is in, from the theme.
     */
    data class BellColour(val argb: Int) : RenderCommand

    /**
     * Whether the surface is wiped to transparent, for a background image.
     */
    data class TransparentBackground(val transparent: Boolean) : RenderCommand

    /**
     * The theme's terminal background changed.
     *
     * The surface is wiped to it before every frame, so it is the colour
     * of everything the grid does not cover.
     */
    data class Background(val argb: Int) : RenderCommand

    /** Whether adjacent operator cells may shape into ligatures. */
    data class Ligatures(val enabled: Boolean) : RenderCommand

    /**
     * Wipe the screen.
     *
     * The session behind the pane changed. The new session's grid is
     * empty until its shell prints, and a frame that draws nothing leaves
     * the previous picture alone — so the old session would stay on
     * screen while the title already says the new one.
     */
    data object Clear : RenderCommand

    /** The view is being released. */
    data object Quit : RenderCommand
}
