package dev.drosh.feature.onboarding.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.drosh.designsystem.theme.LocalFontSet
import dev.drosh.feature.onboarding.theme.SetupPalette

@Composable
fun RecoveryFailureBadge(message: String, detail: String, modifier: Modifier = Modifier) {
    Row(modifier = modifier, verticalAlignment = Alignment.CenterVertically) {
        Box(
            modifier = Modifier
                .size(36.dp)
                .clip(CircleShape)
                .background(SetupPalette.Error.copy(alpha = 0.18f)),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                text = "!",
                color = SetupPalette.Error,
                style = TextStyle(
                    fontFamily = LocalFontSet.current.sans,
                    fontSize = 22.sp,
                    fontWeight = FontWeight.Bold,
                ),
            )
        }
        Spacer(modifier = Modifier.width(14.dp))
        Column {
            Text(
                text = message,
                color = SetupPalette.Text,
                style = TextStyle(
                    fontFamily = LocalFontSet.current.sans,
                    fontSize = 17.sp,
                    fontWeight = FontWeight.SemiBold,
                ),
                modifier = Modifier.semantics { heading() },
            )
            Spacer(modifier = Modifier.height(2.dp))
            Text(
                text = detail,
                color = SetupPalette.TextSecondary,
                style = TextStyle(
                    fontFamily = LocalFontSet.current.sans,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.Normal,
                ),
                maxLines = 3,
            )
        }
    }
}
