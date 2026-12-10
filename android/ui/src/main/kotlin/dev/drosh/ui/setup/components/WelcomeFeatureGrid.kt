package dev.drosh.ui.setup.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.drosh.theme.DroshPrimary
import dev.drosh.theme.DroshSurface
import dev.drosh.theme.DroshText
import dev.drosh.theme.DroshTextMuted
import dev.drosh.theme.LocalFontSet
import dev.drosh.ui.DroshIcons
import dev.drosh.ui.R

private data class WelcomeFeature(
    val icon: ImageVector,
    val title: String,
    val detail: String,
)

/** The eight capabilities, kept in the same order as the original welcome page. */
@Composable
fun WelcomeFeatureGrid(modifier: Modifier = Modifier) {
    val features = listOf(
        WelcomeFeature(
            icon = DroshIcons.Terminal,
            title = stringResource(R.string.welcome_feature_terminal_title),
            detail = stringResource(R.string.welcome_feature_terminal_detail),
        ),
        WelcomeFeature(
            icon = DroshIcons.Brain,
            title = stringResource(R.string.welcome_feature_agent_title),
            detail = stringResource(R.string.welcome_feature_agent_detail),
        ),
        WelcomeFeature(
            icon = DroshIcons.Globe,
            title = stringResource(R.string.welcome_feature_ssh_title),
            detail = stringResource(R.string.welcome_feature_ssh_detail),
        ),
        WelcomeFeature(
            icon = DroshIcons.Pencil,
            title = stringResource(R.string.welcome_feature_editor_title),
            detail = stringResource(R.string.welcome_feature_editor_detail),
        ),
        WelcomeFeature(
            icon = DroshIcons.PanelLeft,
            title = stringResource(R.string.welcome_feature_panes_title),
            detail = stringResource(R.string.welcome_feature_panes_detail),
        ),
        WelcomeFeature(
            icon = DroshIcons.Archive,
            title = stringResource(R.string.welcome_feature_backup_title),
            detail = stringResource(R.string.welcome_feature_backup_detail),
        ),
        WelcomeFeature(
            icon = DroshIcons.ShieldCheck,
            title = stringResource(R.string.welcome_feature_shell_title),
            detail = stringResource(R.string.welcome_feature_shell_detail),
        ),
        WelcomeFeature(
            icon = DroshIcons.Languages,
            title = stringResource(R.string.welcome_feature_locales_title),
            detail = stringResource(R.string.welcome_feature_locales_detail),
        ),
    )

    Column(modifier = modifier.fillMaxWidth()) {
        features.chunked(2).forEachIndexed { rowIndex, row ->
            if (rowIndex > 0) Spacer(modifier = Modifier.height(8.dp))
            Row {
                row.forEachIndexed { columnIndex, feature ->
                    if (columnIndex > 0) Spacer(modifier = Modifier.width(8.dp))
                    WelcomeFeatureCard(
                        feature = feature,
                        modifier = Modifier.weight(1f),
                    )
                }
            }
        }
    }
}

@Composable
private fun WelcomeFeatureCard(
    feature: WelcomeFeature,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier = modifier
            .clip(RoundedCornerShape(14.dp))
            .background(DroshSurface)
            .padding(horizontal = 12.dp, vertical = 12.dp),
    ) {
        androidx.compose.foundation.layout.Box(
            modifier = Modifier
                .size(28.dp)
                .clip(CircleShape)
                .background(DroshPrimary.copy(alpha = 0.12f)),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                imageVector = feature.icon,
                contentDescription = null,
                tint = DroshPrimary,
                modifier = Modifier.size(16.dp),
            )
        }
        Spacer(modifier = Modifier.height(8.dp))
        Text(
            text = feature.title,
            style = TextStyle(
                fontFamily = LocalFontSet.current.sans,
                fontSize = 13.sp,
                fontWeight = FontWeight.SemiBold,
            ),
            color = DroshText,
        )
        Spacer(modifier = Modifier.height(2.dp))
        Text(
            text = feature.detail,
            style = TextStyle(
                fontFamily = LocalFontSet.current.sans,
                fontSize = 11.sp,
                lineHeight = 15.sp,
            ),
            color = DroshTextMuted,
            minLines = 2,
            maxLines = 2,
        )
    }
}
