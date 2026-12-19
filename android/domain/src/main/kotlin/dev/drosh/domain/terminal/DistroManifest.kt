package dev.drosh.domain.terminal

/**
 * The distro the guest is installed from.
 *
 * A manifest is data — the URL, its digest, the archive format and the package
 * manager — so onboarding can offer more than one Linux without a second
 * installer. The list is compiled in; [id] is what the native installer and the
 * guest's package manager both key on.
 *
 * [displayName] is a product name ("Ubuntu 24.04 LTS") and is deliberately not
 * translated: it is the distro's own name, not a description of it.
 *
 * ## The two manifests
 *
 * The Rust manifests in `native/distros/` are the install source: the URL,
 * digest, archive format and package manager the installer uses. [CATALOG] is
 * the Kotlin view a screen needs before it may install anything: the name, the
 * measured cost and whether this build can install it at all. Both sides must
 * name the same ids, and adding a distro in Rust without adding it here leaves
 * it invisible on the picker — which is the safe direction for a mismatch.
 *
 * [downloadBytes] and [installedBytes] are byte counts of the pinned archive,
 * not estimates. A null size is shown as unknown; zero never is.
 */
data class DistroManifest(
    val id: String,
    val displayName: String,
    val packageManager: PackageManager,
    /** The archive's size, measured from the pinned URL's Content-Length. */
    val downloadBytes: Long? = null,
    /** The extracted rootfs's size; null until someone has measured it. */
    val installedBytes: Long? = null,
    /**
     * Whether this build can install the distro.
     *
     * False for a manifest whose digest is still a `PLACEHOLDER:` in
     * `native/distros/`. Such a card is shown so the choice is honest about
     * what is coming, but it cannot be selected and the installer refuses it
     * before the first byte.
     */
    val isInstallable: Boolean = false,
    /** The package sources the guest is provisioned with, one line each. */
    val repositories: List<String> = emptyList(),
) {
    companion object {
        /** Ubuntu 24.04 LTS, the arm64 cloud image the installer pins. */
        val UBUNTU = DistroManifest(
            id = "ubuntu",
            displayName = "Ubuntu 24.04 LTS",
            packageManager = PackageManager.Apt,
            downloadBytes = 210_312_616,
            installedBytes = 1_068_917_654,
            isInstallable = true,
            repositories = listOf(
                "deb http://ports.ubuntu.com/ubuntu-ports noble main restricted universe multiverse",
                "deb http://ports.ubuntu.com/ubuntu-ports noble-updates main restricted universe multiverse",
                "deb http://ports.ubuntu.com/ubuntu-ports noble-security main restricted universe multiverse",
            ),
        )

        /** Debian 12 (bookworm), arm64 generic cloud image. */
        val DEBIAN = DistroManifest(
            id = "debian",
            displayName = "Debian 12 (bookworm)",
            packageManager = PackageManager.Apt,
            downloadBytes = 208_295_296,
            installedBytes = null,
            isInstallable = false,
        )

        /** Arch Linux ARM's rolling aarch64 image. */
        val ARCH = DistroManifest(
            id = "arch",
            displayName = "Arch Linux ARM",
            packageManager = PackageManager.Pacman,
            downloadBytes = 829_367_415,
            installedBytes = 2_112_939_831,
            isInstallable = false,
        )

        /** Every distro the picker offers, in the order it shows them. */
        val CATALOG: List<DistroManifest> = listOf(UBUNTU, DEBIAN, ARCH)

        /** The distro a fresh install uses when the user has not chosen one. */
        val DEFAULT: DistroManifest = UBUNTU

        /** The catalog entry for [id], or null for an id this build does not know. */
        fun find(id: String): DistroManifest? = CATALOG.firstOrNull { it.id == id }

        /** Whether [id] names a distro this build knows how to display. */
        fun isKnownId(id: String): Boolean = find(id) != null
    }
}

/** The package manager a distro's guest uses to install missing tools. */
enum class PackageManager {
    Apt,
    Pacman,
    ;

    /**
     * What the user types, so the log line names the same command the guest
     * runs. Not a user-facing sentence: it is a command.
     */
    val command: String
        get() = when (this) {
            Apt -> "apt-get"
            Pacman -> "pacman"
        }

    companion object {
        /**
         * The manager for a native spelling, or null for one this build does
         * not know.
         *
         * Null rather than a default: a new distro in the Rust manifests must
         * be added here before it can be installed, instead of silently being
         * provisioned with apt.
         */
        fun fromNative(value: String?): PackageManager? = when (value) {
            "apt" -> Apt
            "pacman" -> Pacman
            else -> null
        }
    }
}
