package dev.drosh.feature.onboarding

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.drosh.domain.terminal.BootstrapProgress
import dev.drosh.domain.terminal.BootstrapStep
import dev.drosh.domain.terminal.RootfsDownloadProgress
import dev.drosh.domain.terminal.StepState
import dev.drosh.designsystem.theme.DroshBackground
import dev.drosh.designsystem.theme.DroshTextMuted
import dev.drosh.designsystem.theme.LocalFontSet
import dev.drosh.designsystem.R
import dev.drosh.feature.onboarding.components.LiveLogCard
import dev.drosh.feature.onboarding.components.RootfsDownloadIndicator
import dev.drosh.feature.onboarding.components.SetupHeader
import dev.drosh.feature.onboarding.components.SetupProgressBar
import dev.drosh.feature.onboarding.components.StepHistoryStack

/**
 * The second of two onboarding screens: the one-time install, shown while it
 * runs. It only reports the pipeline started by the welcome account form;
 * there are no additional wizard choices on this page.
 */
@Composable
fun SetupScreen(
    modifier: Modifier = Modifier,
    viewModel: SetupWizardViewModel = hiltViewModel(),
) {
    val progress by viewModel.progress.collectAsStateWithLifecycle()
    val logs by viewModel.liveLogs.collectAsStateWithLifecycle()
    val logDrawerOpen by viewModel.isLogDrawerOpen.collectAsStateWithLifecycle()
    val rootfsDownload by viewModel.rootfsDownload.collectAsStateWithLifecycle()

    SetupContent(
        progress = progress,
        logs = logs,
        logDrawerOpen = logDrawerOpen,
        rootfsDownload = rootfsDownload,
        onToggleLogDrawer = viewModel::toggleLogDrawer,
        onCancelDownload = viewModel::cancelSetup,
        modifier = modifier,
    )
}

@Composable
private fun SetupContent(
    progress: BootstrapProgress,
    logs: List<String>,
    logDrawerOpen: Boolean,
    rootfsDownload: RootfsDownloadProgress?,
    onToggleLogDrawer: () -> Unit,
    onCancelDownload: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Box(modifier = modifier.fillMaxSize().background(DroshBackground)) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .windowInsetsPadding(WindowInsets.statusBars)
                .padding(horizontal = 24.dp)
                .padding(top = 52.dp, bottom = 24.dp),
        ) {
            SetupHeader(currentMessage = progress.currentMessage)

            Spacer(modifier = Modifier.height(12.dp))

            SetupProgressBar(progress = progress)

            Spacer(modifier = Modifier.height(12.dp))

            RootfsDownloadIndicator(
                download = rootfsDownload,
                onCancel = onCancelDownload,
            )

            Spacer(modifier = Modifier.height(20.dp))

            StepHistoryStack(progress = progress)

            Spacer(modifier = Modifier.weight(1f))

            LiveLogCard(
                lines = logs,
                expanded = logDrawerOpen,
                onToggleOpen = onToggleLogDrawer,
            )

            Spacer(modifier = Modifier.height(16.dp))

            Text(
                text = stringResource(R.string.setup_keep_open_note),
                style = TextStyle(
                    fontFamily = LocalFontSet.current.sans,
                    fontSize = 12.sp,
                    textAlign = TextAlign.Center,
                ),
                color = DroshTextMuted,
                modifier = Modifier.fillMaxWidth(),
            )
        }
    }
}

@Preview(showBackground = true)
@Composable
private fun SetupScreenPreview() {
    SetupContent(
        progress = BootstrapProgress(
            currentStep = BootstrapStep.Configuring,
            stepStates = mapOf(
                BootstrapStep.Extracting to StepState.Done,
                BootstrapStep.Configuring to StepState.Active,
                BootstrapStep.Optimizing to StepState.Pending,
            ),
            percent = 45,
            estimatedRemainingMs = 22_000L,
            currentMessage = "Preparing bash...",
        ),
        logs = listOf("→ Extracting Ubuntu rootfs…", "✓ Rootfs extracted."),
        logDrawerOpen = false,
        rootfsDownload = RootfsDownloadProgress(
            downloadedBytes = 84_300_000L,
            totalBytes = 210_312_616L,
            bytesPerSecond = 12_400_000L,
        ),
        onToggleLogDrawer = {},
        onCancelDownload = {},
    )
}
