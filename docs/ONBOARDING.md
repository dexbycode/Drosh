# Onboarding — Phases 2 and 3

Phase 1 kept the two-screen flow and made sudo work in an app-owned guest.
Phase 2 moves the rootfs from a Kotlin, Ubuntu-only downloader to a Rust
component driven by distro manifests, and leaves the account and sudo outcome
exactly as Phase 1 left it. Phase 3 adds the install-time distro picker, with
the measured cost of each distro shown before the download.

## What the install does now

1. The welcome screen collects the account and the distro (Ubuntu by default).
2. `BootstrapStatePort.prepare()` receives both; `UbuntuBootstrap` resolves the
   chosen id through `RootfsInstaller.manifestFor(distroId)`, so an explicit
   choice is what gets installed and there is no silent fallback to Ubuntu.
3. `UbuntuBootstrap` stages the chroot-ng runtime from the APK (unchanged).
4. `RootfsInstaller` (the Rust component behind `libdrosh.so`) downloads the
   distro's archive over HTTPS, checks it against the manifest's SHA-256,
   extracts it into a staging tree and swaps it into place only when the tree
   contains the manifest's shell.
5. `setup.sh`, with the package-manager fragment for the distro prepended on
   stdin, provisions the account, sudo and the completion marker.

A run without a chosen distro installs the default (`ubuntu`), and the default
keeps the `filesDir/ubuntu/` directory Phase 1 used, so an installed guest is
found rather than downloaded again. Other distros get a directory named after
their id, and the marker's `distro=<id>` line is what `UbuntuBootstrap` reads on
the next launch: the terminal, backup and settings paths then resolve to the
guest that is actually on disk instead of assuming Ubuntu.

## The install-time picker (Phase 3)

The welcome screen shows three cards: **Ubuntu 24.04 LTS** (default),
**Debian 12 (bookworm)** and **Arch Linux ARM**. Each card carries the distro's
own logo (the existing Simple Icons vectors, tinted to the theme), the package
manager's command, the measured download size and the measured installed size.
Ubuntu is selected out of the box.

The picker reads `DistroManifest.CATALOG` in `:domain`. That catalog is the
display copy of the Rust manifests: same ids, same names, same measured byte
counts, plus the `isInstallable` flag the UI needs. A distro whose digest is
still a `PLACEHOLDER:` is shown but disabled — styled as unavailable, with a
lock glyph and the reason, not hidden. Its card cannot be selected, and
`SetupPreferences.distroProblem` rejects it before the button that starts the
install is enabled. The view model and the domain both refuse it independently,
so a restored or synthetic state cannot start a download the installer would
abort.

Selected is never colour alone: the border thickens from 1 dp to 2 dp, the
surface tints, a check mark appears and the word "Selected" is written out. The
whole card is the touch target (minimum 92 dp tall), each card has a
content description naming the distro, package manager and both sizes, the rows
follow the layout direction (RTL-safe), and the trailing radio/lock mark changes
shape, not just colour.

### Measured sizes

The byte counts were measured on 2026-12-10 against the URLs in the manifests:

| Distro | Download | Installed | Installable |
| --- | --- | --- | --- |
| Ubuntu 24.04 LTS | 216,215,656 B (Content-Length; SHA-256 verified against the manifest) | 1,093,727,131 B (sum of archive member sizes) | yes |
| Debian 12 | 208,295,296 B (Content-Length) | unknown (`null`) | no — placeholder digest, and see below |
| Arch Linux ARM | 829,367,415 B (Content-Length) | 2,112,939,831 B (sum of archive member sizes) | no — placeholder digest |

A size that has not been measured is `null` in both manifests, and the card
says "installed size unknown" rather than inventing a number. "Installed" means
the bytes in the archive's files, not the block-rounded size on a particular
filesystem. The download sizes for Debian and Arch are snapshots of rolling
images; they are informational until a dated release and digest are pinned.

**Debian's archive is not a rootfs.** The manifest points at
`debian-12-genericcloud-arm64.tar.xz`, whose entire contents are a single
3,221,225,472-byte `disk.raw` image. Even with a digest it would not install a
guest through the current extractor, so enabling Debian also requires pointing
the manifest at a rootfs tarball. That is why its installed size stays `null`;
there is no extracted rootfs to measure.

## Distro manifests

A manifest is JSON, compiled into the library from `native/distros/`:

```json
{
  "id": "ubuntu",
  "displayName": "Ubuntu 24.04 LTS",
  "arch": "aarch64",
  "rootfsUrl": "https://cloud-images.ubuntu.com/releases/noble/release-20261213/ubuntu-24.04-server-cloudimg-arm64-root.tar.xz",
  "sha256": "218c75aedaab045cbde23e5c34dd0ec69751e241bf49925df86283d05a456c60",
  "archive": "tar.xz",
  "packageManager": "apt",
  "shell": "/bin/bash",
  "downloadBytes": 210312616,
  "installedBytes": 1068917654,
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

The URL must pin a dated release directory (`noble/release-20261213/`, not the
rolling `release/`). A rolling directory is republished at every point release,
so a recorded digest goes stale under it and the install fails its own checksum
after a several-hundred-megabyte download — the rootfs SHA-256 mismatch. When
rotating the pin, record the publisher's digest for that dated directory
(the `SHA256SUMS` entry beside the archive), its `Content-Length` as
`downloadBytes`, and the extracted regular-file bytes as `installedBytes`.

| Distro | URL verified | SHA-256 | Installable today |
| --- | --- | --- | --- |
| Ubuntu 24.04 LTS | `cloud-images.ubuntu.com`, pinned `noble/release-20261213` | recorded | yes |
| Debian 12 | `cloud.debian.org` rolling `latest` directory | **placeholder** — the directory is rolling and Debian publishes SHA512SUMS | no, by design |
| Arch Linux ARM | `archlinuxarm.org` rolling image | **placeholder** — ArchLinuxARM publishes an MD5 and a signature, not a SHA-256 | no, by design |

Enabling Debian or Arch is a reviewed manifest edit: pin a dated release and
record its published digest. For Debian, also replace the genericcloud disk
image URL with a rootfs tarball. Nothing else in the pipeline changes — the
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

- **On-device installs.** The Phase 2/3 gate in the plan is Ubuntu, then
  Debian, then Manjaro on a device. Only the Rust and Kotlin/JVM test suites ran
  here; no device build was produced (this checkout has no NDK, so the Android
  native build is CI-only).
- **Debian and Arch provisioning.** Their fragments exist and are tested for
  shape, but neither distro can be installed until its manifest has a recorded
  digest. Debian additionally needs a rootfs URL (see above).
- **The picker on a device.** Layout, TalkBack output and the disabled card
  state were reviewed in code and covered by the JVM tests; they have not been
  checked on a phone or with a screen reader.
- **Installed sizes after a real extraction.** The figures are the sum of the
  archives' member sizes. The filesystem's block rounding and metadata add a
  little, and a device that runs out of space mid-extract still fails the
  install after the download.

