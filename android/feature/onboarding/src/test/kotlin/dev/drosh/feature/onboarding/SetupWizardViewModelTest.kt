package dev.drosh.feature.onboarding

import dev.drosh.domain.terminal.BootstrapProgress
import dev.drosh.domain.terminal.DistroManifest
import dev.drosh.domain.terminal.ObserveBootstrapUseCase
import dev.drosh.domain.terminal.RootfsDownloadProgress
import dev.drosh.domain.terminal.SetupPreferences
import dev.drosh.domain.terminal.TriggerBootstrapUseCase
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.emptyFlow
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class SetupWizardViewModelTest {

    private val dispatcher = StandardTestDispatcher()

    @Before
    fun setUp() {
        Dispatchers.setMain(dispatcher)
    }

    @After
    fun tearDown() {
        Dispatchers.resetMain()
    }

    @Test
    fun `the form starts on the default distro`() = runTest {
        val viewModel = viewModel()

        assertEquals("ubuntu", viewModel.account.value.distroId)
    }

    @Test
    fun `an installable distro can be selected`() = runTest {
        val viewModel = viewModel()

        viewModel.setDistro(DistroManifest.UBUNTU)

        assertEquals("ubuntu", viewModel.account.value.distroId)
    }

    @Test
    fun `a distro without a published checksum cannot be selected`() = runTest {
        val viewModel = viewModel()

        viewModel.setDistro(DistroManifest.DEBIAN)
        viewModel.setDistro(DistroManifest.ARCH)

        assertEquals(
            "the form must stay on the installable distro",
            DistroManifest.DEFAULT.id,
            viewModel.account.value.distroId,
        )
    }

    private fun viewModel(): SetupWizardViewModel =
        SetupWizardViewModel(
            observeBootstrap = object : ObserveBootstrapUseCase {
                override fun progress(): Flow<BootstrapProgress> = emptyFlow()
                override fun liveLogs(): Flow<String> = emptyFlow()
                override fun rootfsDownload(): Flow<RootfsDownloadProgress> = emptyFlow()
            },
            triggerBootstrap = object : TriggerBootstrapUseCase {
                override val state: TriggerBootstrapUseCase.State =
                    TriggerBootstrapUseCase.State.NotStarted
                override fun isInstalled(): Boolean = false
                override fun start(preferences: SetupPreferences) = Unit
                override fun retry() = Unit
                override fun reDownloadRootfs() = Unit
                override fun resetEverything() = Unit
                override fun cancelSetup() = Unit
                override val stateFlow: Flow<TriggerBootstrapUseCase.State> = emptyFlow()
            },
        )
}
