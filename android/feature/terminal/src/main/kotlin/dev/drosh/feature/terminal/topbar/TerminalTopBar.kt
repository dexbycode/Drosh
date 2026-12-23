package dev.drosh.feature.terminal.topbar

import android.content.Context
import android.os.BatteryManager
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsIgnoringVisibility
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.drosh.domain.settings.TopBarMode
import dev.drosh.domain.settings.TopBarStyle
import dev.drosh.feature.terminal.R
import dev.drosh.terminal.session.TOP_BAR_REVEAL_MILLIS
import dev.drosh.terminal.session.topBarCanHide
import dev.drosh.terminal.session.topBarHidden
import dev.drosh.designsystem.theme.DroshOutline
import dev.drosh.designsystem.theme.DroshSurface
import dev.drosh.designsystem.theme.DroshSurfaceHigh
import dev.drosh.designsystem.theme.DroshText
import dev.drosh.designsystem.theme.DroshTextSecondary
import dev.drosh.designsystem.theme.DroshTile
import dev.drosh.designsystem.theme.LocalFontSet
import dev.drosh.designsystem.icons.DroshIcons
import dev.drosh.feature.terminal.sessions.SessionSwitcherViewModel
import kotlinx.coroutines.delay

/**
 * The terminal's floating row: the session, where it is, and the two controls
 * that act on it.
 *
 * ## The layout
 *
 * ```
 * [grid] name                  [keyboard ⋮]
 *        ~/dir        14:32 ▮
 * ```
 *
 * Four things a user reaches for while a shell is on screen, in the order they
 * are reached for. The grid is the app's navigation: sessions are chosen with
 * cards, and the grid is the one button that says so. The middle names the
 * session on screen and carries its start directory, the clock and the battery
 * — the three facts the status bar used to hold, which is why the row can
 * afford to be the only chrome over the terminal. There is no surface under
 * those words, only a shade that darkens the top edge behind them, so they
 * stay readable over bright output without reading as a pill. The keyboard and
 * the overflow share one capsule on the right: one surface, two actions.
 *
 * There is no sidebar button. Drosh's navigation is not a drawer: a hamburger
 * beside a terminal is a control that opens a list of screens the row does not
 * lead to anywhere.
 *
 * ## When it is there
 *
 * [mode] decides, and the rule is `topBarHidden` in the terminal module. Hidden
 * in [TopBarMode.Reveal] until the top band is tapped; hidden in
 * [TopBarMode.Hybrid] only while a full-screen program owns the screen; never
 * hidden in [TopBarMode.Pinned]. A revealed row leaves again after
 * [TOP_BAR_REVEAL_MILLIS] of no use, so it is a glance rather than a state the
 * user has to undo.
 *
 * The band is a strip at the top of the screen and nothing else. A tap on the
 * terminal below it belongs to the terminal: swallowing it would eat the first
 * keystroke of someone returning to their prompt.
 */
private const val BAR_ROW_HEIGHT_DP = 48
private const val BAR_TOP_OFFSET_DP = 10
private const val BAR_BOTTOM_OFFSET_DP = 6
private const val PILL_WIDTH_DP = 48

/** How long the row takes to come in and leave. */
private const val CHROME_ANIMATION_MILLIS = 220

/**
 * Where the row's top edge sits when the status bar is not in the way.
 *
 * Not zero: a row flush with the screen edge reads as pinned to it rather than
 * as a control, and on a cutout it sits under the notch.
 */
private const val ROW_TOP_OFFSET_DP = 6

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun statusBarHeight(): Dp =
    WindowInsets.statusBarsIgnoringVisibility.asPaddingValues().calculateTopPadding()

internal val BAR_ROW_HEIGHT = BAR_ROW_HEIGHT_DP.dp
internal val PILL_WIDTH = PILL_WIDTH_DP.dp

