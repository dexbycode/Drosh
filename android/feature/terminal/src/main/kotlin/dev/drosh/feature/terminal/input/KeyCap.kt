package dev.drosh.feature.terminal.input

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.drosh.domain.input.keyrow.KeyGesture
import dev.drosh.domain.input.keyrow.KeyKind
import dev.drosh.domain.input.keyrow.KeySpec
import dev.drosh.domain.input.keyrow.RepeatSpec
import dev.drosh.domain.input.keyrow.StickyState
import dev.drosh.designsystem.theme.DroshPrimary
import dev.drosh.designsystem.theme.DroshText
import dev.drosh.designsystem.theme.DroshTextMuted
import dev.drosh.designsystem.theme.KeyRowTokens
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

/**
 * One key on the modifier row.
 *
 * A tap arms a modifier (or sends a key), a long-press locks a modifier, and a
 * key the catalog marks repeatable repeats while held. Every key is a button to
 * TalkBack, with its state spoken for a modifier and a lock/unlock action in
 * addition to the tap — the gestures are never the only way.
 */
@Composable
fun KeyCap(
    key: KeySpec,
    modifierState: StickyState,
    tokens: KeyRowTokens,
    repeat: RepeatSpec,
    haptics: Boolean,
    onPress: (KeyGesture) -> Unit,
    modifier: Modifier = Modifier,
) {
    val haptic = LocalHapticFeedback.current
    val scope = rememberCoroutineScope()
    val isModifier = key.kind == KeyKind.Modifier
    val lit = modifierState != StickyState.Off
    var pressed by remember(key.id) { mutableStateOf(false) }

    // The system's animation scale is honoured by snapping when it is off:
    // a user who turned animations off gets the state change, not a fade.
    val context = LocalContext.current
    val animationsOn = remember(context) {
        android.provider.Settings.Global.getFloat(
            context.contentResolver,
            android.provider.Settings.Global.ANIMATOR_DURATION_SCALE,
            1f,
        ) > 0f
    }
    val washSpec = remember(animationsOn) {
        if (animationsOn) tween<Color>(durationMillis = 150) else snap<Color>()
    }
    val pressSpec = remember(animationsOn) {
        if (animationsOn) tween<Float>(durationMillis = 90) else snap<Float>()
    }

    val wash by animateColorAsState(
        targetValue = when {
            modifierState == StickyState.Locked -> DroshPrimary.copy(alpha = tokens.lockedWashAlpha)
            modifierState == StickyState.Armed -> DroshPrimary.copy(alpha = tokens.armedWashAlpha)
            pressed -> DroshText.copy(alpha = tokens.pressWashAlpha)
            else -> Color.Transparent
        },
        animationSpec = washSpec,
        label = "keycap-wash",
    )
    val scale by animateFloatAsState(
        targetValue = if (pressed) 0.96f else 1f,
        animationSpec = pressSpec,
        label = "keycap-press",
    )

    val actions = if (isModifier) {
        listOf(
            if (modifierState == StickyState.Locked) {
                CustomAccessibilityAction("Unlock") { onPress(KeyGesture.Tap); true }
            } else {
                CustomAccessibilityAction("Lock") { onPress(KeyGesture.LongPress); true }
            },
        )
    } else {
        emptyList()
    }

    Box(
        contentAlignment = Alignment.Center,
        modifier = modifier
            .heightIn(min = tokens.touchTarget)
            .pointerInput(key.id, key.repeatable, isModifier) {
                detectTapGestures(
                    onPress = {
                        pressed = true
                        var repeats: kotlinx.coroutines.Job? = null
                        if (key.repeatable && !isModifier) {
                            onPress(KeyGesture.Tap)
                            repeats = scope.launch {
                                delay(repeat.initialDelayMs)
                                while (isActive) {
                                    onPress(KeyGesture.Tap)
                                    delay(repeat.periodMs)
                                }
                            }
                        }
                        tryAwaitRelease()
                        repeats?.cancel()
                        pressed = false
                    },
                    onTap = {
                        if (!key.repeatable) {
                            if (haptics) haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            onPress(KeyGesture.Tap)
                        }
                    },
                    onLongPress = if (isModifier) {
                        {
                            if (haptics) haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                            onPress(KeyGesture.LongPress)
                        }
                    } else {
                        null
                    },
                )
            }
            .semantics(mergeDescendants = true) {
                role = Role.Button
                contentDescription = if (isModifier) "${key.label} modifier" else key.label
                if (isModifier) {
                    stateDescription = when (modifierState) {
                        StickyState.Off -> "off"
                        StickyState.Armed -> "armed for the next key"
                        StickyState.Locked -> "locked"
                    }
                }
                customActions = actions
                onClick(label = "Press") {
                    onPress(KeyGesture.Tap)
                    true
                }
            },
    ) {
        Box(
            contentAlignment = Alignment.Center,
            modifier = Modifier
                .graphicsLayer {
                    scaleX = scale
                    scaleY = scale
                }
                .defaultMinSize(minWidth = tokens.keyMinWidth)
                .heightIn(min = tokens.keyHeight)
                .clip(RoundedCornerShape(tokens.cornerRadius))
                .background(wash)
                .padding(horizontal = 6.dp),
        ) {
            Text(
                text = key.label,
                color = if (lit || isModifier) DroshPrimary else DroshTextMuted,
                fontSize = if (key.kind == KeyKind.Function) 11.sp else 13.sp,
                fontWeight = if (isModifier) FontWeight.SemiBold else FontWeight.Normal,
                maxLines = 1,
                textAlign = TextAlign.Center,
            )
        }
    }
}