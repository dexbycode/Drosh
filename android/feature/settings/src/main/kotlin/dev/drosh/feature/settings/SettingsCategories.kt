package dev.drosh.feature.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import dev.drosh.domain.settings.DroshSettings
import dev.drosh.designsystem.theme.DroshBackground

val GROUP_GAP = 18.dp

/** Content clearance for the system bar, without insetting the background. */
@Composable
private fun statusBarInset(): Dp = WindowInsets.statusBars.asPaddingValues().calculateTopPadding()

/**
 * The frame every category screen sits in.
 *
 * One scaffold rather than eight copies of the same column: the categories
 * differ in what fills the groups and in nothing else, and a top bar that
 * behaved differently per category would be a bug factory.
 */
@Composable
fun SettingsCategoryScreen(
    title: String,
    onBack: () -> Unit,
    modifier: Modifier = Modifier,
    content: @Composable () -> Unit,
) {
    Box(
        modifier = modifier
            .fillMaxSize()
            .background(DroshBackground),
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(top = statusBarInset()),
        ) {
            SettingsTopBar(title = title, onBack = onBack)
            content()
            Spacer(Modifier.height(32.dp))
        }
    }
}

/**
 * Applies a transform produced by a row to the whole settings file.
 *
 * Public because the category screens take it: a row never writes a key,
 * it hands the whole file a transform and the store answers.
 */
typealias OnSettingsUpdate = ((DroshSettings) -> DroshSettings) -> Unit

// ── Appearance ───────────────────────────────────────────────────────────────
