package dev.drosh.feature.settings.keyrow

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.drosh.domain.input.keyrow.KeyModifiers
import dev.drosh.domain.input.keyrow.KeyRowCatalog
import dev.drosh.domain.input.keyrow.KeyRowDensity
import dev.drosh.domain.input.keyrow.KeySpec
import dev.drosh.designsystem.theme.DroshBackground
import dev.drosh.designsystem.theme.DroshBorderSubtle
import dev.drosh.designsystem.theme.DroshError
import dev.drosh.designsystem.theme.DroshPrimary
import dev.drosh.designsystem.theme.DroshSurfaceHigh
import dev.drosh.designsystem.theme.DroshText
import dev.drosh.designsystem.theme.DroshTextMuted
import dev.drosh.designsystem.input.ModifierKeyRow
import dev.drosh.feature.settings.SettingsCategoryScreen
import kotlin.math.roundToInt

/** One key row's height plus its gap, so a drag can be turned into an index. */
private val EDITOR_ROW_HEIGHT = 52.dp

/**
 * The modifier key row's settings editor.
 *
 * The live bar is never editable: reordering lives here, with a drag handle for
 * within-group moves and TalkBack actions for every move the handle can make.
 * Each accepted change goes to Rust at once and the canonical result is what is
 * stored — there is no Save, and no layout Rust has not agreed to is ever kept.
 */
@Composable
fun KeyRowEditorScreen(
    onBack: () -> Unit,
    viewModel: KeyRowEditorViewModel,
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val catalog by viewModel.catalog.collectAsStateWithLifecycle()
    var showPalette by remember { mutableStateOf(false) }

    SettingsCategoryScreen(title = "Extra key row", onBack = onBack) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 16.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Text("Preview", color = DroshTextMuted, fontSize = 12.sp)
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(12.dp))
                    .border(1.dp, DroshBorderSubtle, RoundedCornerShape(12.dp))
                    .background(DroshBackground),
            ) {
                ModifierKeyRow(
                    catalog = catalog.withGroups(state.groups),
                    modifiers = KeyModifiers.Off,
                    density = state.density,
                    style = state.style,
                    haptics = false,
                    onPress = { _, _ -> },
                )
            }

            AppearanceControls(
                density = state.density,
                haptics = state.haptics,
                onDensity = viewModel::setDensity,
                onHaptics = viewModel::setHaptics,
            )

            state.message?.let { message ->
                Text(
                    text = message,
                    color = DroshError,
                    fontSize = 13.sp,
                    modifier = Modifier.clickable { viewModel.clearMessage() },
                )
            }

            Text("Groups", color = DroshText, fontSize = 14.sp)
            state.groups.forEachIndexed { groupIndex, group ->
                KeyGroupEditor(
                    groupIndex = groupIndex,
                    group = group,
                    groupCount = state.groups.size,
                    catalog = catalog,
                    onMoveWithin = viewModel::moveWithin,
                    onMoveToGroup = viewModel::moveToGroup,
                    onRemove = viewModel::remove,
                )
            }

            TextButton(onClick = { showPalette = true }) { Text("Add key", color = DroshPrimary) }
            TextButton(onClick = viewModel::reset) { Text("Reset to default", color = DroshTextMuted) }
        }
    }

    if (showPalette) {
        PaletteSheet(
            unused = viewModel.palette(),
            groupCount = state.groups.size,
            onAdd = { slug, groupIndex ->
                viewModel.add(slug, groupIndex)
                showPalette = false
            },
            onDismiss = { showPalette = false },
        )
    }
}

@Composable
private fun AppearanceControls(
    density: KeyRowDensity,
    haptics: Boolean,
    onDensity: (KeyRowDensity) -> Unit,
    onHaptics: (Boolean) -> Unit,
) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        FilterChip(
            selected = density == KeyRowDensity.Comfortable,
            onClick = { onDensity(KeyRowDensity.Comfortable) },
            label = { Text("Comfortable") },
        )
        Spacer(Modifier.width(8.dp))
        FilterChip(
            selected = density == KeyRowDensity.Compact,
            onClick = { onDensity(KeyRowDensity.Compact) },
            label = { Text("Compact") },
        )
    }
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text("Haptics", color = DroshText, fontSize = 14.sp)
        Spacer(Modifier.width(12.dp))
        Switch(checked = haptics, onCheckedChange = onHaptics)
    }
}

