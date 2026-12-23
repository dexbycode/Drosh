package dev.drosh.linux.native

import dev.drosh.linux.NativeRootfs

/**
 * The rootfs installer's `external fun`s, one object and nothing else.
 *
 * A JNI symbol is the Kotlin class's fully qualified name, so the class that
 * declares an `external fun` is part of the ABI. Keeping the declarations in
 * their own object means [dev.drosh.linux.NativeRootfs] — where the error
 * mapping lives — can grow without moving a symbol, and the checker in
 * `tools/check-jni-symbols.py` sees exactly the two functions Rust exports.
 *
 * Nothing here is called directly except by `NativeRootfs`, which owns the
 * library load and the failure mapping. A missing library surfaces from these
 * calls as `UnsatisfiedLinkError`.
 */
internal object NativeRootfsBindings {

    /**
     * Every distro id the native side ships, or null when the array could not
     * be built.
     *
     * Not on the install path — the installer resolves an id itself — but it
     * is the only way to ask a build *which* manifests it carries, which is
     * what the setup log and a future distro picker need.
     */
    external fun nativeDistroIds(): Array<String>?

    /** The package manager for [id], in the manifest's spelling, or null. */
    external fun nativePackageManager(id: String): String?

    /**
     * Download, verify and extract [id] into [destination].
     *
     * Returns null on success or a message: `cancelled`, `not-installable: …`,
     * or the failure's own text.
     */
    external fun nativeInstall(
        id: String,
        destination: String,
        progress: dev.drosh.linux.NativeRootfs.ProgressSink?,
    ): String?
}