/**
 * How much of the terminal's top edge the glass samples.
 *
 * Deeper than the row: the strip starts at the terminal's own top edge, and on
 * a device with a tall cutout the row begins below the band the status bar
 * leaves. Sampling the band too means a pill can never ask for a slice above
 * the picture it was given.
 */
val TOP_BAR_GLASS_STRIP: Dp = (BAR_ROW_HEIGHT_DP + BAR_TOP_OFFSET_DP + 40).dp

/**
 * The shade behind the whole row: dark at the top edge, gone by the bottom.
 *
 * It spans the full width, not just the middle text, so no hard side edge
 * shows. It sits behind the buttons too, under their glass.
 */
private val TEXT_SHADOW_GRADIENT = Brush.verticalGradient(
    0f to Color.Black.copy(alpha = 0.45f),
    0.65f to Color.Black.copy(alpha = 0.22f),
    1f to Color.Black.copy(alpha = 0f),
)

@Composable
fun TerminalTopBar(
    /** What the user asked the row to do. See [TopBarMode]. */
    mode: TopBarMode,
    /** The focused pane is showing a full-screen program's alternate buffer. */
    tuiActive: Boolean,
    /** Whether the pills are glass, and how far they blur. */
    glass: GlassSpec,
    /** The terminal's top strip, or null when there is nothing to sample. */
    snapshot: ImageBitmap?,
    /** The directory a new session starts in; "" hides it from the pill. */
    startDirectory: String,
    /** Floating pills or one flat box. Boxed never hides. */
    style: TopBarStyle = TopBarStyle.DEFAULT,
    viewModel: SessionSwitcherViewModel,
    /** Opens the session grid. The grid is the app's navigation. */
    onOpenSessions: () -> Unit,
    /** Opens the active session's own sheet. */
    onOpenSessionSheet: () -> Unit = {},
    /** Raises or lowers the soft keyboard. */
    onToggleKeyboard: () -> Unit = {},
    onOpenTools: (TerminalTool) -> Unit,
    onFindInOutput: () -> Unit,
    /** Scroll to the shell's previous prompt. */
    onPreviousPrompt: () -> Unit = {},
    /** Scroll to the shell's next prompt. */
    onNextPrompt: () -> Unit = {},
    onRefresh: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val activeName by viewModel.activeName.collectAsStateWithLifecycle()
    val statusBarH = statusBarHeight()

    // The flat box is part of the frame: it never hides, whatever the mode says.
    val boxed = style == TopBarStyle.Boxed

    // The overflow sheet's state lives here rather than in either style's row,
    // so both styles open the same sheet.
    var moreExpanded by remember { mutableStateOf(false) }

    // ── Is the row there? ─────────────────────────────────────────────────────
    //
    // `revealed` is the tap's answer and lives no longer than the mode allows.
    // `touches` counts the uses of the row so the timer restarts on each: a
    // user reading the menu must not have it vanish mid-reach.
    var revealed by remember { mutableStateOf(false) }
    var touches by remember { mutableIntStateOf(0) }

    val canHide = topBarCanHide(mode, tuiActive)
    val hidden = topBarHidden(mode, tuiActive, revealed)

    // A mode change or a program taking the screen starts from the mode's own
    // answer, not from the last tap's.
    LaunchedEffect(mode, tuiActive) { revealed = false }

    LaunchedEffect(hidden, touches, canHide) {
        if (hidden || !canHide) return@LaunchedEffect
        delay(TOP_BAR_REVEAL_MILLIS)
        revealed = false
    }

    fun keepAlive() {
        touches++
    }

    // ── The clock and the battery ─────────────────────────────────────────────
    val context = LocalContext.current
    var clock by remember { mutableStateOf("") }
    var level by remember { mutableIntStateOf(-1) }

    LaunchedEffect(context) {
        val format = android.text.format.DateFormat.getTimeFormat(context)
        val battery = context.getSystemService(Context.BATTERY_SERVICE) as? BatteryManager
        while (true) {
            clock = format.format(java.util.Date())
            level = battery?.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY) ?: -1
            // Every fifteen seconds: the minute needs no more, and the level
            // changes slower than that. A per-second tick would recompose the
            // row sixty times for a clock that shows minutes.
            delay(15_000L)
        }
    }

    // ── The keyboard's own state ──────────────────────────────────────────────
    //
    // Read from the window insets rather than kept in a flag of ours: the user
    // can lower the keyboard with the system back gesture, and a button that
    // still said "hide" after that would be lying about the screen.
    val density = LocalDensity.current
    val keyboardUp = WindowInsets.ime.getBottom(density) > 0

    val rowHeight = BAR_ROW_HEIGHT

    Box(modifier = modifier.fillMaxWidth()) {
        /*
         * THE BAND
         *
         * The strip that calls the row in, drawn only while the row can be
         * away. It is the status bar's band plus the row's own height: high
         * enough to be a target a thumb finds, low enough that the terminal
         * under it is still the terminal's.
         */
        if (canHide && hidden && !boxed) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(statusBarH + BAR_ROW_HEIGHT)
                    .clickable(
                        interactionSource = remember { MutableInteractionSource() },
                        indication = null,
                    ) { revealed = true },
            )
        }

        if (boxed) {
            BoxedTopBar(
                activeName = activeName,
                offsetY = statusBarH,
                onOpenSessionSheet = onOpenSessionSheet,
                onMore = { moreExpanded = true },
            )
        }

        AnimatedVisibility(
            visible = !hidden && !boxed,
            enter = fadeIn(tween(180)) + slideInVertically(tween(CHROME_ANIMATION_MILLIS)) { -it / 3 },
            exit = fadeOut(tween(140)) + slideOutVertically(tween(CHROME_ANIMATION_MILLIS)) { -it / 3 },
        ) {
            val rowOffset = if (canHide) ROW_TOP_OFFSET_DP.dp else statusBarH + BAR_TOP_OFFSET_DP.dp

            // The shade starts at the screen's own top edge (y = 0), not at
            // the row: with the status-bar space above the pills left
            // unshaded, the dark band began mid-air and the row looked like
            // it was floating under a cut-off shadow. The band runs from the
            // top edge to a little below the pills.
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(rowOffset + BAR_ROW_HEIGHT + BAR_TOP_OFFSET_DP.dp + BAR_BOTTOM_OFFSET_DP.dp)
                    .background(TEXT_SHADOW_GRADIENT),
            ) {}
            Box(modifier = Modifier.fillMaxWidth()) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .offset(y = rowOffset)
                    .height(rowHeight)
                    .padding(horizontal = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                // ── Left: the session grid ───────────────────────────────────
                GlassPillButton(
                    glass = glass,
                    snapshot = snapshot,
                    icon = DroshIcons.SessionGrid,
                    contentDescription = stringResource(R.string.topbar_open_sessions),
                    width = PILL_WIDTH,
                    height = rowHeight,
                    iconSize = 22.dp,
                    onClick = {
                        keepAlive()
                        onOpenSessions()
                    },
                )

                // ── Middle: the session, its directory, the clock, the battery ─
                //
                // No surface under these words — only the shade of
                // [TEXT_SHADOW_GRADIENT] behind them. A tap opens the session's
                // sheet; a hold on the name is the shortcut to the grid, two
                // doors to the switcher and the near one is the one a thumb is
                // already on.
                Box(
                    modifier = Modifier
                        .weight(1f)
                        .height(rowHeight)
                        .combinedClickable(
                            interactionSource = remember { MutableInteractionSource() },
                            indication = null,
                            onLongClick = {
                                keepAlive()
                                onOpenSessions()
                            },
                            onClick = {
                                keepAlive()
                                onOpenSessionSheet()
                            },
                        )
                        .padding(horizontal = 13.dp),
                    contentAlignment = Alignment.CenterStart,
                ) {
                    Column(
                        modifier = Modifier.fillMaxWidth(),
                        verticalArrangement = Arrangement.spacedBy(2.dp),
                    ) {
                        // The name owns the first line. The clock and the
                        // battery used to share it, so a long session name
                        // was squeezed between the grid pill and the clock
                        // and cut off early; alone, the name gets the full
                        // width of the middle.
                        Text(
                            text = activeName ?: stringResource(R.string.topbar_sessions),
                            color = PILL_CONTENT,
                            fontFamily = LocalFontSet.current.sans,
                            fontWeight = FontWeight.Medium,
                            fontSize = 14.sp,
                            lineHeight = 17.sp,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.fillMaxWidth(),
                        )
                        // The second line is where the request already was:
                        // the clock and the battery are glances, and they
                        // belong with the quiet facts, not beside the name.
                        // Pushed to the far end, they read as a small status
                        // cluster under the menu capsule instead of fighting
                        // the name for the same line.
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            if (startDirectory.isNotBlank()) {
                                Text(
                                    text = shortPath(startDirectory),
                                    color = PILL_CONTENT.copy(alpha = 0.52f),
                                    fontFamily = LocalFontSet.current.mono,
                                    fontSize = 11.sp,
                                    lineHeight = 14.sp,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                    modifier = Modifier.weight(1f),
                                )
                            } else {
                                Spacer(Modifier.weight(1f))
                            }
                            if (clock.isNotEmpty()) {
                                Text(
                                    text = clock,
                                    color = PILL_CONTENT.copy(alpha = 0.65f),
                                    fontFamily = LocalFontSet.current.sans,
                                    fontSize = 11.sp,
                                    lineHeight = 14.sp,
                                    maxLines = 1,
                                )
                            }
                            if (level >= 0) {
                                BatteryGlyph(level = level, tint = PILL_CONTENT.copy(alpha = 0.65f))
                            }
                        }
                    }
                }

                // ── Right: keyboard and overflow, one capsule, two buttons ───
                //
                // One surface because the two controls are what a thumb reaches
                // for in the same place: the keyboard it types through, and the
                // menu behind it. Two halves because they are two actions, and
                // each keeps its own label and its own ripple. The keyboard has
                // a button of its own because it is the control a terminal is
                // used through, and reaching it through a menu would be two taps
                // for every time the user puts the phone down.
                GlassSurface(
                    glass = glass,
                    snapshot = snapshot,
                    shape = PILL_SHAPE,
                    modifier = Modifier
                        .width(PILL_WIDTH * 2)
                        .height(rowHeight),
                ) {
                    Row(modifier = Modifier.fillMaxHeight()) {
                        GlassHalfButton(
                            icon = if (keyboardUp) DroshIcons.KeyboardOff else DroshIcons.Keyboard,
                            contentDescription = stringResource(
                                if (keyboardUp) R.string.topbar_hide_keyboard else R.string.topbar_show_keyboard,
                            ),
                            modifier = Modifier
                                .width(PILL_WIDTH)
                                .fillMaxHeight(),
                            iconSize = 22.dp,
                            onClick = {
                                keepAlive()
                                onToggleKeyboard()
                            },
                        )
                        GlassHalfButton(
                            icon = DroshIcons.EllipsisVertical,
                            contentDescription = stringResource(R.string.topbar_more_actions),
                            modifier = Modifier
                                .width(PILL_WIDTH)
                                .fillMaxHeight(),
                            iconSize = 22.dp,
                            onClick = {
                                keepAlive()
                                moreExpanded = true
                            },
                        )
                    }
                }
            }

            }
        }

        MoreActionsSheet(
            expanded = moreExpanded,
            onDismiss = { moreExpanded = false },
            sessionName = activeName,
            onFindInOutput = {
                keepAlive()
                onFindInOutput()
            },
            onPreviousPrompt = onPreviousPrompt,
            onNextPrompt = onNextPrompt,
            onRefresh = onRefresh,
            onOpenTools = onOpenTools,
        )
    }
}

