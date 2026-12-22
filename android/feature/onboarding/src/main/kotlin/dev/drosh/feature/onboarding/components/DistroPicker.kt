package dev.drosh.feature.onboarding.components

import androidx.annotation.DrawableRes
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.drosh.domain.terminal.DistroManifest
import dev.drosh.designsystem.theme.DroshBorderSubtle
import dev.drosh.designsystem.theme.DroshOnPrimary
import dev.drosh.designsystem.theme.DroshPrimary
import dev.drosh.designsystem.theme.DroshSurface
import dev.drosh.designsystem.theme.DroshText
import dev.drosh.designsystem.theme.DroshTextDisabled
import dev.drosh.designsystem.theme.DroshTextMuted
import dev.drosh.designsystem.theme.DroshTextSecondary
import dev.drosh.designsystem.theme.DroshWarning
import dev.drosh.designsystem.theme.LocalFontSet
import dev.drosh.designsystem.icons.DroshIcons
import dev.drosh.designsystem.R

/**
 * The install-time distro picker.
 *
 * It shows every manifest this build carries, the measured cost of each, and
 * which of them can actually be installed. A distro whose digest is still a
 * `PLACEHOLDER:` in `native/distros/` is visible and disabled: hiding it would
 * pretend the choice does not exist, while enabling it would let the user start
 * a download the installer refuses before the first byte.
 *
 * The selected state is never colour alone: the border thickens, the surface
 * tints, a check icon appears and the word "Selected" is written out. The
 * whole card is the touch target, at least 92 dp tall.
 */
@Composable
fun DistroPicker(
    selected: DistroManifest,
    onSelect: (DistroManifest) -> Unit,
    modifier: Modifier = Modifier,
    options: List<DistroManifest> = DistroManifest.CATALOG,
) {
    Column(modifier = modifier.fillMaxWidth()) {
        Text(
            text = stringResource(R.string.setup_distro_title),
            style = TextStyle(
                fontFamily = LocalFontSet.current.sans,
                fontSize = 11.sp,
                fontWeight = FontWeight.Bold,
                letterSpacing = 1.4.sp,
            ),
            color = DroshPrimary,
            modifier = Modifier.semantics { heading() },
        )
        Spacer(modifier = Modifier.height(4.dp))
        Text(
            text = stringResource(R.string.setup_distro_subtitle),
            style = TextStyle(
                fontFamily = LocalFontSet.current.sans,
                fontSize = 13.sp,
                lineHeight = 19.sp,
            ),
            color = DroshTextSecondary,
        )

        Spacer(modifier = Modifier.height(12.dp))

        Column(
            modifier = Modifier.selectableGroup(),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            options.forEach { distro ->
                DistroCard(
                    distro = distro,
                    isSelected = distro.id == selected.id,
                    onSelect = { onSelect(distro) },
                )
            }
        }
    }
}

