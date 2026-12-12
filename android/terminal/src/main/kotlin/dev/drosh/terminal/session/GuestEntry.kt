package dev.drosh.terminal.session

/**
 * One line of the guest's `ls -1p`.
 *
 * A file browser in the app browses the *guest*, not the phone: the paths are
 * the ones a session can `cd` into. So an entry is a name and whether it is a
 * folder, and nothing else — no size, no mtime, no permissions. Each of those
 * would be another column from the shell for a sheet whose one job is "which
 * directory should this session start in".
 *
 * @property name the file's own name, without the trailing slash `ls -p` adds.
 * @property isDirectory true when the line ended in a slash.
 */
data class GuestEntry(
    val name: String,
    val isDirectory: Boolean,
)
