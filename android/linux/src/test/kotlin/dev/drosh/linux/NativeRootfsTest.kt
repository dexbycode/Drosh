package dev.drosh.linux

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * The contract between the Rust installer's string answers and Kotlin's
 * exceptions.
 *
 * These are the only three words the two sides share, and each one sends the
 * setup screen down a different path: a cancellation must not show a failure
 * card, an unverified manifest must say so before a download, and anything
 * else is a real error the user can retry.
 */
class NativeRootfsTest {

    @Test
    fun `a null answer is success`() {
        assertNull(NativeRootfs.classify(null))
    }

    @Test
    fun `the cancelled answer is recognised`() {
        assertEquals(NativeRootfs.CANCELLED, "cancelled")
        val classified = NativeRootfs.classify(NativeRootfs.CANCELLED)
        assertTrue(classified is NativeRootfs.RootfsInstallException.Failed)
    }

    @Test
    fun `a placeholder manifest keeps its own note`() {
        val message = "not-installable: distro `debian` has no published SHA-256 yet: " +
            "PLACEHOLDER: pin a dated release"
        val classified = NativeRootfs.classify(message)
        assertTrue(classified is NativeRootfs.RootfsInstallException.NotInstallable)
        assertEquals(
            "distro `debian` has no published SHA-256 yet: PLACEHOLDER: pin a dated release",
            classified!!.message,
        )
    }

    @Test
    fun `any other answer is a plain failure`() {
        val classified = NativeRootfs.classify("rootfs SHA-256 mismatch: expected a, got b")
        assertTrue(classified is NativeRootfs.RootfsInstallException.Failed)
        assertEquals("rootfs SHA-256 mismatch: expected a, got b", classified!!.message)
    }

    @Test
    fun `the phase constants match the Rust boundary`() {
        // native/src/rootfs/mod.rs: PHASE_DOWNLOADING/VERIFYING/EXTRACTING.
        assertEquals(0, NativeRootfs.Phase.DOWNLOADING)
        assertEquals(1, NativeRootfs.Phase.VERIFYING)
        assertEquals(2, NativeRootfs.Phase.EXTRACTING)
    }
}
