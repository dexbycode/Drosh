package dev.drosh.linux

import android.content.Context
import android.util.Log
import dev.drosh.domain.terminal.DistroManifest
import dev.drosh.domain.terminal.RootfsDownloadProgress
import dev.drosh.domain.terminal.SetupPreferences
import java.io.BufferedReader
import java.io.File
import java.io.FileOutputStream
import java.io.InputStreamReader
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

// Inspired by: github.com/termux/termux-app (asset staging and rootfs layout)
//
// The class keeps its Phase 1 name because `:data`, `:terminal`, `:features`
// and `:app` all hold it; what changed in Phase 2 is where the rootfs comes
// from. The download, checksum, extraction and manifest rules now live in the
// Rust installer (see [RootfsInstaller]); this class stages the runtime,
// provisions the account and decides when the guest is usable.
class UbuntuBootstrap internal constructor(
    private val context: Context,
    private val installer: RootfsInstaller,
) {

    constructor(context: Context) : this(context, NativeRootfsInstaller())

    /**
     * The app-private directory of the distro being installed.
     *
     * Phase 1 used `ubuntu/` and a device that already has it must not be
     * downloaded again, so the default distro keeps that directory and any
     * other distro gets one named after itself.
     */
    private val baseDir: File get() = File(context.filesDir, directoryNameFor(distro.id))

    /**
     * The distro this bootstrap installs.
     *
     * Resolved through the native manifests rather than assumed, so an id the
     * installer does not ship fails here, before a directory is created or a
     * byte is fetched. The default keeps Phase 1's `ubuntu/` directory so an
     * installed guest is found rather than downloaded again.
     */
    private val distro: DistroManifest by lazy { installer.manifestFor(SetupPreferences.distroId(null)) }

    /**
     * The chroot-ng runtime, staged where it can be run.
     *
     * An **asset**, not a native library: the installer does not extract a
     * `lib/` entry that nothing loads, so a runtime that lives there is in the
     * APK and nowhere else, and the guest has nothing to run. The runtime is staged
     * from an asset for the same reason, and it works.
     */
    val chrootNgFile: File get() {
        val override = System.getProperty("dev.drosh.chrootNg.override")
        if (!override.isNullOrBlank()) {
            val file = File(override)
            if (file.isFile) return file
        }
        return File(baseDir, "bin/libchrootng.so")
    }
    val libDir: File get() = File(baseDir, "lib")
    val rootfsDir: File get() = File(baseDir, "rootfs")

    /** Marker file written by `setup.sh` once bootstrap completes. */
    private val setupMarker: File
        get() = File(baseDir, SETUP_MARKER_PATH)

    /**
     * The guest's login shell — the one file a usable rootfs must contain.
     *
     * `bin/bash` rather than a fixed `usr/bin/bash`: the cloud image is a
     * merged-usr layout where `/bin` is a symlink to `usr/bin`, and
     * `File.exists()` follows it, so either path answers for the same file.
     */
    private val guestShell: File
        get() = File(baseDir, GUEST_SHELL_PATH)

    /**
     * Whether the guest's filesystem is installed.
     *
     * The rootfs is the guest's, and it does not belong to an engine: every
     * launcher enters the same filesystem, they only differ in how they do it.
     *
     * Asking about one launcher's binary here tied the two together, so choosing
     * chroot-ng on a device where it had never been staged said "no guest" —
     * and the terminal came up empty, with the vendored terminal quietly
     * falling back to a plain shell and hiding it.
     *
     * The apt layout is deliberately not part of this: the Ubuntu 24.04 cloud
     * image carries no `etc/apt/sources.list` at all — sources live in the
     * deb822 file `etc/apt/sources.list.d/ubuntu.sources` — so checking for
     * the old one-file layout read a correctly installed guest as missing and
     * the terminal said "no guest command". What a finished setup leaves
     * behind is the marker, and what a rootfs cannot lack is the shell; both
     * together are the installation, and neither names a package manager.
     */
    val isInstalled: Boolean
        get() = setupMarker.exists() && guestShell.exists()

    /**
     * Whether [distroId]'s guest is installed.
     *
     * The setup gate asks about the distro the run will use, which is not
     * always this instance's: the service resolves the requested one and
     * compares before it commits to an install. The paths are derived from the
     * id with the same rule as [baseDir], so the answer is about the same
     * directory the install would write.
     */
    fun isInstalled(distroId: String): Boolean {
        val directory = File(context.filesDir, directoryNameFor(distroId))
        return File(directory, SETUP_MARKER_PATH).exists() &&
            File(directory, GUEST_SHELL_PATH).exists()
    }

    /**
     * Why the guest is not installed, or null when it is.
     *
     * The specific reason rather than a boolean: the two failures have
     * different fixes, and the terminal shows this text instead of the bare
     * "no guest command" that told the user nothing.
     */
    val installUnavailableReason: String?
        get() = when {
            !setupMarker.exists() ->
                "setup has not completed (no setup marker in the rootfs) — run setup"
            !guestShell.exists() ->
                "the rootfs has no /bin/bash — the download may be corrupt, run setup again"
            else -> null
        }

    /**
     * Whether the guest runtime can be launched.
     *
     * It is staged from an asset by the bootstrap; this is what says whether
     * it is there.
     */
    val isChrootNgAvailable: Boolean
        get() = chrootNgFile.canExecute()

    @Volatile private var lastFailedStep: String = "Unknown"

    /**
     * Stages the guest's launchers, and nothing else.
     *
     * The launchers are a few megabytes and the rootfs is a gigabyte, so they
     * are staged on their own: a device that has the rootfs but not the
     * runtime — which is every device that was set up before the runtime
     * travelled as an asset — gets the runtime without the rootfs being
     * extracted again.
     *
     * Safe to call more than once: a file that is already there is left
     * alone.
     */
    suspend fun stageRuntimes() = withContext(Dispatchers.IO) {
        baseDir.mkdirs()
        File(baseDir, "bin").mkdirs()
        libDir.mkdirs()

        if (!chrootNgFile.canExecute()) {
            context.assets.open(CHROOT_NG_ASSET).use { input ->
                chrootNgFile.parentFile!!.mkdirs()
                FileOutputStream(chrootNgFile).use { out ->
                    input.copyTo(out)
                }
            }
            chrootNgFile.setExecutable(true, false)
        }
    }

    suspend fun install(
        preferences: SetupPreferences = SetupPreferences.defaults(),
        onState: (UbuntuSetupState) -> Unit,
        onLog: (String) -> Unit = {},
        onDownloadProgress: (RootfsDownloadProgress) -> Unit = {},
    ) {
        // The rootfs is reused when it is already there, so a missing runtime
        // costs the staging of the binary and not the download of the image.
        if (isInstalled && isChrootNgAvailable) {
            onLog("✓ Bootstrap already installed — skipping.")
            onState(UbuntuSetupState.Ready)
            return
        }
        runInstall(preferences, onState, onLog, onDownloadProgress)
    }

    private suspend fun runInstall(
        preferences: SetupPreferences,
        onState: (UbuntuSetupState) -> Unit,
        onLog: (String) -> Unit,
        onDownloadProgress: (RootfsDownloadProgress) -> Unit,
    ) {
        try {
            withContext(Dispatchers.IO) {
                baseDir.mkdirs()
                File(baseDir, "bin").mkdirs()
                libDir.mkdirs()

                onLog("→ Installing the ${distro.displayName} rootfs…")
                onState(UbuntuSetupState.Extracting)

                // The launchers first, on their own: a device that has the
                // rootfs but not the runtime gets it without the rootfs being
                // extracted again.
                lastFailedStep = "Rootfs"
                stageRuntimes()
                onLog("  · Guest launchers staged.")

                // The Rust installer downloads over HTTPS, checks the
                // manifest's SHA-256, extracts into a staging tree and swaps
                // it into place only once the tree has the guest's shell. If
                // an earlier attempt already extracted a rootfs (e.g. setup.sh
                // failed later), it is reused so a retry re-runs setup.sh
                // instead of re-downloading hundreds of megabytes.
                if (guestShell.exists()) {
                    onLog("  · Reusing extracted rootfs.")
                } else {
                    onLog("  · Downloading and verifying ${distro.displayName} (the archive is several hundred MB)…")
                    installer.install(
                        distroId = distro.id,
                        destination = rootfsDir.absolutePath,
                        onProgress = onDownloadProgress,
                    )
                    onLog("✓ Rootfs verified and extracted.")
                }

                onLog("→ Configuring guest (account, sudo, network, bash, completion marker)…")
                onState(UbuntuSetupState.Configuring)
                lastFailedStep = "Configure"
                val abi = android.os.Build.SUPPORTED_ABIS.firstOrNull() ?: "unknown"
                // Non-secret values use chroot-ng's -E environment entries.
                // The password is prepended to the script on stdin instead:
                // -E is host argv, and a secret must not be visible there.
                val flavour = ProvisioningFlavour.forPackageManager(distro.packageManager)
                    ?: throw IllegalStateException(
                        "no provisioning fragment for ${distro.packageManager} (distro ${distro.id})",
                    )
                val setupExit = runScriptInGuest(
                    SCRIPT_SETUP,
                    onLog = onLog,
                    envExtras = preferences.guestAccountEnvironment() +
                        mapOf("ABI" to abi, "DROSH_DISTRO" to distro.id),
                    stdinPrefix = preferences.guestPasswordAssignment() +
                        loadAssetScript(flavour.fragmentAsset),
                )
                // UNTESTED — verify before use: chroot-ng's exit code for a
                // script that failed inside the guest. Ready used to be emitted
                // unconditionally, so a setup that died mid-way still reported
                // success — the loading gate trusted it, the terminal opened,
                // and there was no guest behind it. Both checks are required:
                // a non-zero exit, or a zero exit that never wrote the marker
                // `setup.sh` writes last, means the guest is not set up.
                if (setupExit != 0) {
                    throw IllegalStateException(
                        "setup.sh failed in the guest with exit code $setupExit",
                    )
                }
                if (!setupMarker.exists()) {
                    throw IllegalStateException(
                        "setup.sh exited 0 but never wrote ${setupMarker.path} — the guest is not set up",
                    )
                }
                onLog("✓ Guest configured for ${preferences.userName} with ${distro.packageManager.command}.")

                onLog("✓ Bootstrap complete. Ready.")
                onState(UbuntuSetupState.Ready)
            }
        } catch (e: Exception) {
            Log.e("UbuntuBootstrap", "Setup failed", e)
            onLog("✗ FAILED at [$lastFailedStep]: ${e::class.simpleName}: ${e.message ?: "Unknown error"}")
            onState(
                UbuntuSetupState.Failed(
                    error = "${e::class.simpleName}: ${e.message ?: "Unknown error"}",
                    failedStep = lastFailedStep,
                ),
            )
        }
    }

    // One script does all guest configuration. It lives under
    // linux/src/main/assets/shell-scripts/setup/ and is streamed to the guest
    // via stdin (`bash -s`) — see `runScriptInGuest`.

    // ─── Guest script loading & execution ─────────────────────────

    private fun loadAssetScript(scriptName: String): String {
        val path = "shell-scripts/setup/$scriptName"
        return context.assets.open(path).bufferedReader().use { reader -> reader.readText() }
    }

    /**
     * The guest directory chroot-ng works in: `/home` when the rootfs has one.
     *
     * UNTESTED — verify before use: a rootfs without `/home` would make
     * `--work-dir /home` point at a directory that is not there, and `/root`
     * is the fallback every Ubuntu rootfs does have. HOME follows the same
     * directory so the shell never starts with a home that does not exist.
     */
    private fun workDirIn(rootfs: String): String = if (File(rootfs, "home").isDirectory) "/home" else "/root"

    /**
     * Runs a shell script inside the guest, streaming its output.
     *
     * The script arrives on the guest shell's stdin (`bash -s`), which is what
     * keeps the setup steps out of the argv: a script with a `$` in it would
     * otherwise be expanded by the host shell on the way in.
     */
    private fun pipeScriptInGuest(
        scriptBody: String,
        onLog: (String) -> Unit,
        envExtras: Map<String, String> = emptyMap(),
        stdinPrefix: String = "",
    ): Int {
        val rootfs = rootfsDir.absolutePath
        val runtime = chrootNgFile.absolutePath
        val workDir = workDirIn(rootfs)

        val argv = mutableListOf<String>().apply {
            add(runtime)
            add("--fake-id=0:0")
            add("--link2symlink")
            add("--rewrite")
            listOf("/data", "/storage", "/sdcard")
                .filter { File(it).isDirectory }
                .forEach {
                    add("--bind")
                    add("$it:$it")
                }
            add("--work-dir")
            add(workDir)
            val environment = linkedMapOf(
                "PATH" to "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin",
                "HOME" to workDir,
                "LANG" to "C.UTF-8",
                "TMPDIR" to "/tmp",
            )
            environment.putAll(envExtras)
            environment.forEach { (name, value) ->
                add("-E")
                add("$name=$value")
            }
            add(rootfs)
            add("/bin/bash")
            add("-s")
        }

        val pb = ProcessBuilder(argv)
        pb.environment().clear()
        pb.environment()["TERM"] = "xterm-256color"
        pb.directory(File(rootfs))
        pb.redirectErrorStream(true)

        val process = pb.start()

        // Feed the optional secret assignment and script body via stdin
        // (bash -s reads the script from stdin). Neither is a host argv value.
        process.outputStream.bufferedWriter().use { writer ->
            writer.write(stdinPrefix)
            writer.write(scriptBody)
            writer.flush()
        }

        val reader = BufferedReader(InputStreamReader(process.inputStream))
        var line: String?
        while (reader.readLine().also { line = it } != null) {
            onLog(line ?: "")
        }
        return process.waitFor()
    }

    private fun runScriptInGuest(
        scriptName: String,
        onLog: (String) -> Unit,
        envExtras: Map<String, String> = emptyMap(),
        stdinPrefix: String = "",
    ): Int {
        val body = loadAssetScript(scriptName)
        return pipeScriptInGuest(body, onLog, envExtras, stdinPrefix)
    }

    // ─── Guest command execution (for setup steps) ─────────────────

    /**
     * Runs one shell command inside the guest and streams its output.
     *
     * The same argv shape [ChrootNgRunner] builds for a session, kept here
     * because the bootstrap runs before a session exists.
     */
    private fun runInGuest(
        command: String,
        onLog: (String) -> Unit = {},
    ): Int {
        val rootfs = rootfsDir.absolutePath
        val runtime = chrootNgFile.absolutePath
        val workDir = workDirIn(rootfs)

        val argv = mutableListOf<String>().apply {
            add(runtime)
            add("--fake-id=0:0")
            add("--link2symlink")
            add("--rewrite")
            listOf("/data", "/storage", "/sdcard")
                .filter { File(it).isDirectory }
                .forEach {
                    add("--bind")
                    add("$it:$it")
                }
            add("--work-dir")
            add(workDir)
            listOf(
                "PATH" to "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin",
                "HOME" to workDir,
                "LANG" to "C.UTF-8",
                "TMPDIR" to "/tmp",
            ).forEach { (name, value) ->
                add("-E")
                add("$name=$value")
            }
            add(rootfs)
            add("/bin/bash")
            add("-c")
            add(command)
        }

        val pb = ProcessBuilder(argv)
        pb.environment().clear()
        pb.environment()["TERM"] = "xterm-256color"
        pb.directory(File(rootfs))
        pb.redirectErrorStream(true)

        val process = pb.start()
        // Consume + forward output to prevent buffer deadlock and surface logs.
        val reader = BufferedReader(InputStreamReader(process.inputStream))
        var line: String?
        while (reader.readLine().also { line = it } != null) {
            onLog(line ?: "")
        }
        return process.waitFor()
    }

    /**
     * Remove everything this distro's guest lives in, so the next run starts
     * from a download.
     */
    fun retry() {
        baseDir.deleteRecursively()
    }

    companion object {
        /** The chroot-ng runtime, as it travels in the APK. */
        private const val CHROOT_NG_ASSET = "libchrootng.so"

        // The setup script and its package-manager fragments, shipped in the
        // APK and streamed to the guest via stdin (`bash -s`).
        private const val SCRIPT_SETUP = "setup.sh"

        /** Where `setup.sh` records a finished install, under the distro dir. */
        private const val SETUP_MARKER_PATH = "rootfs/var/lib/drosh/.setup_complete"

        /** The guest shell, under the distro dir. */
        private const val GUEST_SHELL_PATH = "rootfs/bin/bash"

        /**
         * The app-private directory a distro's guest lives in.
         *
         * The default distro keeps Phase 1's `ubuntu/`, so an installed guest
         * is found after the update instead of being downloaded again.
         */
        internal fun directoryNameFor(distroId: String): String = if (distroId == DistroManifest.DEFAULT.id) LEGACY_DIRECTORY else distroId

        private const val LEGACY_DIRECTORY = "ubuntu"
    }
}
