package dev.drosh.linux

import dev.drosh.domain.terminal.PackageManager
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * The package-manager half of provisioning.
 *
 * The bootstrap prepends a fragment to the guest's `setup.sh`. These tests
 * check the two things a mistake in would cost a device: that each manager
 * gets a fragment at all, and that every fragment defines exactly the functions
 * and variables the distro-independent body calls.
 */
class ProvisioningFlavourTest {

    private fun fragment(flavour: ProvisioningFlavour): String {
        // The tests run from the module directory; the assets are beside the
        // sources rather than in the JVM's classpath.
        val candidates = listOf(
            File("src/main/assets/shell-scripts/setup/${flavour.fragmentAsset}"),
            File("linux/src/main/assets/shell-scripts/setup/${flavour.fragmentAsset}"),
        )
        val file = candidates.firstOrNull { it.isFile }
            ?: error("no fragment at ${flavour.fragmentAsset} (looked in $candidates)")
        return file.readText()
    }

    @Test
    fun `every package manager has a fragment`() {
        for (manager in PackageManager.entries) {
            assertTrue(
                "$manager has no provisioning fragment",
                ProvisioningFlavour.forPackageManager(manager) != null,
            )
        }
        assertEquals(ProvisioningFlavour.Apt, ProvisioningFlavour.forPackageManager(PackageManager.Apt))
        assertEquals(ProvisioningFlavour.Pacman, ProvisioningFlavour.forPackageManager(PackageManager.Pacman))
    }

    @Test
    fun `every fragment defines the body's contract`() {
        val required = listOf(
            "drosh_repository_file=",
            "drosh_write_repositories()",
            "drosh_refresh_packages()",
            "drosh_ensure_package()",
        )
        for (flavour in ProvisioningFlavour.entries) {
            val text = fragment(flavour)
            for (definition in required) {
                assertTrue(
                    "${flavour.fragmentAsset} does not define `$definition`",
                    text.contains(definition),
                )
            }
        }
    }

    @Test
    fun `each fragment uses its own package manager`() {
        assertTrue(fragment(ProvisioningFlavour.Apt).contains("apt-get install"))
        assertTrue(fragment(ProvisioningFlavour.Apt).contains("/etc/apt/sources.list"))
        assertTrue(fragment(ProvisioningFlavour.Apt).contains("/etc/apt/apt.conf.d/99-drosh"))
        assertTrue(fragment(ProvisioningFlavour.Apt).contains("APT::Sandbox::User \"root\";"))
        assertTrue(fragment(ProvisioningFlavour.Pacman).contains("pacman -S"))
        assertTrue(fragment(ProvisioningFlavour.Pacman).contains("/etc/pacman.d/mirrorlist"))
    }

    @Test
    fun `the setup body leaves package management to the flavour`() {
        val body = listOf(
            File("src/main/assets/shell-scripts/setup/setup.sh"),
            File("linux/src/main/assets/shell-scripts/setup/setup.sh"),
        ).firstOrNull { it.isFile } ?: error("no setup.sh")

        val text = body.readText()
        // A package-manager command in the shared body is the bug this split
        // exists to prevent: it would run in every distro's guest.
        for (command in listOf("apt-get", "pacman", "dnf", "apt ")) {
            assertTrue(
                "setup.sh still names `$command`; that belongs in a flavour",
                !text.contains(command),
            )
        }
        assertTrue(text.contains("drosh_ensure_package sudo"))
        assertTrue(text.contains("chmod 1777 /tmp"))
        assertTrue(text.contains("drosh_write_repositories"))
    }

    @Test
    fun `the setup body records the distro it provisioned`() {
        val body = listOf(
            File("src/main/assets/shell-scripts/setup/setup.sh"),
            File("linux/src/main/assets/shell-scripts/setup/setup.sh"),
        ).firstOrNull { it.isFile } ?: error("no setup.sh")

        assertTrue(body.readText().contains("distro=\${DROSH_DISTRO:-unknown}"))
    }
}
