package dev.drosh.linux

import java.io.File

/**
 * The guest account a terminal session runs as.
 *
 * `setup.sh` writes this after it has created the account, so the ids here are
 * the ones the guest actually assigned — not the ids onboarding asked for. A
 * rootfs is single-user, so when a requested uid is already taken the
 * provisioner picks a free one, and the session must follow it or every file
 * in the home appears owned by a stranger.
 *
 * The file is small, human-readable and inside the guest's own `/var/lib`, so
 * a backup of the rootfs carries the account with it. Reading is deliberately
 * forgiving: an old rootfs has no file at all, and that means "run the session
 * as the faked root it always did", not "the guest is broken".
 */
data class GuestSessionUser(
    val name: String,
    val uid: Int,
    val gid: Int,
    val home: String,
) {
    companion object {
        /** Guest path of the record, relative to the rootfs. */
        const val SESSION_PATH = "var/lib/drosh/session"

        private val NAME_PATTERN = Regex("[a-z_][a-z0-9_-]{2,31}")
        private val ABSOLUTE_PATH = Regex("/(?:[A-Za-z0-9._-]+/)*[A-Za-z0-9._-]+")

        /**
         * Reads the session account out of [rootfsDir], or null when there is
         * nothing valid to read.
         */
        fun read(rootfsDir: File): GuestSessionUser? {
            val file = File(rootfsDir, SESSION_PATH)
            if (!file.isFile) return null
            val values = runCatching {
                file.readLines()
                    .map { it.trim() }
                    .filter { it.isNotEmpty() && !it.startsWith("#") }
                    .mapNotNull { line ->
                        val separator = line.indexOf('=')
                        if (separator <= 0) {
                            null
                        } else {
                            line.substring(0, separator).trim() to line.substring(separator + 1).trim()
                        }
                    }
                    .toMap()
            }.getOrNull() ?: return null

            val name = values["user"]?.takeIf { NAME_PATTERN.matches(it) } ?: return null
            val uid = values["uid"]?.toIntOrNull()?.takeIf { it in 1..MAX_ID } ?: return null
            val gid = values["gid"]?.toIntOrNull()?.takeIf { it in 1..MAX_ID } ?: return null
            val recordedHome = values["home"]
            val home = when {
                recordedHome == null -> "/home/$name"
                ABSOLUTE_PATH.matches(recordedHome) && ".." !in recordedHome.split('/') -> recordedHome
                else -> return null
            }

            return GuestSessionUser(name = name, uid = uid, gid = gid, home = home)
        }

        /** `useradd`'s default ceiling; ids above it are not an account we made. */
        private const val MAX_ID = 65_535
    }
}
