package dev.drosh.feature.terminal.sessions

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/**
 * The registry is what turns `/proc`'s short, decorated program name into a
 * card's mark. These are the shapes it actually receives.
 */
class ProgramGlyphsTest {

    @Test
    fun a_known_program_gets_its_mark() {
        assertEquals("python", ProgramGlyphMap.slugFor("python3"))
        assertEquals("neovim", ProgramGlyphMap.slugFor("nvim"))
        assertEquals("claude", ProgramGlyphMap.slugFor("claude"))
        assertEquals("nodedotjs", ProgramGlyphMap.slugFor("node"))
    }

    @Test
    fun a_path_and_a_login_dash_are_not_part_of_the_name() {
        assertEquals("python", ProgramGlyphMap.slugFor("/usr/bin/python3"))
        assertEquals("gnubash", ProgramGlyphMap.slugFor("-bash"))
    }

    @Test
    fun a_version_suffix_is_not_a_different_program() {
        assertEquals("python", ProgramGlyphMap.slugFor("python3.12"))
        assertEquals("neovim", ProgramGlyphMap.slugFor("nvim-0.9"))
    }

    @Test
    fun an_unknown_program_has_no_mark() {
        assertNull(ProgramGlyphMap.slugFor("some-unknown-tool"))
        assertNull(ProgramGlyphMap.slugFor(""))
        assertNull(ProgramGlyphMap.slugFor(null))
    }

    @Test
    fun the_program_wins_and_the_title_is_the_fallback() {
        // The program is the kernel's answer; the title is prose.
        assertEquals(
            "neovim",
            ProgramGlyphMap.resolve(program = "nvim", title = "notes — python project"),
        )
        assertEquals("python", ProgramGlyphMap.resolve(program = null, title = "python"))
        assertEquals("github", ProgramGlyphMap.resolve(program = null, title = "gh pr list"))
    }

    @Test
    fun matching_is_by_whole_word() {
        // `vi` inside `virtual` is not a request for an editor's mark.
        assertNull(ProgramGlyphMap.resolve(program = null, title = "virtual machine"))
        assertEquals("vim", ProgramGlyphMap.resolve(program = null, title = "vim ~/.zshrc"))
    }
}
