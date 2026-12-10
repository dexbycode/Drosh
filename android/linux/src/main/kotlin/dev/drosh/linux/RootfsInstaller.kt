package dev.drosh.linux

import dev.drosh.domain.terminal.DistroManifest
import dev.drosh.domain.terminal.PackageManager
import dev.drosh.domain.terminal.RootfsDownloadProgress
import dev.drosh.domain.terminal.SetupPreferences

/**
 * The rootfs the bootstrap installs, resolved from a distro id.
 *
 * The native manifests are the source of truth for *what* to download — URL,
 * digest, archive format, repository lines. This type is the Kotlin view of
 * the one manifest the run will use, plus the answers the installer gives
 * about it.
 *
 * ## Why this is a seam
 *
 * `:linux`'s tests run on the JVM, where `libdrosh.so` cannot be loaded. The
 * bootstrap asks a [RootfsInstaller] for an install, so the pipeline — rootfs
 * reuse, marker checks, account provisioning — is testable without a device,
 * and the native call is one small implementation of the interface.
 */
internal interface RootfsInstaller {

    /**
     * The manifest for [distroId].
     *
     * @throws NativeRootfs.RootfsInstallException.Failed when the distro is
     * not shipped or its package manager is unknown to this build.
     */
    fun manifestFor(distroId: String): DistroManifest

    /**
     * Download, verify and extract [distroId] into [destination].
     *
     * Runs synchronously on the calling thread.
     *
     * @throws NativeRootfs.RootfsInstallException.NotInstallable when the
     * manifest has no verified checksum.
     * @throws java.util.concurrent.CancellationException when the run was
     * cancelled.
     */
    fun install(
        distroId: String,
        destination: String,
        onProgress: (RootfsDownloadProgress) -> Unit,
    )
}

/**
 * The real installer: the Rust component in `libdrosh.so`.
 *
 * It resolves nothing itself. The Rust side has already validated the manifest
 * and refuses a placeholder checksum before it opens a socket; this class only
 * maps its progress phases onto the domain's [RootfsDownloadProgress] and its
 * string answers onto exceptions.
 */
internal class NativeRootfsInstaller : RootfsInstaller {

    override fun manifestFor(distroId: String): DistroManifest {
        val packageManager = NativeRootfs.packageManager(distroId)
            ?: throw NativeRootfs.RootfsInstallException.Failed(
                "no rootfs manifest is shipped for distro `$distroId`",
            )
        val manager = PackageManager.fromNative(packageManager)
            ?: throw NativeRootfs.RootfsInstallException.Failed(
                "distro `$distroId` uses an unknown package manager `$packageManager`",
            )
        return DistroManifest(
            id = distroId,
            displayName = distroId,
            packageManager = manager,
        )
    }

    override fun install(
        distroId: String,
        destination: String,
        onProgress: (RootfsDownloadProgress) -> Unit,
    ) {
        NativeRootfs.install(
            distroId = distroId,
            destination = destination,
            sink = { phase, downloaded, total, bytesPerSecond ->
                // Verifying and extracting carry no byte counts; the setup
                // screen only draws a bar for a download, so only that phase
                // becomes a sample.
                if (phase == NativeRootfs.Phase.DOWNLOADING) {
                    onProgress(RootfsDownloadProgress(downloaded, total, bytesPerSecond))
                }
                true
            },
        )
    }
}

/** The distro a run installs: the requested one, or the default. */
internal fun SetupPreferences?.installDistroId(): String = SetupPreferences.distroId(this)
