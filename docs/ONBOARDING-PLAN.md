# Drosh Onboarding — Redesign & Refactor Plan

_Status: draft. Decisions confirmed 2026-12-09. Base: `refactor/structure` (the
removal PR #122 was reverted/never merged; agent, SSH and editor stay)._

## 1. Goal

Take the existing 2-screen onboarding (`:ui/setup`) and turn it into a
distro-agnostic, sudo-correct installer:

- **2 screens** stay: Welcome + Install, but reworked (refactor, a11y, tests).
- **Non-root user + working sudo** — onboarding collects a username + password;
  the guest rootfs gets a real user with sudo configured, and the terminal
  session runs as that user.
- **Multi-distro:** Ubuntu (default) + Debian + Manjaro/Arch via a distro
  manifest system.
- **Rust component** in `native/` for download → verify → extract → provision,
  called from the Kotlin bootstrap instead of Ubuntu-only shell scripts.
- **Welcome feature grid keeps** terminal, agent, SSH, editor, panes, backup,
  Ubuntu bash, locales (features are retained).

## 2. Current state (read first)

- `android/ui/.../setup/`: `SetupFlowScreen` (2 pages), `WelcomeScreen` (358),
  `SetupScreen` (343), `SetupRecoveryScreen` (332), `SetupWizardViewModel`,
  `BootstrapViewModel`, `StepLabels`, `onboarding/components/WormPageIndicator`,
  `components/LiveLogCard`, `components/StepHistoryStack`.
- Domain: `ObserveFirstLaunchUseCase`, `SetupPreferences` (only `userName`,
  currently unused by UI), `ObserveBootstrapUseCase`,
  `TriggerBootstrapUseCase`, `BootstrapProgress`, `RootfsDownloadProgress`.
- Routing in `MainActivity`: `needsSetup -> "setup_flow"`, `"recovery"` route.
- Guest runtime: `android/linux/.../ChrootNgRunner` drives
  `assets/libchrootng.so` (currently **v1.2.0**; v1.6.0 bump is on the CI
  branch #121, not yet merged).
- Bootstrap is Ubuntu-specific today (rootfs download → extract → bash → marker).

## 3. Confirmed decisions

- Non-root user + sudo (onboarding collects username + password).
- Distros: Ubuntu + Debian + Manjaro/Arch (Ubuntu default).
- Rootfs download/verify/extract/provision in **Rust**.
- 2 screens; welcome grid keeps all current features.
- Module home: refactor inside `:ui/setup` (no new module boundary).
- `sudo` must actually work inside the guest (chroot-ng syscall emulation +
  rootfs sudoers/passwd).

## 4. Phases

### Phase 0 — land the in-flight PRs
- Merge #121 (CI redesign + chroot-ng v1.6.0 + spotless fix). This makes the
  base green and upgrades the guest runtime to v1.6.0 first.

### Phase 1 — Onboarding UI refactor + sudo step (`:ui/setup`, `:domain`,
`:linux`)
- Break `WelcomeScreen`/`SetupScreen`/`SetupRecoveryScreen` into
  `components/`; add accessibility semantics (Role, contentDescription), RTL
  safety, and Compose UI tests.
- Add a **user + password** collection step into the flow (still within the 2
  "pages" or as a small sub-step before Install — UX to confirm).
- Extend `SetupPreferences` (username, password) and persist securely; feed
  into the bootstrap.
- Bootstrap: provision a non-root user, `sudoers` entry, `passwd`, and set the
  terminal session to run as that user (`ChrootNgRunner` argv/`--setuid`).
- Keep pipeline otherwise intact; do not yet touch multi-distro.

### Phase 2 — Rust rootfs + distro manifests (`native/`, `:linux`, `:domain`)
- New `native` module (Rust): download-verify (checksum), extract (tar),
  distro provisioning.
- Distro manifest abstraction: for each distro — rootfs source URL, archive
  type, package manager, shell path, post-install steps.
- Initial manifests: Ubuntu, Debian, Manjaro/Arch.
- Kotlin bootstrap calls the Rust component (JNI boundary, CI-parity checked by
  `check-jni-symbols.py`).
- Replace Ubuntu-only shell provisioning with the manifest path.

**Status: implemented (2026-12-10), on-device gate not yet run.**

- `native/src/rootfs/` — download with throttled byte progress, SHA-256, safe
  tar extraction into a staging tree, swap into place only when the tree has
  the manifest's shell. `native/src/distro.rs` — the manifest model, compiled
  from `native/distros/{ubuntu,debian,arch}.json`.
- JNI: `NativeRootfsBindings` (`nativeDistroIds`, `nativePackageManager`,
  `nativeInstall`), every entry point inside `catch_unwind`. Message contract:
  `cancelled` / `not-installable: …` / the error text.
- Kotlin: `:domain` gains `DistroManifest` and `SetupPreferences.distroId`;
  `:linux` gains `RootfsInstaller` (a seam, so the pipeline is JVM-testable),
  `NativeRootfs`, and `ProvisioningFlavour`. `UbuntuBootstrap` no longer
  downloads, checksums or extracts; it calls the installer and prepends the
  package-manager fragment to `setup.sh`. OkHttp and the XZ decoder left
  `:linux` with the code that used them.
- Manifests: Ubuntu has a recorded digest; **Debian and Arch carry
  `PLACEHOLDER:` checksums and are refused before a download until a dated
  release is pinned.** No checksum was invented.
- Tests: Rust (`cargo test --no-default-features`) covers checksum mismatch,
  traversal / absolute / symlink-escape rejection, the missing-shell refusal,
  archive extraction, and manifest parsing; Kotlin covers the message contract,
  the fragment contract, the installer seam and the distro default.
- Not done: the gate below (Ubuntu → Debian → Manjaro on a device), and the
  distro picker UI that would let a user choose anything but the default.

### Phase 3 — Install-time distro picker (optional UX)
- Welcome/Install lets the user pick a distro (default Ubuntu); documented
  disk/time cost per distro before download.

**Status: implemented (2026-12-10), on-device gate not yet run.**

- `SetupPreferences.distroId` defaults to `ubuntu` and is validated against
  `DistroManifest.CATALOG`; an unknown id or a distro whose digest is a
  placeholder is rejected before the install button enables.
- `UbuntuBootstrap` resolves the chosen id through
  `RootfsInstaller.manifestFor(preferences)` (the Phase 2 code resolved the
  default unconditionally), installs into the id's directory, and reads
  `distro=<id>` from the completion marker on the next launch so the terminal,
  backup and settings paths follow the guest that is actually on disk.
- The picker is `:ui/setup/components/DistroPicker.kt`: logo, package manager,
  measured download and installed sizes, and an explicit unavailable state
  (lock + reason, not selectable). Selection uses border weight, tint, a check
  mark and the word "Selected", so it is not colour-only; cards are at least
  92 dp tall, carry a content description, and follow the layout direction.
- Sizes are in both manifests (`downloadBytes`, `installedBytes`). Ubuntu and
  Arch are measured; Debian's installed size stays `null` because its current
  archive is a `disk.raw` image rather than a rootfs.
- Tests: `:domain:test` (id validation, availability, catalog, sizes),
  `:linux:test` (chosen distro resolution, marker parsing), `:ui:test`
  (unavailable selection guard, size formatting).
- **Still open:** the on-device UX review, TalkBack pass, and enabling Debian
  or Arch once their manifests are pinned (Debian also needs a rootfs URL).

## 4b. chroot-ng multi-distro — confirmed feasible (2026-12-09)

Investigated `dexbycode/chroot-ng` (README, v1.6.0): chroot-ng is a
**distro-agnostic AArch64 userspace emulator** — it loads whatever AArch64
userland is in the rootfs (glibc/musl, static/dynamic, Go/Rust). There is no
chroot-ng-side "distro picker"; distro support is purely a provisioning
concern (rootfs source, extraction, user/sudo config, package manager).

- Non-root + setuid-root `su` is a documented usage
  (`--fake-id 1000:1000 --setuid-root --setgid-root ./rootfs /bin/su -`).
- Shadow-utils (useradd/passwd/su) work; audit-socket denial is mapped to
  `EPROTONOSUPPORT` so those tools proceed.
- Constraints: **AArch64 rootfs only**; requires SELinux `execmem`
  (`chroot-ng --probe` on device); fixed `/dev` whitelist; POSIX mq `ENOSYS`;
  project is early development (per-distro on-device testing needed).

→ The distro picker is not blocked by chroot-ng. All offered distros must be
  arm64 builds (Ubuntu/Debian arm64, Manjaro/Arch ARM).

## 5. Open technical questions (resolve in Phase 1/2)

- **Distro rootfs sources & sizes:** where Ubuntu/Debian/Manjaro rootfs
  archives come from (official cloud/minimal images vs our own builds), checksums.
- **Sudo mechanics in the guest:** how `su`/sudo authenticate under chroot-ng
  (PAM absence in minimal rootfs, `passwd` hashing, `sudoers` without a full
  PAM stack). May need a minimal `/etc/sudoers` + `shadow` setup, or `sudo -S`
  fallback.
- **Non-root default:** whether the shell *starts* as the new user or stays
  root with an easy `su - <user>`; user chose "non-root user + sudo", so
  default = run as the user, escalate via sudo.
- **Password storage:** store onboarding password only to write `shadow`/`passwd`
  during bootstrap (never persist plaintext in app prefs).

## 6. Gate for each phase

Phase 1: `./gradlew :ui:test` (or CI) green + on-device: create user, `sudo
whoami` works, terminal opens as the user.
Phase 2: JNI symbol parity + unit tests + on-device install of Ubuntu then
Debian then Manjaro.
Phase 3: distro picker UX review; the JVM tests and selection guards are in
place, the device/TalkBack pass is not.
