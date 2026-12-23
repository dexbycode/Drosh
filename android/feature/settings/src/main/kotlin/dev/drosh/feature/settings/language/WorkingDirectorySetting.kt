package dev.drosh.feature.settings.language

import dev.drosh.feature.settings.SettingsChevron
import dev.drosh.feature.settings.SettingsDialogConfirmButton
import dev.drosh.feature.settings.SettingsDialogDismissButton
import dev.drosh.feature.settings.SettingsDialogShape
import dev.drosh.feature.settings.SettingsTile
import dev.drosh.feature.settings.TileCap
import dev.drosh.feature.settings.settingsFieldColors

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.drosh.designsystem.theme.DroshPrimary
import dev.drosh.designsystem.theme.DroshText
import dev.drosh.designsystem.theme.DroshTextMuted
import dev.drosh.designsystem.theme.DroshTextSecondary
import dev.drosh.designsystem.theme.DroshTile
import dev.drosh.designsystem.icons.DroshIcons
import dev.drosh.designsystem.R
import kotlinx.coroutines.delay

/**
 * The guest path a new session starts in.
 *
 * ## Why the list comes from the guest
 *
 * The value is a *guest* path, and the guest's filesystem is not the app's:
 * `/sdcard` and `/data` are binds whose host paths the app cannot compute, and
 * the rootfs itself is only visible to the app as a directory tree. So the
 * suggestions are produced by running the guest's own `ls` and parsing it,
 * rather than by listing a host directory and hoping the two agree.
 *
 * ## Why typing and browsing are the same dialog
 *
 * A path is easier to type than to walk to when the user knows it, and easier
 * to walk to than to type when they do not. Both write the same field, and the
 * field is what gets saved: browsing is a way to fill it in, not a second
 * source of truth.
 */
@Composable
fun WorkingDirectoryRow(
    cap: TileCap,
    value: String,
    onConfirm: (String) -> Unit,
    listDirectories: suspend (String) -> List<String>?,
) {
    var showDialog by rememberSaveable { mutableStateOf(false) }
    SettingsTile(
        cap = cap,
        title = stringResource(R.string.settings_working_directory),
        icon = DroshIcons.Folder,
        supporting = value.ifBlank {
            stringResource(R.string.settings_working_directory_desc)
        },
        onClick = { showDialog = true },
    ) {
        SettingsChevron()
    }

    if (showDialog) {
        WorkingDirectoryDialog(
            initial = value,
            listDirectories = listDirectories,
            onDismiss = { showDialog = false },
            onConfirm = { path ->
                showDialog = false
                onConfirm(path)
            },
        )
    }
}

@Composable
private fun WorkingDirectoryDialog(
    initial: String,
    listDirectories: suspend (String) -> List<String>?,
    onDismiss: () -> Unit,
    onConfirm: (String) -> Unit,
) {
    var text by rememberSaveable { mutableStateOf(initial) }
    var browsing by rememberSaveable { mutableStateOf(false) }
    var browseDir by rememberSaveable { mutableStateOf(initial.ifBlank { "/" }) }

    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = DroshTile,
        shape = SettingsDialogShape,
        title = {
            Text(
                text = stringResource(R.string.settings_working_directory),
                color = DroshText,
                fontWeight = FontWeight.SemiBold,
                fontSize = 20.sp,
            )
        },
        text = {
            if (browsing) {
                FolderBrowser(
                    start = browseDir,
                    listDirectories = listDirectories,
                    onPick = { picked ->
                        text = picked
                        browsing = false
                    },
                )
            } else {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedTextField(
                        value = text,
                        onValueChange = { text = it },
                        singleLine = true,
                        shape = RoundedCornerShape(16.dp),
                        placeholder = {
                            Text(
                                stringResource(R.string.settings_working_directory_placeholder),
                                color = DroshTextMuted,
                            )
                        },
                        textStyle = TextStyle(color = DroshText, fontSize = 15.sp),
                        keyboardOptions = KeyboardOptions(
                            keyboardType = KeyboardType.Uri,
                            imeAction = ImeAction.Done,
                        ),
                        colors = settingsFieldColors(),
                        modifier = Modifier.fillMaxWidth(),
                    )
                    Text(
                        text = stringResource(R.string.settings_working_directory_hint),
                        color = DroshTextMuted,
                        fontSize = 12.sp,
                    )
                    PathSuggestions(
                        text = text,
                        listDirectories = listDirectories,
                        onPick = { picked -> text = picked },
                    )
                    TextButton(onClick = {
                        browseDir = text.ifBlank { "/" }
                        browsing = true
                    }) {
                        Text(
                            text = stringResource(R.string.settings_working_directory_browse),
                            color = DroshPrimary,
                            fontWeight = FontWeight.Medium,
                            fontSize = 14.sp,
                        )
                    }
                }
            }
        },
        confirmButton = {
            SettingsDialogConfirmButton(stringResource(R.string.settings_dialog_save)) {
                onConfirm(text.trim())
            }
        },
        dismissButton = {
            SettingsDialogDismissButton(stringResource(R.string.settings_dialog_cancel), onDismiss)
        },
    )
}

