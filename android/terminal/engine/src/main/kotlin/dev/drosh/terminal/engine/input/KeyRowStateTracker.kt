package dev.drosh.terminal.engine.input

import dev.drosh.terminal.engine.ffi.KeyRowBindings
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * The last sticky-modifier mask the engine reported for the focused session.
 *
 * The row is per session, so the tracker follows the focused handle: bind when
 * focus moves, refresh after a press, and account for a physical key that used
 * the armed bits before the row ever saw them. It knows no session type — only
 * a `Long` handle and an integer mask — and it is a process singleton because
 * there is one focused row, whichever pane writes the bytes.
 */
object KeyRowStateTracker {

    private var handle: Long = 0L

    private val _mask = MutableStateFlow(0)

    /** The two-bits-per-modifier paint mask, as Rust reported it. */
    val maskFlow: StateFlow<Int> = _mask.asStateFlow()

    /** Follow [handle] and read its current state. */
    @Synchronized
    fun bind(handle: Long) {
        this.handle = handle
        refresh()
    }

    /** Stop following any handle and report off. */
    @Synchronized
    fun unbind() {
        handle = 0L
        _mask.value = 0
    }

    /** Re-read the tracked handle. */
    @Synchronized
    fun refresh() {
        val current = handle
        _mask.value = if (current == 0L) 0 else KeyRowBindings.modifiers(current)
    }

    /**
     * A physical key was encoded against [consumedHandle].
     *
     * Only the tracked handle matters: a keystroke in the unfocused pane must
     * not repaint the row that belongs to the focused one.
     */
    fun consumed(consumedHandle: Long) {
        if (consumedHandle != 0L && consumedHandle == handle) refresh()
    }

    /** Clear the tracked handle's sticky set and report off. */
    @Synchronized
    fun reset() {
        val current = handle
        if (current != 0L) KeyRowBindings.resetModifiers(current)
        _mask.value = 0
    }
}