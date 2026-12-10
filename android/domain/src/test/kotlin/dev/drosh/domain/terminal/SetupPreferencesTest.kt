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
        assertFalse("an empty password must not start a fresh install", preferences.isValid)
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
