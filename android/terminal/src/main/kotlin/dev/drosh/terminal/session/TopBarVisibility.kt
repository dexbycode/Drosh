package dev.drosh.terminal.session

import dev.drosh.domain.settings.TopBarMode

/**
 * How long a revealed row stays before it leaves again.
 *
 * Three seconds is about a glance: long enough to read the clock or find the
 * button, short enough that the row is gone before it becomes furniture. The
 * clock restarts on every touch of the row, so a user reading a menu is not
 * cut off mid-reach.
 */
const val TOP_BAR_REVEAL_MILLIS = 3_000L

/**
 * Whether the terminal's top row is off screen right now.
 *
 * One rule for all three modes, in the terminal module rather than inside a
 * composable, so each answer can be walked in a test. The mode says what the
 * user asked for; [revealed] says whether a tap has called the row in since
 * the last time it left.
 *
 * The scroll position deliberately plays no part. A row that followed the
 * scrollback was the old single setting, and it made "where am I in the
 * output" decide "is the clock visible" — two questions with no business
 * answering each other. [TopBarMode.Hybrid] keeps the one case where the
 * answer really is about the screen's owner: a full-screen program.
 */
fun topBarHidden(
    mode: TopBarMode,
    /** The focused pane is on the alternate screen buffer: vim, htop, nano. */
    tuiActive: Boolean,
    /** A tap on the top band has called the row in and it has not left yet. */
    revealed: Boolean,
): Boolean = when (mode) {
    TopBarMode.Pinned -> false
    TopBarMode.Reveal -> !revealed
    TopBarMode.Hybrid -> tuiActive && !revealed
}

/**
 * Whether the top band should catch a tap to bring the row in.
 *
 * True exactly when the row can be out of the way in this mode, so the band is
 * never a strip of screen that eats a touch for a row that was already there.
 */
fun topBarCanHide(mode: TopBarMode, tuiActive: Boolean): Boolean =
    topBarHidden(mode, tuiActive, revealed = false)
