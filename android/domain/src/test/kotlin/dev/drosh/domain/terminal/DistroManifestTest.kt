package dev.drosh.domain.terminal

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class DistroManifestTest {

    @Test
    fun `the native package manager spellings map to the domain enum`() {
        assertEquals(PackageManager.Apt, PackageManager.fromNative("apt"))
        assertEquals(PackageManager.Pacman, PackageManager.fromNative("pacman"))
    }

    @Test
    fun `an unknown package manager is not guessed`() {
        // A manifest added in Rust but not here must fail loudly rather than
        // be provisioned with whichever manager happens to be the default.
        assertNull(PackageManager.fromNative("dnf"))
        assertNull(PackageManager.fromNative(null))
    }

    @Test
    fun `the default distro is the one the installer ships with a checksum`() {
        assertEquals("ubuntu", DistroManifest.DEFAULT.id)
        assertEquals(PackageManager.Apt, DistroManifest.DEFAULT.packageManager)
    }

    @Test
    fun `each package manager names its own command`() {
        assertEquals("apt-get", PackageManager.Apt.command)
        assertEquals("pacman", PackageManager.Pacman.command)
    }
}
