package dev.drosh.feature.terminal

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.drosh.domain.settings.CpuSleep
import dev.drosh.domain.settings.DroshSettings
import dev.drosh.domain.settings.ScreenSleep
import dev.drosh.domain.settings.TerminalSettings
import dev.drosh.terminal.session.GuestEntry
import dev.drosh.theme.DroshError
import dev.drosh.theme.DroshPrimary
import dev.drosh.theme.DroshSurface
import dev.drosh.theme.DroshText
import dev.drosh.theme.DroshTextMuted
import dev.drosh.theme.DroshTextSecondary
import dev.drosh.theme.DroshTrack
import dev.drosh.ui.DroshIcons
import dev.drosh.ui.R
import dev.drosh.ui.settings.SettingsSegmented

/**
 * The session's own sheet: what it is, where it starts, and what the two
 * sleeps do.
 *
 * ## Why it exists next to the Settings screen
 *
 * The working directory and the sleep policy are session facts, and the moment
 * a person wants them is the moment they are looking at a session — not while
 * browsing a settings list three screens away. The same keys are edited here
 * and there, through the same store, so the file stays the one place the truth
 * lives and the two screens cannot disagree.
 *
 * ## Why the folder is a second layer
 *
 * The picker used to be an inline list under the field, inside this sheet: the
 * field stayed above it, two ways of naming one path in one column, and the
 * sleeps pushed off the bottom. A folder is now chosen in [GuestFileSheet],
 * which opens over this one and returns a path to it. The sheet keeps one
 * level and the browser keeps its own.
 *
 * ## Why the working directory does not move the running shell
 *
 * It is handed to the launcher as `--work-dir` when a session starts. A running
 * shell moves with `cd`; rewriting the setting under it would change where the
 * *next* session starts while pretending to have changed this one.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TerminalSessionSheet(
    sessionName: String,
    settings: TerminalSettings,
    /** The guest's listing, for the folder browser. */
    listEntries: suspend (String) -> List<GuestEntry>?,
    onUpdate: ((DroshSettings) -> DroshSettings) -> Unit,
    onDismiss: () -> Unit,
    onSwitchSessions: () -> Unit,
    onRestart: () -> Unit,
    onClose: () -> Unit,
) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)

    // The browser, over this sheet. Its own layer so a pick cannot be mistaken
    // for a save: the path is written when it is chosen, and the field above
    // shows the result.
    var explorerOpen by remember { mutableStateOf(false) }
    var directory by remember(settings.workingDirectory) { mutableStateOf(settings.workingDirectory) }

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        containerColor = DroshSurface,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .navigationBarsPadding()
                .padding(horizontal = 20.dp)
                .padding(bottom = 16.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            // ── The session ───────────────────────────────────────────────────
            Text(
                text = sessionName.ifBlank {
                    stringResource(R.string.terminal_session_sheet_title)
                },
                color = DroshText,
                fontWeight = FontWeight.SemiBold,
                fontSize = 19.sp,
            )
            Text(
                text = stringResource(R.string.terminal_session_sheet_start) + " · " +
                    directory.ifBlank { stringResource(R.string.terminal_session_sheet_home) },
                color = DroshTextMuted,
                fontSize = 12.sp,
            )

            // ── Where it starts ───────────────────────────────────────────────
            OutlinedTextField(
                value = directory,
                onValueChange = { directory = it },
                singleLine = true,
                shape = RoundedCornerShape(14.dp),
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
                    // The browser is a button on the field, not a sentence
                    // under it: the thing being chosen is the field's value.
                    IconButton(onClick = { explorerOpen = true }) {
                        Icon(
                            imageVector = DroshIcons.FolderOpen,
                            contentDescription = stringResource(R.string.terminal_files_browse),
                            tint = DroshTextSecondary,
                            modifier = Modifier.size(20.dp),
                        )
                    }
                },
                modifier = Modifier.fillMaxWidth(),
            )

            Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                TextButton(
                    onClick = {
                        onUpdate {
                            it.copy(terminal = it.terminal.copy(workingDirectory = directory.trim()))
                        }
                    },
                ) {
                    Text(
                        text = stringResource(R.string.terminal_session_sheet_save),
                        color = DroshPrimary,
                        fontWeight = FontWeight.Medium,
                        fontSize = 14.sp,
                    )
                }
            }

            Spacer(Modifier.height(2.dp))

            // ── The sleeps ────────────────────────────────────────────────────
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

            Text(
                text = stringResource(R.string.terminal_session_sheet_scrollback) + ": " +
                    stringResource(R.string.terminal_session_sheet_lines, settings.scrollbackLines),
                color = DroshTextMuted,
                fontSize = 12.sp,
            )

            Spacer(Modifier.height(2.dp))

            // ── What to do with it ────────────────────────────────────────────
            //
            // Closing is last and in the app's error colour: it is the one
            // action here that ends something, and it must not sit where the
            // thumb lands while reaching for "restart".
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                TextButton(onClick = onSwitchSessions) {
                    Text(
                        text = stringResource(R.string.terminal_session_sheet_switch),
                        color = DroshPrimary,
                        fontSize = 14.sp,
                    )
                }
                TextButton(onClick = onRestart) {
                    Text(
                        text = stringResource(R.string.terminal_session_sheet_restart),
                        color = DroshTextSecondary,
                        fontSize = 14.sp,
                    )
                }
                Spacer(Modifier.weight(1f))
                TextButton(onClick = onClose) {
                    Text(
                        text = stringResource(R.string.terminal_session_sheet_close),
                        color = DroshError,
                        fontSize = 14.sp,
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
            },
        )
    }
}
