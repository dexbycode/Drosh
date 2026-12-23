package dev.drosh.feature.settings.backup

import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue

/**
 * The steps the repository reports, as something a person reads.
 *
 * The contract asks the repository for "short, stable" step names and says the
 * UI may map them to a phrase — the phrase is what the progress row shows.
 * Known names are mapped; anything unknown falls through unchanged, so a step
 * the repository learns later still reaches the screen rather than being
 * swallowed as blank.
 */
internal fun stepLabel(step: String): String = when (step) {
    "settings" -> STEP_SETTINGS
    "app data" -> STEP_APP_DATA
    "database" -> STEP_DATABASE
    "themes" -> STEP_THEMES
    "snippets" -> STEP_SNIPPETS
    "input preferences" -> STEP_INPUT_PREFS
    "rootfs" -> STEP_ROOTFS
    "manifest" -> STEP_MANIFEST
    "verifying" -> STEP_VERIFYING
    else -> step
}