/**
 * The directories under what has been typed so far.
 *
 * The listing is of the *parent* of the last segment, filtered by that segment:
 * typing `/ho` lists `/` and offers `home`, which is what a shell's own
 * completion does. A trailing slash means the user has finished a segment, so
 * the listing moves into it.
 */
@Composable
private fun PathSuggestions(
    text: String,
    listDirectories: suspend (String) -> List<String>?,
    onPick: (String) -> Unit,
) {
    val (dir, prefix) = remember(text) { listingFor(text) }
    var entries by remember { mutableStateOf<List<String>?>(null) }
    var loading by remember { mutableStateOf(false) }

    LaunchedEffect(dir, prefix) {
        loading = true
        // A keystroke per `ls` would spawn a guest process per character; the
        // debounce is what keeps typing a path from being a fork bomb.
        delay(250)
        entries = listDirectories(dir)
        loading = false
    }

    val matches = entries
        ?.filter { it.startsWith(prefix, ignoreCase = true) }
        ?.take(8)
        .orEmpty()

    when {
        loading -> Unit
        entries == null -> Text(
            text = stringResource(R.string.settings_working_directory_unavailable),
            color = DroshTextMuted,
            fontSize = 12.sp,
        )
        matches.isEmpty() -> Text(
            text = stringResource(R.string.settings_working_directory_invalid),
            color = DroshTextMuted,
            fontSize = 12.sp,
        )
        else -> Column {
            matches.forEach { name ->
                Text(
                    text = joinPath(dir, name),
                    color = DroshTextSecondary,
                    fontSize = 14.sp,
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable { onPick(joinPath(dir, name)) }
                        .padding(vertical = 8.dp),
                )
            }
        }
    }
}

/** The folder picker: directories only, one level at a time. */
@Composable
private fun FolderBrowser(
    start: String,
    listDirectories: suspend (String) -> List<String>?,
    onPick: (String) -> Unit,
) {
    var current by rememberSaveable { mutableStateOf(start.ifBlank { "/" }) }
    var entries by remember { mutableStateOf<List<String>?>(null) }
    var loading by remember { mutableStateOf(false) }

    LaunchedEffect(current) {
        loading = true
        entries = listDirectories(current)
        loading = false
    }

    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            TextButton(
                onClick = { current = parentOf(current) },
                enabled = current != "/",
            ) {
                Text(
                    text = stringResource(R.string.settings_working_directory_up),
                    color = if (current == "/") DroshTextMuted else DroshPrimary,
                    fontSize = 14.sp,
                )
            }
            Text(
                text = current,
                color = DroshTextSecondary,
                fontSize = 13.sp,
                modifier = Modifier.padding(start = 4.dp),
            )
        }

        val dirs = entries.orEmpty()
        when {
            loading -> Unit
            entries == null -> Text(
                text = stringResource(R.string.settings_working_directory_unavailable),
                color = DroshTextMuted,
                fontSize = 12.sp,
            )
            dirs.isEmpty() -> Text(
                text = stringResource(R.string.settings_working_directory_empty),
                color = DroshTextMuted,
                fontSize = 12.sp,
            )
            else -> LazyColumn(modifier = Modifier.heightIn(max = 220.dp)) {
                items(dirs) { name ->
                    Text(
                        text = "$name/",
                        color = DroshText,
                        fontSize = 15.sp,
                        modifier = Modifier
                            .fillMaxWidth()
                            .clickable { current = joinPath(current, name) }
                            .padding(vertical = 9.dp),
                    )
                }
            }
        }

        TextButton(onClick = { onPick(current) }) {
            Text(
                text = stringResource(R.string.settings_working_directory_use),
                color = DroshPrimary,
                fontWeight = FontWeight.Medium,
                fontSize = 14.sp,
            )
        }
    }
}

/** The directory to list and the prefix to filter it by, for a half-typed path. */
private fun listingFor(text: String): Pair<String, String> {
    val trimmed = text.trim()
    if (trimmed.isEmpty()) return "/" to ""
    if (trimmed.endsWith("/")) {
        val dir = trimmed.trimEnd('/').ifEmpty { "/" }
        return dir to ""
    }
    val dir = parentOf(trimmed)
    return dir to trimmed.substringAfterLast('/')
}

private fun parentOf(path: String): String {
    val trimmed = path.trim().trimEnd('/')
    if (trimmed.isEmpty()) return "/"
    val index = trimmed.lastIndexOf('/')
    return if (index <= 0) "/" else trimmed.substring(0, index)
}

private fun joinPath(dir: String, name: String): String = if (dir == "/") "/$name/" else "$dir/$name/"
