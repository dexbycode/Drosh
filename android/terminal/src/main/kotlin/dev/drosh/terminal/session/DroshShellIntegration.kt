/*
 * Copyright (C) 2026 Drosh contributors
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU General Public License for more details.
 */

package dev.drosh.terminal.session

import android.content.Context
import java.io.File

/**
 * Installs OSC 133 shell integration for the shell Drosh is about to launch.
 *
 * The terminal emulator interprets the marks, so this side only has to make
 * the shell emit them. Nothing is written to the user's home directory and no
 * shell configuration file is modified: Drosh controls the launch argv and
 * environment, so it can point the shell at a script it owns.
 *
 * Per shell:
 *  - **bash** reads `--rcfile`, which sources the user's `.bashrc` first and
 *    then installs the marks, so an existing `PROMPT_COMMAND` still runs.
 *  - **zsh** is pointed at a `ZDOTDIR` containing a `.zshenv`; that file
 *    sources the user's own `.zshenv`, installs the marks as prompt hooks, and
 *    then hands `ZDOTDIR` back so `.zshrc` and the rest are read as usual.
 *  - **fish** gets `--init-command`, which runs after `config.fish` and before
 *    the first prompt, so the user's configuration is already loaded.
 *  - **dash**/**sh** have no prompt hook. They only get the startup command,
 *    delivered through `ENV`, and the emulator reports
 *    [dev.drosh.domain.terminal.ShellIntegrationLevel.NONE].
 *  - **anything else** gets the locale and nothing else.
 *
 * The scripts live in the app's own files directory. chroot-ng binds `/data`
 * into the guest, so the guest sees the same absolute path the host does.
 */
object DroshShellIntegration {

    const val SCRIPT_FILE_NAME = "dev_drosh_shell_integration"

    private const val ZDOTDIR_NAME = "zdotdir"

    /** Replaced with [EDITOR_FUNCTION] (or [FISH_EDITOR_FUNCTION]) by [renderScript]. */
    private const val EDITOR_PLACEHOLDER = "__drosh_editor_function"

    /** Replaced with the startup command by [renderScript]. */
    private const val STARTUP_PLACEHOLDER = "__drosh_startup_command__"

    data class Plan(
        /** Extra environment entries for the terminal session. */
        val environment: Map<String, String> = emptyMap(),
        /** Extra argv entries appended after the shell path. */
        val shellArgs: List<String> = emptyList(),
    )

    /**
     * @param locale the shell's locale, as stored in the settings file — an
     *   "en_US.UTF-8"-shaped tag, or "" to leave the image's own default
     *   alone. It rides in the session environment rather than in the user's
     *   dotfiles: the app owns the launch environment, so a locale set once
     *   in the file reaches every session — the one on screen and the one the
     *   agent opens — without touching a file that is the user's.
     * @param startupCommand a command to run every time this shell starts,
     *   from the settings file. Empty is the usual answer. It goes into the
     *   integration script rather than into the argv, and that is the
     *   difference between a setting that works and one that ends the session:
     *   a shell started as `shell -c <command>` is not an interactive shell —
     *   it runs the command and exits, and the terminal is left staring at a
     *   closed prompt.
     */
    fun install(
        context: Context,
        shellPath: String,
        locale: String = "",
        startupCommand: String = "",
    ): Plan {
        val name = shellPath.substringAfterLast('/').lowercase()
        val localeEnv = localeEnvironment(locale)
        return when (name) {
            "bash" -> {
                val script = writeScript(
                    context,
                    "bash",
                    renderScript(BASH, EDITOR_FUNCTION, startupSnippet(startupCommand)),
                )
                Plan(
                    shellArgs = listOf("--rcfile", script.absolutePath),
                    environment = localeEnv,
                )
            }

            "zsh" -> {
                val zdotdir = writeZshWrapper(
                    context,
                    renderScript(ZSH, EDITOR_FUNCTION, zshStartupSnippet(startupCommand)),
                )
                Plan(
                    environment = localeEnv + ("ZDOTDIR" to zdotdir.absolutePath),
                )
            }

            "fish" -> {
                val script = writeScript(
                    context,
                    "fish",
                    renderScript(FISH, FISH_EDITOR_FUNCTION, startupSnippet(startupCommand)),
                )
                Plan(
                    shellArgs = listOf("--init-command=source ${script.absolutePath}"),
                    environment = localeEnv,
                )
            }

            // POSIX interactive shells read $ENV. That is the only hook they
            // have, and it is enough for the startup command; the marks are
            // not attempted, because there is no prompt callback to hang them
            // on. With no command there is nothing to deliver, so the shell is
            // left exactly as the image configured it.
            "dash", "sh" -> {
                if (startupCommand.isBlank()) {
                    Plan(environment = localeEnv)
                } else {
                    val script = writeScript(
                        context,
                        "sh",
                        renderScript(SH_ENV, "", startupSnippet(startupCommand)),
                    )
                    Plan(
                        environment = localeEnv + ("ENV" to script.absolutePath),
                    )
                }
            }

            else -> Plan(environment = localeEnv)
        }
    }

