package dev.drosh.domain.settings

/**
 * Whether the guest's CPU keeps running while the app is not in front.
 *
 * The screen and the CPU are two different promises. A phone can keep its
 * panel lit and still freeze the app the moment the user looks away, and a
 * long build does not need the panel at all — it needs the process to be
 * allowed to finish. Treating them as one switch is how a terminal both
 * burns the battery on the desk and kills a compile in the pocket.
 */
enum class CpuSleep {
    /** Android may freeze the app when nothing is on screen. */
    System,

    /**
     * Hold a partial wake lock for the whole session.
     *
     * A partial lock keeps the CPU up without the screen: the guest keeps
     * running with the phone in a pocket, which is what a long `make` needs.
     * It costs battery, so it is a choice rather than the default.
     */
    KeepRunning,
    ;

    /** The file's spelling: snake_case, so the file reads like prose. */
    val tomlName: String get() = if (this == KeepRunning) "keep_running" else "system"

    companion object {
        fun fromToml(value: String?): CpuSleep? {
            val key = value?.trim()?.replace("_", "") ?: return null
            return entries.firstOrNull { it.name.equals(key, ignoreCase = true) }
        }
    }
}

/**
 * Whether the display stays on while a terminal is showing.
 *
 * Separate from [CpuSleep] because it is a different question with a different
 * cost: this one is about the panel, and it holds only while the pane is on
 * screen — it is not a reason to keep running in the background.
 */
enum class ScreenSleep {
    /** The system's own timeout applies. */
    System,

    /** The display stays on while a terminal pane is visible. */
    KeepAwake,

    /**
     * The terminal darkens itself after a spell with no touch.
     *
     * Not the system's timeout: the process keeps running and the session
     * stays up, only the grid is covered. A terminal left on a desk reading
     * `tail -f` should not light the room at three in the morning.
     */
    Veil,
    ;

    /** The file's spelling: the same `keep_awake` key older builds wrote. */
    val tomlName: String get() = when (this) {
        System -> "system"
        KeepAwake -> "keep_awake"
        Veil -> "veil"
    }

    companion object {
        fun fromToml(value: String?): ScreenSleep? {
            val key = value?.trim()?.replace("_", "") ?: return null
            return entries.firstOrNull { it.name.equals(key, ignoreCase = true) }
        }
    }
}
