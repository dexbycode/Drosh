package dev.drosh.designsystem.locale

import android.app.Activity
import androidx.compose.runtime.compositionLocalOf

/**
 * The hosting activity.
 *
 * Provided separately from [LocalContext] because [ProvideLocale] replaces the
 * context with a localized wrapper, and anything casting the ambient context
 * to an Activity would break on that wrapper.
 */
val LocalDroshActivity = compositionLocalOf<Activity> {
    error("No activity provided; wrap the tree in the activity's setContent.")
}
