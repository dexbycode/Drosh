package dev.drosh.domain.settings

import dev.drosh.domain.input.keyrow.KeyRowDensity
import dev.drosh.domain.input.keyrow.KeyRowStyle
import dev.drosh.domain.terminal.PanePresentation
import dev.drosh.domain.terminal.TerminalZoom

/**
 * Every user preference, as one value.
 *
 * The shape replaces the per-key interface the settings surface grew out of:
 * forty-odd keys are forty-odd flows under that model, and every consumer
 * collects the five it cares about from five places. Here one snapshot
 * travels, a consumer maps the part it needs, and a write is a single
 * transform over the whole thing — which is also what makes the file the
 * store writes behind it cheap to reason about: one snapshot, one render,
 * one atomic replace.
 *
 * Sections mirror the categories of the settings screen, in the order they
 * are shown: the file reads like the screen that edits it.
 */
data class DroshSettings(
    val appearance: AppearanceSettings = AppearanceSettings(),
    val terminal: TerminalSettings = TerminalSettings(),
    val background: BackgroundSettings = BackgroundSettings(),
    val input: InputSettings = InputSettings(),
    val shell: ShellSettings = ShellSettings(),
    val security: SecuritySettings = SecuritySettings(),
    val session: SessionSettings = SessionSettings(),
    val meta: MetaSettings = MetaSettings(),
) {
    companion object {
        val DEFAULT = DroshSettings()
    }
}

/** Theme, type and language — how Drosh looks. */
data class AppearanceSettings(
    val themeMode: ThemeMode = ThemeMode.System,
    val fontPack: FontPack = FontPack.Geist,
    /**
     * The terminal's face, as the font store names it.
     *
     * The id of a font downloaded from the store; empty means the bundled
     * JetBrains Mono, which is what the app has always drawn with. The id is
     * also the file's name on disk, so the renderer's marker and this setting
     * cannot disagree about which face is the active one.
     */
    val terminalFontId: String = "",
    /** BCP-47-ish tag; "" follows the system. */
    val language: String = "",
) {
    companion object {
        val DEFAULT = AppearanceSettings()
    }
}

/**
 * The terminal's own behaviour.
 *
 * The colours are a whole palette rather than three keys: a theme is
 * twenty-two of them, and the file is where they live — the theme store
 * fills them, the agent can edit them, and the screen shows which theme is
 * active rather than each colour.
 */