@Composable
private fun DistroCard(
    distro: DistroManifest,
    isSelected: Boolean,
    onSelect: () -> Unit,
) {
    val available = distro.isInstallable
    val shape = RoundedCornerShape(14.dp)
    val download = sizeText(distro.downloadBytes)
    val installed = distro.installedBytes?.let { formatDistroBytes(it) }
    val downloadText = stringResource(R.string.setup_distro_download_size, download)
    val installedText = installed?.let {
        stringResource(R.string.setup_distro_installed, it)
    } ?: stringResource(R.string.setup_distro_installed_unknown)
    val description = stringResource(
        R.string.setup_distro_card_description,
        distro.displayName,
        distro.packageManager.command,
        downloadText,
        installedText,
    ) + if (available) {
        ""
    } else {
        stringResource(R.string.setup_distro_card_unavailable_description)
    }

    val background = when {
        !available -> DroshSurface.copy(alpha = 0.5f)
        isSelected -> DroshPrimary.copy(alpha = 0.12f)
        else -> DroshSurface
    }
    val borderColor = when {
        isSelected -> DroshPrimary
        else -> DroshBorderSubtle
    }
    val borderWidth = if (isSelected) 2.dp else 1.dp
    val nameColor = if (available) DroshText else DroshTextDisabled

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 92.dp)
            .clip(shape)
            .background(background)
            .border(borderWidth, borderColor, shape)
            .selectable(
                selected = isSelected,
                enabled = available,
                role = Role.RadioButton,
                onClick = onSelect,
            )
            .semantics(mergeDescendants = true) {
                contentDescription = description
            }
            .padding(horizontal = 14.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        DistroLogo(distro.id, available = available, selected = isSelected)

        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = distro.displayName,
                style = TextStyle(
                    fontFamily = LocalFontSet.current.sans,
                    fontSize = 15.sp,
                    fontWeight = FontWeight.SemiBold,
                ),
                color = nameColor,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Spacer(modifier = Modifier.height(2.dp))
            Text(
                text = stringResource(
                    R.string.setup_distro_meta,
                    distro.packageManager.command,
                    downloadText,
                    installedText,
                ),
                style = TextStyle(
                    fontFamily = LocalFontSet.current.mono,
                    fontSize = 11.sp,
                    lineHeight = 17.sp,
                ),
                color = if (available) DroshTextMuted else DroshTextDisabled,
            )
            Spacer(modifier = Modifier.height(2.dp))
            if (available) {
                if (isSelected) {
                    Text(
                        text = stringResource(R.string.setup_distro_selected),
                        style = TextStyle(
                            fontFamily = LocalFontSet.current.sans,
                            fontSize = 11.sp,
                            fontWeight = FontWeight.Bold,
                        ),
                        color = DroshPrimary,
                    )
                }
            } else {
                Text(
                    text = stringResource(R.string.setup_distro_unavailable),
                    style = TextStyle(
                        fontFamily = LocalFontSet.current.sans,
                        fontSize = 11.sp,
                        lineHeight = 16.sp,
                    ),
                    color = DroshWarning,
                )
            }
        }

        if (available) {
            SelectedMark(isSelected = isSelected)
        } else {
            Icon(
                imageVector = DroshIcons.Lock,
                contentDescription = null,
                tint = DroshTextDisabled,
                modifier = Modifier.size(18.dp),
            )
        }
    }
}

/**
 * The distro's own mark.
 *
 * Decorative: the card's content description already names the distro, so a
 * second "Ubuntu logo" announcement would only lengthen the reading. The
 * vectors are white and are tinted to the theme's text/primary colours so they
 * stay visible on both surfaces.
 */
@Composable
private fun DistroLogo(distroId: String, available: Boolean, selected: Boolean) {
    val logo: Int? = logoResource(distroId)
    if (logo == null) {
        Spacer(modifier = Modifier.size(34.dp))
        return
    }
    val tint = when {
        !available -> DroshTextDisabled
        selected -> DroshPrimary
        else -> DroshTextSecondary
    }
    Image(
        painter = painterResource(logo),
        contentDescription = null,
        colorFilter = ColorFilter.tint(tint),
        modifier = Modifier.size(34.dp),
    )
}

/** The trailing radio mark; the shape changes with state, not just its colour. */
@Composable
private fun SelectedMark(isSelected: Boolean) {
    if (!isSelected) {
        Box(
            modifier = Modifier
                .size(20.dp)
                .border(1.5.dp, DroshBorderSubtle, CircleShape),
        )
        return
    }
    Box(
        modifier = Modifier
            .size(22.dp)
            .clip(CircleShape)
            .background(DroshPrimary),
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            imageVector = DroshIcons.Check,
            contentDescription = null,
            tint = DroshOnPrimary,
            modifier = Modifier.size(14.dp),
        )
    }
}

@Composable
private fun sizeText(bytes: Long?): String =
    bytes?.let { formatDistroBytes(it) } ?: stringResource(R.string.setup_distro_size_unknown)

@DrawableRes
private fun logoResource(distroId: String): Int? = when (distroId) {
    "ubuntu" -> R.drawable.brand_ubuntu
    "debian" -> R.drawable.brand_debian
    "arch", "archlinux", "manjaro" -> R.drawable.brand_archlinux
    else -> null
}
