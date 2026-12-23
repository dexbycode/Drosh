package dev.drosh.feature.onboarding.components

import java.util.Locale

/**
 * A byte count as the picker states it.
 *
 * Decimal units, matching the download notification (`1_000_000` bytes to a
 * megabyte), so the card and the progress bar tell the same story. One decimal
 * place is enough to compare distros without inventing precision: the archive
 * sizes are measured to the byte, not to the tenth of a megabyte.
 *
 * The unit suffix is not translated here. The numbers are a fact about an
 * archive; "216.2 MB" stays true in every locale, and the string resources
 * around it carry the translated labels.
 */
internal fun formatDistroBytes(bytes: Long): String = when {
    bytes >= GIGABYTE -> String.format(Locale.US, "%.1f GB", bytes / GIGABYTE.toDouble())
    bytes >= MEGABYTE -> String.format(Locale.US, "%.1f MB", bytes / MEGABYTE.toDouble())
    else -> String.format(Locale.US, "%.0f KB", bytes / KILOBYTE.toDouble())
}

private const val KILOBYTE = 1_000L
private const val MEGABYTE = 1_000_000L
private const val GIGABYTE = 1_000_000_000L
