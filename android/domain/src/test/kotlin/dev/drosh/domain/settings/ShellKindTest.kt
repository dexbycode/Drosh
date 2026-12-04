package dev.drosh.domain.settings

import dev.drosh.domain.terminal.ShellIntegrationLevel
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * The shell path the settings file stores and the kind the picker shows.
 *
 * The path is the value the launch side uses; the kind is derived from its
 * basename so a custom install such as `/usr/local/bin/zsh` is still zsh. An
 * unknown shell reads as sh, the POSIX fallback the image is guaranteed to
 * have.
 */
class ShellKindTest {

    @Test
    fun `bash is the default`() {
        assertEquals(ShellKind.BASH, ShellKind.DEFAULT)
        assertEquals("/bin/bash", ShellKind.DEFAULT.path)
    }

    @Test
    fun `a path resolves by its basename`() {
        assertEquals(ShellKind.BASH, ShellKind.fromPath("/bin/bash"))
        assertEquals(ShellKind.ZSH, ShellKind.fromPath("/usr/bin/zsh"))
        assertEquals(ShellKind.FISH, ShellKind.fromPath("/usr/local/bin/fish"))
        assertEquals(ShellKind.DASH, ShellKind.fromPath("/bin/dash"))
        assertEquals(ShellKind.SH, ShellKind.fromPath("/bin/sh"))
    }

    @Test
    fun `a bare name resolves too`() {
        assertEquals(ShellKind.ZSH, ShellKind.fromPath("zsh"))
    }

    @Test
    fun `an unknown shell reads as sh`() {
        assertEquals(ShellKind.SH, ShellKind.fromPath("/usr/local/bin/not-a-shell"))
        assertEquals(ShellKind.SH, ShellKind.fromPath(null))
    }

    @Test
    fun `the picker offers every shell in display order`() {
        assertEquals(
            listOf(ShellKind.BASH, ShellKind.ZSH, ShellKind.FISH, ShellKind.DASH, ShellKind.SH),
            ShellKind.choices,
        )
    }

    @Test
    fun `only the shells with a prompt hook report full integration`() {
        assertEquals(ShellIntegrationLevel.FULL, ShellKind.BASH.integrationLevel)
        assertEquals(ShellIntegrationLevel.FULL, ShellKind.ZSH.integrationLevel)
        assertEquals(ShellIntegrationLevel.FULL, ShellKind.FISH.integrationLevel)
        assertEquals(ShellIntegrationLevel.NONE, ShellKind.DASH.integrationLevel)
        assertEquals(ShellIntegrationLevel.NONE, ShellKind.SH.integrationLevel)
        assertTrue(ShellKind.choices.all { it.rcFile != null })
    }
}