data class TerminalSettings(
    val mode: TerminalMode = TerminalMode.Stream,
    /** Which isolation engine runs the Linux guest. */
    val guestIsolation: GuestIsolation = GuestIsolation.DEFAULT,
    // The engine switch is gone. The old Rust engine's library is not in the
    // APK any more, so its "off" was a choice between the one engine and a
    // missing one. There is one engine, and nothing to switch.
    /** The size a session opens at. A pinch moves the session, not this. */
    val defaultFontSizeSp: Float = TerminalZoom.DEFAULT_SP,
    val cursorStyle: CursorStyle = CursorStyle.Block,
    /** Milliseconds; 0 is off. The view accepts 100..2000. */
    val cursorBlinkMs: Int = 500,
    /**
     * The guest path a new session starts in.
     *
     * A *guest* path, not an Android one: it is handed to the launcher as
     * `--work-dir` and must name a directory inside the rootfs or one of the
     * binds. Empty means the guest's home. It does not follow the project a
     * session was opened from — a terminal starts where the user says it
     * starts, the way `cd` does, and a `cd` typed at the prompt moves the
     * running shell without touching this value.
     */
    val workingDirectory: String = "",
    /** Whether the guest's CPU keeps running while the app is in the background. */
    val cpuSleep: CpuSleep = CpuSleep.System,
    /** Whether the display stays on while a terminal is visible. */
    val screenSleep: ScreenSleep = ScreenSleep.System,
    /** Bold text in the first eight colours uses the bright half. */
    val boldBrightens: Boolean = true,
    /** Programming-ligature shaping, where the typeface carries them. */
    val ligatures: Boolean = true,
    /**
     * How tall a cell is, as a multiple of the font's own line box.
     *
     * The one typographic knob a terminal has that is not the size: a run of
     * output is easier to read with the rows a little apart, and a phone in
     * landscape prefers them close. Clamped by the screen, not by the file, so a
     * hand-edited 4 does not leave three blank rows between two lines of text.
     */
    val lineHeight: Float = 1f,
    /**
     * How many lines of history the terminal keeps, above the screen.
     *
     * Zero turns scrollback off entirely — the viewport and nothing behind it,
     * which is what someone who would rather have the memory asks for. The
     * engine prunes in pages, so the number is close rather than exact, and the
     * file is clamped to a range that a phone can hold.
     */
    val scrollbackLines: Int = 10_000,
    /** The unfocused pane of a split is drawn dimmer. */
    val dimInactivePanes: Boolean = true,
    /** Whether the pill row stays, leaves, or waits to be called. See [TopBarMode]. */
    val topBarMode: TopBarMode = TopBarMode.DEFAULT,
    /**
     * Whether the row's pills are drawn as glass.
     *
     * The glass is the terminal's own content, sampled and blurred, under a
     * translucent fill. Off, the pills are flat dark discs: cheaper to draw,
     * and the choice for anyone who would rather not have the output showing
     * through a control that covers it.
     */
    val glassTopBar: Boolean = true,
    /**
     * How far the glass blurs what is behind it, in dp.
     *
     * Zero is a flat tint with no blur: the fill alone has to hide the text,
     * which it does, so zero is a legitimate setting rather than a broken one.
     */
    val glassBlurDp: Int = DEFAULT_GLASS_BLUR_DP,
    /**
     * The top bar's look: floating pills or one flat box.
     *
     * Boxed never hides, so [topBarMode] is ignored while it is selected.
     */
    val topBarStyle: TopBarStyle = TopBarStyle.DEFAULT,
    /** The colours the terminal draws with; a theme writes all of them. */
    val palette: ThemePalette = ThemePalette.DEFAULT,
    /** Which installed theme put the palette there; "" means the file's own. */
    val themeId: String = "",
) {
    companion object {
        val DEFAULT = TerminalSettings()

        /** The glass blur a fresh install starts at, in dp. */
        const val DEFAULT_GLASS_BLUR_DP = 18

        /** The blur range the settings slider offers, in dp. */
        const val MIN_GLASS_BLUR_DP = 0
        const val MAX_GLASS_BLUR_DP = 40

        /**
         * The line-height range the screen offers, and the file is clamped to.
         *
         * Below one the rows overlap the descenders of the line above; above
         * 1.6 a phone shows fewer than twenty lines and the terminal stops
         * being one.
         */
        const val MIN_LINE_HEIGHT = 0.85f
        const val MAX_LINE_HEIGHT = 1.6f

        /** The scrollback values the screen offers, in lines. */
        val SCROLLBACK_CHOICES = listOf(0, 1_000, 5_000, 10_000, 50_000)

        /** The ceiling for a hand-edited file, in lines. */
        const val MAX_SCROLLBACK_LINES = 200_000
    }
}

/**
 * What sits behind and around the terminal.
 *
 * The image is a convention rather than a setting: a file called
 * `background.<ext>` in `.drosh/` *is* the background, so there is no path
 * to get wrong and a shell can put one there as easily as the picker can.
 * [blurRadius] is applied once, to a cached file, rather than every frame.
 */
data class BackgroundSettings(
    /** A background file in `.drosh/` is used when there is one. */
    val imageEnabled: Boolean = true,
    /** 0..100 — how much of the image shows through. */
    val imageOpacity: Int = 100,
    /** 0 is none; anything else is a radius, applied once and cached. */
    val blurRadius: Int = 0,
    /** Pixels of empty space around the terminal grid. */
    val contentPaddingDp: Int = 0,
    /** Rounded corners on the terminal content. */
    val cornerRadiusDp: Int = 0,
) {
    companion object {
        val DEFAULT = BackgroundSettings()
    }
}

/** How the keyboard and its bars behave. */
data class InputSettings(
    val extraKeysBar: Boolean = true,
    /** The modifier key row's stored layout and appearance. */
    val keyRow: KeyRowSettings = KeyRowSettings(),
    /**
     * Whether touch is reported to programs that asked for the mouse.
     *
     * A program that turns a tracking mode on (`vim`, `htop`, `less` with
     * mouse mode) wants taps and drags as mouse events, not as scrollback
     * scrolls and keyboard raises. With this on, a touch is reported to such
     * programs and stays local for everything else — so the gesture the user
     * knows keeps working in the shell. Off, gestures are always local,
     * whatever the program asked.
     */
    val mouseReporting: Boolean = true,
    /**
     * Whether the terminal answers a program that rings the bell.
     *
     * The bell is a flash, a buzz and a sound: the terminal saying "something
     * happened" the way a terminal does. Off, the program is silent and the
     * terminal is quiet.
     */
    val bellEnabled: Boolean = true,
    /**
     * Whether a program may write the clipboard.
     *
     * `OSC 52` is the one escape sequence that reaches *outside* the
     * terminal: a program behind an ssh connection, or a `cat` of a file
     * somebody else wrote, could otherwise replace what the user pastes next.
     * So it is off unless the user asks for it.
     */
    val allowClipboardWrites: Boolean = false,
    /**
     * Which touch raises the keyboard.
     *
     * The terminal takes every other gesture: a drag scrolls, a pinch zooms,
     * two fingers scroll. This is the one gesture with no natural answer, so it
     * is asked for rather than assumed.
     */
    val keyboardActivation: KeyboardActivation = KeyboardActivation.Tap,
    /**
     * Whether the block input offers the commands it has seen before.
     *
     * A prediction is a whole line taken from this session's own history —
     * nothing is invented and nothing leaves the device. Typing `git st` offers
     * `git status`; tapping the chip fills the line in, it does not run it.
     * Off, the strip is not drawn and no history is consulted.
     */
    val commandPrediction: Boolean = true,
) {
    companion object {
        val DEFAULT = InputSettings()
    }
}

