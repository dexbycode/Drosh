package dev.drosh.domain.terminal

import kotlinx.coroutines.flow.Flow

/**
 * Use case that triggers / re-triggers the bootstrap pipeline.
 *
 * The UI calls [start] from the welcome screen with the account it collected,
 * and Retry / Re-download / Reset on the recovery screen reuse the account the
 * process already handed over. The password is held in memory for the length
 * of the install, never in a preference, so a process that dies mid-install
 * asks again rather than provisioning an account nobody chose.
 */
interface TriggerBootstrapUseCase {
    val state: State

    /** True only when the guest is really installed, independent of the first-launch flag. */
    fun isInstalled(): Boolean

    /**
     * Starts the pipeline with [preferences]. The no-argument call is for the
     * paths that never collect an account: an already-installed guest, and the
     * launch that only checks installation state.
     */
    fun start(preferences: SetupPreferences = SetupPreferences.defaults())
    fun retry()
    fun reDownloadRootfs()
    fun resetEverything()

    /** Explicitly cancels a running background setup; backgrounding the app never does. */
    fun cancelSetup()

    enum class State { NotStarted, Running }
    val stateFlow: Flow<State>
}
