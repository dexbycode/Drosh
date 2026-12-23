package dev.drosh.feature.onboarding

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.widget.Toast
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.drosh.domain.terminal.BootstrapError
import dev.drosh.designsystem.theme.LocalFontSet
import dev.drosh.designsystem.R
import dev.drosh.feature.onboarding.components.RecoveryActions
import dev.drosh.feature.onboarding.components.RecoveryFailureBadge
import dev.drosh.feature.onboarding.components.RecoveryLogPeek
import dev.drosh.feature.onboarding.theme.SetupPalette

/**
 * Recovery screen rendered when `BootstrapProgress.isFailed` is true.
 * Presentation is split into a failure summary, an inline log peek and the
 * recovery action list; this file owns only their state and side effects.
 */
@Composable
fun SetupRecoveryScreen(
    viewModel: BootstrapViewModel = hiltViewModel(),
    modifier: Modifier = Modifier,
) {
    val progress by viewModel.progress.collectAsStateWithLifecycle()
    val liveLogs by viewModel.liveLogs.collectAsStateWithLifecycle()
    val context = LocalContext.current
    val error: BootstrapError = progress.error ?: return

    Column(
        modifier = modifier
            .fillMaxSize()
            .background(SetupPalette.Background),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Spacer(modifier = Modifier.height(48.dp))
        Column(
            modifier = Modifier
                .widthIn(max = 480.dp)
                .fillMaxWidth()
                .padding(horizontal = 24.dp),
        ) {
            RecoveryFailureBadge(
                message = stringResource(R.string.setup_failed_message, error.step.label()),
                detail = error.shortMessage,
            )

            Spacer(modifier = Modifier.height(20.dp))

            Text(
                text = stringResource(R.string.setup_logs_title),
                color = SetupPalette.TextMuted,
                style = TextStyle(
                    fontFamily = LocalFontSet.current.sans,
                    fontSize = 11.sp,
                    fontWeight = FontWeight.Medium,
                ),
            )
            Spacer(modifier = Modifier.height(6.dp))
            RecoveryLogPeek(lines = liveLogs.takeLast(50))

            Spacer(modifier = Modifier.height(28.dp))

            RecoveryActions(
                actions = error.recoveryActions,
                onRetry = { viewModel.retry() },
                onReDownload = { viewModel.reDownloadRootfs() },
                onReset = { viewModel.resetEverything() },
                onReport = { reportIssue(context, error, liveLogs.takeLast(50)) },
            )
        }
    }
}

// ───── Side-effects ─────

private fun reportIssue(
    context: Context,
    error: BootstrapError,
    lastLogLines: List<String>,
) {
    val body = buildString {
        appendLine("**Setup failed at:** ${error.step.label()}")
        appendLine("**Error:** ${error.shortMessage}")
        appendLine()
        appendLine("**Last 50 log lines:**")
        appendLine("```")
        lastLogLines.forEach { appendLine(it) }
        appendLine("```")
        appendLine()
        appendLine("**Device:** ${android.os.Build.MANUFACTURER} ${android.os.Build.MODEL}")
        appendLine("**Android:** ${android.os.Build.VERSION.RELEASE} (API ${android.os.Build.VERSION.SDK_INT})")
        appendLine("**ABI:** ${android.os.Build.SUPPORTED_ABIS.joinToString()}")
    }
    val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
    clipboard.setPrimaryClip(ClipData.newPlainText(context.getString(R.string.setup_diagnostic), body))
    Toast.makeText(context, context.getString(R.string.setup_diagnostic_copied), Toast.LENGTH_SHORT).show()

    val intent = Intent(
        Intent.ACTION_VIEW,
        Uri.parse(GITHUB_ISSUES_URL),
    ).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    runCatching { context.startActivity(intent) }
}

private const val GITHUB_ISSUES_URL = "https://github.com/dexbycode/Drosh/issues/new"
