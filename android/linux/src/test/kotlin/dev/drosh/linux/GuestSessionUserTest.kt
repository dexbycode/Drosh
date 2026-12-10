package dev.drosh.linux

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import java.io.File
import java.nio.file.Files

class GuestSessionUserTest {

    private fun rootfs(): File = Files.createTempDirectory("drosh-session-user").toFile()

    @Test
    fun `the provisioned account is read from the guest record`() {
        val rootfs = rootfs()
        try {
            val record = File(rootfs, GuestSessionUser.SESSION_PATH).apply {
                parentFile.mkdirs()
                writeText("# written by setup.sh\nuser=dev\nuid=1001\ngid=1002\nhome=/home/dev\n")
            }

            assertEquals(
                GuestSessionUser(name = "dev", uid = 1001, gid = 1002, home = "/home/dev"),
                GuestSessionUser.read(rootfs),
            )
            assertEquals("var/lib/drosh/session", record.path.removePrefix(rootfs.path).removePrefix("/"))
        } finally {
            rootfs.deleteRecursively()
        }
    }

    @Test
    fun `an old rootfs without a record keeps the legacy session`() {
        val rootfs = rootfs()
        try {
            assertNull(GuestSessionUser.read(rootfs))
        } finally {
            rootfs.deleteRecursively()
        }
    }

    @Test
    fun `a malformed record is ignored rather than becoming an argv`() {
        val rootfs = rootfs()
        try {
            val record = File(rootfs, GuestSessionUser.SESSION_PATH).apply {
                parentFile.mkdirs()
                writeText("user=dev\nuid=not-a-number\ngid=1000\nhome=/home/dev\n")
            }
            assertNull(GuestSessionUser.read(rootfs))

            record.writeText("user=dev\nuid=0\ngid=1000\nhome=/home/dev\n")
            assertNull("uid 0 would turn the session back into root", GuestSessionUser.read(rootfs))

            record.writeText("user=dev\nuid=1000\ngid=0\nhome=/home/dev\n")
            assertNull("gid 0 is not the provisioned account's group", GuestSessionUser.read(rootfs))

            record.writeText("user=dev\nuid=1000\ngid=1000\nhome=../../outside\n")
            assertNull(GuestSessionUser.read(rootfs))
        } finally {
            rootfs.deleteRecursively()
        }
    }

    @Test
    fun `the account environment never carries the password in argv`() {
        val preferences = dev.drosh.domain.terminal.SetupPreferences(
            userName = "dev",
            password = "a secret with spaces",
            userId = 1001,
            groupId = 1002,
        )
        val environment = preferences.guestAccountEnvironment()

        assertEquals("dev", environment["DROSH_USERNAME"])
        assertNull(environment["DROSH_PASSWORD"])
        assertEquals("1001", environment["DROSH_UID"])
        assertEquals("1002", environment["DROSH_GID"])
        assertEquals("dev", environment["IRIS_USERNAME"])
        assertEquals("DROSH_PASSWORD='a secret with spaces'\n", preferences.guestPasswordAssignment())
    }

    @Test
    fun `the stdin password assignment quotes shell metacharacters`() {
        val preferences = dev.drosh.domain.terminal.SetupPreferences(
            userName = "dev",
            password = "eight'\$`\\\" characters",
        )

        assertEquals(
            "DROSH_PASSWORD='eight'\\''\$`\\\" characters'\n",
            preferences.guestPasswordAssignment(),
        )
    }
}
