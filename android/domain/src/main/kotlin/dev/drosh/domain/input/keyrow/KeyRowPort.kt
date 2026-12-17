package dev.drosh.domain.input.keyrow

import kotlinx.coroutines.flow.StateFlow

/** One modifier's sticky state, for painting. */
enum class StickyState {
    /** Not held. */
    Off,

    /** Held for exactly one key. */
    Armed,

    /** Held until it is tapped off. */
    Locked,
}

/**
 * The three modifiers' paint state, decoded from Rust's mask.
 *
 * Rust owns this state; this is its read-only shadow for the bar. Each modifier
 * occupies two bits in the mask: `00` off, `01` armed, `10` locked.
 */
data class KeyModifiers(
    val ctrl: StickyState = StickyState.Off,
    val alt: StickyState = StickyState.Off,
    val shift: StickyState = StickyState.Off,
) {
    companion object {
        val Off = KeyModifiers()

        /** Decode Rust's two-bits-per-modifier paint mask. */
        fun fromMask(mask: Int): KeyModifiers = KeyModifiers(
            ctrl = stateOf(mask shr 0),
            alt = stateOf(mask shr 2),
            shift = stateOf(mask shr 4),
        )

        private fun stateOf(field: Int): StickyState = when (field and 0b11) {
            0b01 -> StickyState.Armed
            0b10 -> StickyState.Locked
            else -> StickyState.Off
        }
    }
}

/** What a touch on a key means: a tap toggles, a long-press locks. */
enum class KeyGesture {
    Tap,
    LongPress,
}

/**
 * The live modifier key row, as the UI sees it.
 *
 * Implemented in `:terminal`, where the engine handle and the transport live.
 * The UI draws the catalog, sends a press, and reads the modifier paint state;
 * it never decides which key is which or what bytes a key makes.
 */
interface KeyRowPort {

    /** The active catalog. Rust's answer, never a Kotlin guess. */
    val catalog: StateFlow<KeyRowCatalog>

    /** The sticky paint state of the three modifiers. */
    val modifiers: StateFlow<KeyModifiers>

    /** Resolve and send one key press to the focused pane. */
    fun press(keyId: Int, gesture: KeyGesture)

    /**
     * Apply a stored layout.
     *
     * Rust validates it and answers with the canonical arrangement, or null
     * when it refused the layout. Only the returned arrangement may be
     * persisted.
     */
    suspend fun applyLayout(groups: List<List<String>>): List<List<String>>?

    /** Put the row back to Rust's default arrangement. */
    suspend fun resetLayout()

    /** Re-read the catalog and the sticky state from Rust. */
    fun refresh()

    /** Type IME text through the row, so an armed modifier applies to it. */
    fun writeText(text: String)
}

/** How tall and how tight the bar is. */
enum class KeyRowDensity(val wire: String) {
    Comfortable("comfortable"),
    Compact("compact"),
    ;

    companion object {
        /** Unknown or absent falls back to the roomy default. */
        fun fromWire(value: String?): KeyRowDensity =
            entries.firstOrNull { it.wire == value?.trim()?.lowercase() } ?: Comfortable
    }
}

/**
 * The bar's visual style.
 *
 * v1 ships `flat` only. `glass` is documented but unimplemented, so any other
 * stored value falls back to flat rather than guessing.
 */
enum class KeyRowStyle(val wire: String) {
    Flat("flat"),
    ;

    companion object {
        fun fromWire(value: String?): KeyRowStyle =
            entries.firstOrNull { it.wire == value?.trim()?.lowercase() } ?: Flat
    }
}