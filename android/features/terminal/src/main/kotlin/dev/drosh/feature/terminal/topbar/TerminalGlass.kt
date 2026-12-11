package dev.drosh.feature.terminal.topbar

import android.os.Build
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.BlurredEdgeTreatment
import androidx.compose.ui.draw.blur
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import dev.drosh.feature.terminal.TerminalAppearanceSource
import kotlin.math.roundToInt
import kotlinx.coroutines.delay

/**
 * The row's glass, built from the terminal's own pixels.
 *
 * ## What "glass" can mean here
 *
 * A real backdrop blur — the kind a Compose app gets from `Modifier.blur` over
 * its own content — is not available over a terminal. The terminal is an
 * Android `View` inside an `AndroidView` (and, with the block engine, a
 * `LazyColumn` of engine output), so it is not in the Compose display list.
 * Nothing above it can blur it, because there is nothing underneath to blur.
 *
 * So the glass is made the other way round: the terminal hands over a picture
 * of its top strip, and each pill draws *its slice* of that picture, magnified
 * and blurred, under a translucent scrim. What a user sees is the output behind
 * the bar, softened — which is the whole of what a frosted bar looks like. It
 * is not a live compositor effect, and this comment says so rather than
 * implying one.
 *
 * ## Why the sample is on a timer
 *
 * Drawing the terminal into a bitmap walks every visible row. Once per output
 * chunk would be a second full terminal render on the main thread for a
 * progress bar printing a hundred times a second. The sample is therefore
 * refreshed on an interval, only while the app is resumed, and only when the
 * terminal says its content changed.
 */
private const val SAMPLE_INTERVAL_MILLIS = 400L

/** The token of a terminal nobody has looked at yet. */
private const val NO_TOKEN = -1

/**
 * How glassy a pill is: on or off, and how far it blurs.
 *
 * Passed down from the setting rather than read inside each pill, so a row of
 * four pills cannot disagree about what it is made of.
 */
data class GlassSpec(
    val enabled: Boolean,
    val blur: Dp,
) {
    companion object {
        /** The flat fill, for a call site that has no setting to hand. */
        val Off = GlassSpec(enabled = false, blur = 0.dp)
    }
}

/**
 * Whether the platform can blur at all.
 *
 * `Modifier.blur` is a RenderEffect, which is API 31. Below it the modifier
 * does nothing at all rather than degrading, so a pill that assumed a blur
 * would show the terminal's text at full strength. Below 31 the flat fill has
 * to carry the job of hiding the text, and this flag is how the fill knows.
 */
internal val GLASS_BLUR_SUPPORTED: Boolean = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S

/**
 * The terminal's top strip, as a bitmap, refreshed while it is wanted.
 *
 * @param source the terminal that can draw itself into a bitmap, or null when
 *   the pane on screen has no view to sample (the block engine reports cell
 *   colours and nothing else).
 * @param stripHeight how much of the terminal's top edge to capture.
 * @param active false while nothing draws the strip: a capture for a bitmap
 *   nobody reads is main-thread work for no picture.
 */
@Composable
internal fun rememberTerminalSnapshot(
    source: TerminalAppearanceSource?,
    stripHeight: Dp,
    active: Boolean,
): State<ImageBitmap?> {
    // Dp.toPx needs a composable context; the effect block below is not one.
    val stripPx = with(LocalDensity.current) { stripHeight.toPx() }
    val snapshot = remember { mutableStateOf<ImageBitmap?>(null) }
    val lifecycle = LocalLifecycleOwner.current.lifecycle

    LaunchedEffect(source, stripPx, active, lifecycle) {
        if (source == null || !active) {
            snapshot.value = null
            return@LaunchedEffect
        }
        // Suspended while the app is not resumed. A capture draws the whole
        // terminal; running one per tick behind a backgrounded app is work for
        // a window nobody is looking at.
        lifecycle.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            var seen = NO_TOKEN
            while (true) {
                val token = source.contentToken
                if (token != seen) {
                    seen = token
                    source.captureStrip(stripPx.roundToInt())?.let {
                        snapshot.value = it.asImageBitmap()
                    }
                }
                delay(SAMPLE_INTERVAL_MILLIS)
            }
        }
    }
    return snapshot
}

