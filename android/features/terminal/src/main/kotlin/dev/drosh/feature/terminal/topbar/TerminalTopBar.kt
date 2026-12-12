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
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsIgnoringVisibility
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.drosh.domain.settings.TopBarMode
import dev.drosh.feature.terminal.R
import dev.drosh.terminal.session.TOP_BAR_REVEAL_MILLIS
import dev.drosh.terminal.session.topBarCanHide
import dev.drosh.terminal.session.topBarHidden
import dev.drosh.theme.LocalFontSet
import dev.drosh.ui.DroshDropdownMenu
import dev.drosh.ui.DroshIcons
import dev.drosh.ui.DroshMenuDensity
import dev.drosh.ui.DroshMenuItem
import dev.drosh.ui.session.SessionSwitcherViewModel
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
        if (canHide && hidden) {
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

        AnimatedVisibility(
            visible = !hidden,
            enter = fadeIn(tween(180)) + slideInVertically(tween(CHROME_ANIMATION_MILLIS)) { -it / 3 },
            exit = fadeOut(tween(140)) + slideOutVertically(tween(CHROME_ANIMATION_MILLIS)) { -it / 3 },
        ) {
            val rowOffset = if (canHide) ROW_TOP_OFFSET_DP.dp else statusBarH + BAR_TOP_OFFSET_DP.dp
            var moreExpanded by remember { mutableStateOf(false) }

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

            // Material's DropdownMenu anchors to the composable it is called on.
            // This one is called in the row's own Box, which is full width, so
            // it would open under the left edge instead of under the button
            // that opened it. A zero-width box aligned to the end puts the
            // anchor where the thumb already is.
            Box(modifier = Modifier.align(Alignment.TopEnd)) {
                MoreActionsDropdown(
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
        }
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
 * The overflow menu.
 *
 * Entries about the output and about the terminal itself. Nothing here chooses
 * a session; the grid does that. The session's name is the menu's title: these
 * actions act on that terminal, and a menu that does not say which one is a
 * menu the user has to remember the context of.
 */
@Composable
private fun MoreActionsDropdown(
    expanded: Boolean,
    onDismiss: () -> Unit,
    sessionName: String?,
    onFindInOutput: () -> Unit,
    onRefresh: () -> Unit,
    onPreviousPrompt: () -> Unit,
    onNextPrompt: () -> Unit,
    onOpenTools: (TerminalTool) -> Unit,
) {
    DroshDropdownMenu(
        expanded = expanded,
        onDismissRequest = onDismiss,
        title = sessionName.orEmpty(),
        // Further below the button than the default: the menu is a card, not a
        // tooltip hanging off the icon, and it should clear the row entirely.
        offset = DpOffset(0.dp, 14.dp),
        density = DroshMenuDensity.Slim,
        items = buildList {
            add(DroshMenuItem(label = stringResource(R.string.topbar_find), icon = DroshIcons.Search, id = MENU_FIND))
            add(DroshMenuItem(label = stringResource(R.string.topbar_refresh), icon = DroshIcons.RotateCw, id = MENU_REFRESH))
            add(
                DroshMenuItem(
                    label = stringResource(R.string.topbar_previous_prompt),
                    icon = DroshIcons.ArrowUp,
                    id = MENU_PREVIOUS_PROMPT,
                    dividerBefore = true,
                ),
            )
            add(DroshMenuItem(label = stringResource(R.string.topbar_next_prompt), icon = DroshIcons.ArrowDown, id = MENU_NEXT_PROMPT))
            add(
                DroshMenuItem(
                    label = stringResource(R.string.topbar_tool_processes),
                    icon = DroshIcons.Terminal,
                    id = MENU_PROCESSES,
                    dividerBefore = true,
                ),
            )
            add(DroshMenuItem(label = stringResource(R.string.topbar_tool_resources), icon = DroshIcons.Gauge, id = MENU_RESOURCES))
            add(DroshMenuItem(label = stringResource(R.string.topbar_tool_keyboard), icon = DroshIcons.Keyboard, id = MENU_KEYBOARD))
            add(DroshMenuItem(label = stringResource(R.string.topbar_tool_settings), icon = DroshIcons.Settings, id = MENU_SETTINGS))
        },
        onItemClick = { item ->
            onDismiss()
            when (item.id) {
                MENU_REFRESH -> onRefresh()
                MENU_FIND -> onFindInOutput()
                MENU_PREVIOUS_PROMPT -> onPreviousPrompt()
                MENU_NEXT_PROMPT -> onNextPrompt()
                MENU_PROCESSES -> onOpenTools(TerminalTool.Processes)
                MENU_RESOURCES -> onOpenTools(TerminalTool.Resources)
                MENU_KEYBOARD -> onOpenTools(TerminalTool.Keyboard)
                MENU_SETTINGS -> onOpenTools(TerminalTool.Settings)
            }
        },
    )
}

/** Stable routing ids, matching the card menu's habit of never dispatching on a label. */
private const val MENU_REFRESH = "refresh"
private const val MENU_FIND = "find"
private const val MENU_PREVIOUS_PROMPT = "prev_prompt"
private const val MENU_NEXT_PROMPT = "next_prompt"
private const val MENU_PROCESSES = "processes"
private const val MENU_RESOURCES = "resources"
private const val MENU_KEYBOARD = "keyboard"
private const val MENU_SETTINGS = "settings"

/**
 * The terminal's own tools, reached from the overflow menu.
 */
enum class TerminalTool { Processes, Resources, Keyboard, Settings }
