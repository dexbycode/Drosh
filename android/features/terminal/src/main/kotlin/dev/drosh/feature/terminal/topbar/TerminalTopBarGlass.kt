package dev.drosh.feature.terminal.topbar

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.drawOutline
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/**
 * The row's own colour for its text and its icons.
 *
 * The row floats over the terminal, and the terminal is dark in every theme
 * — a dark terminal in a light app. So the row's content is the light one
 * whatever the app's own text colour is: what is behind the row is the
 * terminal, and the terminal's foreground is what belongs on it.
 */
internal val PILL_CONTENT = Color(0xFFD6D7DC)

/**
 * The pill's opaque ground.
 *
 * Dark rather than themed: the row floats over the terminal, and the terminal is
 * dark in every theme, so the button is dark in every theme too. See
 * [PILL_CONTENT] for why its content is light.
 */
internal val PILL_SURFACE = Color(0xFF2A2A2C).copy(alpha = 0.78f)

/** Thickness of the pill's edge. Visible stroke width, measured inside the shape. */
private val PILL_EDGE_WIDTH = 1.dp

/**
 * The edge's light, along the top-left -> bottom-right diagonal.
 *
 * Bright at the top-left crest, nearly gone through the middle, a softer second
 * catch at the bottom-right. The floor is never 0: a little rim all the way round
 * keeps the silhouette readable on a bright terminal, which a pure two-corner
 * highlight loses.
 */
private val PILL_EDGE_STOPS = arrayOf(
    0.00f to Color.White.copy(alpha = 0.42f),
    0.30f to Color.White.copy(alpha = 0.14f),
    0.50f to Color.White.copy(alpha = 0.09f),
    0.70f to Color.White.copy(alpha = 0.14f),
    1.00f to Color.White.copy(alpha = 0.30f),
)

/**
 * The pill's edge: a diagonal gradient stroke that follows [shape] exactly.
 *
 * Drawn at double width and clipped to the shape, which leaves exactly [width]
 * of it inside -- no inset arithmetic, and it works for any [Shape].
 */
private fun Modifier.pillEdge(shape: Shape, width: Dp = PILL_EDGE_WIDTH): Modifier = this
    .clip(shape)
    .drawWithCache {
        val strokePx = width.toPx()
        val outline = shape.createOutline(size, layoutDirection, this)
        val brush = Brush.linearGradient(
            colorStops = PILL_EDGE_STOPS,
            start = Offset.Zero,
            end = Offset(size.width, size.height),
        )
        onDrawWithContent {
            drawContent()
            if (strokePx > 0f) {
                drawOutline(outline, brush, style = Stroke(width = strokePx * 2f))
            }
        }
    }

/** The full capsule. Every pill in the row is one of these. */
internal val PILL_SHAPE = RoundedCornerShape(percent = 50)

/**
 * The sessions button's shape: a square with soft corners.
 *
 * A circle says "one action"; a square with rounded corners says "a list of
 * things", which is what the button opens.
 */
internal val SESSION_BUTTON_SHAPE = RoundedCornerShape(14.dp)


/**
 * The row's pill button.
 *
 * An opaque shape with a gradient edge. A press is answered by the ripple
 * alone; the button does not shrink under the thumb.
 */
@Composable
internal fun GlassPillButton(
    glass: GlassSpec,
    snapshot: ImageBitmap?,
    drawableRes: Int? = null,
    icon: ImageVector? = null,
    contentDescription: String,
    onClick: () -> Unit,
    width: Dp = PILL_WIDTH,
    height: Dp = BAR_ROW_HEIGHT,
    iconSize: Dp = 22.dp,
    /** The button's own content, when it is not a single icon. */
    content: (@Composable () -> Unit)? = null,
    /** False when this button sits inside a body that already carries the fill and the edge. */
    ownSurface: Boolean = true,
    /** The button's clip. A full circle for every pill in the row. */
    shape: RoundedCornerShape = PILL_SHAPE,
    /** A second action behind a hold: the row is short of room for a fourth button. */
    onLongClick: (() -> Unit)? = null,
) {
    GlassPillBody(
        contentDescription, onClick, width, height, iconSize, glass, snapshot, ownSurface, shape, onLongClick,
    ) { tint ->
        when {
            content != null -> content()

            drawableRes != null -> Icon(
                painter = painterResource(drawableRes),
                contentDescription = null,
                tint = tint,
                modifier = Modifier.size(iconSize),
            )

            icon != null -> Icon(
                imageVector = icon,
                contentDescription = contentDescription,
                tint = tint,
                modifier = Modifier.size(iconSize),
            )
        }
    }
}

