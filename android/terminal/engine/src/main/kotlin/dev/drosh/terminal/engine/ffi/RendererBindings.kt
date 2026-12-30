package dev.drosh.terminal.engine.ffi

import android.view.Surface

/**
 * The Rust renderer, as the app reaches it.
 *
 * ## What is here and what is not
 *
 * This object carries values across the boundary and nothing else: a surface, a
 * size, a colour. The context, the shaders, the atlas and the draw order are the
 * other side's, and none of them is a Kotlin object the app could hold by
 * mistake.
 *
 * That split is the point of the move. The renderer's rules used to be Kotlin
 * and its data Rust, so every rule had a copy on each side and the copies
 * disagreed only on the phones nobody tested. Now the boundary is eight calls
 * with plain arguments.
 *
 * ## The handle
 *
 * [create] returns a handle, and every other call takes it back. The handle is
 * owned by whoever made it: [destroy] is called exactly once, and a call on a
 * destroyed or zero handle does nothing. That is what makes a surface being lost
 * during teardown — the common case — a no-op rather than a crash.
 *
 * ## Not yet wired
 *
 * Every call is real: the native side reads the session's frame and draws it.
 * This is the only drawing path: the Kotlin renderer that used to share the
 * work is gone.
 */
object RendererBindings {

    /**
     * Bring the renderer up for [session], drawing into [surface].
     *
     * The context is created on the render thread, not here: a GL context
     * belongs to the thread that makes it current, and creating it on the UI
     * thread would be a context the render thread cannot use.
     *
     * Returns a handle, or 0 when the renderer could not start. A zero handle is
     * "no renderer", not an error the caller has to handle: every other call
     * accepts it.
     */
    fun create(
        session: Long,
        surface: Surface,
        widthPx: Int,
        heightPx: Int,
        scale: Float,
    ): Long {
        if (session <= 0L || widthPx <= 0 || heightPx <= 0 || scale <= 0f) return 0L
        if (!LibraryLoader.ensureLoaded()) return 0L
        return try {
            nativeCreate(session, surface, widthPx, heightPx, scale)
        } catch (error: UnsatisfiedLinkError) {
            // A library built before this boundary existed still loads; it simply
            // has no entry point. The terminal keeps its old renderer.
            0L
        }
    }

    /** The surface has a new size, in pixels. */
    fun resize(handle: Long, widthPx: Int, heightPx: Int, scale: Float) {
        if (handle <= 0L || widthPx <= 0 || heightPx <= 0 || scale <= 0f) return
        if (!LibraryLoader.ensureLoaded()) return
        try {
            nativeResize(handle, widthPx, heightPx, scale)
        } catch (_: UnsatisfiedLinkError) {
        }
    }

    /**
     * A window came back: draw into it, without rebuilding the context.
     *
     * A keyboard opening destroys and recreates the `Surface`, and a renderer
     * that rebuilt its context for it would show a black rectangle for every
     * frame it took. The atlas and the programs stay.
     */
    fun attach(
        handle: Long,
        surface: Surface,
        widthPx: Int,
        heightPx: Int,
        scale: Float,
    ) {
        if (handle <= 0L || widthPx <= 0 || heightPx <= 0 || scale <= 0f) return
        if (!LibraryLoader.ensureLoaded()) return
        try {
            nativeAttach(handle, surface, widthPx, heightPx, scale)
        } catch (_: UnsatisfiedLinkError) {
        }
    }

    /** A program rang the bell: the screen flashes. */
    fun bell(handle: Long) {
        if (handle <= 0L) return
        if (!LibraryLoader.ensureLoaded()) return
        try {
            nativeBell(handle)
        } catch (_: UnsatisfiedLinkError) {
        }
    }

    /** The colour the bell's wash is in, as packed ARGB. */
    fun setBellColour(handle: Long, argb: Int) {
        if (handle <= 0L) return
        if (!LibraryLoader.ensureLoaded()) return
        try {
            nativeSetBellColour(handle, argb)
        } catch (_: UnsatisfiedLinkError) {
        }
    }

    /**
     * The picture's sub-row shift, in pixels.
     *
     * A finger dragging between two rows moves the whole picture by a fraction
     * of a row. The engine has already scrolled to the nearest row; this is the
     * part that makes the motion smooth instead of a line at a time.
     */
    fun setScroll(handle: Long, offsetPx: Float) {
        if (handle <= 0L) return
        if (!LibraryLoader.ensureLoaded()) return
        try {
            nativeSetScroll(handle, offsetPx)
        } catch (_: UnsatisfiedLinkError) {
        }
    }

