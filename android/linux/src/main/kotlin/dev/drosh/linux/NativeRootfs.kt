package dev.drosh.linux

import dev.drosh.linux.native.NativeRootfsBindings

/**
 * The Rust rootfs installer, as Kotlin sees it.
 *
 * `libdrosh.so` owns the download, the SHA-256 check, the extraction and the
 * distro manifests; this object only names the entry points and turns their
 * string answers into exceptions. Keeping it that thin is deliberate: every
 * rule about what a rootfs may contain lives in Rust, where it is unit-tested,
 * and nothing here can re-implement one differently.
 *
 * The `external` declarations themselves are in
 * [dev.drosh.linux.native.NativeRootfsBindings], the one object per JNI class
 * the checker can read; this object is the policy on top of them.
 *
 * ## Loading
 *
 * The library is loaded on first use rather than at startup. The install is the
 * only caller, it runs on the setup service's IO thread, and a device whose
 * engine failed to load should still be able to say *why* the install did not
 * start instead of dying on a class initialiser.
 *
 * ## Failures
 *
 * A native install returns `null` on success and a message otherwise. Two
 * messages are not plain errors:
 *
 *  - `cancelled` is the progress sink saying stop, and becomes
 *    [java.util.concurrent.CancellationException] so a coroutine treats it like
 *    any other cancel;
 *  - `not-installable: …` is a shipped manifest with no verified checksum yet.
 *    That is a deliberate state, not a corrupt download, and
 *    [RootfsInstallException.NotInstallable] keeps the two apart.
 */
internal object NativeRootfs {

    /** Thrown when the installer could not produce a rootfs. */
    sealed class RootfsInstallException(message: String, cause: Throwable? = null) :
        IllegalStateException(message, cause) {
        /** The manifest is shipped but cannot be installed yet. */
        class NotInstallable(message: String) : RootfsInstallException(message)

        /** Anything else: network, digest, archive, disk. */
        class Failed(message: String) : RootfsInstallException(message)
    }

    /** The prefix the Rust boundary uses for a cancellation. */
    const val CANCELLED = "cancelled"

    /** The prefix the Rust boundary uses for an unverified manifest. */
    const val NOT_INSTALLABLE_PREFIX = "not-installable: "

    /**
     * Receives the installer's progress. Called on the thread running
     * [install]; returning false cancels the install.
     */
    fun interface ProgressSink {
        fun onProgress(phase: Int, downloaded: Long, total: Long, bytesPerSecond: Long): Boolean
    }

    @Volatile
    private var loadFailure: String? = null

    @Volatile
    private var loaded: Boolean = false

    /** Why the library is not available, or null when it is. */
    val unavailableReason: String?
        get() = ensureLoaded()

    private fun ensureLoaded(): String? {
        if (loaded) return null
        loadFailure?.let { return it }
        return try {
            System.loadLibrary("drosh")
            loaded = true
            null
        } catch (error: UnsatisfiedLinkError) {
            val reason = error.message ?: error.javaClass.name
            loadFailure = reason
            reason
        }
    }

    /**
     * The package manager for [distroId], in the native spelling, or null when
     * the distro is not shipped.
     */
    fun packageManager(distroId: String): String? {
        if (ensureLoaded() != null) return null
        return try {
            nativePackageManager(distroId)
        } catch (error: UnsatisfiedLinkError) {
            loadFailure = error.message ?: error.javaClass.name
            null
        }
    }

    /**
     * Install [distroId] into [destination], reporting through [sink].
     *
     * Runs synchronously on the calling thread; call it from `Dispatchers.IO`.
     */
    fun install(distroId: String, destination: String, sink: ProgressSink?) {
        ensureLoaded()?.let { reason ->
            throw RootfsInstallException.Failed("the native installer did not load: $reason")
        }
        val message = nativeInstall(distroId, destination, sink) ?: return
        when {
            message == CANCELLED -> throw java.util.concurrent.CancellationException(message)
            message.startsWith(NOT_INSTALLABLE_PREFIX) ->
                throw RootfsInstallException.NotInstallable(message.removePrefix(NOT_INSTALLABLE_PREFIX))
            else -> throw RootfsInstallException.Failed(message)
        }
    }

    /**
     * The message [install] would throw for a native answer, or null for
     * success. Separated so the mapping is testable without the library.
     *
     * A cancellation is deliberately not classified here: the caller turns
     * the exact `cancelled` message into a `CancellationException`, and this
     * helper only serves the failure card.
     */
    internal fun classify(message: String?): RootfsInstallException? = when {
        message == null -> null
        message == CANCELLED -> RootfsInstallException.Failed(message)
        message.startsWith(NOT_INSTALLABLE_PREFIX) ->
            RootfsInstallException.NotInstallable(message.removePrefix(NOT_INSTALLABLE_PREFIX))
        else -> RootfsInstallException.Failed(message)
    }

    internal fun nativePackageManager(id: String): String? = NativeRootfsBindings.nativePackageManager(id)

    internal fun nativeInstall(
        id: String,
        destination: String,
        progress: ProgressSink?,
    ): String? = NativeRootfsBindings.nativeInstall(id, destination, progress)

    /**
     * The phases [ProgressSink.onProgress] reports.
     *
     * Nested in the object rather than a sibling `object`: the JNI checker
     * attributes a top-level object's declarations to the previous class
     * header, and a member object inside [NativeRootfs] needs no symbol at all.
     */
    object Phase {
        const val DOWNLOADING = 0
        const val VERIFYING = 1
        const val EXTRACTING = 2
    }
}
