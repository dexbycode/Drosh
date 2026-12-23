package dev.drosh.feature.settings.keyrow

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import dagger.hilt.android.lifecycle.HiltViewModel
import dev.drosh.domain.input.InputPreferencesRepository
import dev.drosh.domain.input.keyrow.KeyRowCatalog
import dev.drosh.domain.input.keyrow.KeyRowDensity
import dev.drosh.domain.input.keyrow.KeyRowPort
import dev.drosh.domain.input.keyrow.KeyRowStyle
import javax.inject.Inject
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** The editor's state: the arrangement being edited and the bar's appearance. */
data class KeyRowEditorUiState(
    val groups: List<List<String>> = emptyList(),
    val density: KeyRowDensity = KeyRowDensity.Comfortable,
    val style: KeyRowStyle = KeyRowStyle.Flat,
    val haptics: Boolean = true,
    /** A layout Rust refused, or null. */
    val message: String? = null,
)

/**
 * Drives the key row editor.
 *
 * Every change is sent to Rust at once and the canonical arrangement it returns
 * is what the editor shows and persists — there is no Save button, and no
 * layout Rust has not accepted is ever written. The palette comes from the
 * catalog the live row draws, so a key that exists is exactly a key the row can
 * show.
 */
@HiltViewModel
class KeyRowEditorViewModel @Inject constructor(
    private val keyRow: KeyRowPort,
    private val prefs: InputPreferencesRepository,
) : ViewModel() {

    /** The palette and the ids behind the preview row. */
    val catalog: StateFlow<KeyRowCatalog> = keyRow.catalog

    private val _state = MutableStateFlow(KeyRowEditorUiState())
    val state: StateFlow<KeyRowEditorUiState> = _state.asStateFlow()

    init {
        // The live row may have been built before this screen opened; re-read
        // so the editor starts from what the row is actually showing.
        keyRow.refresh()
        _state.value = _state.value.copy(groups = keyRow.catalog.value.canonicalGroups())
        viewModelScope.launch {
            prefs.keyRowDensity.collect { density -> _state.update { it.copy(density = density) } }
        }
        viewModelScope.launch {
            prefs.keyRowStyle.collect { style -> _state.update { it.copy(style = style) } }
        }
        viewModelScope.launch {
            prefs.keyRowHaptics.collect { haptics -> _state.update { it.copy(haptics = haptics) } }
        }
    }

    /** The catalog keys the arrangement does not already place. */
    fun palette(): List<dev.drosh.domain.input.keyrow.KeySpec> {
        val placed = _state.value.groups.flatten().toSet()
        return catalog.value.keys.filterNot { it.slug in placed }
    }

    fun moveWithin(groupIndex: Int, from: Int, to: Int) {
        commit(KeyRowEditorState.moveWithin(_state.value.groups, groupIndex, from, to))
    }

    fun moveToGroup(fromGroup: Int, keyIndex: Int, toGroup: Int) {
        commit(KeyRowEditorState.moveToGroup(_state.value.groups, fromGroup, keyIndex, toGroup))
    }

    fun add(slug: String, groupIndex: Int) {
        commit(KeyRowEditorState.add(_state.value.groups, slug, groupIndex))
    }

    fun remove(groupIndex: Int, keyIndex: Int) {
        commit(KeyRowEditorState.remove(_state.value.groups, groupIndex, keyIndex))
    }

    fun reset() {
        viewModelScope.launch {
            keyRow.resetLayout()
            val groups = keyRow.catalog.value.canonicalGroups()
            _state.update { it.copy(groups = groups, message = null) }
            prefs.setKeyRowLayout(groups)
        }
    }

    fun setDensity(density: KeyRowDensity) {
        viewModelScope.launch { prefs.setKeyRowDensity(density) }
    }

    fun setHaptics(enabled: Boolean) {
        viewModelScope.launch { prefs.setKeyRowHaptics(enabled) }
    }

    fun clearMessage() {
        _state.update { it.copy(message = null) }
    }

    /**
     * Send the arrangement to Rust and keep only what it returned.
     *
     * A refused layout leaves the row and the file exactly as they were: the
     * user sees the reason, not a row Rust never agreed to.
     */
    private fun commit(next: List<List<String>>) {
        if (next == _state.value.groups) return
        viewModelScope.launch {
            val canonical = keyRow.applyLayout(next)
            if (canonical == null) {
                _state.update { it.copy(message = "That layout was refused.") }
            } else {
                _state.update { it.copy(groups = canonical, message = null) }
                prefs.setKeyRowLayout(canonical)
            }
        }
    }
}