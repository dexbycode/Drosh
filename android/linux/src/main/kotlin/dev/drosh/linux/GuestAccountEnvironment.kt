package dev.drosh.linux

import dev.drosh.domain.terminal.SetupPreferences

/**
 * The non-secret account values, as the environment `setup.sh` reads inside
 * the guest. `IRIS_USERNAME` is still sent for a rootfs whose script predates
 * the rename; the new script prefers `DROSH_USERNAME`.
 *
 * The password is deliberately absent. chroot-ng receives `-E` entries on its
 * argv, so putting a secret there would expose it to host process inspection.
 */
internal fun SetupPreferences.guestAccountEnvironment(): Map<String, String> = mapOf(
    "DROSH_USERNAME" to userName,
    "DROSH_UID" to userId.toString(),
    "DROSH_GID" to groupId.toString(),
    "IRIS_USERNAME" to userName,
)

/**
 * A shell assignment prepended to the script on stdin. `bash -s` evaluates it
 * in the same shell as setup.sh, so no export and no argv entry is needed.
 * Single-quote escaping keeps `$`, backticks, quotes and spaces inert.
 */
internal fun SetupPreferences.guestPasswordAssignment(): String =
    "DROSH_PASSWORD=${password.shellLiteral()}\n"

private fun String.shellLiteral(): String = "'${replace("'", "'\\''")}'"
