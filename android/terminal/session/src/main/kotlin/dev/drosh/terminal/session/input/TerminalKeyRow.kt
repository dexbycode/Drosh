package dev.drosh.terminal.session.input

import dev.drosh.domain.input.keyrow.KeyGesture
import dev.drosh.domain.input.keyrow.KeyModifiers
import dev.drosh.domain.input.keyrow.KeyRowCatalog
import dev.drosh.domain.input.keyrow.KeyRowLayoutRequest
import dev.drosh.domain.input.keyrow.KeyRowPort
import dev.drosh.terminal.engine.input.KeyRowStateTracker
import dev.drosh.terminal.engine.ffi.KeyRowBindings
import dev.drosh.terminal.session.TerminalSessionCoordinator
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.launchIn
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.onEach
import kotlinx.coroutines.flow.stateIn
import kotlinx.serialization.json.Json

/**
 * The live modifier key row, bound to the focused engine pane.
 *
 * Rust resolves the press and produces the bytes; this class finds the focused
 * handle, asks Rust for the bytes and writes them through the pane's transport.
 * It also keeps the sticky paint state in step with the engine, including a
 * physical key that consumed the armed bits before the row saw them.
 */
class TerminalKeyRow(
    private val coordinator: TerminalSessionCoordinator,
) : KeyRowPort {

    private val scope = CoroutineScope(Dispatchers.Main + SupervisorJob())
    private val json = Json { encodeDefaults = true }

    private val initial = readCatalog() ?: KeyRowCatalog.EMPTY
    private val _catalog = MutableStateFlow(initial)
    override val catalog: StateFlow<KeyRowCatalog> = _catalog.asStateFlow()

    /** Rust's default arrangement, captured before any stored layout lands. */
    private val defaultGroups: List<List<String>> = initial.canonicalGroups()

    override val modifiers: StateFlow<KeyModifiers> =
        KeyRowStateTracker.maskFlow
            .map { KeyModifiers.fromMask(it) }
            .stateIn(scope, SharingStarted.Eagerly, KeyModifiers.Off)

    init {
        coordinator.focusedPane.onEach { bindFocused() }.launchIn(scope)
        bindFocused()
    }

    override fun press(keyId: Int, gesture: KeyGesture) {
        val handle = coordinator.focusedKeyRowHandle()
        if (handle == 0L) return
        val out = ByteArray(MAX_KEY_BYTES)
        val written = KeyRowBindings.press(handle, keyId, gesture.nativeCode, out)
        if (written > 0) coordinator.writeToFocused(out.copyOf(written))
        // A modifier press changed the sticky set; a key press consumed it.
        KeyRowStateTracker.refresh()
    }

    override suspend fun applyLayout(groups: List<List<String>>): List<List<String>>? {
        val request = json.encodeToString(
            KeyRowLayoutRequest.serializer(),
            KeyRowLayoutRequest(groups = groups),
        )
        val canonical = KeyRowBindings.applyLayout(request) ?: return null
        val parsed = KeyRowCatalog.fromJson(canonical) ?: return null
        _catalog.value = parsed
        // A layout change is a new row: no armed modifier survives it.
        resetEveryPane()
        return parsed.canonicalGroups()
    }

    override suspend fun resetLayout() {
        applyLayout(defaultGroups)
    }

    override fun refresh() {
        readCatalog()?.let { _catalog.value = it }
        bindFocused()
    }

    override fun writeText(text: String) {
        val handle = coordinator.focusedKeyRowHandle()
        if (handle == 0L) return
        // Kitty sequences for modified keys are much longer than four bytes
        // per character; leave room for the longest encoded sequence.
        val out = ByteArray(maxOf(MAX_KEY_BYTES, text.toByteArray(Charsets.UTF_8).size + text.length * 16 + 16))
        val written = KeyRowBindings.text(handle, text, out)
        if (written > 0) coordinator.writeToFocused(out.copyOf(written))
        KeyRowStateTracker.refresh()
    }

    private fun bindFocused() {
        KeyRowStateTracker.bind(coordinator.focusedKeyRowHandle())
    }

    private fun readCatalog(): KeyRowCatalog? = KeyRowCatalog.fromJson(KeyRowBindings.catalog())

    private fun resetEveryPane() {
        coordinator.keyRowHandles().forEach { KeyRowBindings.resetModifiers(it) }
        KeyRowStateTracker.reset()
        bindFocused()
    }

    private val KeyGesture.nativeCode: Int
        get() = when (this) {
            KeyGesture.Tap -> 0
            KeyGesture.LongPress -> 1
        }

    private companion object {
        /** The longest sequence one key can produce, matching the native bound. */
        const val MAX_KEY_BYTES = 256
    }
}