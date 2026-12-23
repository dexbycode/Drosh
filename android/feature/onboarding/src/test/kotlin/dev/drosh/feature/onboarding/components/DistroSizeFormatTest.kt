package dev.drosh.feature.onboarding.components

import org.junit.Assert.assertEquals
import org.junit.Test

class DistroSizeFormatTest {

    @Test
    fun `the measured archive sizes read as megabytes`() {
        assertEquals("216.2 MB", formatDistroBytes(216_215_656))
        assertEquals("208.3 MB", formatDistroBytes(208_295_296))
        assertEquals("829.4 MB", formatDistroBytes(829_367_415))
    }

    @Test
    fun `a size that crosses a gigabyte is shown in gigabytes`() {
        assertEquals("1.0 GB", formatDistroBytes(1_000_000_000))
        assertEquals("1.2 GB", formatDistroBytes(1_234_567_890))
    }

    @Test
    fun `a small size stays in kilobytes`() {
        assertEquals("5 KB", formatDistroBytes(5_000))
        assertEquals("0 KB", formatDistroBytes(0))
    }
}
