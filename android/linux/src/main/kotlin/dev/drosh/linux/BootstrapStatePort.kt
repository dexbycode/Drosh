package dev.drosh.linux

import dev.drosh.domain.terminal.RootfsDownloadProgress
import dev.drosh.domain.terminal.SetupPreferences
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * Internal bridge that lets `:data` observe bootstrap state + logs without
 * `ui/` ever importing `guest/UbuntuSetupState` or `UbuntuBootstrap`.
 *
 * The `:data` layer calls [runBootstrap] to drive the pipeline. The port
 * forwards each state transition and each emitted log line through typed
 * flows. The `:data` repository translates these into the `:domain` shape
 * (`BootstrapProgress` + log `Flow<String>`).
 *
 * The account arrives through [prepare] rather than a persisted preference:
 * the password must not outlive the install, so the port holds it in memory
 * for this process and drops it once the guest is ready.
 *
 * Contravariant design: the bootstrap instance is owned by `MainActivity`'s
 * DI graph (Hilt); the port is the thin facade over it.
 */
class BootstrapStatePort(private val bootstrap: UbuntuBootstrap) {

    private val _state = MutableStateFlow<UbuntuSetupState>(
        if (bootstrap.isInstalled) UbuntuSetupState.Ready else UbuntuSetupState.Idle,
    )
    val state: StateFlow<UbuntuSetupState> = _state.asStateFlow()

    private val _logs = MutableSharedFlow<String>(extraBufferCapacity = 256)
    val logs: SharedFlow<String> = _logs.asSharedFlow()

    /**
     * Byte progress from the running download. Dropping the oldest sample is
     * deliberate: the UI only needs the newest, and a slow observer must never
     * stall a chunk writer. The flow is process-scoped, so a recreated Activity
     * rebinds to the same ongoing download.
     */
    private val _rootfsDownload = MutableSharedFlow<RootfsDownloadProgress>(
        extraBufferCapacity = 64,
        onBufferOverflow = BufferOverflow.DROP_OLDEST,
    )
    val rootfsDownload: SharedFlow<RootfsDownloadProgress> = _rootfsDownload.asSharedFlow()

    /**
     * The account the next run should provision. Null after a successful
     * install, and in a fresh process: the foreground service uses that to
     * refuse a restart that would otherwise provision the default account
     * because the human's password died with the process.
     */
    @Volatile
    private var pendingPreferences: SetupPreferences? = null

    /**
     * The distro a run installs.
     *
     * The distro is not a secret and is not lost with the process, so it is
     * kept here even after [pendingPreferences] is cleared: the foreground
     * service re-reads the requested distro when it starts, and the default
     * (`ubuntu`) is what every earlier install used.
     */
    @Volatile
    private var requestedDistroId: String = SetupPreferences.distroId(null)

    /** True when this process still holds the account someone entered. */
    val hasPendingPreferences: Boolean
        get() = pendingPreferences != null

    /**
     * Whether the guest's filesystem is actually installed — the rootfs and
     * its completion marker, not the first-launch flag. Lets the navigation
     * gate send a device with a stale flag but an incomplete guest back to
     * setup instead of into an empty terminal.
     *
     * The no-argument form asks about the distro whose marker is on disk, so a
     * Debian install is found on the next launch instead of being measured
     * against Ubuntu's directory and reported missing.
     */
    fun isInstalled(): Boolean = bootstrap.isInstalled

    /** Whether [distroId]'s guest is installed, whatever marker is on disk. */
    fun isInstalled(distroId: String): Boolean = bootstrap.isInstalled(distroId)

    /**
     * Hands the account to the next [runBootstrap] call, in this process only.
     *
     * The distro goes with it, and outlives it: a retry after the account has
     * been collected again installs the same distro.
     */
    fun prepare(preferences: SetupPreferences) {
        requestedDistroId = SetupPreferences.distroId(preferences)
        pendingPreferences = preferences
    }

    /**
     * Drives the whole pipeline in the caller's coroutine, so a foreground
     * service (not an Activity) owns the lifetime and cancellation. Safe to call
     * more than once: an installed guest short-circuits to `Ready`.
     */
    suspend fun runBootstrap(): UbuntuSetupState {
        val distroId = requestedDistroId
        if (bootstrap.isInstalled(distroId)) {
            _state.value = UbuntuSetupState.Ready
            pendingPreferences = null
            return UbuntuSetupState.Ready
        }
        val preferences = pendingPreferences
        if (preferences == null || !preferences.isValid) {
            // Never turn a missing in-memory password into an empty-password
            // account. This is reachable after process death or a caller that
            // skipped the form; the next welcome screen can collect it again.
            val failure = UbuntuSetupState.Failed(
                error = "The Linux account is unavailable. Return to welcome and enter it again.",
                failedStep = "Configure",
            )
            _state.value = failure
            return failure
        }
        _state.value = UbuntuSetupState.Idle
        bootstrap.install(
            preferences = preferences.copy(distroId = distroId),
            onState = { _state.value = it },
            onLog = { _logs.tryEmit(it) },
            onDownloadProgress = { _rootfsDownload.tryEmit(it) },
        )
        val result = _state.value
        // Ready means the password has been written to the guest's shadow by
        // setup.sh; keeping it in the process would only enlarge the window it
        // can be observed in. A failure keeps it, so Retry can finish the job.
        if (result is UbuntuSetupState.Ready) {
            pendingPreferences = null
        }
        return result
    }
}
