package dev.drosh.data.input

import dev.drosh.domain.input.InputPreferencesRepository
import dev.drosh.domain.settings.SettingsRepository
import javax.inject.Inject
import javax.inject.Singleton
import kotlinx.coroutines.flow.Flow

/**
 * Delegates [InputPreferencesRepository] to the shared
 * [SettingsRepository]. Kept as its own type so the UI can depend on a
 * narrow interface (input-system concerns only) without dragging the
 * whole settings surface along.
 *
 * UNTESTED — verify before use in production.
 */
@Singleton
class SettingsInputPreferencesRepository @Inject constructor(
    private val settings: SettingsRepository,
) : InputPreferencesRepository {

    override val extraKeysBarVisible: Flow<Boolean> = settings.extraKeysBarVisible

    override suspend fun setExtraKeysBarVisible(visible: Boolean) {
        settings.setExtraKeysBarVisible(visible)
    }
}
