package dev.drosh.linux

/**
 * Builds the argv chroot-ng is given, as a pure function of a [GuestSpec].
 *
 * No Android types live here: the filesystem answers and the warning sink are
 * supplied by [ChrootNgRunner], so the exact argv can be tested without a
 * device. A misplaced argument does not fail at the call site — it fails on a
 * device, where the shell does not start and the reason is a line in a log.
 *
 * The contract this keeps, in order:
 *
 *  1. the runtime path;
 *  2. every option (`--fake-id`, `--link2symlink`, `--rewrite`, binds,
 *     `--work-dir`, `-E`);
 *  3. the rootfs;
 *  4. the program and its arguments.
 *
 * chroot-ng stops parsing options at the rootfs, so an option after it would be
 * taken for the program to run.
 */
class ChrootNgCommandBuilder(
    private val chrootNgPath: String,
    private val rootfsPath: String,
    private val devicePaths: List<String>,
    private val isDirectory: (String) -> Boolean,
    /** Called when a requested work directory does not exist; the fallback is used. */
    private val warn: (String) -> Unit = {},
) {

    /** The binds, as `SRC:DST` pairs. chroot-ng refuses a missing source. */
    private fun deviceBinds(): List<String> =
        devicePaths
            .filter(isDirectory)
            .map { "$it:$it" }

    /** The guest's home, which is where a session starts when nothing says otherwise. */
    private fun defaultWorkingDirectory(): String =
        if (isDirectory("$rootfsPath/home")) DEFAULT_HOME else DEFAULT_ROOT_HOME

    /**
     * Where the guest starts, and why it is not always what was asked for.
     *
     * chroot-ng refuses a work directory that does not exist rather than
     * quietly demoting it to the root. A host path that was never created is
     * exactly that, so it falls back to the home the rootfs does have.
     */
    private fun workingDirectory(spec: GuestSpec): String {
        val requested = spec.workingDirectory
        if (requested != null) {
            if (isDirectory(requested)) return requested
            warn("the work directory $requested does not exist; starting in the home")
        }
        return defaultWorkingDirectory()
    }

    fun build(spec: GuestSpec): GuestCommand {
        val argv = mutableListOf<String>().apply {
            add(chrootNgPath)
            add(FLAG_FAKE_ID)
            add(FLAG_LINK2SYMLINK)
            add(FLAG_REWRITE)
            deviceBinds().forEach { bind ->
                add(FLAG_BIND)
                add(bind)
            }
            add(FLAG_WORK_DIR)
            add(workingDirectory(spec))
            guestEnvironment(spec).forEach { entry ->
                add(FLAG_ENV)
                add(entry)
            }
            add(rootfsPath)
            if (spec.command.isNotBlank()) {
                add(spec.shell)
                add(FLAG_COMMAND)
                add(spec.command)
            } else {
                add(spec.shell)
                addAll(spec.shellArgs)
                // A login shell ignores bash's `--rcfile`, and the integration
                // script is delivered that way. Pick one: the rc file for a
                // shell that asked for it, the login flag for everything else.
                // A caller that already asked for a login shell gets no second
                // flag.
                val hasRcFile = spec.shellArgs.any { it == FLAG_RCFILE }
                val hasLogin = spec.shellArgs.any { it == FLAG_LOGIN || it == FLAG_LOGIN_SHORT }
                if (!hasRcFile && !hasLogin) add(loginFlagFor(spec.shell))
            }
        }

        return GuestCommand(
            executable = chrootNgPath,
            argv = argv,
            // The parent, not the rootfs itself. Forking inside the directory
            // that is about to become the guest's `/` gives the child a cwd
            // that the loader and the guest resolve against two different
            // roots; the parent costs nothing and is what a shell does by hand.
            cwd = rootfsPath.substringBeforeLast('/', "").ifEmpty { rootfsPath },
            // Only TERM crosses over; chroot-ng builds the rest itself.
            environment = listOf(ENV_TERM),
        )
    }

    /**
     * The login flag the shell actually accepts.
     *
     * bash, zsh and fish accept `--login`; dash and sh do not and answer an
     * `Illegal option`, which would end the session before the prompt. `-l` is
     * the portable spelling those two understand.
     */
    private fun loginFlagFor(shell: String): String =
        if (shell.substringAfterLast('/') in POSIX_LOGIN_SHELLS) FLAG_LOGIN_SHORT else FLAG_LOGIN

    /** A one-shot command runs through the shell, line-buffered for the caller. */
    fun buildCommand(spec: GuestSpec, command: String): GuestCommand =
        build(
            spec.copy(
                command = "stdbuf -oL $command",
                shellArgs = emptyList(),
            ),
        )

    /**
     * The guest's environment, as `-E` arguments.
     *
     * chroot-ng starts the guest from a clean environment, so every variable
     * the guest needs is spelled out here. Values a hook adds (the locale, the
     * integration script's `ENV`) are applied on top, so they can override a
     * default.
     */
    private fun guestEnvironment(spec: GuestSpec): List<String> {
        val environment = linkedMapOf(
            "PATH" to DEFAULT_PATH,
            "HOME" to DEFAULT_HOME,
            "LANG" to DEFAULT_LANG,
            "TMPDIR" to DEFAULT_TMPDIR,
            "SHELL" to spec.shell,
        )
        environment.putAll(spec.environment)
        return environment.map { (name, value) -> "$name=$value" }
    }

    companion object {
        const val DEFAULT_HOME = "/home"
        private const val DEFAULT_ROOT_HOME = "/root"
        const val DEFAULT_PATH = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin"
        const val DEFAULT_LANG = "C.UTF-8"
        const val DEFAULT_TMPDIR = "/tmp"
        const val ENV_TERM = "TERM=xterm-256color"

        const val FLAG_FAKE_ID = "--fake-id=0:0"
        const val FLAG_LINK2SYMLINK = "--link2symlink"
        const val FLAG_REWRITE = "--rewrite"
        const val FLAG_BIND = "--bind"
        const val FLAG_WORK_DIR = "--work-dir"
        const val FLAG_ENV = "-E"
        const val FLAG_LOGIN = "--login"
        const val FLAG_LOGIN_SHORT = "-l"
        const val FLAG_COMMAND = "-c"
        const val FLAG_RCFILE = "--rcfile"

        /** The shells that only understand the short login flag. */
        private val POSIX_LOGIN_SHELLS = setOf("dash", "sh")
    }
}
