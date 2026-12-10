package dev.drosh.domain.terminal

/**
 * The Linux account onboarding collects and the bootstrap provisions.
 *
 * The password is **transient**. It travels from the welcome form to the guest
 * through the setup service in memory and is written to the guest's `shadow`
 * by `setup.sh`; it is never stored in DataStore, a Room row, or any other
 * durable app preference. That is why this type has no serializer and why
 * `SetupPreferences.defaults()` carries an empty password — the defaults exist
 * for the paths that never ask a human (an already-installed guest, a recovery
 * retry), not for a fresh install.
 *
 * [userName] is also the name in the bash prompt. [userId] and [groupId] are
 * only the ids to *try*: the guest records the ids it actually assigned in
 * `/var/lib/drosh/session`, so a taken uid cannot desynchronise the session
 * from the account.
 *
 * [distroId] is the manifest the guest is installed from; it defaults to
 * [DistroManifest.DEFAULT]. It is the one setup choice that survives a process
 * death, because it says what is already on disk.
 */
data class SetupPreferences(
    val userName: String = DEFAULT_USER_NAME,
    val password: String = "",
    val userId: Int = DEFAULT_USER_ID,
    val groupId: Int = DEFAULT_GROUP_ID,
    val distroId: String = DistroManifest.DEFAULT.id,
) {
    val userNameProblem: SetupAccountProblem?
        get() = userNameProblem(userName)

    val passwordProblem: SetupAccountProblem?
        get() = passwordProblem(password)

    /**
     * Why the chosen distro cannot be installed, or null when it can.
     *
     * An id this build does not know and a distro whose digest is still a
     * placeholder both fail here, before the welcome form enables the button,
     * so the install is never asked to fall back silently to Ubuntu.
     */
    val distroProblem: SetupDistroProblem?
        get() = when {
            !DistroManifest.isKnownId(distroId) -> SetupDistroProblem.Unknown
            DistroManifest.find(distroId)?.isInstallable != true -> SetupDistroProblem.Unavailable
            else -> null
        }

    val isValid: Boolean
        get() = userNameProblem == null && passwordProblem == null && distroProblem == null

    companion object {
        const val DEFAULT_USER_NAME = "user"
        const val DEFAULT_USER_ID = 1000
        const val DEFAULT_GROUP_ID = 1000
        const val PASSWORD_MIN_LENGTH = 8
        const val PASSWORD_MAX_LENGTH = 128

        /**
         * Conservative `useradd` shape: a letter or underscore first, then
         * lowercase letters, digits, dashes and underscores, 3-32 characters.
         *
         * The guest's `useradd` accepts more, but a name that also works as a
         * directory, an environment variable and a sudoers field is the one
         * worth guaranteeing.
         */
        private val USER_NAME_PATTERN = Regex("[a-z_][a-z0-9_-]{2,31}")

        /**
         * Accounts the guest must keep as they ship. Provisioning would either
         * refuse the name or, worse, rewrite an account the rootfs needs.
         */
        private val RESERVED_USER_NAMES = setOf(
            "root", "daemon", "bin", "sys", "sync", "games", "man", "lp",
            "mail", "news", "uucp", "proxy", "www-data", "backup", "list",
            "irc", "nobody", "ubuntu",
        )

        fun defaults(): SetupPreferences = SetupPreferences()

        /** The distro a run installs: the requested one, or the default. */
        fun distroId(preferences: SetupPreferences?): String = preferences?.distroId?.takeIf { it.isNotBlank() } ?: DistroManifest.DEFAULT.id

        fun userNameProblem(name: String): SetupAccountProblem? = when {
            !USER_NAME_PATTERN.matches(name) -> SetupAccountProblem.UserNameInvalid
            name in RESERVED_USER_NAMES -> SetupAccountProblem.UserNameReserved
            else -> null
        }

        fun passwordProblem(password: String): SetupAccountProblem? = when {
            password.length < PASSWORD_MIN_LENGTH -> SetupAccountProblem.PasswordTooShort
            password.length > PASSWORD_MAX_LENGTH -> SetupAccountProblem.PasswordTooLong
            password.any { it == '\n' || it == '\r' || it == '\u0000' } ->
                SetupAccountProblem.PasswordHasLineBreak
            else -> null
        }
    }
}

/**
 * Why a proposed account cannot be provisioned.
 *
 * An enum rather than a message: the domain stays free of user-facing English,
 * and the form maps each case to a string the translator can see.
 */
enum class SetupAccountProblem {
    UserNameInvalid,
    UserNameReserved,
    PasswordTooShort,
    PasswordTooLong,
    PasswordHasLineBreak,
}

/**
 * Why the chosen distro cannot be installed.
 *
 * Two states, because the fixes differ: an unknown id is a build/state bug,
 * while a known-but-unavailable distro is waiting for its published digest.
 */
enum class SetupDistroProblem {
    Unknown,
    Unavailable,
}
