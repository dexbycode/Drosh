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
 */
data class DistroManifest(
    val id: String,
    val displayName: String,
    val packageManager: PackageManager,
) {
    companion object {
        /** The distro a fresh install uses when the user has not chosen one. */
        val DEFAULT: DistroManifest = DistroManifest(
            id = "ubuntu",
            displayName = "Ubuntu 24.04 LTS",
            packageManager = PackageManager.Apt,
        )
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
