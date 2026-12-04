package dev.drosh.terminal.session

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * The shell integration's startup command.
 *
 * The command is appended to the rc script rather than handed to the shell as
 * `-c`, because `-c` is a session that runs the command and exits. What is
 * tested here is the shape of that append: nothing for no command, and the
 * command intact — on its own line, at the file's own indent — for one.
 */
class DroshShellIntegrationTest {

    @Test
    fun `no command adds nothing to the rc script`() {
        assertEquals("", DroshShellIntegration.startupSnippet(""))
        assertEquals("", DroshShellIntegration.startupSnippet("   "))
    }

    @Test
    fun `a command is appended on its own line`() {
        val snippet = DroshShellIntegration.startupSnippet("cd ~/projects && ls")

        assertTrue(snippet.startsWith("\n"))
        assertTrue(snippet.contains("\ncd ~/projects && ls\n"))
    }

    @Test
    fun `a command is not trimmed away by the script writer`() {
        // writeScript runs `trimIndent()` over the whole body, and the command
        // is the one line in it that has no indentation: a snippet that started
        // with spaces would make that line the origin and shift the shell
        // integration out from under itself.
        val snippet = DroshShellIntegration.startupSnippet("export FOO=1")
        val line = snippet.lines().first { it.contains("export FOO=1") }
        assertEquals("export FOO=1", line)
    }

    @Test
    fun `the editor placeholder is replaced by the function body`() {
        // The script is written literally, so a placeholder that survives is a
        // command the shell tries to run and cannot find.
        val script = DroshShellIntegration.renderScript(
            template = """
                if true; then
                  __drosh_editor_function
                fi
            """,
            editorFunction = "editor() {\n  :\n}",
        )

        assertFalse(script.contains("__drosh_editor_function"))
        assertTrue(script.contains("editor() {"))
    }

    @Test
    fun `the startup placeholder is replaced and then removed`() {
        val script = DroshShellIntegration.renderScript(
            template = "before\n__drosh_startup_command__\nafter",
            editorFunction = "",
            startup = "\n# The startup command from settings.toml.\necho hi\n",
        )

        assertFalse(script.contains("__drosh_startup_command__"))
        assertTrue(script.contains("echo hi"))
    }

    @Test
    fun `no startup command leaves no placeholder behind`() {
        val script = DroshShellIntegration.renderScript(
            template = "before\n__drosh_startup_command__\nafter",
            editorFunction = "",
            startup = "",
        )

        assertFalse(script.contains("__drosh_startup_command__"))
    }

    @Test
    fun `zsh runs the startup command once before the first prompt`() {
        val snippet = DroshShellIntegration.zshStartupSnippet("cd ~/projects")

        assertTrue(snippet.contains("__drosh_startup_command()"))
        assertTrue(snippet.contains("cd ~/projects"))
        assertTrue(snippet.contains("precmd_functions+=(__drosh_startup_command)"))
        assertEquals("", DroshShellIntegration.zshStartupSnippet("   "))
    }
}
