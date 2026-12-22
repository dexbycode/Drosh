# Drosh agent notes

## Branch and pull-request rules

These are not preferences. An agent that skips them leaves work nobody can find
or a `main` nobody can trust.

- **`main` is the only long-lived branch.** There is no `dev`, no `develop`, no
  release branch. Everything lands on `main` through a pull request.
- **One task, one branch, one PR.** Branch off current `main`, keep the branch
  alive for a day or two at most, open the PR early (draft is fine), and delete
  the branch when it merges. A branch that has been open for a week is a merge
  conflict waiting to happen and a review nobody can do.
- **Name the branch `type/short-slug`**, matching the commit type:
  `feat/terminal-split`, `fix/session-name`, `ci/workflow-redesign`,
  `docs/onboarding`, `chore/repo-cleanup`.
- **Never push directly to `main`.** No exceptions for "small fixes", docs, or
  CI files. A one-line change still goes through a PR so CI sees it.
- **Never force-push a branch someone else may be working on.** On your own
  branch, `--force-with-lease` only, and never over a commit you did not write.
- **The PR body says what changed, why, and what was verified.** Name the
  commands you ran and their results. "Builds" is not verification.
- **Merge only when CI is green.** If a job fails for a reason outside the
  branch, say so in the PR and link the run — do not merge past a red gate
  without recording why.
- **Squash-merge by default**, so `main` stays one commit per change and a
  revert is one click. Keep a merge commit only for an integration branch that
  carries many unrelated commits.
- **Delete the branch after merge**, on the remote and locally. Stale branches
  hide the real state of the repository.
- **Never commit generated or machine-local files**: agent chat logs,
  `graphify-out/`, screenshots, local SDK paths (`local.properties`), keystores
  or secrets. If one is already tracked, removing it is its own `chore(repo)`
  commit.
- **Long invisible work is not a branch.** If a change cannot land in a day or
  two, split it: land the seam, the tests, and the behaviour as separate PRs
  behind it. A three-week branch is the failure mode this rule exists to stop.

## Build and verify

- Android’s Gradle root is `android/`, not the repository root. Use its wrapper: `cd android && ./gradlew <task>`.
- JDK 17 is required. Common checks: `./gradlew check` (unit tests plus module boundaries), `./gradlew spotlessCheck`, and `./gradlew assembleDebug`.
- Focused Android tests: `./gradlew :<module>:test`, e.g. `:domain:test` or `:terminal:test`.
- A local Android SDK may be present at `/opt/android-sdk` (`android/local.properties` points at it); export `ANDROID_HOME=/opt/android-sdk` before Gradle. It carries `platforms;android-36` and `build-tools;36.0.0` but **no NDK**, so Rust/`aarch64-linux-android` builds still happen in CI only.
- Fast pre-push check (no SDK needed, ~20 s): `tools/check-fast.sh` — Kotlin layout, module imports, JNI symbol parity, whitespace/newline hygiene, `bash -n` on guest shell scripts. Use it before a Gradle round trip or a push.
- **Test rule:** every behaviour change ships with a test that fails without it. Prefer a focused unit test in the module you touched (`:domain:test`, `:linux:test`, …) over relying on CI. A change that only compiles is not verified: say what you ran and what you could not run, and never claim a build/test passed unless it did.
- CI also runs `python3 tools/check-kotlin-layout.py` from the repository root, then `python3 ../tools/check-module-imports.py` from `android/`, and `./gradlew checkModuleBoundaries test` from `android/`.
- Rust host tests must disable the default `engine` feature: `cd native && cargo test --no-default-features`. The engine links Android native libraries and is not host-testable.
- For Rust Android builds, follow `.github/workflows/native.yml`; it pins NDK r28c, targets `aarch64-linux-android`, and fetches/verifies the Ghostty VT library with `tools/fetch-ghostty-vt.sh`.

## Structure that affects changes

- This is an Android app plus one Rust crate. `android/app` is the composition root; `domain` is pure Kotlin; `data` owns persistence; `linux` owns the guest runtime; `terminal/engine` and `terminal/session` own the engine and session halves; `feature/*`, `designsystem`, and `core` have separate Gradle module boundaries. The app theme (`dev.drosh.designsystem.theme`) and shared resources live in `:designsystem`, and the TOML parser lives in `:data`. The enforced module graph lives in `android/build.gradle.kts` (`boundaryRules`).
- `native/` is a separate Cargo crate. Kotlin JNI declarations and Rust JNI exports must stay in sync; CI checks them with `python3 tools/check-jni-symbols.py`.
- When changing a Room entity/schema, preserve the migration history and update the exported schema under `android/data/schemas`; verify `DroshDatabase.IDENTITY_HASH` too. CI rejects uncommitted schema changes after building.
- The Android application version code uses Git history. Keep full history for builds, or supply `-PversionCode=<n>` when the checkout is shallow.

## Instruction sources

- `.opencode/opencode.json` loads `docs/AGENT.md` as OpenCode instructions. Consult it for the project’s broader collaboration and change-safety expectations; this file is the concise repo-specific command and architecture map.
