package dev.drosh.domain.settings

/**
 * How the terminal's top bar is drawn.
 *
 * [Floating] is the app's own look: small rounded pills floating over the
 * output, with the hiding the top bar mode controls.
 *
 * [Boxed] is the flat Android look: one full-width surface directly below the
 * status bar, with flat buttons and a thin bottom rule. It never hides — the
 * bar is part of the frame, so the mode that hides the pills does not
 * apply to it.
 */
enum class TopBarStyle {
    Floating,
    Boxed,
    ;

    /** The file's spelling: lower-case, hand-editable. */
    val tomlName: String get() = when (this) {
        Floating -> "floating"
        Boxed -> "boxed"
    }

    companion object {
        val DEFAULT = Floating

        /** Case-insensitive; an unknown or missing value falls back to [DEFAULT]. */
        fun fromToml(value: String?): TopBarStyle? = entries.firstOrNull {
            it.tomlName.equals(value?.trim(), ignoreCase = true) ||
                it.name.equals(value?.trim(), ignoreCase = true)
        }
    }
}
