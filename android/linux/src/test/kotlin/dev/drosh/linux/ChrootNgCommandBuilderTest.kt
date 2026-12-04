package dev.drosh.linux

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.nio.file.Files

/**
 * The shell's own arguments in the chroot-ng argv.
 *
 * chroot-ng takes the options first, the rootfs second and the program third;
 * everything after the program belongs to the shell. These tests pin the part
 * the shell decides — the login flag, the rc file and the shell's environment —
 * because a wrong one starts the shell and then kills it before the prompt.
 */
class ChrootNgCommandBuilderTest {

    private fun rootfs(): File = Files.createTempDirectory("drosh-builder-rootfs-").toFile().apply {
        File(this, "home").mkdirs()
    }

    private fun builder(rootfs: File): ChrootNgCommandBuilder =
        ChrootNgCommandBuilder(
            chrootNgPath = "/data/app/libchrootng.so",
            rootfsPath = rootfs.absolutePath,
            devicePaths = emptyList(),
            isDirectory = { File(it).isDirectory },
        )

    private fun shellIndex(command: GuestCommand, shell: String): Int {
        val index = command.argv.indexOf(shell)
        assertTrue("the shell $shell is not in ${command.argv}", index >= 0)
        return index
    }

    private fun argumentsAfterShell(command: GuestCommand, shell: String): List<String> =
        command.argv.drop(shellIndex(command, shell) + 1)

    @Test
    fun `bash gets the long login flag`() {
        val command = builder(rootfs()).build(GuestSpec(shell = "/bin/bash"))

        assertEquals(listOf("--login"), argumentsAfterShell(command, "/bin/bash"))
    }

    @Test
    fun `zsh gets the long login flag`() {
        val command = builder(rootfs()).build(GuestSpec(shell = "/usr/bin/zsh"))

        assertEquals(listOf("--login"), argumentsAfterShell(command, "/usr/bin/zsh"))
    }

    @Test
    fun `fish gets the long login flag`() {
        val command = builder(rootfs()).build(GuestSpec(shell = "/usr/bin/fish"))

        assertEquals(listOf("--login"), argumentsAfterShell(command, "/usr/bin/fish"))
    }

    @Test
    fun `dash gets the short login flag it accepts`() {
        // dash answers `Illegal option --` for `--login`, so the session would
        // die before the prompt. `-l` is the spelling it understands.
        val command = builder(rootfs()).build(GuestSpec(shell = "/bin/dash"))

        assertEquals(listOf("-l"), argumentsAfterShell(command, "/bin/dash"))
    }

    @Test
    fun `sh gets the short login flag it accepts`() {
        val command = builder(rootfs()).build(GuestSpec(shell = "/bin/sh"))

        assertEquals(listOf("-l"), argumentsAfterShell(command, "/bin/sh"))
    }

    @Test
    fun `an rcfile replaces the login flag`() {
        // A login bash ignores --rcfile, and the integration script is
        // delivered that way. The two cannot both be passed.
        val command = builder(rootfs()).build(
            GuestSpec(
                shell = "/bin/bash",
                shellArgs = listOf("--rcfile", "/data/rc"),
            ),
        )

        assertEquals(
            listOf("--rcfile", "/data/rc"),
            argumentsAfterShell(command, "/bin/bash"),
        )
        assertFalse(argumentsAfterShell(command, "/bin/bash").contains("--login"))
    }

    @Test
    fun `a caller-provided login flag is not duplicated`() {
        val command = builder(rootfs()).build(
            GuestSpec(shell = "/bin/bash", shellArgs = listOf("-l")),
        )

        assertEquals(listOf("-l"), argumentsAfterShell(command, "/bin/bash"))
    }

    @Test
    fun `the guest environment names the shell it runs`() {
        val command = builder(rootfs()).build(GuestSpec(shell = "/bin/dash"))

        val envs = command.argv.windowed(2, 2, partialWindows = false)
            .filter { it[0] == "-E" }
            .map { it[1] }
        assertTrue("SHELL must follow the selected shell", envs.any { it == "SHELL=/bin/dash" })
    }
}