/**
 * A path, shortened for a pill.
 *
 * The home directory becomes `~` and the middle of a deep path is dropped: the
 * end of a path is the part that says where the user is, and a pill that shows
 * `/ho…/pro` answers nothing.
 */
private fun shortPath(path: String): String {
    val home = Regex("^/home/[^/]+")
    val trimmed = home.replace(path, "~").trimEnd('/').ifEmpty { "/" }
    if (trimmed.length <= 28) return trimmed
    val head = trimmed.substringBefore('/')
    val tail = trimmed.substringAfterLast('/')
    return "$head/…/$tail"
}

/**
 * The battery, as a small drawn battery.
 *
 * Drawn rather than an icon: a set of five icons for five levels cannot say
 * "43%" without choosing a bucket, and this is the one place the row shows a
 * number that is not text.
 */
@Composable
private fun BatteryGlyph(level: Int, tint: Color) {
    val fill = (level.coerceIn(0, 100) / 100f)
    Canvas(modifier = Modifier.size(width = 20.dp, height = 11.dp)) {
        val bodyWidth = size.width - 3.dp.toPx()
        val stroke = 1.1.dp.toPx()
        drawRoundRect(
            color = tint.copy(alpha = 0.55f),
            topLeft = Offset(stroke / 2, stroke / 2),
            size = Size(bodyWidth - stroke, size.height - stroke),
            cornerRadius = androidx.compose.ui.geometry.CornerRadius(2.dp.toPx()),
            style = Stroke(width = stroke),
        )
        // The nub, at the end the phone charges from.
        drawRoundRect(
            color = tint.copy(alpha = 0.55f),
            topLeft = Offset(bodyWidth + stroke / 2, size.height * 0.30f),
            size = Size(2.dp.toPx(), size.height * 0.40f),
            cornerRadius = androidx.compose.ui.geometry.CornerRadius(1.dp.toPx()),
        )
        if (fill > 0f) {
            val inset = stroke * 2f
            drawRoundRect(
                color = tint,
                topLeft = Offset(inset, inset),
                size = Size((bodyWidth - inset * 2f) * fill, size.height - inset * 2f),
                cornerRadius = androidx.compose.ui.geometry.CornerRadius(1.dp.toPx()),
            )
        }
    }
}

