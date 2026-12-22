package dev.drosh.feature.terminal

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.slideInVertically
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.drosh.domain.settings.CpuSleep
import dev.drosh.domain.settings.DroshSettings
import dev.drosh.domain.settings.ScreenSleep
import dev.drosh.domain.settings.TerminalSettings
import dev.drosh.terminal.session.GuestEntry
import dev.drosh.designsystem.theme.DroshError
import dev.drosh.designsystem.theme.DroshPrimary
import dev.drosh.designsystem.theme.DroshSurface
import dev.drosh.designsystem.theme.DroshText
import dev.drosh.designsystem.theme.DroshTextMuted
import dev.drosh.designsystem.theme.DroshTextSecondary
import dev.drosh.designsystem.theme.DroshTrack
import dev.drosh.designsystem.icons.DroshIcons
import dev.drosh.designsystem.R
import dev.drosh.designsystem.components.SettingsSegmented
import kotlinx.coroutines.launch

/**
 * The nearest session's sheet: what it is, where it starts, and what the two
 * sleeps do.
 *
 * A sheet rather than a screen because its facts are session facts and the
 * moment a person wants them is while looking at a session. Its keys are the
 * same keys the Settings screen edits, through the same store, so the two
 * cannot disagree.
 *
 * The working directory saves itself when the field loses focus — there is
 * no Save button — and it is the directory the *next* session starts in;
 * handed to the launcher as `--work-dir` at start. A running shell moves with
 * `cd`.
 *
 * No "switch": the grid button in the top bar is that door.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TerminalSessionSheet(
    sessionName: String,
    settings: TerminalSettings,
    listEntries: suspend (String) -> List<GuestEntry>?,
    onUpdate: ((DroshSettings) -> DroshSettings) -> Unit,
    onDismiss: () -> Unit,
    onRestart: () -> Unit,
    onClose: () -> Unit,
) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val scope = rememberCoroutineScope()
    var explorerOpen by remember { mutableStateOf(false) }
    var directory by remember(settings.workingDirectory) { mutableStateOf(settings.workingDirectory) }
    var hadFocus by remember { mutableStateOf(false) }
    var entered by remember { mutableStateOf(false) }

    LaunchedEffect(Unit) { entered = true }

    fun saveDirectory() {
        val trimmed = directory.trim()
        if (trimmed != settings.workingDirectory) {
            onUpdate { it.copy(terminal = it.terminal.copy(workingDirectory = trimmed)) }
        }
    }

    fun hide() {
        scope.launch { sheetState.hide() }
        onDismiss()
    }

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        containerColor = DroshSurface,
        shape = RoundedCornerShape(topStart = 28.dp, topEnd = 28.dp),
        dragHandle = {
            Box(
                modifier = Modifier
                    .padding(top = 10.dp, bottom = 2.dp)
                    .size(width = 36.dp, height = 4.dp)
                    .clip(CircleShape)
                    .background(DroshTrack),
            )
        },
    ) {
        AnimatedVisibility(
            visible = entered,
            enter = fadeIn(tween(260)) + slideInVertically(tween(300)) { it / 6 },
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .navigationBarsPadding()
                    .padding(horizontal = 20.dp)
                    .padding(bottom = 16.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                // Header: round icon, session name, X.
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Box(
                        modifier = Modifier
                            .size(40.dp)
                            .clip(CircleShape)
                            .background(DroshTrack),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            imageVector = DroshIcons.SessionGrid,
                            contentDescription = null,
                            tint = DroshTextSecondary,
                            modifier = Modifier.size(20.dp),
                        )
                    }
                    Text(
                        text = sessionName.ifBlank {
                            stringResource(R.string.terminal_session_sheet_title)
                        },
                        color = DroshText,
                        fontWeight = FontWeight.SemiBold,
                        fontSize = 19.sp,
                        modifier = Modifier.weight(1f),
                        maxLines = 1,
                    )
                    IconButton(onClick = { hide() }) {
                        Icon(
                            imageVector = DroshIcons.X,
                            contentDescription = stringResource(R.string.action_close),
                            tint = DroshTextSecondary,
                            modifier = Modifier.size(20.dp),
                        )
                    }
                }

                // Info chips: start directory (or Home), scrollback size.
                val dir = directory.ifBlank { stringResource(R.string.terminal_session_sheet_home) }
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    InfoChip(
                        text = stringResource(R.string.terminal_session_sheet_start) + ": " + dir,
                        modifier = Modifier.weight(1f, fill = false),
                    )
                    InfoChip(
                        text = stringResource(R.string.terminal_session_sheet_lines, settings.scrollbackLines),
                    )
                }

                // Start directory — saves itself when the focus leaves the field.
                Text(
                    text = stringResource(R.string.terminal_session_sheet_cwd),
                    color = DroshTextSecondary,
                    fontSize = 13.sp,
                )
                OutlinedTextField(
                    value = directory,
                    onValueChange = { directory = it },
                    singleLine = true,
                    shape = RoundedCornerShape(16.dp),
                    placeholder = {
                        Text(
                            text = stringResource(R.string.settings_working_directory_placeholder),
                            color = DroshTextMuted,
                        )
                    },
                    textStyle = androidx.compose.ui.text.TextStyle(color = DroshText, fontSize = 14.sp),
                    colors = androidx.compose.material3.OutlinedTextFieldDefaults.colors(
                        focusedBorderColor = DroshPrimary,
                        unfocusedBorderColor = DroshTrack,
                        focusedContainerColor = DroshTrack,
                        unfocusedContainerColor = DroshTrack,
                        cursorColor = DroshPrimary,
                        focusedTextColor = DroshText,
                        unfocusedTextColor = DroshText,
                    ),
                    trailingIcon = {
                        IconButton(onClick = { explorerOpen = true }) {
                            Icon(
                                imageVector = DroshIcons.FolderOpen,
                                contentDescription = stringResource(R.string.terminal_files_browse),
                                tint = DroshTextSecondary,
                                modifier = Modifier.size(20.dp),
                            )
                        }
                    },
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(52.dp)
                        .onFocusChanged { state ->
                            if (state.isFocused) {
                                hadFocus = true
                            } else if (hadFocus) {
                                hadFocus = false
                                saveDirectory()
                            }
                        },
                )

                Spacer(Modifier.height(2.dp))

                // Sleep — one card, two labelled rows.
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(RoundedCornerShape(18.dp))
                        .background(DroshTrack)
                        .padding(horizontal = 12.dp, vertical = 12.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(
                        text = stringResource(R.string.terminal_session_sheet_cpu),
                        color = DroshTextSecondary,
                        fontSize = 13.sp,
                    )
                    SettingsSegmented(
                        options = listOf(
                            CpuSleep.System to stringResource(R.string.settings_cpu_sleep_system),
                            CpuSleep.KeepRunning to stringResource(R.string.settings_cpu_sleep_keep),
                        ),
                        selected = settings.cpuSleep,
                        onSelect = { policy ->
                            onUpdate { it.copy(terminal = it.terminal.copy(cpuSleep = policy)) }
                        },
                    )
                    Text(
                        text = stringResource(R.string.terminal_session_sheet_screen),
                        color = DroshTextSecondary,
                        fontSize = 13.sp,
                    )
                    SettingsSegmented(
                        options = listOf(
                            ScreenSleep.System to stringResource(R.string.settings_screen_sleep_system),
                            ScreenSleep.KeepAwake to stringResource(R.string.settings_screen_sleep_keep),
                            ScreenSleep.Veil to stringResource(R.string.settings_screen_sleep_veil),
                        ),
                        selected = settings.screenSleep,
                        onSelect = { policy ->
                            onUpdate { it.copy(terminal = it.terminal.copy(screenSleep = policy)) }
                        },
                    )
                }

                Spacer(Modifier.height(2.dp))

                OutlinedButton(
                    onClick = onRestart,
                    shape = RoundedCornerShape(16.dp),
                    border = BorderStroke(1.dp, DroshTrack),
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(52.dp),
                ) {
                    Icon(
                        imageVector = DroshIcons.RotateCw,
                        contentDescription = null,
                        tint = DroshTextSecondary,
                        modifier = Modifier.size(18.dp),
                    )
                    Text(
                        text = stringResource(R.string.terminal_session_sheet_restart),
                        color = DroshTextSecondary,
                        fontSize = 14.sp,
                        modifier = Modifier.padding(start = 8.dp),
                    )
                }

                Button(
                    onClick = onClose,
                    shape = RoundedCornerShape(16.dp),
                    colors = ButtonDefaults.buttonColors(containerColor = Color.Transparent),
                    border = BorderStroke(1.dp, DroshError),
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(52.dp),
                ) {
                    Text(
                        text = stringResource(R.string.terminal_session_sheet_close),
                        color = DroshError,
                        fontSize = 14.sp,
                        fontWeight = FontWeight.Medium,
                    )
                }
            }
        }
    }

    if (explorerOpen) {
        GuestFileSheet(
            startPath = directory.ifBlank { "/" },
            listEntries = listEntries,
            onDismiss = { explorerOpen = false },
            onChoose = { path ->
                directory = path
                explorerOpen = false
                saveDirectory()
            },
        )
    }
}

@Composable
private fun InfoChip(text: String, modifier: Modifier = Modifier) {
    Box(
        modifier = modifier
            .clip(RoundedCornerShape(50))
            .background(DroshTrack)
            .padding(horizontal = 10.dp, vertical = 5.dp),
    ) {
        Text(
            text = text,
            color = DroshTextMuted,
            fontSize = 12.sp,
            maxLines = 1,
        )
    }
}
