package dev.drosh.feature.settings.device

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil3.compose.AsyncImage
import dev.drosh.designsystem.theme.DroshPrimary

/**
 * The device in the circle: its product image once one has been looked up and
 * cached, a monogram until then. Wikimedia may simply have nothing for the
 * model, so the monogram is the resting state rather than a failure.
 *
 * Shared with the settings header, which asks the same question.
 */
@Composable
fun DeviceBadge(
    imageUrl: String?,
    fallbackLetter: String,
    size: Dp = 36.dp,
) {
    Box(
        modifier = Modifier
            .size(size)
            .clip(CircleShape)
            .background(
                // Tinted with the accent rather than a flat grey, so the
                // placeholder reads as deliberate instead of as a missing image.
                brush = Brush.linearGradient(
                    listOf(
                        DroshPrimary.copy(alpha = 0.22f),
                        DroshPrimary.copy(alpha = 0.10f),
                    ),
                ),
            ),
        contentAlignment = Alignment.Center,
    ) {
        if (imageUrl != null) {
            AsyncImage(
                model = imageUrl,
                contentDescription = null,
                modifier = Modifier.fillMaxSize().clip(CircleShape),
                contentScale = ContentScale.Crop,
            )
        } else {
            Text(
                text = fallbackLetter,
                color = DroshPrimary,
                fontSize = (size.value * 0.42f).sp,
                fontWeight = FontWeight.Bold,
            )
        }
    }
}