    /**
     * The `editor` command, appended to the bash and zsh scripts.
     *
     * A shell function rather than an executable dropped into the rootfs, and
     * that is the whole reason for the shape. A script would need a shebang
     * the *host* kernel can resolve before PRoot is ever entered, and inside a
     * PRoot guest the only resolvable shebangs are host paths — which run the
     * interpreter outside the guest, where `/dev/tty` is not the PTY this
     * terminal owns and the escape sequence would be written into the void.
     * A function is already inside the guest shell, so [__drosh_osc]'s
     * already-open fd on the guest's `/dev/tty` is simply reused.
     *
     * It also means no binary is planted in `/usr/local/bin`, nothing is
     * shadowed on the user's `$PATH`, and removing the feature removes the
     * command with it.
     *
     * The relative-path case is resolved here rather than in the app because
     * `$PWD` is the only authority on where the user actually is; OSC 7
     * reports the same thing but only once the prompt is redrawn, which has not
     * happened yet when a command runs.
     *
     * POSIX sh only — this text is pasted into a zsh script and a bash script
     * alike, so `local`, arrays and zsh globbing syntax are all avoided.
     */
    private val EDITOR_FUNCTION = """
        # `editor <file>` — open a file in Drosh's native editor.
        editor() {
          if [ "${'$'}#" -lt 1 ]; then
            printf 'editor: usage: editor <file>\n' >&2
            return 2
          fi
          __drosh_editor_target="${'$'}1"
          case "${'$'}__drosh_editor_target" in
            /*) ;;
            *) __drosh_editor_target="${'$'}{PWD:-/}/${'$'}__drosh_editor_target" ;;
          esac
          # BEL and ESC would close the OSC before the path was complete.
          __drosh_editor_target=${'$'}(printf '%s' "${'$'}__drosh_editor_target" | tr -d '\007\033')
          if [ -z "${'$'}__drosh_editor_target" ]; then
            printf 'editor: empty path\n' >&2
            return 1
          fi
          __drosh_osc "${'$'}(printf '\033]1339;%s\a' "${'$'}__drosh_editor_target")"
        }
    """

    /** The same command, in fish's own syntax. */
    private val FISH_EDITOR_FUNCTION = """
        # `editor <file>` — open a file in Drosh's native editor.
        function editor
            if test (count ${'$'}argv) -lt 1
                printf 'editor: usage: editor <file>\n' >&2
                return 2
            end
            set -l __drosh_editor_target ${'$'}argv[1]
            if not string match -q '/*' -- ${'$'}__drosh_editor_target
                set __drosh_editor_target ${'$'}PWD/${'$'}__drosh_editor_target
            end
            # BEL and ESC would close the OSC before the path was complete.
            set __drosh_editor_target (printf '%s' ${'$'}__drosh_editor_target | tr -d '\007\033')
            if test -z "${'$'}__drosh_editor_target"
                printf 'editor: empty path\n' >&2
                return 1
            end
            __drosh_osc (printf '\033]1339;%s\a' ${'$'}__drosh_editor_target)
        end
    """

