package dev.drosh.linux

import dev.drosh.domain.terminal.PackageManager

/**
 * The guest's provisioning script, per package manager.
 *
 * Phase 1 shipped one `setup.sh` written for Ubuntu: it rewrote
 * `/etc/apt/sources.list`, installed `sudo` with `apt-get`, and knew that a
 * merged-usr image keeps `/bin` as a symlink. A Debian guest shares most of
 * that; an Arch guest shares none of the package-manager part. So the
 * distro-independent body is one asset, and the two package-manager facts are
 * a small fragment prepended to it — the same mechanism that carries the
 * password on stdin.
 *
 * The fragment defines what the body calls:
 *
 *  - `drosh_repository_file`  — the file the repository lines are written to;
 *  - `drosh_write_repositories` — writes them, replacing the rootfs's own;
 *  - `drosh_ensure_package <name>` — installs a tool the guest lacks;
 *  - `drosh_refresh_packages` — makes the manager's index current.
 *
 * Keeping the fragment tiny is the point: it is the only part of provisioning
 * that differs between distros, so it is the only part that needs a new test
 * when a distro is added.
 */
internal enum class ProvisioningFlavour(val fragmentAsset: String) {
    /** Ubuntu, Debian and the other apt distributions. */
    Apt("flavours/apt.sh"),

    /** Arch Linux ARM and the other pacman distributions. */
    Pacman("flavours/pacman.sh"),
    ;

    companion object {
        /**
         * The flavour for a package manager, or null for one this build has
         * no fragment for.
         *
         * Null rather than a default: provisioning an Arch guest with the apt
         * fragment would fail on the first `apt-get`, after the account
         * directory has already been created.
         */
        fun forPackageManager(manager: PackageManager): ProvisioningFlavour? =
            when (manager) {
                PackageManager.Apt -> Apt
                PackageManager.Pacman -> Pacman
            }
    }
}
