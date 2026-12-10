# Drosh agent notes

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

- This is an Android app plus one Rust crate. `android/app` is the composition root; `domain` is pure Kotlin; `data` owns persistence; `linux` owns the guest runtime; `terminal` owns terminal engine/session code; `features/*`, `ui`, `theme`, and `core` have separate Gradle module boundaries. See `docs/ARCHITECTURE.md` for the enforced module graph and Kotlin/Rust boundary.
- `native/` is a separate Cargo crate. Kotlin JNI declarations and Rust JNI exports must stay in sync; CI checks them with `python3 tools/check-jni-symbols.py`.
- When changing a Room entity/schema, preserve the migration history and update the exported schema under `android/data/schemas`; verify `DroshDatabase.IDENTITY_HASH` too. CI rejects uncommitted schema changes after building.
- The Android application version code uses Git history. Keep full history for builds, or supply `-PversionCode=<n>` when the checkout is shallow.

## Instruction sources

- `.opencode/opencode.json` loads `docs/AGENT.md` as OpenCode instructions. Consult it for the project’s broader collaboration and change-safety expectations; this file is the concise repo-specific command and architecture map.
- `docs/ARCHITECTURE.md` is normative for module boundaries and naming; the Gradle build enforces its import rules.
