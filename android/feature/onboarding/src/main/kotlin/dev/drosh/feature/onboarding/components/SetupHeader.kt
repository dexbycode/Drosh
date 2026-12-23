package dev.drosh.feature.onboarding.components

import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.drosh.designsystem.theme.DroshPrimary
import dev.drosh.designsystem.theme.DroshText
import dev.drosh.designsystem.theme.DroshTextSecondary
import dev.drosh.designsystem.theme.LocalFontSet
import dev.drosh.designsystem.icons.DroshIcons
import dev.drosh.designsystem.R

@Composable
fun SetupHeader(currentMessage: String, modifier: Modifier = Modifier) {
    androidx.compose.foundation.layout.Column(modifier = modifier) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(
                imageVector = DroshIcons.Terminal,
                contentDescription = null,
                tint = DroshPrimary,
                modifier = Modifier.size(22.dp),
            )
            Spacer(modifier = Modifier.width(8.dp))
            Text(
                text = stringResource(R.string.welcome_brand),
                style = TextStyle(
                    fontFamily = LocalFontSet.current.sans,
                    fontWeight = FontWeight.ExtraBold,
                    fontSize = 15.sp,
                    letterSpacing = 2.sp,
                ),
                color = DroshText,
            )
        }

        Spacer(modifier = Modifier.height(24.dp))

        Text(
            text = stringResource(R.string.setup_title),
            style = TextStyle(
                fontFamily = LocalFontSet.current.sans,
                fontWeight = FontWeight.ExtraBold,
                fontSize = 26.sp,
                letterSpacing = 0.4.sp,
            ),
            color = DroshText,
            modifier = Modifier.semantics { heading() },
        )

        Spacer(modifier = Modifier.height(6.dp))

        Text(
            text = stringResource(R.string.setup_subtitle),
            style = TextStyle(
                fontFamily = LocalFontSet.current.sans,
                fontSize = 13.sp,
                lineHeight = 19.sp,
            ),
            color = DroshTextSecondary,
        )

        Spacer(modifier = Modifier.height(20.dp))

        Text(
            text = currentMessage,
            style = TextStyle(
                fontFamily = LocalFontSet.current.mono,
                fontSize = 12.sp,
            ),
            color = DroshPrimary,
            modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
        )
    }
}