    /**
     * The startup command, as the tail of an rc script.
     *
     * Blank answers an empty string, so a user who never opened the setting
     * gets a script with nothing added to it. A failing command is not fatal:
     * an interactive shell that has already sourced its rc keeps running, which
     * is what a terminal wants when the command is a `cd` into a directory the
     * user deleted last week.
     */
    internal fun startupSnippet(command: String): String {
        if (command.isBlank()) return ""
        return "\n# The startup command from settings.toml.\n$command\n"
    }

    /**
     * The startup command for zsh, run once before the first prompt.
     *
     * zsh reads `.zshenv` before `.zshrc`, so appending the command there would
     * run it before the user's aliases and functions exist. A one-shot
     * `precmd` hook runs after all of them, and removes itself so it cannot
     * fire again in the same shell.
     */
    internal fun zshStartupSnippet(command: String): String {
        if (command.isBlank()) return ""
        return """
            # The startup command from settings.toml, run once before the first prompt.
            __drosh_startup_command() {
              $command
              precmd_functions=(${'$'}{precmd_functions:#__drosh_startup_command})
            }
            precmd_functions+=(__drosh_startup_command)
        """.trimIndent()
    }

    /**
     * Fills a script template's editor and startup placeholders.
     *
     * Pure, so the shape of the generated script can be tested without an
     * Android context. The editor function is inserted after the template's
     * own indentation is removed, which is what keeps the placeholder from
     * appearing literally in the shell — the bug this helper exists to fix.
     */
    internal fun renderScript(
        template: String,
        editorFunction: String,
        startup: String = "",
    ): String {
        val body = template.trimIndent()
            .replace(EDITOR_PLACEHOLDER, editorFunction.trimIndent())
        return if (startup.isBlank()) {
            body.replace(STARTUP_PLACEHOLDER, "")
        } else {
            body.replace(STARTUP_PLACEHOLDER, startup.trim())
        }
    }

    private fun localeEnvironment(locale: String): Map<String, String> =
        if (locale.isBlank()) {
            emptyMap()
        } else {
            mapOf("LANG" to locale, "LC_ALL" to locale)
        }

    private fun writeScript(context: Context, suffix: String, body: String): File {
        val dir = File(context.filesDir, "shell-integration").apply { mkdirs() }
        val file = File(dir, "$SCRIPT_FILE_NAME.$suffix")
        file.writeText(body + "\n")
        file.setReadable(true, false)
        return file
    }

    private fun writeZshWrapper(context: Context, body: String): File {
        val dir = File(context.filesDir, "shell-integration/$ZDOTDIR_NAME").apply { mkdirs() }
        File(dir, ".zshenv").apply {
            writeText(body + "\n")
            setReadable(true, false)
        }
        return dir
    }

