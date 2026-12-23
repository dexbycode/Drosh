package dev.drosh.designsystem.theme

import androidx.compose.runtime.Immutable
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/**
 * The modifier key row's measurements.
 *
 * Colours are not here: the wash under an armed or locked modifier is the
 * theme's accent at a token alpha, so it follows the palette instead of
 * fighting it. What is here is the geometry, in two sets the density setting
 * picks between. The touch target stays 48 dp even where the visual key is
 * smaller, because the finger does not shrink with the row.
 */
@Immutable
data class KeyRowTokens(
    val barHeight: Dp,
    val keyHeight: Dp,
    val keyMinWidth: Dp,
    val keyGap: Dp,
    val groupGap: Dp,
    val cornerRadius: Dp,
    val touchTarget: Dp,
    val armedWashAlpha: Float,
    val lockedWashAlpha: Float,
    val pressWashAlpha: Float,
) {
    companion object {
        /** The roomy default: 48 dp keys on a 56 dp bar. */
        val Comfortable: KeyRowTokens = KeyRowTokens(
            barHeight = 56.dp,
            keyHeight = 48.dp,
            keyMinWidth = 44.dp,
            keyGap = 4.dp,
            groupGap = 8.dp,
            cornerRadius = 8.dp,
            touchTarget = 48.dp,
            armedWashAlpha = 0.18f,
            lockedWashAlpha = 0.32f,
            pressWashAlpha = 0.10f,
        )

        /** The tight set: 40 dp keys on a 48 dp bar, still a 48 dp target. */
        val Compact: KeyRowTokens = KeyRowTokens(
            barHeight = 48.dp,
            keyHeight = 40.dp,
            keyMinWidth = 38.dp,
            keyGap = 3.dp,
            groupGap = 6.dp,
            cornerRadius = 6.dp,
            touchTarget = 48.dp,
            armedWashAlpha = 0.18f,
            lockedWashAlpha = 0.32f,
            pressWashAlpha = 0.10f,
        )

        /** The token set for a compact bar. */
        fun forCompact(compact: Boolean): KeyRowTokens = if (compact) Compact else Comfortable
    }
}