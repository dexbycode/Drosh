package dev.drosh.feature.onboarding.components

import dev.drosh.feature.onboarding.label

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.drosh.domain.terminal.RecoveryAction
import dev.drosh.designsystem.theme.LocalFontSet
import dev.drosh.designsystem.R
import dev.drosh.feature.onboarding.theme.SetupPalette

@Composable
fun RecoveryActions(
    actions: List<RecoveryAction>,
    onRetry: () -> Unit,
    onReDownload: () -> Unit,
    onReset: () -> Unit,
    onReport: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier = modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        actions.forEach { action ->
            when (action) {
                RecoveryAction.Retry -> RecoveryButton(
                    label = stringResource(R.string.action_retry),
                    sublabel = stringResource(R.string.setup_retry_sublabel),
                    accent = SetupPalette.Primary,
                    onClick = onRetry,
                )
                RecoveryAction.ReDownloadRootfs -> RecoveryButton(
                    label = stringResource(R.string.setup_redownload_label),
                    sublabel = stringResource(R.string.setup_redownload_sublabel),
                    accent = SetupPalette.Primary,
                    onClick = onReDownload,
                )
                RecoveryAction.ResetEverything -> RecoveryButton(
                    label = stringResource(R.string.setup_reset_label),
                    sublabel = stringResource(R.string.setup_reset_sublabel),
                    accent = SetupPalette.Warning,
                    onClick = onReset,
                )
                RecoveryAction.ReportIssue -> RecoveryButton(
                    label = stringResource(R.string.setup_report_label),
                    sublabel = stringResource(R.string.setup_report_sublabel),
                    accent = SetupPalette.TextSecondary,
                    onClick = onReport,
                )
            }
        }
    }
}

@Composable
private fun RecoveryButton(
    label: String,
    sublabel: String,
    accent: Color,
    onClick: () -> Unit,
) {
    OutlinedButton(
        onClick = onClick,
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 60.dp),
        shape = RoundedCornerShape(12.dp),
        border = BorderStroke(1.dp, accent),
        colors = ButtonDefaults.outlinedButtonColors(
            contentColor = SetupPalette.Text,
        ),
        contentPadding = PaddingValues(horizontal = 16.dp, vertical = 12.dp),
    ) {
        Column(modifier = Modifier.fillMaxWidth()) {
            Text(
                text = label,
                color = accent,
                style = TextStyle(
                    fontFamily = LocalFontSet.current.sans,
                    fontSize = 14.sp,
                    fontWeight = FontWeight.SemiBold,
                ),
            )
            Spacer(modifier = Modifier.height(2.dp))
            Text(
                text = sublabel,
                color = SetupPalette.TextMuted,
                style = TextStyle(
                    fontFamily = LocalFontSet.current.sans,
                    fontSize = 11.sp,
                ),
            )
        }
    }
}
