package dev.drosh.feature.terminal

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.drosh.terminal.session.GuestEntry
import dev.drosh.designsystem.theme.DroshPrimary
import dev.drosh.designsystem.theme.DroshSurface
import dev.drosh.designsystem.theme.DroshText
import dev.drosh.designsystem.theme.DroshTextMuted
import dev.drosh.designsystem.theme.DroshTextSecondary
import dev.drosh.designsystem.theme.DroshTrack
import dev.drosh.designsystem.icons.DroshIcons
import dev.drosh.designsystem.R

/**
 * The guest's files, as a sheet.
 *
 * ## What it browses
 *
 * The *guest's* tree, not the phone's. A session starts in a directory inside
 * the Linux rootfs or one of its binds, so the only listing that can answer
 * "where should this session start" comes from a shell in the guest. That is
 * why an entry is a name and a folder flag and nothing else: size, owner and
 * modification time would each be another column from the shell for a sheet
 * whose one question is which folder to open.
 *
 * ## Why it is a sheet of its own
 *
 * It used to be an inline list under the field, inside the session sheet, with
 * the field still above it. Two ways to say the same path in one column, and a
 * list that pushed the rest of the session's settings off the screen. A second
 * layer is the honest shape: the sheet stays, the browser is over it, and
 * choosing a folder returns to the sheet that asked.
 *
 * ## Read-only on purpose
 *
 * Nothing here deletes, renames or creates. A file manager inside a terminal
 * app is a way to find a path; the terminal is the way to change it, and a
 * delete in a sheet that has no undo is not worth the tap it saves.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun GuestFileSheet(
    /** The directory to open at. A file's parent is the caller's job. */
    startPath: String,
    listEntries: suspend (String) -> List<GuestEntry>?,
    onDismiss: () -> Unit,
    /** The folder the user picked. */
    onChoose: (String) -> Unit,
) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)

    var path by remember {
        mutableStateOf(startPath.trim().ifEmpty { "/" }.let { if (it.startsWith("/")) it else "/$it" })
    }
    var entries by remember { mutableStateOf<List<GuestEntry>?>(null) }
    var loading by remember { mutableStateOf(true) }

    LaunchedEffect(path) {
        loading = true
        entries = listEntries(path)
        loading = false
    }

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
            // ── The header ────────────────────────────────────────────────────
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    text = stringResource(R.string.terminal_files_title),
                    color = DroshText,
                    fontWeight = FontWeight.SemiBold,
                    fontSize = 19.sp,
                    modifier = Modifier.weight(1f),
                )
                // The parent, as a control rather than as a crumb: a deep path
                // pushes its own start off the crumb row, and going up is the
                // one move a browser needs on every screen.
                IconButton(
                    onClick = { path = parentOf(path) },
                    enabled = path != "/",
                ) {
                    Icon(
                        imageVector = DroshIcons.ArrowUp,
                        contentDescription = stringResource(R.string.terminal_files_up),
                        tint = if (path == "/") DroshTextMuted else DroshTextSecondary,
                        modifier = Modifier.size(20.dp),
                    )
                }
            }

            // ── The crumbs ────────────────────────────────────────────────────
            //
            // Scrolled, not truncated: the last segment is the one that says
            // where the user is, and a path that shortens its own end would
            // answer the wrong question.
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState()),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                val segments = crumbs(path)
                segments.forEachIndexed { index, (label, target) ->
                    if (index > 0) {
                        Text(
                            text = "/",
                            color = DroshTextMuted,
                            fontSize = 12.sp,
                            modifier = Modifier.padding(horizontal = 2.dp),
                        )
                    }
                    val current = index == segments.lastIndex
                    Text(
                        text = label,
                        color = if (current) DroshText else DroshTextSecondary,
                        fontWeight = if (current) FontWeight.Medium else FontWeight.Normal,
                        fontSize = 12.sp,
                        modifier = Modifier
                            .clip(RoundedCornerShape(6.dp))
                            .clickable { path = target }
                            .padding(horizontal = 4.dp, vertical = 4.dp),
                    )
                }
            }

            // ── The listing ───────────────────────────────────────────────────
            when {
                loading && entries == null -> Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(96.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    CircularProgressIndicator(
                        modifier = Modifier.size(22.dp),
                        color = DroshPrimary,
                        strokeWidth = 2.dp,
                    )
                }

                entries == null -> Text(
                    text = stringResource(R.string.terminal_files_unavailable),
                    color = DroshTextMuted,
                    fontSize = 13.sp,
                )

                entries.isNullOrEmpty() -> Text(
                    text = stringResource(R.string.terminal_files_empty),
                    color = DroshTextMuted,
                    fontSize = 13.sp,
                )

                else -> LazyColumn(
                    modifier = Modifier
                        .fillMaxWidth()
                        .heightIn(max = 380.dp),
                    verticalArrangement = Arrangement.spacedBy(2.dp),
                ) {
                    items(entries.orEmpty(), key = { it.name }) { entry ->
                        EntryRow(
                            entry = entry,
                            // A file is shown and not enterable: there is
                            // nothing behind it to browse, and a tap that did
                            // nothing would read as a broken list.
                            onClick = if (entry.isDirectory) {
                                { path = joinPath(path, entry.name) }
                            } else {
                                null
                            },
                        )
                    }
                }
            }

            Spacer(Modifier.height(2.dp))

            // ── The footer ────────────────────────────────────────────────────
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                TextButton(onClick = onDismiss) {
                    Text(
                        text = stringResource(R.string.terminal_files_cancel),
                        color = DroshTextMuted,
                        fontSize = 14.sp,
                    )
                }
                Spacer(Modifier.weight(1f))
                // The whole point of the sheet: this folder, not the one the
                // user happened to type.
                TextButton(
                    onClick = { onChoose(path) },
                    enabled = entries != null,
                ) {
                    Text(
                        text = stringResource(R.string.terminal_files_use),
                        color = if (entries != null) DroshPrimary else DroshTextMuted,
                        fontWeight = FontWeight.Medium,
                        fontSize = 14.sp,
                    )
                }
            }
        }
    }
}