/**
 * One half of the shared right-hand capsule: an icon that answers only its
 * own half of the surface. Both halves sit inside one [GlassSurface], so there
 * is one ground, one blur and one edge — and two actions, each with its own
 * ripple and its own label.
 */
@Composable
internal fun GlassHalfButton(
    icon: ImageVector,
    contentDescription: String,
    modifier: Modifier = Modifier,
    iconSize: Dp = 20.dp,
    onClick: () -> Unit,
) {
    Box(
        modifier = modifier
            .clip(CircleShape)
            .clickable(
            interactionSource = remember { MutableInteractionSource() },
            indication = ripple(bounded = true),
            onClick = onClick,
        ),
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            imageVector = icon,
            contentDescription = contentDescription,
            tint = PILL_CONTENT,
            modifier = Modifier.size(iconSize),
        )
    }
}

@Composable
private fun GlassPillBody(
    contentDescription: String,
    onClick: () -> Unit,
    width: Dp = PILL_WIDTH,
    height: Dp = BAR_ROW_HEIGHT,
    iconSize: Dp = 22.dp,
    glass: GlassSpec,
    snapshot: ImageBitmap?,
    ownSurface: Boolean,
    shape: RoundedCornerShape,
    onLongClick: (() -> Unit)?,
    content: @Composable (Color) -> Unit,
) {
    GlassSurface(
        glass = glass,
        snapshot = snapshot,
        shape = shape,
        modifier = Modifier.width(width).height(height),
        ownSurface = ownSurface,
        onClick = onClick,
        onLongClick = onLongClick,
    ) {
        Box(
            modifier = Modifier.size(iconSize),
            contentAlignment = Alignment.Center,
        ) { content(PILL_CONTENT) }
    }
}

/**
 * One pill: glass, gradient edge, then content.
 *
 * Shared by the buttons and the session pill so they cannot drift apart.
 * Clip comes before the ripple on purpose -- a bounded ripple is a rectangle, and
 * it is the clip ahead of it that keeps it inside the shape.
 *
 * [glass] and [snapshot] are the terminal behind the pill; see [GlassFill].
 * With the glass off, or below API 31 where a blur is not available, the pill
 * is the flat fill that [PILL_SURFACE] has always been — the same pill, less
 * depth, and still readable over any output.
 */
@Composable
internal fun GlassSurface(
    glass: GlassSpec,
    snapshot: ImageBitmap?,
    shape: RoundedCornerShape,
    modifier: Modifier = Modifier,
    ownSurface: Boolean = true,
    onClick: (() -> Unit)? = null,
    onLongClick: (() -> Unit)? = null,
    content: @Composable BoxScope.() -> Unit,
) {
    val interactionSource = remember { MutableInteractionSource() }

    Box(
        modifier = modifier
            .clip(shape)
            .then(
                when {
                    onClick != null && onLongClick != null -> Modifier.combinedClickable(
                        interactionSource = interactionSource,
                        indication = ripple(bounded = true),
                        onLongClick = onLongClick,
                        onClick = onClick,
                    )
                    onClick != null -> Modifier.clickable(
                        interactionSource = interactionSource,
                        indication = ripple(bounded = true),
                        onClick = onClick,
                    )
                    else -> Modifier
                },
            ),
        contentAlignment = Alignment.Center,
    ) {
        if (ownSurface) {
            if (glass.enabled) {
                GlassFill(
                    spec = glass,
                    snapshot = snapshot,
                    shape = shape,
                    modifier = Modifier.matchParentSize(),
                )
            } else {
                Box(
                    modifier = Modifier
                        .matchParentSize()
                        .background(PILL_SURFACE),
                )
            }
            Box(
                modifier = Modifier
                    .matchParentSize()
                    .pillEdge(shape),
            )
        }
        content()
    }
}