/**
 * The flat box: one full-width surface directly below the status bar, with a
 * thin bottom rule and flat buttons. Always visible; no hiding.
 */
@Composable
private fun BoxedTopBar(
    activeName: String?,
    offsetY: Dp,
    onOpenSessionSheet: () -> Unit,
    onMore: () -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .offset(y = offsetY)
            .background(DroshSurface),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(48.dp)
                .padding(horizontal = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Row(
                modifier = Modifier
                    .height(48.dp)
                    .clickable(onClick = onOpenSessionSheet)
                    .padding(horizontal = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Text(
                    text = activeName ?: stringResource(R.string.topbar_sessions),
                    color = DroshText,
                    fontFamily = LocalFontSet.current.sans,
                    fontWeight = FontWeight.Medium,
                    fontSize = 15.sp,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.widthIn(max = 230.dp),
                )
                Icon(
                    imageVector = DroshIcons.ChevronDown,
                    contentDescription = null,
                    tint = DroshTextSecondary,
                    modifier = Modifier.size(16.dp),
                )
            }
            Spacer(Modifier.weight(1f))
            IconButton(
                onClick = onMore,
                modifier = Modifier.size(48.dp),
            ) {
                Icon(
                    imageVector = DroshIcons.EllipsisVertical,
                    contentDescription = stringResource(R.string.topbar_more_actions),
                    tint = DroshText,
                    modifier = Modifier.size(22.dp),
                )
            }
        }
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(1.dp)
                .background(DroshOutline),
        )
    }
}

