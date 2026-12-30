package dev.drosh.terminal.engine.input

import org.junit.Assert.assertEquals
import org.junit.Test

class TerminalTextEditingTest {

    @Test
    fun `crlf and lf both become one carriage return`() {
        assertEquals("a\rb\rc", TerminalTextEditing.normalizeNewlines("a\r\nb\nc"))
        assertEquals("\r\r", TerminalTextEditing.normalizeNewlines("\r\r\n"))
    }

    @Test
    fun `deleting first consumes unsent composing text`() {
        val removed = TerminalTextEditing.removeBefore("merhaba", 3, codePoints = false)
        assertEquals("merh", removed.text)
        assertEquals(0, removed.deletesInTerminal)
    }

    @Test
    fun `deleting past composing sends only the overflow to the pty`() {
        val removed = TerminalTextEditing.removeBefore("ab", 5, codePoints = false)
        assertEquals("", removed.text)
        assertEquals(3, removed.deletesInTerminal)
    }

    @Test
    fun `code point deletion removes a whole emoji`() {
        val removed = TerminalTextEditing.removeBefore("a\uD83D\uDE00", 1, codePoints = true)
        assertEquals("a", removed.text)
        assertEquals(0, removed.deletesInTerminal)
    }
}
