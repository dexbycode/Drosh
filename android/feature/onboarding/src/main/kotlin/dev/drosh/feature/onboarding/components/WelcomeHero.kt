package dev.drosh.feature.onboarding.components

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.drosh.designsystem.theme.DroshPrimary
import dev.drosh.designsystem.theme.DroshText
import dev.drosh.designsystem.theme.DroshTextSecondary
import dev.drosh.designsystem.theme.LocalFontSet
import dev.drosh.designsystem.R

@Composable
fun WelcomeHero(modifier: Modifier = Modifier) {
    Column(modifier = modifier, horizontalAlignment = Alignment.CenterHorizontally) {
        Text(
            text = stringResource(R.string.welcome_headline),
            style = TextStyle(
                fontFamily = LocalFontSet.current.sans,
                fontWeight = FontWeight.ExtraBold,
                fontSize = 29.sp,
                lineHeight = 35.sp,
                letterSpacing = 0.4.sp,
                textAlign = TextAlign.Center,
            ),
            color = DroshText,
            textAlign = TextAlign.Center,
            modifier = Modifier.semantics { heading() },
        )

        Spacer(modifier = Modifier.height(6.dp))

        Text(
            text = stringResource(R.string.welcome_headline_accent),
            style = TextStyle(
                fontFamily = LocalFontSet.current.sans,
                fontStyle = FontStyle.Italic,
                fontWeight = FontWeight.SemiBold,
                fontSize = 22.sp,
                textAlign = TextAlign.Center,
            ),
            color = DroshPrimary,
        )

        Spacer(modifier = Modifier.height(14.dp))

        Text(
            text = stringResource(R.string.welcome_subtitle),
            style = TextStyle(
                fontFamily = LocalFontSet.current.sans,
                fontSize = 14.sp,
                lineHeight = 21.sp,
                textAlign = TextAlign.Center,
            ),
            color = DroshTextSecondary,
            textAlign = TextAlign.Center,
        )
    }
}
