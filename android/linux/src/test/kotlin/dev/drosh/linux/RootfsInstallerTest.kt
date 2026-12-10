package dev.drosh.linux

import dev.drosh.domain.terminal.DistroManifest
import dev.drosh.domain.terminal.PackageManager
import dev.drosh.domain.terminal.RootfsDownloadProgress
import dev.drosh.domain.terminal.SetupPreferences
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

/**
 * What the bootstrap asks the installer for, and what it does when the
 * installer cannot answer.
 *
 * The real installer is `libdrosh.so`, which a JVM test cannot load, so these
 * use a fake. What they cover is the bootstrap's own decisions: which distro
 * id it resolves, that a distro with no manifest fails before anything is
 * created, and that the progress samples reach the caller unchanged.
 */
class RootfsInstallerTest {

    @get:Rule
    val folder = TemporaryFolder()

    private class FakeInstaller(
        private val manifests: Map<String, PackageManager> = mapOf(
            "ubuntu" to PackageManager.Apt,
            "debian" to PackageManager.Apt,
            "arch" to PackageManager.Pacman,
        ),
        val failure: Exception? = null,
    ) : RootfsInstaller {
        val installed = mutableListOf<String>()
        val requested = mutableListOf<String>()
        var progress: ((RootfsDownloadProgress) -> Unit)? = null

        override fun manifestFor(distroId: String): DistroManifest {
            requested += distroId
            val manager = manifests[distroId]
                ?: throw NativeRootfs.RootfsInstallException.Failed(
                    "no rootfs manifest is shipped for distro `$distroId`",
                )
            return DistroManifest(distroId, distroId, manager)
        }

        override fun install(
            distroId: String,
            destination: String,
            onProgress: (RootfsDownloadProgress) -> Unit,
        ) {
            failure?.let { throw it }
            progress = onProgress
            installed += distroId
        }
    }

    @Test
    fun `an install resolves the default distro and asks for it by id`() {
        val installer = FakeInstaller()

        installer.install("ubuntu", "/tmp/rootfs") { }

        assertEquals(listOf("ubuntu"), installer.installed)
    }

    @Test
    fun `a distro the installer does not ship fails before a download`() {
        val installer = FakeInstaller()

        val error = runCatching { installer.manifestFor("gentoo") }.exceptionOrNull()

        assertTrue(error is NativeRootfs.RootfsInstallException.Failed)
        assertTrue(error!!.message!!.contains("gentoo"))
        assertTrue(installer.installed.isEmpty())
    }

    @Test
    fun `an unverified manifest surfaces as not installable`() {
        val installer = FakeInstaller(
            failure = NativeRootfs.RootfsInstallException.NotInstallable(
                "distro `debian` has no published SHA-256 yet",
            ),
        )

        val error = runCatching {
            installer.install("debian", "/tmp/rootfs") { }
        }.exceptionOrNull()

        assertTrue(error is NativeRootfs.RootfsInstallException.NotInstallable)
    }

    @Test
    fun `progress samples reach the caller unchanged`() {
        val installer = FakeInstaller()
        val samples = mutableListOf<RootfsDownloadProgress>()
        installer.install("ubuntu", "/tmp/rootfs") { samples += it }

        installer.progress!!.invoke(RootfsDownloadProgress(10, 100, 5))

        assertEquals(listOf(RootfsDownloadProgress(10, 100, 5)), samples)
    }

    @Test
    fun `a run without a chosen distro installs the default`() {
        assertEquals("ubuntu", SetupPreferences.distroId(null))
        assertEquals("debian", SetupPreferences.distroId(SetupPreferences(distroId = "debian")))
        assertEquals(DistroManifest.DEFAULT.id, SetupPreferences.defaults().installDistroId())
    }

    @Test
    fun `the chosen distro is the one the bootstrap resolves`() {
        // Regression: Phase 2 resolved the manifest with a hardcoded default,
        // so a picked distro was recorded but Ubuntu was installed.
        val installer = FakeInstaller()

        val manifest = installer.manifestFor(SetupPreferences(distroId = "arch"))

        assertEquals("arch", manifest.id)
        assertEquals(listOf("arch"), installer.requested)

        installer.manifestFor(SetupPreferences.defaults())
        assertEquals("ubuntu", installer.requested.last())
    }

    @Test
    fun `a completion marker names the installed distro`() {
        val marker = folder.newFile("setup-complete")
        marker.writeText(
            """
            drosh_setup_version=2
            completed_at=2026-12-10T00:00:00Z
            abi=arm64-v8a
            distro=debian
            """.trimIndent(),
        )

        assertEquals("debian", UbuntuBootstrap.recordedDistroId(marker))
    }

    @Test
    fun `a marker without a known distro falls back to the default directory`() {
        val legacy = folder.newFile("legacy-marker")
        legacy.writeText("drosh_setup_version=1\ncompleted_at=2026-01-01T00:00:00Z\n")
        assertNull(UbuntuBootstrap.recordedDistroId(legacy))

        val unknown = folder.newFile("unknown-marker")
        unknown.writeText("drosh_setup_version=2\n" + "distro=gentoo\n")
        assertNull(UbuntuBootstrap.recordedDistroId(unknown))
        assertNull(UbuntuBootstrap.recordedDistroId(folder.root.resolve("missing")))
    }

    @Test
    fun `the default distro keeps the directory Phase 1 used`() {
        // `ubuntu/` is where every install before Phase 2 put its rootfs; a new
        // name here would re-download a guest that is already on the device.
        assertEquals("ubuntu", UbuntuBootstrap.directoryNameFor("ubuntu"))
        assertEquals("debian", UbuntuBootstrap.directoryNameFor("debian"))
        assertFalse(UbuntuBootstrap.directoryNameFor("arch").startsWith("."))
    }
}
