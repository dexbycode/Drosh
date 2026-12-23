package dev.drosh.feature.onboarding.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.drosh.domain.terminal.BootstrapProgress
import dev.drosh.designsystem.theme.DroshBorderSubtle
import dev.drosh.designsystem.theme.DroshPrimary
import dev.drosh.designsystem.theme.DroshTextMuted
import dev.drosh.designsystem.theme.DroshTextSecondary
import dev.drosh.designsystem.theme.LocalFontSet
import dev.drosh.designsystem.R

@Composable
fun SetupProgressBar(progress: BootstrapProgress, modifier: Modifier = Modifier) {
    val pct = progress.percent.coerceIn(0, 100)
    val etaSec = (progress.estimatedRemainingMs ?: 0L) / 1000L

    Column(modifier = modifier.fillMaxWidth()) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(8.dp)
                .clip(RoundedCornerShape(4.dp))
                .background(DroshBorderSubtle.copy(alpha = 0.4f))
                .semantics {
                    progressBarRangeInfo = ProgressBarRangeInfo(
                        current = pct.toFloat(),
                        range = 0f..100f,
                    )
                },
        ) {
            Box(
                modifier = Modifier
                    .fillMaxWidth(fraction = pct / 100f)
                    .height(8.dp)
                    .clip(RoundedCornerShape(4.dp))
                    .background(DroshPrimary),
            )
        }

        Spacer(modifier = Modifier.height(8.dp))

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = "$pct%",
                style = TextStyle(
                    fontFamily = LocalFontSet.current.mono,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.SemiBold,
                ),
                color = DroshTextSecondary,
            )
            Text(
                text = when {
                    progress.isReady -> stringResource(R.string.setup_progress_done)
                    etaSec <= 0L -> stringResource(R.string.setup_progress_finalizing)
                    else -> stringResource(R.string.setup_progress_eta, etaSec)
                },
                style = TextStyle(
                    fontFamily = LocalFontSet.current.sans,
                    fontSize = 12.sp,
                ),
                color = DroshTextMuted,
            )
        }
    }
}