/** One row: an icon, a name, and a chevron for the ones that open. */
@Composable
private fun EntryRow(entry: GuestEntry, onClick: (() -> Unit)?) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
            .padding(horizontal = 8.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        // The icon carries the row's colour: a folder is where the eye goes
        // first, and a file is deliberately quieter.
        Box(
            modifier = Modifier
                .size(28.dp)
                .clip(RoundedCornerShape(8.dp))
                .background(if (entry.isDirectory) DroshTrack else DroshTrack.copy(alpha = 0.5f)),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                imageVector = if (entry.isDirectory) DroshIcons.Folder else DroshIcons.File,
                contentDescription = null,
                tint = if (entry.isDirectory) DroshPrimary else DroshTextMuted,
                modifier = Modifier.size(16.dp),
            )
        }
        Text(
            text = entry.name,
            color = if (entry.isDirectory) DroshText else DroshTextSecondary,
            fontSize = 14.sp,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        if (entry.isDirectory) {
            Icon(
                imageVector = DroshIcons.ChevronRight,
                contentDescription = null,
                tint = DroshTextMuted,
                modifier = Modifier.size(16.dp),
            )
        }
    }
}

/**
 * The crumbs for a path, from the root to the path itself.
 *
 * The root is its own crumb with an empty label, so a path of `/home/drosh`
 * reads as three targets rather than as one string that cannot be walked back.
 */
private fun crumbs(path: String): List<Pair<String, String>> {
    val parts = path.trim('/').split('/').filter { it.isNotEmpty() }
    val result = mutableListOf<Pair<String, String>>("root" to "/")
    var running = ""
    parts.forEach { part ->
        running = "$running/$part"
        result += part to running
    }
    return result
}

/** The directory above [path]; "/" is its own parent. */
private fun parentOf(path: String): String {
    val trimmed = path.trimEnd('/')
    if (trimmed.isEmpty()) return "/"
    val index = trimmed.lastIndexOf('/')
    return if (index <= 0) "/" else trimmed.substring(0, index)
}

/** Two path segments joined, with exactly one slash between them. */
private fun joinPath(dir: String, name: String): String =
    if (dir == "/") "/$name" else "${dir.trimEnd('/')}/$name"
