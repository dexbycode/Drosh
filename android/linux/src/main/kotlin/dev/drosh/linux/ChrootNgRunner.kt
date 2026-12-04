package dev.drosh.linux

import android.util.Log
import java.io.File

/** The log tag the guest runtime's own messages go out under. */
private const val TAG = "DroshGuest"

/**
 * Drives `libchrootng.so` — the ptrace-free chroot/bind emulator from the
 * chroot-ng project (a fork of `sylirre/fake-chroot-ng`).
 *
 * chroot-ng intercepts only path-bearing syscalls in-process (seccomp
 * `RET_TRAP` → `SIGSYS`) and runs guest programs with its own userland ELF
 * loader, so it works on static / Go / Rust / raw-syscall binaries where an
 * `LD_PRELOAD` shim would not.
 *
 * The binary is the vendored release asset at
 * `android/linux/src/main/assets/libchrootng.so`, pinned by tag and SHA-256 in
 * CI, and staged by the bootstrap into the app's own storage — the one
 * directory an app may exec from.
 *
 * ## Two things worth knowing
 *
 * **The environment is built, not inherited.** chroot-ng starts the guest from
 * a clean environment and carries over only `TERM` and `COLORTERM`, because a
 * host variable describes the host rather than the rootfs. Every other guest
 * variable is therefore spelled out as `-E VAR=VAL` on the argv, and the
 * process environment handed to chroot-ng itself carries only `TERM` — so
 * nothing of the Android app's namespace leaks into the guest.
 *
 * **`/proc` and `/dev` need no binds.** chroot-ng synthesises both, and
 * deliberately keeps them narrower than a real device's: the guest sees a
 * `/proc` that describes the guest rather than the host, and a `/dev` with a
 * fixed whitelist of nodes. The binds below are the ones a guest genuinely
 * needs to see the device: the storage the user's files live in, and `/data`.
 */
class ChrootNgRunner(
    private val rootfsDir: File,
    /**
     * The staged runtime — the file the bootstrap put in the app's own
     * storage, not a path in the APK's native library folder.
     */
    private val runtimeFile: File,
    /**
     * Host paths the guest sees as themselves.
     *
     * A parameter rather than a constant so the argv can be tested without a
     * device: what the guest needs to see is the storage the user's files live
     * in, and `/data`.
     */
    private val devicePaths: List<String> = listOf("/data", "/storage", "/sdcard"),
) : GuestLauncher {

    /**
     * Whether the packaged runtime is there.
     *
     * The binary travels as an asset and the bootstrap stages it where it can
     * be exec'd. A build that skipped the staging has no chroot-ng at all, and
     * the session then dies with an `ENOENT` that says nothing about the
     * cause.
     */
    override val isAvailable: Boolean
        get() = runtimeFile.isFile && runtimeFile.canExecute()

    private val builder = ChrootNgCommandBuilder(
        chrootNgPath = runtimeFile.absolutePath,
        rootfsPath = rootfsDir.absolutePath,
        devicePaths = devicePaths,
        isDirectory = { File(it).isDirectory },
        warn = { Log.w(TAG, it) },
    )

    override fun build(spec: GuestSpec): GuestCommand = builder.build(spec)

    override fun buildCommand(spec: GuestSpec, command: String): GuestCommand =
        builder.buildCommand(spec, command)
}
