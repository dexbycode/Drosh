# Onboarding — Phase 2

Phase 1 kept the two-screen flow and made sudo work in an app-owned guest.
Phase 2 moves the rootfs from a Kotlin, Ubuntu-only downloader to a Rust
component driven by distro manifests, and leaves the account and sudo outcome
exactly as Phase 1 left it.

## What the install does now

1. `BootstrapStatePort.prepare()` receives the account and the requested distro.
2. `UbuntuBootstrap` stages the chroot-ng runtime from the APK (unchanged).
3. `RootfsInstaller` (the Rust component behind `libdrosh.so`) downloads the
   distro's archive over HTTPS, checks it against the manifest's SHA-256,
   extracts it into a staging tree and swaps it into place only when the tree
   contains the manifest's shell.
4. `setup.sh`, with the package-manager fragment for the distro prepended on
   stdin, provisions the account, sudo and the completion marker.

A distro the user has not chosen is the default (`ubuntu`), and the default
keeps the `filesDir/ubuntu/` directory Phase 1 used, so an installed guest is
found rather than downloaded again.

## Distro manifests

A manifest is JSON, compiled into the library from `native/distros/`:

```json
{
  "id": "ubuntu",
  "displayName": "Ubuntu 24.04 LTS",
  "arch": "aarch64",
  "rootfsUrl": "https://cloud-images.ubuntu.com/releases/24.04/release/ubuntu-24.04-server-cloudimg-arm64-root.tar.xz",
  "sha256": "b68ef0444ca56ce4f00ae7e8ccfb0c553ffbc92e4a1b14ed7dd8aa18c6d68652",
  "archive": "tar.xz",
  "packageManager": "apt",
  "shell": "/bin/bash",
  "repositories": ["deb http://ports.ubuntu.com/ubuntu-ports noble main ..."]
}
```

`arch` is checked and must be `aarch64`: chroot-ng runs AArch64 userlands only,
and an archive for another architecture would install a guest that cannot start
after a several-hundred-megabyte download.

### Checksums

A manifest may not carry an invented checksum. `sha256` is either 64 hex digits
or a string starting with `PLACEHOLDER:`, and a placeholder is refused **before**
the download — the install fails with `not-installable: …` and the manifest's
own note, which the setup log shows.

| Distro | URL verified | SHA-256 | Installable today |
| --- | --- | --- | --- |
| Ubuntu 24.04 LTS | `cloud-images.ubuntu.com`, the Phase 1 URL | recorded | yes |
| Debian 12 | `cloud.debian.org` rolling `latest` directory | **placeholder** — the directory is rolling and Debian publishes SHA512SUMS | no, by design |
| Arch Linux ARM | `archlinuxarm.org` rolling image | **placeholder** — ArchLinuxARM publishes an MD5 and a signature, not a SHA-256 | no, by design |

Enabling Debian or Arch is a reviewed manifest edit: pin a dated release and
record its published digest. Nothing else in the pipeline changes — the
fragments and the Kotlin wiring already exist.

## Provisioning fragments

`setup.sh` no longer names a package manager. It is one asset, and the two
facts that differ between distributions are a fragment prepended on stdin:

- `flavours/apt.sh` — Ubuntu and Debian: `/etc/apt/sources.list`,
  `apt-get update`, `apt-get install`;
- `flavours/pacman.sh` — Arch Linux ARM: `/etc/pacman.d/mirrorlist`,
  `pacman -Sy`, `pacman -S`.

Both define the same four names (`drosh_repository_file`,
`drosh_write_repositories`, `drosh_refresh_packages`, `drosh_ensure_package`);
a unit test fails if a fragment stops defining one, or if the shared body starts
naming a package manager again. The completion marker now records
`distro=<id>` alongside the version, timestamp and ABI.

## Account and credential lifetime (unchanged from Phase 1)

`SetupPreferences` is an in-memory value. The password is not written to
DataStore, Room, saved instance state, an Intent, or a log. It reaches the guest
on `setup.sh`'s stdin, not through chroot-ng's `-E` (which is host argv), and
`chpasswd` writes only the guest's normal `shadow` entry. No password or hash is
written to `/var/lib/drosh/session` or the completion marker. The distro id is
not a secret and outlives the account value in the process.

If Android kills the process, the password is gone; a sticky service restart
refuses to provision a default account when the guest is incomplete. A retry in
the same process retains the account until the install reaches Ready.

## Sudo and session identity (unchanged from Phase 1)

`setup.sh` creates (or reuses) the named non-root account, chooses free uid/gid
values when the requested ones are taken, writes the actual values to
`/var/lib/drosh/session`, and installs `/etc/sudoers.d/90-drosh`:

```text
<username> ALL=(ALL) NOPASSWD: ALL
```

**Phase 1 deliberately uses `NOPASSWD: ALL`.** The rootfs is an app-owned,
single-user guest, and a PAM password prompt is not a dependable interaction
under chroot-ng. The account still has a real password in `shadow`; NOPASSWD
only removes the second sudo prompt.

`ChrootNgRunner` reads the session record and starts the login shell with
`--fake-id <uid>:<gid> --setuid-root --setgid-root`. Setuid binaries such as
`sudo` can then elevate on exec. The Rust extractor preserves ordinary modes but
not setuid, so `setup.sh` restores the bits on `sudo`, `su` and `passwd` after
provisioning. A rootfs without the session record retains the legacy faked-root
behaviour.

## The native boundary

`native/src/rootfs/` owns download, SHA-256 and extraction; `native/src/distro.rs`
owns the manifests. The JNI entry points live in `native/src/jni/rootfs.rs` and
are declared once, in `dev.drosh.linux.native.NativeRootfsBindings`:

| Kotlin | Returns |
| --- | --- |
| `nativeDistroIds()` | every shipped distro id |
| `nativePackageManager(id)` | `"apt"`, `"pacman"`, or null for an unknown id |
| `nativeInstall(id, destination, sink)` | null on success, else a message |

A message is `cancelled`, `not-installable: <note>`, or the failure's own text.
Every entry point runs inside `catch_unwind`, so a bug in the installer becomes
a failed install with a message rather than a panic reaching ART.

Extraction rules (each has a Rust unit test): an entry path must be relative and
free of `..`; a path may not pass through a symlink; a symlink target that would
resolve above the rootfs is refused, while an absolute target (`/bin ->
/usr/bin`) is rewritten relative; files are opened with `O_NOFOLLOW`. The
destination is replaced only after the extracted tree contains the manifest's
shell.

## What is not verified

- **On-device installs.** The Phase 2 gate in the plan is Ubuntu, then Debian,
  then Manjaro on a device. Only the Rust and Kotlin test suites ran here; no
  device build was produced.
- **Debian and Arch provisioning.** Their fragments exist and are tested for
  shape, but neither distro can be installed until its manifest has a recorded
  digest.
- **Debian's archive layout.** The genericcloud image's top level was not
  inspected on this branch.
