package dev.drosh.data.input

import dev.drosh.domain.input.InputPreferencesRepository
import dev.drosh.domain.input.keyrow.KeyRowDensity
import dev.drosh.domain.input.keyrow.KeyRowStyle
import dev.drosh.domain.settings.SettingsRepository
import dev.drosh.domain.settings.SettingsStore
import javax.inject.Inject
import javax.inject.Singleton
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map

/**
 * Delegates [InputPreferencesRepository] to the shared settings surface.
 *
 * Visibility goes through [SettingsRepository] like every other switch; the key
 * row's layout and appearance go through [SettingsStore] because they are part
 * of the same snapshot as the rest of the file. Reading them from the store's
 * flow is what makes an external `settings.toml` edit reach the row without a
 * restart.
 */
@Singleton
class SettingsInputPreferencesRepository @Inject constructor(
    private val settings: SettingsRepository,
    private val store: SettingsStore,
) : InputPreferencesRepository {

    override val extraKeysBarVisible: Flow<Boolean> = settings.extraKeysBarVisible

    override suspend fun setExtraKeysBarVisible(visible: Boolean) {
        settings.setExtraKeysBarVisible(visible)
    }

    override val keyRowLayout: Flow<List<List<String>>?> =
        store.settings.map { it.input.keyRow.groups }.distinctUntilChanged()

    override val keyRowDensity: Flow<KeyRowDensity> =
        store.settings.map { it.input.keyRow.density }.distinctUntilChanged()

    override val keyRowStyle: Flow<KeyRowStyle> =
        store.settings.map { it.input.keyRow.style }.distinctUntilChanged()

    override val keyRowHaptics: Flow<Boolean> =
        store.settings.map { it.input.keyRow.haptics }.distinctUntilChanged()

    override suspend fun setKeyRowLayout(groups: List<List<String>>) {
        store.update { current ->
            current.copy(input = current.input.copy(keyRow = current.input.keyRow.copy(groups = groups)))
        }
    }

    override suspend fun setKeyRowDensity(density: KeyRowDensity) {
        store.update { current ->
            current.copy(input = current.input.copy(keyRow = current.input.keyRow.copy(density = density)))
        }
    }

    override suspend fun setKeyRowStyle(style: KeyRowStyle) {
        store.update { current ->
            current.copy(input = current.input.copy(keyRow = current.input.keyRow.copy(style = style)))
        }
    }

    override suspend fun setKeyRowHaptics(enabled: Boolean) {
        store.update { current ->
            current.copy(input = current.input.copy(keyRow = current.input.keyRow.copy(haptics = enabled)))
        }
    }
}