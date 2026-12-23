package dev.drosh.feature.terminal.input

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dagger.hilt.android.lifecycle.HiltViewModel
import dev.drosh.domain.input.HardwareKeyboardPresence
import dev.drosh.domain.input.ImePresence
import dev.drosh.domain.input.InputPreferencesRepository
import dev.drosh.domain.input.keyrow.KeyGesture
import dev.drosh.domain.input.keyrow.KeyModifiers
import dev.drosh.domain.input.keyrow.KeyRowCatalog
import dev.drosh.domain.input.keyrow.KeyRowDensity
import dev.drosh.domain.input.keyrow.KeyRowPort
import dev.drosh.domain.input.keyrow.KeyRowStyle
import javax.inject.Inject
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch

/**
 * UI state for the on-screen modifier key row.
 *
 * Only visibility remains here: whether the user wants the bar, whether a
 * hardware keyboard makes it redundant, and whether the Drosh Keyboard already
 * brings its own row. The keys, the sticky modifiers and the bytes are Rust's
 * and arrive through [KeyRowPort].
 */
data class InputBarUiState(
    val barVisible: Boolean = false,
    val hardwareKeyboardPresent: Boolean = false,
    val droshKeyboardActive: Boolean = false,
)

/** Single source of truth for whether the modifier key row is on screen. */
@HiltViewModel
class InputBarViewModel @Inject constructor(
    private val prefs: InputPreferencesRepository,
    private val hardwareKeyboard: HardwareKeyboardPresence,
    private val imePresence: ImePresence,
    private val keyRow: KeyRowPort,
) : ViewModel() {

    private val _uiState = MutableStateFlow(InputBarUiState())
    val uiState: StateFlow<InputBarUiState> = _uiState.asStateFlow()

    /** The catalog to draw. Rust's answer, never a Kotlin list. */
    val catalog: StateFlow<KeyRowCatalog> = keyRow.catalog

    /** The sticky paint state of Ctrl, Alt and Shift. */
    val modifiers: StateFlow<KeyModifiers> = keyRow.modifiers

    /** The stored bar density. */
    val density: StateFlow<KeyRowDensity> = prefs.keyRowDensity
        .stateIn(viewModelScope, SharingStarted.Eagerly, KeyRowDensity.Comfortable)

    /** The stored bar style; v1 is always flat. */
    val style: StateFlow<KeyRowStyle> = prefs.keyRowStyle
        .stateIn(viewModelScope, SharingStarted.Eagerly, KeyRowStyle.Flat)

    /** Whether the row buzzes on a press. */
    val haptics: StateFlow<Boolean> = prefs.keyRowHaptics
        .stateIn(viewModelScope, SharingStarted.Eagerly, true)

    init {
        observePreferences()
        observeHardwareKeyboard()
        observeDroshKeyboard()
        observeStoredLayout()
    }

    /**
     * Re-apply whatever layout is stored whenever it changes.
     *
     * This is also the external-edit path: a shell rewriting `settings.toml`
     * reloads into the store, the flow emits, and the row changes without a
     * restart. Nothing is written back here — the editor is the only writer of
     * a canonical layout — so reacting to the file cannot feed itself.
     */
    private fun observeStoredLayout() {
        viewModelScope.launch {
            prefs.keyRowLayout.collect { groups ->
                if (groups == null) keyRow.resetLayout() else keyRow.applyLayout(groups)
            }
        }
    }

    private fun observePreferences() {
        viewModelScope.launch {
            prefs.extraKeysBarVisible.collect { visible ->
                _uiState.value = _uiState.value.copy(barVisible = visible)
            }
        }
    }

    private fun observeHardwareKeyboard() {
        viewModelScope.launch {
            hardwareKeyboard.isPresent.collect { present ->
                _uiState.value = _uiState.value.copy(hardwareKeyboardPresent = present)
            }
        }
    }

    private fun observeDroshKeyboard() {
        viewModelScope.launch {
            imePresence.droshKeyboardActive.collect { active ->
                _uiState.value = _uiState.value.copy(droshKeyboardActive = active)
            }
        }
    }

    /** Re-reads the active input method; the user may have switched it away. */
    fun refreshImePresence() = imePresence.refresh()

    fun toggleBarVisible() {
        val next = !_uiState.value.barVisible
        viewModelScope.launch { prefs.setExtraKeysBarVisible(next) }
    }

    /** Send one row press; Rust decides the bytes and the sticky result. */
    fun press(keyId: Int, gesture: KeyGesture) {
        keyRow.press(keyId, gesture)
    }
}