/** One group's editable list of keys. */
@Composable
private fun KeyGroupEditor(
    groupIndex: Int,
    group: List<String>,
    groupCount: Int,
    catalog: KeyRowCatalog,
    onMoveWithin: (Int, Int, Int) -> Unit,
    onMoveToGroup: (Int, Int, Int) -> Unit,
    onRemove: (Int, Int) -> Unit,
) {
    val itemHeightPx = with(LocalDensity.current) { EDITOR_ROW_HEIGHT.toPx() }
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .background(DroshSurfaceHigh)
            .padding(8.dp),
    ) {
        Text("Group ${groupIndex + 1}", color = DroshTextMuted, fontSize = 12.sp)
        group.forEachIndexed { keyIndex, slug ->
            androidx.compose.runtime.key(slug) {
                EditableKeyRow(
                    label = catalog.keys.firstOrNull { it.slug == slug }?.label ?: slug,
                    index = keyIndex,
                    count = group.size,
                    groupIndex = groupIndex,
                    groupCount = groupCount,
                    itemHeightPx = itemHeightPx,
                    onMoveWithin = { to -> onMoveWithin(groupIndex, keyIndex, to) },
                    onMoveToGroup = { to -> onMoveToGroup(groupIndex, keyIndex, to) },
                    onRemove = { onRemove(groupIndex, keyIndex) },
                )
            }
        }
    }
}

/** One key, with its drag handle and the TalkBack actions that mirror it. */
@Composable
private fun EditableKeyRow(
    label: String,
    index: Int,
    count: Int,
    groupIndex: Int,
    groupCount: Int,
    itemHeightPx: Float,
    onMoveWithin: (Int) -> Unit,
    onMoveToGroup: (Int) -> Unit,
    onRemove: () -> Unit,
) {
    val actions = buildList {
        if (index > 0) add(CustomAccessibilityAction("Move up") { onMoveWithin(index - 1); true })
        if (index < count - 1) add(CustomAccessibilityAction("Move down") { onMoveWithin(index + 1); true })
        for (group in 0 until groupCount) {
            if (group != groupIndex) {
                add(CustomAccessibilityAction("Move to group ${group + 1}") { onMoveToGroup(group); true })
            }
        }
        add(CustomAccessibilityAction("Remove") { onRemove(); true })
    }
    Row(
        verticalAlignment = Alignment.CenterVertically,
        modifier = Modifier
            .fillMaxWidth()
            .height(EDITOR_ROW_HEIGHT)
            .semantics(mergeDescendants = true) {
                contentDescription = label
                customActions = actions
            },
    ) {
        DragHandle(index = index, count = count, itemHeightPx = itemHeightPx, onMove = onMoveWithin)
        Text(label, color = DroshText, fontSize = 14.sp, modifier = Modifier.weight(1f))
        Text(
            text = "\u2715",
            color = DroshTextMuted,
            fontSize = 16.sp,
            modifier = Modifier
                .clickable(onClick = onRemove)
                .padding(12.dp),
        )
    }
}

/** The dedicated drag handle: never the key body. */
@Composable
private fun DragHandle(
    index: Int,
    count: Int,
    itemHeightPx: Float,
    onMove: (Int) -> Unit,
) {
    val haptic = LocalHapticFeedback.current
    var accumulated by remember(index) { mutableFloatStateOf(0f) }
    var lastTarget by remember(index) { mutableIntStateOf(index) }
    Box(
        contentAlignment = Alignment.Center,
        modifier = Modifier
            .size(48.dp)
            .pointerInput(index, count) {
                detectDragGestures(
                    onDragStart = {
                        accumulated = 0f
                        lastTarget = index
                    },
                    onDrag = { change, drag ->
                        change.consume()
                        accumulated += drag.y
                        val target = (index + (accumulated / itemHeightPx).roundToInt())
                            .coerceIn(0, count - 1)
                        if (target != lastTarget) {
                            onMove(target)
                            lastTarget = target
                            haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        }
                    },
                )
            },
    ) {
        Text("\u2261", color = DroshTextMuted, fontSize = 18.sp)
    }
}

/** The palette: catalog keys the arrangement does not place yet. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun PaletteSheet(
    unused: List<KeySpec>,
    groupCount: Int,
    onAdd: (String, Int) -> Unit,
    onDismiss: () -> Unit,
) {
    var targetGroup by remember { mutableIntStateOf(0) }
    ModalBottomSheet(onDismissRequest = onDismiss) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text("Add a key", color = DroshText, fontSize = 16.sp)
            if (groupCount > 0) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (group in 0 until groupCount) {
                        FilterChip(
                            selected = targetGroup == group,
                            onClick = { targetGroup = group },
                            label = { Text("Group ${group + 1}") },
                        )
                    }
                }
            }
            if (unused.isEmpty()) {
                Text("Every catalog key is already on the row.", color = DroshTextMuted, fontSize = 14.sp)
            } else {
                unused.forEach { key ->
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable { onAdd(key.slug, targetGroup) }
                            .padding(vertical = 12.dp),
                    ) {
                        Text(key.label, color = DroshText, fontSize = 14.sp, modifier = Modifier.weight(1f))
                        Text(key.slug, color = DroshTextMuted, fontSize = 12.sp)
                    }
                }
            }
        }
    }
}