package dev.drosh.feature.onboarding

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.drosh.domain.terminal.BootstrapStep
import dev.drosh.designsystem.theme.DroshBackground
import dev.drosh.feature.onboarding.components.WormPageIndicator

/**
 * The two-screen onboarding flow: a presentation of Drosh, then the one-time
 * install. There is no theme page and no third "ready" page — the install
 * screen hands straight off to the terminal when the bootstrap finishes.
 *
 * Failure leaves the flow entirely: [onSetupFailed] opens the recovery route,
 * which stays available as the diagnostic path.
 */
@Composable
fun SetupFlowScreen(
    onReady: () -> Unit,
    onSetupFailed: () -> Unit,
    modifier: Modifier = Modifier,
    viewModel: SetupWizardViewModel = hiltViewModel(),
) {
    var currentPage by rememberSaveable { mutableStateOf(0) }
    val progress by viewModel.progress.collectAsStateWithLifecycle()
    val account by viewModel.account.collectAsStateWithLifecycle()

    if (progress.isFailed) {
        onSetupFailed()
        return
    }

    // The bootstrap finishing is the hand-off. Keyed on the page as well as
    // readiness: a device that was already installed can report ready before
    // the user leaves the welcome screen, and the transition into the setup
    // page must still open the terminal rather than showing a finished bar.
    LaunchedEffect(progress.isReady, currentPage) {
        if (progress.isReady && currentPage == 1) {
            onReady()
        }
    }

    // A process death loses the in-memory password by design. If Android also
    // restored the install page, return to the account form instead of leaving
    // a stranded, idle progress screen with no way to start again.
    LaunchedEffect(currentPage, account.isValid, progress.currentStep) {
        if (currentPage == 1 && !account.isValid && progress.currentStep == BootstrapStep.Idle) {
            currentPage = 0
        }
    }

    val slideDistance = 32
    val durationEnter = 280
    val durationExit = 250

    Box(
        modifier = modifier
            .fillMaxSize()
            .background(DroshBackground),
    ) {
        AnimatedContent(
            targetState = currentPage,
            transitionSpec = {
                val isForward = targetState > initialState
                val slideIn = slideInHorizontally(
                    animationSpec = tween(durationMillis = durationEnter),
                    initialOffsetX = { if (isForward) -slideDistance else slideDistance },
                )
                val slideOut = slideOutHorizontally(
                    animationSpec = tween(durationMillis = durationExit),
                    targetOffsetX = { if (isForward) slideDistance else -slideDistance },
                )
                (slideIn + fadeIn(animationSpec = tween(durationMillis = durationEnter))) togetherWith
                    (slideOut + fadeOut(animationSpec = tween(durationMillis = durationExit)))
            },
            label = "setup-flow",
        ) { page ->
            when (page) {
                0 -> WelcomeScreen(
                    account = account,
                    onUserNameChange = viewModel::setUserName,
                    onPasswordChange = viewModel::setPassword,
                    onDistroChange = viewModel::setDistro,
                    onGetStarted = {
                        when {
                            // An installed guest needs no new account. Move to
                            // the install page so its Ready effect hands off
                            // to the terminal, even if a completion flag was
                            // lost just after the last successful install.
                            progress.isReady -> currentPage = 1
                            // A fresh install cannot leave the form until its
                            // account is valid.
                            account.isValid -> {
                                viewModel.startBootstrap()
                                currentPage = 1
                            }
                        }
                    },
                    isGuestReady = progress.isReady,
                )
                1 -> SetupScreen(viewModel = viewModel)
            }
        }

        WormPageIndicator(
            pageCount = 2,
            currentPage = currentPage,
            modifier = Modifier
                .align(Alignment.TopCenter)
                .windowInsetsPadding(WindowInsets.statusBars)
                .padding(top = 20.dp),
        )
    }
}
