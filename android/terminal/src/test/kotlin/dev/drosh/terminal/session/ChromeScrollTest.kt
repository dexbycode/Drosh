package dev.drosh.terminal.session

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * The dead zone the terminal applies to its own scroll position.
 *
 * This used to be the first half of the top chrome's rule: the row left when
 * the viewport went up into the scrollback. The row no longer follows the
 * scroll — see `topBarHidden`, which reads the mode and the screen's owner —
 * but the manager still resolves "at the live edge" for the rest of the app,
 * and the hysteresis is still the part that is easy to get wrong.
 *
 * Both directions are pinned because the asymmetry is the mechanism: -2 and -4
 * must resolve differently, or a slow drag makes the answer flap.
 */
class ChromeScrollTest {

    // ── The dead zone ─────────────────────────────────────────────────────────

    /**
     * The dead zone holds whatever the previous answer was.
     *
     * Resolve these from `topRow` alone and you have replaced a flapping
     * boundary with a jittering one.
     */
    @Test
    fun `the dead zone keeps the previous answer`() {
        for (topRow in -4..-2) {
            assertTrue(
                "topRow $topRow should not collapse a showing chrome",
                chromeIsAtLiveEdge(topRow, wasAtLiveEdge = true),
            )
            assertFalse(
                "topRow $topRow should not restore a collapsed chrome",
                chromeIsAtLiveEdge(topRow, wasAtLiveEdge = false),
            )
        }
    }

    /**
     * Reading one or two rows back does not move the answer.
     *
     * Reading the last line or two of output is not a scroll, and without the
     * dead zone the state moves for a distance nobody would call one.
     */
    @Test
    fun `reading one or two rows back does not move the answer`() {
        var atEdge = true
        var transitions = 0
        for (topRow in 0 downTo -1) {
            val next = chromeIsAtLiveEdge(topRow, atEdge)
            if (next != atEdge) transitions++
            atEdge = next
        }
        assertEquals(0, transitions)
        assertTrue(atEdge)
    }

    // ── The whole gesture ─────────────────────────────────────────────────────

    /**
     * A fling up and all the way back changes the answer once per direction.
     *
     * Counting transitions over a walk is the only way to catch the original
     * complaint: every individual call returns a defensible value and the
     * sequence is what a user sees.
     */
    @Test
    fun `a fling up and back flips once per direction`() {
        var atEdge = true
        var transitions = 0

        for (topRow in -1 downTo -30) {
            val next = chromeIsAtLiveEdge(topRow, atEdge)
            if (next != atEdge) transitions++
            atEdge = next
        }
        assertEquals("one change for the whole fling up", 1, transitions)
        assertFalse("history is fullscreen", atEdge)

        for (topRow in -29..0) {
            val next = chromeIsAtLiveEdge(topRow, atEdge)
            if (next != atEdge) transitions++
            atEdge = next
        }
        assertEquals("one change for the whole return", 2, transitions)
        assertTrue("the live edge brings it back", atEdge)
    }

    /**
     * A flick up and straight back is not a scroll.
     *
     * It never reached the thresholds, so nothing downstream sees a change.
     */
    @Test
    fun `a scroll that never leaves the first screen moves nothing`() {
        var atEdge = true
        var transitions = 0
        for (topRow in listOf(-1, -2, -3, -4, -3, -2, -1, 0)) {
            val next = chromeIsAtLiveEdge(topRow, atEdge)
            if (next != atEdge) transitions++
            atEdge = next
        }
        assertEquals(0, transitions)
        assertTrue(atEdge)
    }
}