    /**
     * zsh, delivered through `ZDOTDIR`.
     *
     * `$ENV` is not read by zsh outside sh/ksh emulation, so the old ENV
     * approach never installed anything. `ZDOTDIR` is the one hook zsh
     * honours: our `.zshenv` runs first, sources the user's, installs the
     * prompt hooks, and restores `ZDOTDIR` so `.zshrc` is the user's own.
     *
     * `precmd_functions`/`preexec_functions` are used rather than replacing
     * `precmd`/`preexec`, so an existing prompt framework keeps working.
     */
    private val ZSH = """
        # Drosh shell integration: OSC 133 (FinalTerm) prompt/command marks
        # and OSC 7 (working directory). Loaded as ${'$'}ZDOTDIR/.zshenv; the
        # user's own .zshenv is sourced first and ZDOTDIR is handed back, so
        # .zshrc and the rest of the user's files are read as usual.

        __drosh_drosh_zdotdir="${'$'}{ZDOTDIR:-}"
        __drosh_user_zdotdir="${'$'}{DROSH_USER_ZDOTDIR:-${'$'}HOME}"
        if [ -f "${'$'}__drosh_user_zdotdir/.zshenv" ]; then
          ZDOTDIR="${'$'}__drosh_user_zdotdir"
          . "${'$'}__drosh_user_zdotdir/.zshenv"
        fi
        # Keep a ZDOTDIR the user's own .zshenv chose; otherwise go home.
        if [ -n "${'$'}__drosh_drosh_zdotdir" ] && [ "${'$'}ZDOTDIR" = "${'$'}__drosh_drosh_zdotdir" ]; then
          ZDOTDIR="${'$'}__drosh_user_zdotdir"
        fi

        if [ -z "${'$'}{DROSH_SHELL_INTEGRATION:-}" ]; then
          export DROSH_SHELL_INTEGRATION=1

          exec {__drosh_tty_fd}<>/dev/tty 2>/dev/null
          if [ -z "${'$'}{__drosh_tty_fd}" ]; then
            unset __drosh_tty_fd
            return 0 2>/dev/null || true
          fi

          __drosh_osc() {
            builtin print -rn -u "${'$'}{__drosh_tty_fd}" -- "${'$'}1" 2>/dev/null
          }

          __drosh_editor_function

          __drosh_wrap_prompt() {
            case "${'$'}PROMPT" in
              *${'$'}'\e]133;A'*) return 0 ;;
            esac
            PROMPT=${'$'}'%{\e]133;A\a%}'"${'$'}PROMPT"${'$'}'%{\e]133;B\a%}'
          }

          __drosh_precmd_drosh() {
            # Must be first: ${'$'}? is the previous command's status and any
            # earlier statement would clobber it.
            local __drosh_status=${'$'}?
            __drosh_osc ${'$'}'\e]133;D;'"${'$'}__drosh_status"${'$'}'\a'
            __drosh_osc ${'$'}'\e]7;file://'"${'$'}PWD"${'$'}'\a'
            __drosh_wrap_prompt
          }

          __drosh_preexec_drosh() {
            __drosh_osc ${'$'}'\e]133;C\a'
          }

          if autoload -Uz add-zsh-hook 2>/dev/null; then
            add-zsh-hook precmd __drosh_precmd_drosh
            add-zsh-hook preexec __drosh_preexec_drosh
          else
            precmd_functions+=(__drosh_precmd_drosh)
            preexec_functions+=(__drosh_preexec_drosh)
          fi

          __drosh_startup_command__
        fi
    """