/**
 * The modifier key row's stored layout and appearance.
 *
 * `groups` is the arrangement as catalog slugs. Null means "Rust's default":
 * a fresh install stores no layout at all, so an app update that changes the
 * default row reaches existing users until they edit it.
 */
data class KeyRowSettings(
    val groups: List<List<String>>? = null,
    val density: KeyRowDensity = KeyRowDensity.Comfortable,
    val style: KeyRowStyle = KeyRowStyle.Flat,
    val haptics: Boolean = true,
)

/**
 * The Linux environment's shell, prompt and greeting.
 *
 * Only what the app actually controls at runtime: the shell it launches,
 * how it greets, and the language it speaks. Anything else — zsh themes,
 * plugins, history size — belongs to the user's dotfiles, which are
 * theirs, not ours to duplicate.
 */
data class ShellSettings(
    /**
     * The greeting, off unless the user asks for it.
     *
     * It used to be plain text by default, which put a card in front of the
     * prompt on every new session for a message nobody had written: a terminal
     * that opens with a speech from the app is a terminal someone has to dismiss
     * before they can type. The setting is still here, and one tap turns the
     * greeting back on for whoever wants it.
     */
    val motdMode: MotdMode = MotdMode.Disabled,
    val motdText: String = MotdDefaults.DEFAULT_MOTD_TEXT,
    /** Custom guest start command; "" is the default shell. */
    val startupCommand: String = "",
    /**
     * The shell's locale, as LANG/LC_ALL on every session — from the file
     * rather than from the user's dotfiles, so the agent's shell and a
     * session opened next week speak the same one. "" leaves the image's
     * own default alone.
     */
    val locale: String = "",
) {
    companion object {
        val DEFAULT = ShellSettings()
    }
}

/** Locking and privacy. */
data class SecuritySettings(
    /** The PIN itself lives in encrypted prefs; this is only the timeout. */
    val autoLock: AutoLockTimeout = AutoLockTimeout.Immediately,
    val pinLength: Int = 4,
    val blockScreenshots: Boolean = false,
) {
    companion object {
        val DEFAULT = SecuritySettings()
    }
}

/** Pane arrangement — runtime state, but state the user leaves behind. */
data class SessionSettings(
    val secondarySessionId: String = "",
    val presentation: PanePresentation = PanePresentation.DOCKED,
    val splitFraction: Float = 0.5f,
    // The same numbers as NormalizedRect.DEFAULT, which lives in :domain's
    // terminal package and cannot be referenced from here without dragging
    // the pane model into the settings surface.
    val floatLeft: Float = 0.04f,
    val floatTop: Float = 0.12f,
    val floatWidth: Float = 0.92f,
    val floatHeight: Float = 0.70f,
    val maximized: Boolean = false,
) {
    companion object {
        val DEFAULT = SessionSettings()
    }
}

/** Bookkeeping the file carries about itself. */
data class MetaSettings(
    val firstLaunchCompleted: Boolean = false,
    /** Bumped when a load migrates an older layout; read, never shown. */
    val settingsVersion: Int = 1,
) {
    companion object {
        val DEFAULT = MetaSettings()
    }
}

/** Block engine or plain stream. */
enum class TerminalMode {
    Blocks,
    Stream,
    ;

    /** Lower-case in the file, so a hand-edit reads like prose. */
    fun tomlName(): String = name.lowercase()

    companion object {
        fun fromToml(value: String?): TerminalMode = entries.firstOrNull { it.name.equals(value, ignoreCase = true) } ?: Stream
    }
}
