package dev.drosh.domain.settings

/**
 * What the terminal's top bar does while a session is on screen.
 *
 * Three answers, because there are three things a person can want from a row
 * that floats over their output:
 *
 *  - [Reveal] — the row is out of the way, and a tap on the band at the top of
 *    the screen brings it in for a moment. For someone who wants the terminal
 *    and nothing else, and who reaches up only when they need the clock.
 *  - [Hybrid] — the row stays while the user is at their own prompt, and goes
 *    away while a full-screen program (vim, htop, nano) owns the terminal,
 *    where it would sit over somebody else's interface. It comes back on a tap
 *    and leaves again on its own. This is the default: the bar is where the
 *    user expects it in an ordinary shell, and out of the way exactly when the
 *    screen is not the shell's.
 *  - [Pinned] — the row never leaves, whatever is on screen.
 *
 * The rule that reads this lives in `topBarHidden`, next to the terminal's own
 * chrome code, so all three modes are one testable function rather than three
 * branches in a screen.
 */
enum class TopBarMode(val tomlName: String) {
    Reveal("reveal"),
    Hybrid("hybrid"),
    Pinned("pinned"),
    ;

    companion object {
        val DEFAULT = Hybrid

        /** Null for an unknown or absent name, so the caller keeps its own default. */
        fun fromToml(name: String?): TopBarMode? = entries.firstOrNull { it.tomlName == name }
    }
}