/**
 * One pill's glass: the terminal behind it, blurred, then a scrim.
 *
 * The slice is found from the pill's own position in the window, because the
 * strip is captured from the terminal's top edge and the pill floats over it
 * at wherever the row happens to be.
 *
 * The picture is drawn at twice the size of the region it takes from the strip.
 * A 1:1 crop blurred at a radius as large as the pill is an average — one
 * colour, no shapes — while a magnified crop keeps the output's structure and
 * lets the blur soften it into glass. That is the difference between a frosted
 * bar and a grey rectangle.
 */
@Composable
internal fun GlassFill(
    spec: GlassSpec,
    snapshot: ImageBitmap?,
    shape: androidx.compose.ui.graphics.Shape,
    modifier: Modifier = Modifier,
) {
    var position by remember { mutableStateOf(Offset.Zero) }
    val blurPx = spec.blur

    Box(
        modifier = modifier
            .clip(shape)
            .onGloballyPositioned { position = it.positionInRoot() }
            .then(
                if (snapshot != null && blurPx > 0.dp && GLASS_BLUR_SUPPORTED) {
                    // Unbounded: the default treatment clips the blur to the
                    // node before it spreads, which on a radius this large
                    // leaves almost nothing spread at all.
                    Modifier.blur(radius = blurPx, edgeTreatment = BlurredEdgeTreatment.Unbounded)
                } else {
                    Modifier
                },
            ),
    ) {
        if (snapshot != null) {
            Canvas(Modifier.fillMaxSize()) {
                val width = size.width.roundToInt()
                val height = size.height.roundToInt()
                if (width <= 0 || height <= 0) return@Canvas
                // Half the pill's size, drawn over all of it: see the note above.
                val sourceWidth = (width / MAGNIFICATION).coerceAtLeast(1)
                val sourceHeight = (height / MAGNIFICATION).coerceAtLeast(1)
                val left = (position.x.roundToInt() + (width - sourceWidth) / 2)
                    .coerceIn(0, (snapshot.width - sourceWidth).coerceAtLeast(0))
                val top = (position.y.roundToInt() + (height - sourceHeight) / 2)
                    .coerceIn(0, (snapshot.height - sourceHeight).coerceAtLeast(0))
                drawImage(
                    image = snapshot,
                    srcOffset = IntOffset(left, top),
                    srcSize = IntSize(sourceWidth, sourceHeight),
                    dstOffset = IntOffset.Zero,
                    dstSize = IntSize(width, height),
                    // The terminal is dark in every theme; a glass that copied
                    // it at full strength would be a hole, not a surface.
                    alpha = GLASS_IMAGE_ALPHA,
                )
            }
        }
        // The scrim: the pill's own colour, a little stronger at the bottom so
        // the row reads as a solid control rather than a window.
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        0f to PILL_SURFACE.copy(alpha = GLASS_SCRIM_TOP),
                        1f to PILL_SURFACE.copy(alpha = GLASS_SCRIM_BOTTOM),
                    ),
                ),
        )
        // The catch of light along the top edge: what makes a flat tint read as
        // a pane with thickness. Drawn last so nothing washes it out.
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        0f to Color.White.copy(alpha = 0.10f),
                        0.55f to Color.Transparent,
                    ),
                ),
        )
    }
}

/** How much larger the picture behind a pill is drawn than the glass it fills. */
private const val MAGNIFICATION = 2

/** How strongly the terminal itself shows through the scrim. */
private const val GLASS_IMAGE_ALPHA = 0.85f

/** The scrim's own strength, top and bottom. */
private const val GLASS_SCRIM_TOP = 0.42f
private const val GLASS_SCRIM_BOTTOM = 0.66f
