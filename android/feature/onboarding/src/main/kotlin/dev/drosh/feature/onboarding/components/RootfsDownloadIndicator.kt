package dev.drosh.feature.onboarding.components

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.drosh.domain.terminal.RootfsDownloadProgress
import dev.drosh.designsystem.theme.DroshBorderSubtle
import dev.drosh.designsystem.theme.DroshPrimary
import dev.drosh.designsystem.theme.DroshTextSecondary
import dev.drosh.designsystem.theme.LocalFontSet
import dev.drosh.designsystem.R

/**
 * Byte-level progress for the large Ubuntu Server archive.
 *
 * Hidden until the first sample arrives and once the download is complete:
 * before that there is nothing honest to show, and after it the stepper carries
 * the rest of the install. MB are decimal (bytes / 1_000_000), matching what the
 * release directory reports.
 */
@Composable
fun RootfsDownloadIndicator(
    download: RootfsDownloadProgress?,
    onCancel: () -> Unit,
    modifier: Modifier = Modifier,
) {
    if (download == null) return
    if (download.totalBytes > 0L && download.downloadedBytes >= download.totalBytes) return
    val fraction = if (download.totalBytes > 0L) {
        (download.downloadedBytes.toFloat() / download.totalBytes.toFloat()).coerceIn(0f, 1f)
    } else {
        0f
    }
    Column(modifier = modifier.fillMaxWidth()) {
        LinearProgressIndicator(
            progress = { fraction },
            modifier = Modifier
                .fillMaxWidth()
                .height(6.dp)
                .clip(RoundedCornerShape(3.dp)),
            color = DroshPrimary,
            trackColor = DroshBorderSubtle.copy(alpha = 0.4f),
        )
        Spacer(modifier = Modifier.height(8.dp))
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                text = if (download.totalBytes > 0L) {
                    stringResource(
                        R.string.setup_download_progress,
                        download.downloadedBytes / BYTES_PER_MB,
                        download.totalBytes / BYTES_PER_MB,
                        download.bytesPerSecond / BYTES_PER_MB,
                    )
                } else {
                    stringResource(
                        R.string.setup_download_progress_unknown,
                        download.downloadedBytes / BYTES_PER_MB,
                        download.bytesPerSecond / BYTES_PER_MB,
                    )
                },
                style = TextStyle(
                    fontFamily = LocalFontSet.current.sans,
                    fontSize = 12.sp,
                ),
                color = DroshTextSecondary,
                modifier = Modifier.weight(1f),
            )
            TextButton(
                onClick = onCancel,
                modifier = Modifier.heightIn(min = 48.dp),
            ) {
                Text(
                    text = stringResource(R.string.setup_cancel),
                    color = DroshPrimary,
                    fontSize = 12.sp,
                )
            }
        }
    }
}

private const val BYTES_PER_MB = 1_000_000f
