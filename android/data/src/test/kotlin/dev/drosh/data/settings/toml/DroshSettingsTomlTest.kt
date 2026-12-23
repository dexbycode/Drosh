package dev.drosh.data.settings.toml

import dev.drosh.data.toml.TomlDocument
import dev.drosh.domain.settings.DroshSettings
import dev.drosh.domain.settings.TopBarStyle
import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * The top bar style's trip through `settings.toml`.
 *
 * The value is a hand-editable string in the file, and the bar's whole
 * behaviour (including whether it can hide) hangs off it, so the key has to
 * round-trip and an absent or unknown value has to land on the floating pills
 * the app has always had.
 */
class DroshSettingsTomlTest {

    @Test
    fun `top bar style defaults to floating`() {
        assertEquals(TopBarStyle.Floating, DroshSettings.DEFAULT.terminal.topBarStyle)
    }

    @Test
    fun `boxed top bar style round-trips through the file`() {
        val original = DroshSettings.DEFAULT.copy(
            terminal = DroshSettings.DEFAULT.terminal.copy(topBarStyle = TopBarStyle.Boxed),
        )

        val text = DroshSettingsToml.toDocument(original).render()
        val parsed = DroshSettingsToml.fromDocument(TomlDocument.parse(text))

        assertEquals(TopBarStyle.Boxed, parsed.terminal.topBarStyle)
    }

    @Test
    fun `missing top bar style reads as floating`() {
        val parsed = DroshSettingsToml.fromDocument(TomlDocument())

        assertEquals(TopBarStyle.Floating, parsed.terminal.topBarStyle)
    }

    @Test
    fun `unknown top bar style reads as floating`() {
        val document = TomlDocument().apply {
            putString("terminal", "top_bar_style", "glass")
        }

        val parsed = DroshSettingsToml.fromDocument(document)

        assertEquals(TopBarStyle.Floating, parsed.terminal.topBarStyle)
    }
}
