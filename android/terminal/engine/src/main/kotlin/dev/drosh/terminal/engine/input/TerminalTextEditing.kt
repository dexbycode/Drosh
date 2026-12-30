package dev.drosh.terminal.engine.input

/**
 * Pure rules for turning IME text into terminal bytes.
 *
 * A terminal expects CR, never LF or CRLF. Deleting in an IME must consume
 * unsent composing text first; only the remainder can become DEL bytes for the
 * PTY. Keeping this logic free of Android classes makes it host-testable.
 */
object TerminalTextEditing {

    /** Result of deleting before the cursor from a pending composition. */
    data class Removed(val text: String, val deletesInTerminal: Int)

    /** Convert LF and CRLF to CR while leaving an existing CR alone. */
    fun normalizeNewlines(text: String): String {
        val out = StringBuilder(text.length)
        var index = 0
        while (index < text.length) {
            val ch = text[index]
            if (ch == '\r' && index + 1 < text.length && text[index + 1] == '\n') {
                out.append('\r')
                index += 2
            } else if (ch == '\n') {
                out.append('\r')
                index += 1
            } else {
                out.append(ch)
                index += 1
            }
        }
        return out.toString()
    }

    /**
     * Delete up to [count] units before the cursor.
     *
     * Units are UTF-16 chars or Unicode code points. Units taken from unsent
     * [pending] text cost no terminal delete; the rest are reported back.
     */
    fun removeBefore(pending: String, count: Int, codePoints: Boolean): Removed {
        val wanted = count.coerceAtLeast(0)
        val available = if (codePoints) pending.codePointCount(0, pending.length) else pending.length
        val fromPending = minOf(wanted, available)
        if (fromPending == 0) return Removed(pending, wanted)
        val cut = if (codePoints) {
            pending.offsetByCodePoints(pending.length, -fromPending)
        } else {
            pending.length - fromPending
        }
        return Removed(pending.substring(0, cut), wanted - fromPending)
    }
}
