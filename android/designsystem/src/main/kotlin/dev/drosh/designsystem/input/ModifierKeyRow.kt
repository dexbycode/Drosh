package dev.drosh.designsystem.input

import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import dev.drosh.domain.input.keyrow.KeyGesture
import dev.drosh.domain.input.keyrow.KeyModifiers
import dev.drosh.domain.input.keyrow.KeyRowCatalog
import dev.drosh.domain.input.keyrow.KeyRowDensity
import dev.drosh.domain.input.keyrow.KeyRowStyle
import dev.drosh.domain.input.keyrow.KeySpec
import dev.drosh.domain.input.keyrow.StickyState
import dev.drosh.designsystem.theme.DroshBorderSubtle
import dev.drosh.designsystem.theme.DroshSurfaceLow
import dev.drosh.designsystem.theme.KeyRowTokens

/**
 * The read-only live modifier row.
 *
 * Groups come from the catalog, in the order it gives them, with a divider
 * between groups and a fade at both edges as the row scrolls. There is no key
 * list here: the catalog is Rust's, and the row is never edited in place —
 * reordering happens in the settings editor.
 */
@Composable
fun ModifierKeyRow(
    catalog: KeyRowCatalog,
    modifiers: KeyModifiers,
    density: KeyRowDensity = KeyRowDensity.Comfortable,
    style: KeyRowStyle = KeyRowStyle.Flat,
    haptics: Boolean = true,
    onPress: (keyId: Int, gesture: KeyGesture) -> Unit,
    modifier: Modifier = Modifier,
) {
    // v1 implements flat; any other stored style already folded to it upstream.
    if (catalog.groups.isEmpty()) return

    val tokens = KeyRowTokens.forCompact(density == KeyRowDensity.Compact)
    val scroll = rememberScrollState()
    val bar = DroshSurfaceLow

    Box(
        contentAlignment = Alignment.Center,
        modifier = modifier
            .fillMaxWidth()
            .height(tokens.barHeight)
            .background(bar)
            .drawWithContent {
                drawContent()
                val fade = 24.dp.toPx()
                drawRect(
                    brush = Brush.horizontalGradient(listOf(bar, Color.Transparent), 0f, fade),
                    size = Size(fade, size.height),
                )
                drawRect(
                    brush = Brush.horizontalGradient(
                        listOf(Color.Transparent, bar),
                        size.width - fade,
                        size.width,
                    ),
                    topLeft = Offset(size.width - fade, 0f),
                    size = Size(fade, size.height),
                )
            },
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier
                .fillMaxWidth()
                .horizontalScroll(scroll)
                .padding(horizontal = 10.dp),
        ) {
            catalog.groups.forEachIndexed { index, group ->
                if (index > 0) GroupDivider(tokens)
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(tokens.keyGap),
                ) {
                    group.forEach { id ->
                        val key = catalog.key(id) ?: return@forEach
                        KeyCap(
                            key = key,
                            modifierState = stickyOf(key, modifiers),
                            tokens = tokens,
                            repeat = catalog.repeat,
                            haptics = haptics,
                            onPress = { gesture -> onPress(id, gesture) },
                        )
                    }
                }
            }
        }
    }
}

/** A hairline between two groups. */
@Composable
private fun GroupDivider(tokens: KeyRowTokens) {
    Box(
        modifier = Modifier
            .padding(horizontal = tokens.groupGap / 2)
            .width(1.dp)
            .height(24.dp)
            .background(DroshBorderSubtle),
    )
}

/** The paint state of a key, when the key is a modifier. */
private fun stickyOf(key: KeySpec, modifiers: KeyModifiers): StickyState = when (key.slug) {
    "ctrl" -> modifiers.ctrl
    "alt" -> modifiers.alt
    "shift" -> modifiers.shift
    else -> StickyState.Off
}