/** One action in the bottom sheet's grid. */
private data class SheetAction(
    val label: String,
    val icon: ImageVector,
    val onClick: () -> Unit,
)

/**
 * The overflow menu, as a bottom sheet.
 *
 * Entries about the output and about the terminal itself. Nothing here chooses
 * a session; the grid does that. The session's name is the sheet's title: these
 * actions act on that terminal, and a sheet that does not say which one is a
 * sheet the user has to remember the context of.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun MoreActionsSheet(
    expanded: Boolean,
    onDismiss: () -> Unit,
    sessionName: String?,
    onFindInOutput: () -> Unit,
    onRefresh: () -> Unit,
    onPreviousPrompt: () -> Unit,
    onNextPrompt: () -> Unit,
    onOpenTools: (TerminalTool) -> Unit,
) {
    if (!expanded) return

    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val title = sessionName?.takeIf { it.isNotBlank() }
        ?: stringResource(R.string.topbar_more_actions)
    val actions = listOf(
        SheetAction(stringResource(R.string.topbar_find), DroshIcons.Search, onFindInOutput),
        SheetAction(stringResource(R.string.topbar_refresh), DroshIcons.RotateCw, onRefresh),
        SheetAction(stringResource(R.string.topbar_previous_prompt), DroshIcons.ArrowUp, onPreviousPrompt),
        SheetAction(stringResource(R.string.topbar_next_prompt), DroshIcons.ArrowDown, onNextPrompt),
        SheetAction(stringResource(R.string.topbar_tool_processes), DroshIcons.Terminal) {
            onOpenTools(TerminalTool.Processes)
        },
        SheetAction(stringResource(R.string.topbar_tool_resources), DroshIcons.Gauge) {
            onOpenTools(TerminalTool.Resources)
        },
        SheetAction(stringResource(R.string.topbar_tool_keyboard), DroshIcons.Keyboard) {
            onOpenTools(TerminalTool.Keyboard)
        },
        SheetAction(stringResource(R.string.topbar_tool_settings), DroshIcons.Settings) {
            onOpenTools(TerminalTool.Settings)
        },
    )

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        containerColor = DroshSurface,
        dragHandle = {
            Box(
                modifier = Modifier
                    .padding(vertical = 12.dp)
                    .size(width = 38.dp, height = 4.dp)
                    .clip(RoundedCornerShape(999.dp))
                    .background(DroshOutline),
            )
        },
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .navigationBarsPadding()
                .padding(horizontal = 20.dp)
                .padding(bottom = 20.dp),
        ) {
            Text(
                text = title,
                color = DroshText,
                fontFamily = LocalFontSet.current.sans,
                fontWeight = FontWeight.SemiBold,
                fontSize = 18.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.padding(bottom = 14.dp),
            )

            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                actions.chunked(2).forEach { rowItems ->
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        rowItems.forEach { action ->
                            SheetTile(
                                label = action.label,
                                icon = action.icon,
                                modifier = Modifier.weight(1f),
                                onClick = {
                                    onDismiss()
                                    action.onClick()
                                },
                            )
                        }
                        if (rowItems.size == 1) {
                            Spacer(Modifier.weight(1f))
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun SheetTile(
    label: String,
    icon: ImageVector,
    modifier: Modifier = Modifier,
    onClick: () -> Unit,
) {
    Row(
        modifier = modifier
            .height(54.dp)
            .clip(RoundedCornerShape(16.dp))
            .background(DroshTile)
            .clickable(onClick = onClick)
            .padding(horizontal = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Box(
            modifier = Modifier
                .size(28.dp)
                .clip(RoundedCornerShape(9.dp))
                .background(DroshSurfaceHigh),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                imageVector = icon,
                contentDescription = null,
                tint = DroshTextSecondary,
                modifier = Modifier.size(16.dp),
            )
        }
        Text(
            text = label,
            color = DroshText,
            fontFamily = LocalFontSet.current.sans,
            fontWeight = FontWeight.Medium,
            fontSize = 13.sp,
            lineHeight = 15.sp,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/**
 * The terminal's own tools, reached from the overflow menu.
 */
enum class TerminalTool { Processes, Resources, Keyboard, Settings }