    /**
     * bash.
     *
     * `C` is emitted from `PS0`, which bash expands after reading a line and
     * before running it. That is the documented mechanism and the one Windows
     * Terminal uses. `PS0` writes to stderr, verified here rather than assumed,
     * so `ls > out.txt` is not polluted with mark bytes.
     *
     * `D` goes to the tty through `PROMPT_COMMAND`, prepended so `${'$'}?` is
     * still the command's status.
     *
     * Requires bash 5.1+ for `PS0`. On older bash the marks degrade to `A`,
     * `B` and `D`: no command start, so the exit code arrives without a
     * matching start. The emulator reports that as FULL only once it has seen
     * a command mark, so this cannot be mistaken for working integration.
     */
    private val BASH = """
        # Drosh shell integration: OSC 133 (FinalTerm) prompt/command marks
        # and OSC 7 (working directory). Loaded via --rcfile, after the user's
        # own .bashrc, which is never modified.

        [ -f "${'$'}HOME/.bashrc" ] && . "${'$'}HOME/.bashrc"

        if [ -z "${'$'}{DROSH_SHELL_INTEGRATION:-}" ]; then
          export DROSH_SHELL_INTEGRATION=1

          # A mark is written straight to the terminal rather than through a
          # held fd: opening one with `exec` makes bash stop expanding PS0,
          # which is where the command-start mark comes from. The probe below
          # skips the integration when there is no terminal to write to.
          if ! { : > /dev/tty; } 2>/dev/null; then
            return 0 2>/dev/null || true
          fi

          __drosh_osc() {
            builtin printf '%s' "${'$'}1" > /dev/tty 2>/dev/null
          }

          __drosh_editor_function

          # A and B frame the prompt. bash's \[ \] keep readline from counting
          # the escape bytes as printable width.
          __drosh_wrap_prompt() {
            # PS1 holds the prompt escapes literally, so the marker is the
            # plain `]133;A` text rather than an ESC byte.
            case "${'$'}{PS1:-}" in
              *']133;A'*) return 0 ;;
            esac
            PS1='\[\033]133;A\a\]'"${'$'}{PS1:-}"'\[\033]133;B\a\]'
          }

          # Command finished. Must capture ${'$'}? before anything else runs.
          __drosh_precmd() {
            local __drosh_status=${'$'}?
            __drosh_osc ${'$'}'\033]133;D;'"${'$'}__drosh_status"${'$'}'\a'
            __drosh_osc ${'$'}'\033]7;file://'"${'$'}PWD"${'$'}'\a'
            __drosh_wrap_prompt
          }

          if [ -n "${'$'}{PROMPT_COMMAND:-}" ]; then
            PROMPT_COMMAND="__drosh_precmd;${'$'}PROMPT_COMMAND"
          else
            PROMPT_COMMAND="__drosh_precmd"
          fi

          # PS0 is printed after the line is read, before execution.
          # Zero-width markers are meaningless here, PS0 is not a prompt.
          PS0=${'$'}'\033]133;C\a'

          __drosh_startup_command__
        fi
    """

    /**
     * fish.
     *
     * fish has no rcfile option, but `--init-command` runs after
     * `config.fish` and before the first prompt. The events are fish's own
     * prompt lifecycle, so nothing in the user's config is replaced.
     */
    private val FISH = """
        # Drosh shell integration: OSC 133 (FinalTerm) prompt/command marks
        # and OSC 7 (working directory). Loaded with --init-command, after the
        # user's config.fish, which is never modified.

        if not set -q DROSH_SHELL_INTEGRATION
          set -gx DROSH_SHELL_INTEGRATION 1

          function __drosh_osc
            printf '%s' ${'$'}argv[1] > /dev/tty 2>/dev/null
          end

          __drosh_editor_function

          # fish does not interpret backslash escapes inside double quotes,
          # and an unquoted `;` would end the command, so each mark is built
          # by printf — whose format string does interpret them — and handed
          # over as literal bytes.
          function __drosh_prompt --on-event fish_prompt
            __drosh_osc (printf '\e]133;A\a')
            __drosh_osc (printf '\e]133;B\a')
            __drosh_osc (printf '\e]7;file://%s\a' "${'$'}PWD")
          end

          function __drosh_preexec --on-event fish_preexec
            __drosh_osc (printf '\e]133;C\a')
          end

          function __drosh_postexec --on-event fish_postexec
            # Read the status first: the printf below would replace it.
            set -l __drosh_status ${'$'}status
            __drosh_osc (printf '\e]133;D;%s\a' "${'$'}__drosh_status")
          end

          __drosh_startup_command__
        end
    """

    /**
     * dash/sh, delivered through `ENV`.
     *
     * These shells have no prompt callback, so only the startup command is
     * delivered. The guard stops a nested interactive shell from running the
     * command a second time.
     */
    private val SH_ENV = """
        # Drosh startup command, sourced from ${'$'}ENV by an interactive
        # POSIX shell. No prompt marks are installed: this shell has no hook
        # to hang them on.
        if [ -z "${'$'}{DROSH_SHELL_INTEGRATION:-}" ]; then
          export DROSH_SHELL_INTEGRATION=1
          __drosh_startup_command__
        fi
    """
}
