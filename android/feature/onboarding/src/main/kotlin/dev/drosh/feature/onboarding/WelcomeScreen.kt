package dev.drosh.feature.onboarding

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.drosh.domain.terminal.DistroManifest
import dev.drosh.domain.terminal.SetupPreferences
import dev.drosh.designsystem.theme.DroshBackground
import dev.drosh.designsystem.theme.DroshPrimary
import dev.drosh.designsystem.theme.DroshTextMuted
import dev.drosh.designsystem.theme.LocalFontSet
import dev.drosh.designsystem.R
import dev.drosh.feature.onboarding.components.AccountSetupCard
import dev.drosh.feature.onboarding.components.DistroPicker
import dev.drosh.feature.onboarding.components.PillButtonFull
import dev.drosh.feature.onboarding.components.WelcomeBrandMark
import dev.drosh.feature.onboarding.components.WelcomeFeatureGrid
import dev.drosh.feature.onboarding.components.WelcomeHero

/**
 * The first of two onboarding screens: what Drosh is, and the account that
 * will own the Linux session. The feature list stays complete; the distro
 * picker and the account card are the two focused steps before the install
 * begins.
 *
 * No palette is picked here. The app draws in its own tokens, and setup starts
 * with the defaults — the theme is a Settings concern, not a prerequisite for
 * getting a shell. Every claim on this screen names something that ships: the
 * Ghostty VT core and our OpenGL renderer, the agent tools and provider
 * protocols, SSH, the editor, split panes, backup, the Linux rootfs and the
 * bundled locales.
 */
@Composable
fun WelcomeScreen(
    account: SetupPreferences,
    onUserNameChange: (String) -> Unit,
    onPasswordChange: (String) -> Unit,
    onDistroChange: (DistroManifest) -> Unit,
    onGetStarted: () -> Unit,
    modifier: Modifier = Modifier,
    /** An installed guest can continue even though no password is in memory. */
    isGuestReady: Boolean = false,
) {
    var entered by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { entered = true }

    val appear by animateFloatAsState(
        targetValue = if (entered) 1f else 0f,
        animationSpec = tween(durationMillis = 260),
        label = "welcome-appear",
    )
    val rise by animateFloatAsState(
        targetValue = if (entered) 0f else 12f,
        animationSpec = tween(durationMillis = 260),
        label = "welcome-rise",
    )

    Box(modifier = modifier.fillMaxSize().background(DroshBackground)) {
        // A single quiet halo behind the wordmark. It gives the page a centre
        // without introducing a second accent colour the theme does not own.
        Box(
            modifier = Modifier
                .align(Alignment.TopCenter)
                .offset(y = (-140).dp)
                .size(420.dp)
                .clip(CircleShape)
                .background(
                    Brush.radialGradient(
                        listOf(DroshPrimary.copy(alpha = 0.18f), Color.Transparent),
                    ),
                ),
        )

        Column(
            modifier = Modifier
                .fillMaxSize()
                .windowInsetsPadding(WindowInsets.statusBars)
                .verticalScroll(rememberScrollState())
                .graphicsLayer {
                    alpha = appear
                    translationY = rise
                }
                .padding(horizontal = 24.dp)
                .padding(top = 52.dp, bottom = 24.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            WelcomeBrandMark()

            Spacer(modifier = Modifier.height(28.dp))

            WelcomeHero()

            Spacer(modifier = Modifier.height(28.dp))

            Text(
                text = stringResource(R.string.welcome_features_title),
                style = TextStyle(
                    fontFamily = LocalFontSet.current.sans,
                    fontSize = 11.sp,
                    fontWeight = FontWeight.Bold,
                    letterSpacing = 1.4.sp,
                ),
                color = DroshPrimary,
                modifier = Modifier.fillMaxWidth(),
            )

            Spacer(modifier = Modifier.height(12.dp))

            WelcomeFeatureGrid()

            Spacer(modifier = Modifier.height(24.dp))

            DistroPicker(
                selected = DistroManifest.find(account.distroId) ?: DistroManifest.DEFAULT,
                onSelect = onDistroChange,
            )

            Spacer(modifier = Modifier.height(24.dp))

            AccountSetupCard(
                account = account,
                onUserNameChange = onUserNameChange,
                onPasswordChange = onPasswordChange,
            )

            Spacer(modifier = Modifier.height(20.dp))

            PillButtonFull(
                text = stringResource(R.string.welcome_get_started),
                onClick = onGetStarted,
                enabled = account.isValid || isGuestReady,
                modifier = Modifier.fillMaxWidth(),
            )

            Spacer(modifier = Modifier.height(12.dp))

            Text(
                text = stringResource(R.string.welcome_setup_note),
                style = TextStyle(
                    fontFamily = LocalFontSet.current.sans,
                    fontSize = 12.sp,
                    lineHeight = 18.sp,
                    textAlign = TextAlign.Center,
                ),
                color = DroshTextMuted,
                textAlign = TextAlign.Center,
            )
        }
    }
}

@Preview(showBackground = true)
@Composable
private fun WelcomeScreenPreview() {
    WelcomeScreen(
        account = SetupPreferences(userName = "user", password = "preview-password"),
        onUserNameChange = {},
        onPasswordChange = {},
        onDistroChange = {},
        onGetStarted = {},
    )
}
