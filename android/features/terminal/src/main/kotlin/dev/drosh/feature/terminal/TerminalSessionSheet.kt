package dev.drosh.feature.terminal

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.drosh.domain.settings.CpuSleep
import dev.drosh.domain.settings.DroshSettings
import dev.drosh.domain.settings.ScreenSleep
import dev.drosh.domain.settings.TerminalSettings
import dev.drosh.theme.DroshPrimary
import dev.drosh.theme.DroshSurface
import dev.drosh.theme.DroshText
import dev.drosh.theme.DroshTextMuted
import dev.drosh.theme.DroshTextSecondary
import dev.drosh.theme.DroshTrack
import dev.drosh.ui.R
import dev.drosh.ui.settings.SettingsSegmented
import kotlinx.coroutines.delay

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
    listDirectories: suspend (String) -> List<String>?,
    onUpdate: ((DroshSettings) -> DroshSettings) -> Unit,
    onDismiss: () -> Unit,
    onSwitchSessions: () -> Unit,
    onRestart: () -> Unit,
    onClose: () -> Unit,
) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)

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
            Text(
                text = sessionName.ifBlank {
                    stringResource(R.string.terminal_session_sheet_title)
                },
                color = DroshText,
                fontWeight = FontWeight.SemiBold,
                fontSize = 19.sp,
            )

            WorkingDirectorySection(
                value = settings.workingDirectory,
                listDirectories = listDirectories,
                onSave = { path ->
                    onUpdate { it.copy(terminal = it.terminal.copy(workingDirectory = path)) }
                },
            )

            Spacer(Modifier.height(2.dp))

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
                text = stringResource(
                    R.string.terminal_session_sheet_scrollback,
                ) + ": " + stringResource(
                    R.string.terminal_session_sheet_lines,
                    settings.scrollbackLines,
                ),
                color = DroshTextMuted,
                fontSize = 12.sp,
            )

            Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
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
                TextButton(onClick = onClose) {
                    Text(
                        text = stringResource(R.string.terminal_session_sheet_close),
                        color = DroshTextMuted,
                        fontSize = 14.sp,
                    )
                }
            }
        }
    }
}

/**
 * The directory field, with the guest's own listing under it.
 *
 * Typing and browsing write the same value; the button only changes how it is
 * filled in. Completion is the parent's listing filtered by the segment being
 * typed, which is what a shell does — the difference is that the list comes
 * from `ls` inside the guest, so it names directories a session can actually
 * start in.
 */
@Composable
private fun WorkingDirectorySection(
    value: String,
    listDirectories: suspend (String) -> List<String>?,
    onSave: (String) -> Unit,
) {
    var text by remember(value) { mutableStateOf(value) }
    var browsing by remember { mutableStateOf(false) }
    var currentDir by remember(value) { mutableStateOf(value.ifBlank { "/" }) }
    var entries by remember { mutableStateOf<List<String>?>(null) }

    LaunchedEffect(browsing, currentDir, text) {
        if (browsing) return@LaunchedEffect
        delay(250)
        entries = listDirectories(parentOf(text))
    }

    Text(
        text = stringResource(R.string.terminal_session_sheet_cwd),
        color = DroshTextSecondary,
        fontSize = 13.sp,
    )
    OutlinedTextField(
        value = text,
        onValueChange = { text = it },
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
        modifier = Modifier.fillMaxWidth(),
    )

    Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        TextButton(
            onClick = {
                onSave(text.trim())
            },
        ) {
            Text(
                text = stringResource(R.string.terminal_session_sheet_save),
                color = DroshPrimary,
                fontWeight = FontWeight.Medium,
                fontSize = 14.sp,
            )
        }
        TextButton(
            onClick = {
                currentDir = text.ifBlank { "/" }
                browsing = !browsing
            },
        ) {
            Text(
                text = stringResource(R.string.terminal_session_sheet_pick),
                color = DroshTextSecondary,
                fontSize = 14.sp,
            )
        }
    }

    if (browsing) {
        LaunchedEffect(currentDir) {
            entries = listDirectories(currentDir)
        }
        Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            TextButton(
                onClick = { currentDir = parentOf(currentDir) },
                enabled = currentDir != "/",
            ) {
                Text(
                    text = stringResource(R.string.settings_working_directory_up),
                    color = if (currentDir == "/") DroshTextMuted else DroshPrimary,
                    fontSize = 13.sp,
                )
            }
            Text(
                text = currentDir,
                color = DroshTextSecondary,
                fontSize = 12.sp,
                modifier = Modifier.padding(top = 14.dp),
            )
        }
        DirectoryList(
            entries = entries,
            onEnter = { name -> currentDir = joinPath(currentDir, name) },
        )
        TextButton(onClick = {
            text = currentDir
            browsing = false
        }) {
            Text(
                text = stringResource(R.string.settings_working_directory_use),
                color = DroshPrimary,
                fontSize = 13.sp,
            )
        }
    } else {
        val prefix = text.substringAfterLast('/')
        val matches = entries
            ?.filter { it.startsWith(prefix, ignoreCase = true) }
            ?.take(6)
            .orEmpty()
        if (matches.isNotEmpty()) {
            Column {
                matches.forEach { name ->
                    Text(
                        text = joinPath(parentOf(text), name),
                        color = DroshTextSecondary,
                        fontSize = 13.sp,
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable { text = joinPath(parentOf(text), name) }
                            .padding(vertical = 7.dp),
                    )
                }
            }
        }
    }
}

@Composable
private fun DirectoryList(entries: List<String>?, onEnter: (String) -> Unit) {
    when {
        entries == null -> Text(
            text = stringResource(R.string.settings_working_directory_unavailable),
            color = DroshTextMuted,
            fontSize = 12.sp,
        )
        entries.isEmpty() -> Text(
            text = stringResource(R.string.settings_working_directory_empty),
            color = DroshTextMuted,
            fontSize = 12.sp,
        )
        else -> LazyColumn(modifier = Modifier.heightIn(max = 180.dp)) {
            items(entries.orEmpty()) { name ->
                Text(
                    text = "$name/",
                    color = DroshText,
                    fontSize = 14.sp,
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable { onEnter(name) }
                        .padding(vertical = 8.dp),
                )
            }
        }
    }
}

private fun parentOf(path: String): String {
    val trimmed = path.trim().trimEnd('/')
    if (trimmed.isEmpty()) return "/"
    val index = trimmed.lastIndexOf('/')
    return if (index <= 0) "/" else trimmed.substring(0, index)
}

private fun joinPath(dir: String, name: String): String = if (dir == "/") "/$name/" else "$dir/$name/"
