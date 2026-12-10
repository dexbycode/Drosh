package dev.drosh.domain.terminal

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SetupPreferencesTest {

    @Test
    fun `the default account keeps the legacy prompt name and no password`() {
        val preferences = SetupPreferences.defaults()

        assertEquals("user", preferences.userName)
        assertEquals("", preferences.password)
        assertEquals(1000, preferences.userId)
        assertEquals(1000, preferences.groupId)
        assertEquals("ubuntu", preferences.distroId)
        assertFalse("an empty password must not start a fresh install", preferences.isValid)
    }

    @Test
    fun `the default distro is installable and has no problem`() {
        assertNull(SetupPreferences.defaults().distroProblem)
        assertNull(SetupPreferences(distroId = "ubuntu").distroProblem)
    }

    @Test
    fun `a distro without a published checksum cannot be selected`() {
        // Debian and Arch are offered by the picker but their manifests still
        // carry PLACEHOLDER: digests, so the form must not accept them.
        assertEquals(
            SetupDistroProblem.Unavailable,
            SetupPreferences(distroId = "debian").distroProblem,
        )
        assertEquals(
            SetupDistroProblem.Unavailable,
            SetupPreferences(distroId = "arch").distroProblem,
        )
        assertFalse(
            SetupPreferences(
                userName = "dev",
                password = "correct horse",
                distroId = "debian",
            ).isValid,
        )
    }

    @Test
    fun `a distro id this build does not ship is rejected, not defaulted`() {
        assertEquals(
            SetupDistroProblem.Unknown,
            SetupPreferences(distroId = "gentoo").distroProblem,
        )
        assertEquals(
            SetupDistroProblem.Unknown,
            SetupPreferences(distroId = "").distroProblem,
        )
    }

    @Test
    fun `a normal account is valid`() {
        val preferences = SetupPreferences(userName = "dev_user-2", password = "correct horse")

        assertNull(preferences.userNameProblem)
        assertNull(preferences.passwordProblem)
        assertTrue(preferences.isValid)
    }

    @Test
    fun `a username must have the useradd shape`() {
        assertEquals(
            SetupAccountProblem.UserNameInvalid,
            SetupPreferences.userNameProblem("2dev"),
        )
        assertEquals(
            SetupAccountProblem.UserNameInvalid,
            SetupPreferences.userNameProblem("Dev"),
        )
        assertEquals(
            SetupAccountProblem.UserNameInvalid,
            SetupPreferences.userNameProblem("ab"),
        )
        assertEquals(
            SetupAccountProblem.UserNameInvalid,
            SetupPreferences.userNameProblem("a".repeat(33)),
        )
    }

    @Test
    fun `a username cannot replace a system account`() {
        assertEquals(
            SetupAccountProblem.UserNameReserved,
            SetupPreferences.userNameProblem("root"),
        )
        assertEquals(
            SetupAccountProblem.UserNameReserved,
            SetupPreferences.userNameProblem("ubuntu"),
        )
    }

    @Test
    fun `password length is bounded`() {
        assertEquals(
            SetupAccountProblem.PasswordTooShort,
            SetupPreferences.passwordProblem("a".repeat(SetupPreferences.PASSWORD_MIN_LENGTH - 1)),
        )
        assertNull(SetupPreferences.passwordProblem("a".repeat(SetupPreferences.PASSWORD_MIN_LENGTH)))
        assertNull(SetupPreferences.passwordProblem("a".repeat(SetupPreferences.PASSWORD_MAX_LENGTH)))
        assertEquals(
            SetupAccountProblem.PasswordTooLong,
            SetupPreferences.passwordProblem("a".repeat(SetupPreferences.PASSWORD_MAX_LENGTH + 1)),
        )
    }

    @Test
    fun `a password cannot inject another chpasswd record`() {
        assertEquals(
            SetupAccountProblem.PasswordHasLineBreak,
            SetupPreferences.passwordProblem("eight-characters\nother:password"),
        )
        assertEquals(
            SetupAccountProblem.PasswordHasLineBreak,
            SetupPreferences.passwordProblem("eight-characters\r"),
        )
        assertEquals(
            SetupAccountProblem.PasswordHasLineBreak,
            SetupPreferences.passwordProblem("eight\u0000characters"),
        )
    }

    @Test
    fun `a run without a chosen distro installs the default`() {
        assertEquals("ubuntu", SetupPreferences.distroId(null))
        assertEquals("ubuntu", SetupPreferences.distroId(SetupPreferences.defaults()))
        assertEquals("ubuntu", SetupPreferences.distroId(SetupPreferences(distroId = "  ")))
    }

    @Test
    fun `a chosen distro is the one installed`() {
        assertEquals("debian", SetupPreferences.distroId(SetupPreferences(distroId = "debian")))
    }
}
