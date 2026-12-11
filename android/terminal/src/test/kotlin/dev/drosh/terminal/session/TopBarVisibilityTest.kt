package dev.drosh.terminal.session

import dev.drosh.domain.settings.TopBarMode
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * The three top-bar modes, walked as a table.
 *
 * The rule is `topBarHidden` in the terminal module rather than an expression
 * inside the composable, so every combination can be pinned here. The three
 * modes are easy to describe and easy to get subtly wrong: `Hybrid` and
 * `Reveal` differ only in the shell, and `Pinned` differs from both only in
 * the TUI — each pair shares two of its four answers.
 */
class TopBarVisibilityTest {

    // ── Reveal ────────────────────────────────────────────────────────────────

    /** Out of the way until it is called, in the shell and in a program alike. */
    @Test
    fun `reveal is hidden until a tap`() {
        for (tui in listOf(false, true)) {
            assertTrue("hidden in the shell", topBarHidden(TopBarMode.Reveal, tui, revealed = false))
            assertFalse("a tap brings it in", topBarHidden(TopBarMode.Reveal, tui, revealed = true))
        }
    }

    @Test
    fun `reveal can always be hidden`() {
        assertTrue(topBarCanHide(TopBarMode.Reveal, tuiActive = false))
        assertTrue(topBarCanHide(TopBarMode.Reveal, tuiActive = true))
    }

    // ── Hybrid ────────────────────────────────────────────────────────────────

    /**
     * In the shell the row stays; in a full-screen program it leaves and waits
     * to be called. That difference is the whole mode.
     */
    @Test
    fun `hybrid keeps the row in the shell and hides it in a program`() {
        assertFalse("the shell keeps its row", topBarHidden(TopBarMode.Hybrid, tuiActive = false, revealed = false))
        assertTrue("a program owns the screen", topBarHidden(TopBarMode.Hybrid, tuiActive = true, revealed = false))
        assertFalse("a tap brings it in", topBarHidden(TopBarMode.Hybrid, tuiActive = true, revealed = true))
    }

    @Test
    fun `hybrid only offers the band while a program is open`() {
        assertFalse(topBarCanHide(TopBarMode.Hybrid, tuiActive = false))
        assertTrue(topBarCanHide(TopBarMode.Hybrid, tuiActive = true))
    }

    // ── Pinned ────────────────────────────────────────────────────────────────

    @Test
    fun `pinned never leaves`() {
        for (tui in listOf(false, true)) {
            for (revealed in listOf(false, true)) {
                assertFalse(topBarHidden(TopBarMode.Pinned, tui, revealed))
            }
        }
    }

    /**
     * The band is only there when the row can leave.
     *
     * A band over a row that is always on screen would take taps meant for the
     * terminal's first line, which is the failure this pins: the band and the
     * hidden state must agree.
     */
    @Test
    fun `a mode that never hides has no band`() {
        assertFalse(topBarCanHide(TopBarMode.Pinned, tuiActive = false))
        assertFalse(topBarCanHide(TopBarMode.Pinned, tuiActive = true))
    }

    // ── The states that share an answer ───────────────────────────────────────

    /**
     * The three modes must not collapse into fewer than three behaviours.
     *
     * For every mode and screen, record the answer with and without a tap, and
     * check that each mode's row of the table is different from the other two.
     * A later refactor that made `Reveal` and `Hybrid` the same thing would
     * still pass every test above; it fails here.
     */
    @Test
    fun `the modes are three different behaviours`() {
        fun row(mode: TopBarMode): List<Boolean> = listOf(false, true).flatMap { tui ->
            listOf(false, true).map { revealed -> topBarHidden(mode, tui, revealed) }
        }

        val rows = TopBarMode.entries.associateWith(::row)
        assertEquals("one row per mode", 3, rows.size)
        assertEquals("three distinct behaviours", 3, rows.values.toSet().size)
        assertEquals(
            "topBarMode's default is one of the modes",
            true,
            TopBarMode.entries.contains(TopBarMode.DEFAULT),
        )
    }
}
