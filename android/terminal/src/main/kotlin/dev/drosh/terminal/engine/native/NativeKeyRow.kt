package dev.drosh.terminal.engine.native

/**
 * The modifier key row's native surface.
 *
 * Six calls and nothing else: Rust owns the catalog, the sticky modifiers and
 * the bytes. Every public method passes the library-load guard first, so a
 * device without the engine gets an empty row rather than a crash.
 */
object NativeKeyRow {

    /** Rust's catalog as JSON, or an empty string when the engine is missing. */
    fun catalog(): String {
        if (!NativeLibraries.ensureLoaded()) return ""
        return nativeCatalog()
    }

    /**
     * Validate a stored layout and make it active.
     *
     * Returns the canonical catalog JSON, or null when Rust refused it.
     */
    fun applyLayout(json: String): String? {
        if (!NativeLibraries.ensureLoaded()) return null
        return nativeApplyLayout(json)
    }

    /**
     * Resolve and encode one row press into [out].
     *
     * @return the byte count, 0 for a modifier (no bytes), or a negative code
     */
    fun press(handle: Long, keyId: Int, gesture: Int, out: ByteArray): Int {
        if (handle == 0L || !NativeLibraries.ensureLoaded()) return -1
        return nativePress(handle, keyId, gesture, out)
    }

    /**
     * Encode IME text into [out]: raw while no modifier is armed, engine-encoded
     * with the armed modifiers otherwise, consuming them.
     */
    fun text(handle: Long, text: String, out: ByteArray): Int {
        if (handle == 0L || !NativeLibraries.ensureLoaded()) return -1
        return nativeText(handle, text, out)
    }

    /** The sticky paint mask: two bits per modifier. */
    fun modifiers(handle: Long): Int {
        if (handle == 0L || !NativeLibraries.ensureLoaded()) return 0
        return nativeModifiers(handle)
    }

    /** Clear the session's sticky set. */
    fun resetModifiers(handle: Long) {
        if (handle == 0L || !NativeLibraries.ensureLoaded()) return
        nativeResetModifiers(handle)
    }

    private external fun nativeCatalog(): String

    private external fun nativeApplyLayout(json: String): String?

    private external fun nativePress(handle: Long, keyId: Int, gesture: Int, out: ByteArray): Int

    private external fun nativeText(handle: Long, text: String, out: ByteArray): Int

    private external fun nativeModifiers(handle: Long): Int

    private external fun nativeResetModifiers(handle: Long)
}