package dev.drosh.domain.input

import dev.drosh.domain.input.keyrow.KeyRowDensity
import dev.drosh.domain.input.keyrow.KeyRowStyle
import kotlinx.coroutines.flow.Flow

/**
 * User preferences for the on-screen input system.
 *
 * Two things live here: whether the modifier key row is shown, and the layout
 * and appearance it was last given. The layout is stored as slugs — the
 * catalog's stable names — and `null` means "Rust's default", so a row the user
 * never edited follows the catalog rather than a frozen copy of it.
 */
interface InputPreferencesRepository {

    /** Hot stream of the bar-visibility flag. Emits false on first launch. */
    val extraKeysBarVisible: Flow<Boolean>

    /** Persists the bar-visibility flag. */
    suspend fun setExtraKeysBarVisible(visible: Boolean)

    /** The stored arrangement as slugs, or null for Rust's default. */
    val keyRowLayout: Flow<List<List<String>>?>

    /** The stored bar density. */
    val keyRowDensity: Flow<KeyRowDensity>

    /** The stored bar style. */
    val keyRowStyle: Flow<KeyRowStyle>

    /** Whether the row should buzz on a press. */
    val keyRowHaptics: Flow<Boolean>

    /** Persists the arrangement exactly as Rust returned it. */
    suspend fun setKeyRowLayout(groups: List<List<String>>)

    suspend fun setKeyRowDensity(density: KeyRowDensity)

    suspend fun setKeyRowStyle(style: KeyRowStyle)

    suspend fun setKeyRowHaptics(enabled: Boolean)
}