    /**
     * Paint the whole screen again from the cells the engine has now.
     *
     * A selection swaps a cell's colours without the engine marking the row
     * dirty, so the renderer has to be told that the picture it holds is out of
     * date.
     */
    fun repaint(handle: Long) {
        if (handle <= 0L) return
        if (!LibraryLoader.ensureLoaded()) return
        try {
            nativeRepaint(handle)
        } catch (_: UnsatisfiedLinkError) {
        }
    }

    /** The measured font cell changed, in pixels. */
    fun setCell(handle: Long, widthPx: Float, heightPx: Float) {
        if (handle <= 0L || widthPx <= 0f || heightPx <= 0f) return
        if (!LibraryLoader.ensureLoaded()) return
        try {
            nativeSetCell(handle, widthPx, heightPx)
        } catch (_: UnsatisfiedLinkError) {
        }
    }

    /** Ask for one frame. Drawing happens on the render thread. */
    fun draw(handle: Long) {
        if (handle <= 0L) return
        if (!LibraryLoader.ensureLoaded()) return
        try {
            nativeDraw(handle)
        } catch (_: UnsatisfiedLinkError) {
        }
    }

    /** The font changed: every sprite is rasterised again at [sizePx]. */
    fun setFont(handle: Long, sizePx: Float) {
        if (handle <= 0L || sizePx <= 0f) return
        if (!LibraryLoader.ensureLoaded()) return
        try {
            nativeSetFont(handle, sizePx)
        } catch (_: UnsatisfiedLinkError) {
        }
    }

    /**
     * Whether adjacent cells may shape into the font's ligatures.
     *
     * Every row is shaped again, so this is a rebuild and not a redraw of the
     * rows that changed: the setting is a fact about the font.
     */
    fun setLigatures(handle: Long, enabled: Boolean) {
        if (handle <= 0L) return
        if (!LibraryLoader.ensureLoaded()) return
        try {
            nativeSetLigatures(handle, enabled)
        } catch (_: UnsatisfiedLinkError) {
        }
    }

    /** The terminal's own colours changed. Both are packed ARGB. */
    fun setPalette(handle: Long, background: Int, foreground: Int) {
        if (handle <= 0L) return
        if (!LibraryLoader.ensureLoaded()) return
        try {
            nativeSetPalette(handle, background, foreground)
        } catch (_: UnsatisfiedLinkError) {
        }
    }

    /**
     * Where the cursor is, and how it looks.
     *
     * [shape] is the engine's cursor shape as it reports it: 1 block, 2 bar,
     * 3 underline, 4 hollow block. Anything else is drawn as a block, which is
     * the shape every terminal starts with.
     */
    fun setCursor(handle: Long, column: Int, row: Int, shape: Int, colour: Int) {
        if (handle <= 0L || column < 0) return
        if (!LibraryLoader.ensureLoaded()) return
        try {
            nativeSetCursor(handle, column, row, shape, colour)
        } catch (_: UnsatisfiedLinkError) {
        }
    }

    /** The surface is gone: stop drawing into it, keep the context. */
    fun surfaceLost(handle: Long) {
        if (handle <= 0L) return
        if (!LibraryLoader.ensureLoaded()) return
        try {
            nativeSurfaceLost(handle)
        } catch (_: UnsatisfiedLinkError) {
        }
    }

    /** Stop the render thread and release the surface. Called exactly once. */
    fun destroy(handle: Long) {
        if (handle <= 0L) return
        if (!LibraryLoader.ensureLoaded()) return
        try {
            nativeDestroy(handle)
        } catch (_: UnsatisfiedLinkError) {
        }
    }

    private external fun nativeCreate(
        session: Long,
        surface: Surface,
        widthPx: Int,
        heightPx: Int,
        scale: Float,
    ): Long

    private external fun nativeResize(handle: Long, widthPx: Int, heightPx: Int, scale: Float)

    private external fun nativeAttach(
        handle: Long,
        surface: Surface,
        widthPx: Int,
        heightPx: Int,
        scale: Float,
    )

    private external fun nativeSetCell(handle: Long, widthPx: Float, heightPx: Float)

    private external fun nativeDraw(handle: Long)

    private external fun nativeBell(handle: Long)

    private external fun nativeSetBellColour(handle: Long, argb: Int)

    private external fun nativeSetScroll(handle: Long, offsetPx: Float)

    private external fun nativeRepaint(handle: Long)

    private external fun nativeSetFont(handle: Long, sizePx: Float)

    private external fun nativeSetLigatures(handle: Long, enabled: Boolean)

    private external fun nativeSetPalette(handle: Long, background: Int, foreground: Int)

    private external fun nativeSetCursor(handle: Long, column: Int, row: Int, shape: Int, colour: Int)

    private external fun nativeSurfaceLost(handle: Long)

    private external fun nativeDestroy(handle: Long)
}
