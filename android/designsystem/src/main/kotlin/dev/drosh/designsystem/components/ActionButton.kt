package dev.drosh.designsystem.components

import dev.drosh.designsystem.glass.glassEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.drosh.designsystem.theme.DroshError
import dev.drosh.designsystem.theme.DroshOnPrimary
import dev.drosh.designsystem.theme.DroshPrimary
import dev.drosh.designsystem.theme.DroshSurfaceHigh
import dev.drosh.designsystem.theme.DroshTextMuted

/** 44dp — for labelled buttons, where the label makes the target obvious. */
val BUTTON_HEIGHT: Dp = 44.dp

/**
 * A filled button.
 *
 * 44dp rather than the 48dp touch minimum: 44 is still a comfortable tap target
 * and a full-width button at 48dp reads as a slab on a phone. One per screen, so
 * the primary action stays unambiguous.
 */
@Composable
fun ActionButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    destructive: Boolean = false,
) {
    Box(
        modifier = modifier
            .heightIn(min = BUTTON_HEIGHT)
            .clip(RoundedCornerShape(11.dp))
            .background(
                if (enabled) {
                    if (destructive) DroshError else DroshPrimary
                } else {
                    DroshSurfaceHigh
                },
            )
            .glassEdge(RoundedCornerShape(11.dp), strength = if (enabled) 0.6f else 0.8f)
            .clickable(enabled = enabled, onClick = onClick)
            .semantics { contentDescription = text },
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = text,
            fontSize = 13.5.sp,
            fontWeight = FontWeight.SemiBold,
            color = if (enabled) {
                if (destructive) Color(0xFF1A1A1A) else DroshOnPrimary
            } else {
                DroshTextMuted
            },
        )
    }
}
