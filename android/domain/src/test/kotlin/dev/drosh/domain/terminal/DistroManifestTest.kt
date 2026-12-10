package dev.drosh.domain.terminal

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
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
        assertTrue(DistroManifest.DEFAULT.isInstallable)
    }

    @Test
    fun `the catalog offers the three arm64 distros in picker order`() {
        assertEquals(
            listOf("ubuntu", "debian", "arch"),
            DistroManifest.CATALOG.map { it.id },
        )
    }

    @Test
    fun `a distro whose digest is a placeholder cannot be installed`() {
        // native/distros/debian.json and arch.json carry PLACEHOLDER: checksums;
        // the UI must show them but never let one start a download.
        assertFalse(DistroManifest.DEBIAN.isInstallable)
        assertFalse(DistroManifest.ARCH.isInstallable)
    }

    @Test
    fun `every card has a measured download size and never a zero`() {
        for (distro in DistroManifest.CATALOG) {
            val bytes = distro.downloadBytes
            assertTrue("${distro.id}: download size is missing", bytes != null)
            assertTrue("${distro.id}: download size is zero", bytes!! > 0)
            assertTrue(
                "${distro.id}: installed size must be null, not zero",
                distro.installedBytes == null || distro.installedBytes!! > 0,
            )
        }
    }

    @Test
    fun `an unknown id is not a catalog entry`() {
        assertNull(DistroManifest.find("gentoo"))
        assertFalse(DistroManifest.isKnownId("gentoo"))
        assertEquals(DistroManifest.UBUNTU, DistroManifest.find("ubuntu"))
    }

    @Test
    fun `each package manager names its own command`() {
        assertEquals("apt-get", PackageManager.Apt.command)
        assertEquals("pacman", PackageManager.Pacman.command)
    }
}
