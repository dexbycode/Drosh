package dev.drosh.domain.settings

import dev.drosh.domain.terminal.ShellIntegrationLevel

/**
 * The shells Drosh knows how to start, and what each one can tell the app.
 *
 * A shell is a path in the guest, not a name: the settings file stores the
 * absolute path (`/bin/bash`), which is also what `SHELL` and the launch argv
 * use. The kind is derived from that path so the launch side and the settings
 * screen agree about which shell they are talking about.
 *
 * The paths are the Debian/Ubuntu ones. A merged-usr image has `/bin` as a
 * symlink to `usr/bin`, so `/bin/bash` and `/usr/bin/bash` name the same file;
 * the canonical path is kept because it is what a desktop `SHELL` carries.
 *
 * [integrationLevel] is the most the shell can report. It is a capability, not
 * a promise: a bash older than 5.1 still starts, but it cannot emit the
 * command-start mark (`PS0`), so the app sees prompt boundaries and exit
 * codes without a matching start. The integration script degrades on its own.
 */
enum class ShellKind(
    /** The absolute guest path, and the value stored in `settings.toml`. */
    val path: String,
    /** The shell's short name, as `/etc/shells` spells it. */
    val shellName: String,
    /**
     * The file the shell reads for an interactive session, relative to the
     * guest home. `null` when the shell has no file Drosh should create.
     */
    val rcFile: String?,
    val integrationLevel: ShellIntegrationLevel,
) {
    BASH(
        path = "/bin/bash",
        shellName = "bash",
        rcFile = ".bashrc",
        integrationLevel = ShellIntegrationLevel.FULL,
    ),
    ZSH(
        path = "/usr/bin/zsh",
        shellName = "zsh",
        rcFile = ".zshrc",
        integrationLevel = ShellIntegrationLevel.FULL,
    ),
    FISH(
        path = "/usr/bin/fish",
        shellName = "fish",
        rcFile = ".config/fish/config.fish",
        integrationLevel = ShellIntegrationLevel.FULL,
    ),
    DASH(
        path = "/bin/dash",
        shellName = "dash",
        rcFile = ".profile",
        integrationLevel = ShellIntegrationLevel.NONE,
    ),
    SH(
        path = "/bin/sh",
        shellName = "sh",
        rcFile = ".profile",
        integrationLevel = ShellIntegrationLevel.NONE,
    ),
    ;

    companion object {
        /** The shell a fresh install opens. */
        val DEFAULT = BASH

        /**
         * The kind for a stored path or a shell's own name.
         *
         * Matching is by basename, so `/usr/local/bin/zsh`, `/usr/bin/zsh`
         * and `zsh` are the same shell. An unknown name is read as [SH]: it is
         * the POSIX fallback every rootfs has, and the launch side still uses
         * the configured path if it exists.
         */
        fun fromPath(path: String?): ShellKind {
            val name = path?.trim()?.substringAfterLast('/')?.lowercase()
            return entries.firstOrNull { it.shellName == name } ?: SH
        }

        /** Every shell Drosh offers in the picker, in display order. */
        val choices: List<ShellKind> = listOf(BASH, ZSH, FISH, DASH, SH)
    }
}
