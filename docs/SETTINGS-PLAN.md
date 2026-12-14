# Settings Rewrite Plan — Rust owns the model, Kotlin owns the screen

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make `native/` the single owner of Drosh's settings — the schema, the defaults, the TOML file, validation, migration, and the diff that reaches the engine. Kotlin keeps three jobs and loses the rest: it *declares* the native surface, it *renders* the screen, and it *applies* the settings that are Android's own (PIN lock, screenshot flag, locale). One setting is defined in one place, and every other artefact is generated from it or fails to build.

**Architecture:** A declarative field table in `native/src/config/` generates the typed `Settings` struct, the per-key setter, the schema descriptor, the migration functions, and the diff into the renderer's existing producer messages. `toml_edit` reads and *patches* the file, so a hand-edited comment survives an app write and an unknown key is reported rather than dropped. Kotlin's `:data` adapter becomes a thin shell over one JNI surface with eight verbs instead of eight setters per setting, and `:ui` builds its rows from generated key constants plus a schema descriptor that names the control, the group and the reload class.

**Spec:** this plan. It is bound by `docs/ARCHITECTURE.md` §2, §2.1, §3 and §4.2 — the JNI surface stays in `android/terminal/engine/native/`, boundary files stay at or under 120 lines, and no module gains an import the graph forbids.

**Tech Stack:** Rust 2021, `toml_edit` (new, the only new dependency), `serde`/`serde_json` (already present), JNI 0.21. Kotlin: Compose, `kotlinx.serialization` (already present), the existing `:data`/`:ui`/`:terminal` split.

## Decisions

| Decision | Value | Why |
|---|---|---|
| Who owns the schema | Rust (`native/src/config/schema.rs`) | The engine has to apply the values, so the file and the apply path must agree; two languages agreeing about a schema is a drift factory |
| File format | TOML, unchanged | Themes are already TOML, the guest shell edits the file, and the repo's whole settings story assumes it. Ghostty's `key = value` syntax is a different product's history, not a better format |
| Ghostty borrowings | semantics, not syntax: `config-file` includes, `?` optional paths, cycle detection as a diagnostic, accumulating diagnostics, explicit reload with per-option reload classes, `show-config`/`validate-config`/`explain-config` equivalents | These are the parts that make a hand-editable config trustworthy; the syntax is taste |
| TOML engine | `toml_edit` in Rust | Its whole reason to exist is preserving comments and formatting across edits, which is exactly the behaviour the current whole-file re-render destroys |
| Unknown key | diagnostic + preserved in the file | A typo today is silently ignored, which is the worst of the three options |
| Badly typed or out-of-range known key | diagnostic + default, or clamp, per field metadata | Today's `.coerceIn` calls are right in spirit; they just cannot say anything to the user |
| Write path | per-key patch, atomic rename, both copies | A whole-snapshot render clobbers a hand-edit made a second earlier; a patch keeps it |
| Watch | stays in Kotlin (`FileObserver`), self-write detection moves to Rust (content hash) | Watching is a platform concern; deciding *what changed* is not. Removes the 2 s mtime guess |
| Engine apply | one `apply(diff)` call, driven by schema reload classes | Today each setting is a `LaunchedEffect` and a JNI setter; ordering is implicit and untestable |
| Config vs state | split `settings.toml` from `state.toml`, in P2a | Pane geometry, the split fraction and "maximized" are window state, not configuration. They are also written on every drag, and a drag must not rewrite the file a user hand-edits |
| Android-only settings | same schema, applied by Kotlin, with a per-key `authority` | One schema, one UI, one truth — but the guest shell and the agent can write the file, and a lock timeout is not theirs to set |
| Authority | `File` \| `AppOnly` \| `Secret`, per field | Ghostty already ships this idea (`config-default-files` is documented, and a file value is discarded); Drosh needs it for a real reason, and can diagnose instead of silently ignoring |
| Kotlin type safety | generated `SettingsKeys.kt` (keys, defaults, ranges) + `settings-schema.json` asset; the typed snapshot is hand-written with a parity test | Compile-time keys without a 75-field generated data class nobody reads in review |
| Secrets | never in the file | The file lives inside the rootfs, world-readable. The PIN hash stays in encrypted prefs; the file carries only its length and timeout, and those are `AppOnly` |

## Why rewrite — the measured case

Not a preference: five parallel descriptions of one setting, and they already disagree.

| Fact | Evidence |
|---|---|
| One setting is written out five times: the model, the file's write half, the file's read half, the per-key façade, the engine handoff | `DroshSettings.kt:22-447`, `DroshSettingsToml.kt:37-158`, `DroshSettingsToml.kt:160-321`, `TomlSettingsRepository.kt:19-211`, `TerminalConfig.kt:27-56` |
| The cursor-blink default is three values | `500` in `DroshSettings.kt:89` and `TerminalSessionCoordinator.kt:2771`, `750` in `TerminalConfig.kt:37,59` |
| The bold-brightens default is two values, opposite | `true` in `DroshSettings.kt:106`, `false` in `TerminalConfig.kt:39` |
| The engine keeps a third default of its own | `native/src/session.rs:407-414` (`DEFAULT_SCROLLBACK_LINES`) |
| A typo in a hand-edit is silently ignored | `DroshSettingsToml.fromDocument` only reads keys it knows |
| One bad line abandons the whole file and falls back to the app's backup | `TomlSettingsStore.kt:204-235` |
| Every write re-renders the file from scratch, so a hand-written comment is gone | `TomlSettingsStore.kt:342-357` + `SETTINGS_FILE_HEADER` |
| "Did we write this ourselves?" is answered by a 2-second clock and an mtime comparison | `TomlSettingsStore.kt:158-187`, `:432` |
| The engine is told one setting at a time, from Compose effects | `GhosttyTerminalHost.kt:175-176`, `TerminalPaneBody.kt:279` |
| 26 legacy DataStore keys stay in the build as a one-time source | `TomlSettingsStore.kt:237-294`, `:441-465` |
| The per-key façade's own doc comment describes a system that no longer exists | `SettingsRepository.kt:5-18` |
| The settings ViewModel carries ~20 per-key flows *beside* the snapshot | `SettingsViewModel.kt:97-197` |
| The store and the file format have no tests at all — only the generic TOML reader does | `android/data/src/test` contains no settings test; the only coverage is `core/src/test/.../TomlDocumentTest.kt` |

The cost is not the line count. It is that adding one setting is a six-file edit, and every one of those six places is a chance to disagree silently — which is what already happened twice, in the two defaults above.

## What Ghostty does, verified against its source

Facts checked in `ghostty-org/ghostty` (`src/config/Config.zig`, `src/cli/*.zig`) and on `ghostty.org/docs/config`, not recalled:

- The config is a **typed struct whose doc comments are the documentation**. `ghostty +show-config --default --docs` prints a full annotated default config generated from the same source that parses it. Documentation cannot drift from behaviour because it is the same field.
- **Every config key is also a CLI flag**, generated from the field.
- **`config-file` is repeatable**, resolves relative to the including file, accepts `?path` for optional includes, and **detects cycles** — reporting a diagnostic and ignoring the file, rather than failing the load.
- **Diagnostics accumulate.** `Config` holds `_diagnostics` and `_replay_steps`; a bad key is recorded and the rest of the file still applies. Loading is partial by design.
- **Reload is an explicit action** (`reload_config`, `ctrl+shift+,`), and the docs say per option whether it can be reloaded at runtime. `+validate-config` exits non-zero on errors; `+explain-config` explains one option; `edit-config` opens the file.
- **Themes are config files** in a `themes/` directory, listed with `+list-themes`, and selectable by name.
- There is **no GUI config** today; a native GUI is planned *in addition to* the text file. Text is the source of truth.

What we take: the typed-field-with-doc idea, accumulating diagnostics, includes with `?` and cycle detection, reload classes, the show/validate/explain triad, themes as config files.

What we do not take: the flat `key = value` syntax (we have TOML and a theme format), the CLI (we are an app; the equivalents are UI actions and, later, a guest-side binary), and "no GUI" (our GUI is the reason most users never open the file — that is an advantage, not a compromise).

### The trust boundary Ghostty does not have

"Ghostty's config is a plain file too, so why is ours dangerous?" — because on a desktop the file's writer and the app's user are the same principal. The shell that can write `~/.config/ghostty/config.ghostty` is the user's own shell, in the user's own home, with the user's own privileges. Writing `keybind = ctrl+z=quit` from that shell is not privilege escalation; it is the user editing their config. And Ghostty has no lock screen to weaken.

Drosh's file sits inside a Linux rootfs that runs *other people's code*: the agent, `npm install`, a cloned repo's `make`, a downloaded script. That code can write `settings.toml` too. So the same sentence — "the file is the source of truth" — has a different meaning: the writer is no longer always the user. A file that can set `security.auto_lock = "never"` hands the app's lock screen to whatever ran last.

Ghostty already has the mechanism; it just needs it once. `config-default-files` is a documented config field, and its documentation says, in its own words: *"This is a CLI-only configuration. Setting this in a configuration file will have no effect. It is not an error, but it will not do anything."* `Config.zig` goes further and *resets the field to its default after file load* so a file value cannot survive. So "a key that exists in the schema and whose file value is discarded" is Ghostty's own idea, not an invention of this plan.

Where we differ, and why we can be better: Ghostty can afford silence because a human rarely hand-writes a CLI-only key. Our case is a person genuinely trying to set their lock timeout by hand, and silence there is a bug report. So `AppOnly` diagnoses instead of ignoring.

The rendering rule, chosen so the file cannot lie:

- An `AppOnly` key appears in the file **as a commented line, with its documentation** — `# auto_lock = "immediately"  # app-private; set it in Settings`.
- If a live `auto_lock = ...` is present, it is reported (`Diagnostic::AppPrivateKey`, warning) and **not applied**. The app's value stays whatever Settings set.
- `show-config` prints the live value with its source: `app-private`.
- The authoritative value lives in app-private storage, never in the rootfs. `Secret` keys (the PIN hash, API keys) are not in the document at all, commented or otherwise.

That keeps one schema, one UI, and one file the user reads — without handing the lock to the guest.

## Layers, after

```
settings.toml  (rootfs, primary)      state.toml   (rootfs, runtime state)
        │                                   │
        └──────────────┬────────────────────┘
                       ▼
        native/src/config/            ← schema, parse, validate, patch, migrate
          schema.rs     field table, defaults, ranges, reload class, control+group
          model.rs      typed Settings struct (generated from schema)
          toml_io.rs    read → DocumentMut, patch by key, atomic write
          diff.rs       Settings × Settings → Vec<ConfigMessage>
          generate/     schema descriptor JSON + Kotlin keys (build-time binary)
                       ▼
        native/src/jni/settings.rs    ← 8 verbs, ≤ 120 lines, no logic
                       ▼
        :terminal  NativeSettings.kt  ← the only Kotlin that says `external fun`
                       ▼
        :data  SettingsStoreAdapter   ← watch + platform apply + nothing else
                       ▼
        :domain  SettingsEngine (port)  SettingsSnapshot, SettingsSchema, Diagnostic
                       ▼
        :ui  SettingsScreen ← rows chosen by control kind from the schema
```

`SettingsEngine` is a `:domain` interface. `:terminal` implements it; `:app` binds it; `:data`'s adapter consumes it. That direction is what keeps `data → terminal` at zero rather than adding to the 22 known violations in `ARCHITECTURE.md` §3.1 — the composition root is the only place that knows both halves.

## The schema

One table entry per setting. Everything else is derived from it:

```rust
Setting {
    key: "terminal.cursor_blink_ms",
    ty: Int(0..=2000),
    default: 500,
    reload: Live,                 // Live | NextSession | Restart
    authority: File,              // File | AppOnly | Secret
    control: Control::Slider { step: 50, unit: "ms" },
    group: "Cursor",
    platforms: All,               // All | AndroidOnly
    doc: "How long the cursor takes to blink. Zero is steady.",
}
```

Generated from that: the struct field, `set(key, value)`, the schema JSON the UI reads, the Kotlin `object SettingsKeys` constants, the per-key validation and the message diff. Ranges live in the schema — today they are `const val`s on `TerminalSettings` and `coerceIn` calls in the reader; they become one attribute.

Field types cover exactly what the file holds today: `bool`, `int(range)`, `float(range)`, `enum(members)`, `string`, `path`, `color(hex)`, `duration_ms`, `list<string>`, `list<table>` (approval rules). A type that needs a new variant is a schema change with a test, not a special case in a reader.

Doc comments are written for the file: they become the commented defaults in `show-config`, the label fallback in the UI, and the text `explain` returns. Same sentence in all three places, because it is one string.

## File I/O and the write path

- **Read**: `toml_edit::DocumentMut` → the typed struct. Unknown keys produce `Diagnostic::UnknownKey { key, line }` and *stay in the document*. Ill-typed values produce `Diagnostic::BadType` and take the default. Out-of-range values clamp when the schema says `clamp`, otherwise the same diagnostic.
- **No parse failure is fatal.** A document that will not parse at all is the one case that falls back to the backup copy, and it says so — that is today's behaviour minus the silent part.
- **Write**: `set(key, value)` patches the live document in place, preserving every other byte including comments and blank lines. Then tmp + rename, primary then backup — the same two-copy rule as today, for the same reason (the rootfs may not be mounted).
- **Self-write detection**: Rust keeps a hash of the text it last wrote. The Kotlin watcher asks `reload()` on any event; the engine compares the file's hash with the one it remembers and returns "no change" if they match. No quiet window, no mtime comparison, and it is testable on the host.
- **Concurrent external edit**: because writes are patches, an edit made between our read and our write survives unless it touched the same key. When it touched the same key, the user's newest write wins and the other is reported as a diagnostic — a policy the plan tests explicitly.
- **Includes** (P6): `config-file = "?relative/path"`, resolved relative to the includer, cycles reported as a diagnostic, loaded after the defining file — Ghostty's semantics, documented the same way. This is what lets a theme be a config file and lets `state.toml` be included rather than special-cased.
- **Splitting state out**: `[session]` and `[meta]` move to `state.toml`. They are written far more often than config (every pane drag), they are not things a user hand-edits, and they are not things a theme can set.

## Diagnostics, provenance and reload classes

Three outputs from every load, not one:

1. `snapshot` — the typed values.
2. `diagnostics` — ordered list of `{ key, severity, message, line? }`, surfaced in the UI. Severity `Warning` keeps the file usable; `Error` means the value was not applied.
3. `provenance` — optional, computed on demand: for a key, the file it came from, its line, and whether it differs from the default. This is `explain-config`, and it is what makes "why is my font size 16?" answerable without opening a shell.

Reload class per field drives three things: whether a change is hot-applied, whether the UI badges the row "takes effect in a new terminal", and what a restart-diff is. Today that knowledge is nowhere — it is implicit in which `LaunchedEffect` happens to read which flow.

## JNI surface

Eight verbs, one file, no logic beyond marshalling and handle validation:

| Verb | Returns | Notes |
|---|---|---|
| `nativeSettingsLoad()` | `Long` handle | Synchronous, called from the store's constructor; ~4 KB file |
| `nativeSettingsSnapshot(handle)` | `String` JSON | The typed snapshot |
| `nativeSettingsSet(handle, key, valueJson)` | `String` JSON | Returns the new snapshot + diagnostics of that write |
| `nativeSettingsReset(handle, key)` | `String` JSON | `key = ""` for "all" |
| `nativeSettingsReload(handle)` | `String` JSON | Snapshot + diagnostics + changed keys, or "unchanged" |
| `nativeSettingsSchema()` | `String` JSON | Static; the build also emits it as an asset, so the UI usually reads the asset |
| `nativeSettingsValidate(handle)` | `String` JSON | `+validate-config` |
| `nativeSettingsShowConfig(handle, changesOnly)` | `String` | `+show-config`, with comments |
| `nativeSettingsApply(handle, target)` | `Int` | Loads the diff into a renderer/session; returns messages applied |

`nativeSetLigatures`, `nativeSetFont`, `nativeSetPalette`, `nativeSetCursor`, `nativeSetScrollback` are deleted once P3 lands: they exist to carry configuration, and configuration now has a transport. The setters that carry *runtime* facts — cursor position, selection, scroll offset, bell colour — stay exactly as they are.

**Sequencing constraint that has bitten this codebase before:** `System.loadLibrary("drosh")` happens in `:terminal`'s and `:linux`'s static initialisers, but the store is built in the app graph before any terminal exists (`MainActivity.attachBaseContext` reads settings). The binding must either load the library itself or the load must move to a shared initialiser; the plan makes this explicit in P1 rather than discovering it as a crash on a cold start.

## Kotlin side, after

- `:domain` — `SettingsEngine` (port), `SettingsSnapshot`, `SettingsSchema`, `Diagnostic`, `ReloadClass`. Pure Kotlin, no Android, no JSON annotations that leak into the model.
- `:terminal` — `NativeSettings.kt` (`external fun`s) + `NativeSettingsEngine` (JSON ↔ model, handle lifetime).
- `:data` — `TomlSettingsStore` shrinks to: construct the engine, `FileObserver` on both directories, apply the Android-only settings, expose `StateFlow`. All of `DroshSettingsToml`, `TomlDocument`, `SettingsPaths`' settings half, `StoredLocaleReader`, and the DataStore migration leave.
- `:ui` — `SettingsViewModel` drops to one `snapshot` flow, one `diagnostics` flow, one `externalChange` flow, `set(key, value)`, `reset(key)`, `reload()`, `validate()`. The twenty per-key flows and `SettingsRepository` go with the last consumer; `TomlSettingsRepository.kt` is deleted, not kept as a facade.
- Generated artefacts, checked in and drift-checked in CI: `android/domain/src/main/kotlin/dev/drosh/domain/settings/SettingsKeys.kt` (keys, defaults, ranges, enum members) and `android/app/src/main/assets/settings-schema.json` (labels, controls, groups, docs, reload classes).

`SettingsKeys.kt` is generated rather than reflected on purpose: a missing key should be a compile error, and Android pays for reflection in start-up time it does not have.

## UI: professional, not generic

The screen keeps its hand-designed components. What changes is where its *structure* comes from.

- **Rows stay hand-built.** A switch is `SettingsSwitchRow`, a slider is `SettingsSliderRow`; the schema names a control kind and the renderer picks one. An unknown control kind is a CI failure, not a silently missing row.
- **Categories come from the schema's groups**, ordered by the schema, labelled from resources keyed by the group. Adding a setting adds a row without touching a screen file.
- **Search.** A field at the top of Settings, over label + key + doc from the schema. This is the one thing every user of a large settings screen wants and the one thing Ghostty's command palette gives its users.
- **Show the file.** A "View config" sheet that renders `show-config` output read-only, with copy. It is the app admitting the file is the truth, and it turns every screenshot-worthy "where do I put this?" question into one tap.
- **Diagnostics are visible.** A single banner on Settings home ("2 settings could not be read — tap for details") opening a sheet of key, line, message. Never silent. Today a bad line silently swaps in the backup.
- **Restart badges.** Rows whose reload class is `NextSession` or `Restart` say so, in the row, before the user wonders why the toggle did nothing.
- **Per-row reset** plus "reset all", both with a preview of what changes. Cheap once defaults live in the schema; impossible today without a second table of defaults.
- **One semantics node per row**, with `stateDescription` on switches and sliders and a value text on sliders. The base rule is that this screen must be usable with TalkBack, which today's ~900-line component file has never been audited for.
- **Recomposition discipline.** The snapshot is one flow; a slider drag must not recompose sixty rows. Rows read a `derivedStateOf` selector for their own key, and the category list is keyed by key, not index. This is a real cost of moving from per-key flows to one snapshot, and it is paid in P4 where the rows move.

## Phases

Each phase lands on its own branch and its own PR. Nothing is deleted until the replacement is proven against the same file.

### P0 — Schema and TOML engine, host-tested, unwired
- [ ] `native/src/config/{schema,model,toml_io,diagnostic}.rs`; the field table covers every key the current Kotlin writer emits.
- [ ] Every field carries `authority`; `security.auto_lock`, `security.pin_length`, `security.block_screenshots`, `appearance.language`, `appearance.theme_mode` are `AppOnly`, and the PIN hash stays `Secret` (absent from the document, commented nowhere).
- [ ] `toml_edit` added to `Cargo.toml` with a comment saying why (comment-preserving patch writes), version pinned. No other dependency.
- [ ] Tests: round-trip a fixture corpus this phase introduces (all keys, the 22-colour palette, approval rules, a hand-commented file, a file with CRLF) — there is nothing to inherit, see the evidence table.
- [ ] Tests: an unknown key is a diagnostic *and survives a write*; a comment above one key survives a `set` of another; a range violation reports; an ill-typed value takes the default and reports; `show-config` output re-parses to the same snapshot.
- [ ] Tests: an `AppOnly` key written live in the file is diagnosed and not applied; the file renders that key commented, with its doc, and a write never uncomments it.
- [ ] Golden test: the file written on a fresh install is byte-identical to `show-config --default` output, so the file a user opens and the docs printed from the same table cannot diverge.
- [ ] Drift guard for the two defaults that already disagree: one test asserts `terminal.cursor_blink_ms` and `terminal.bold_brightens` have exactly one default in the tree, so the schema is the answer to "what is the default" and nothing else is.
- **Exit:** `cd native && cargo test --no-default-features` green. No Kotlin touched.

### P1 — The JNI seam, running in parallel
- [ ] `native/src/jni/settings.rs` (≤ 120 lines) + `NativeSettings.kt` + `NativeSettingsEngine`.
- [ ] `SettingsEngine` port in `:domain`; `:app` binds the native implementation.
- [ ] `tools/check-jni-symbols.py` covers the new declarations (it should already; prove it).
- [ ] Parity test corpus: for each of the current store's fixtures, native snapshot == Kotlin snapshot. This is the test that makes the cutover safe, and it is why the cutover is a separate phase.
- [ ] The library-load ordering question is settled here and documented in a comment at the load site.
- **Exit:** parity green; the app still runs on the Kotlin store.

### P2a — Split state out, cut the store over
- [ ] `state.toml` first, while the old store still runs: `[session]` and `[meta]` move out of `settings.toml` into `<rootfs>/home/.drosh/state.toml` (+ the app-private copy), with a one-shot migration that reads `[session]`/`[meta]` out of the existing `settings.toml` and removes them. `DataStorePaneLayoutRepository` keeps its interface and changes nothing above it.
- [ ] `TomlSettingsStore` becomes the adapter over the port. `DroshSettingsToml` and the store's legacy DataStore migration are deleted.
- [ ] `SettingsPaths` keeps the two `.drosh` directories — themes and background images use it — and only gains a second file name; it is not deleted.
- [ ] `core/toml/TomlDocument` **stays for now** — `ThemeToml` and `StoredLocaleReader` still read through it — and is deleted in P6 when themes become config files. Deleting it here would take the theme store down with it, which is the kind of collateral damage this phase order exists to avoid.
- [ ] Legacy DataStore values are carried over exactly once, in Kotlin, before the native store's first load (one release of grace, then the dependency and its 26 keys go).
- **Exit (P2a):** `./gradlew check` + `tools/check-fast.sh` green; a settings file with no `[session]` section, a populated `state.toml`, and the same arrangement on screen after an upgrade.

### P2b — Retire the per-key façade
- [ ] `SettingsRepository` and `TomlSettingsRepository` deleted; the last consumers (`MainActivity`, `TerminalSessionCoordinator`, `AgentLoop`, `ShellTool`, `TerminalViewModel`) move to the snapshot.
- [ ] `:data`'s settings use of `androidx.datastore` removed. The artifact stays: sessions, the grid layout, pinned sessions and the update channel still use it, and `irisShellDataStore` is shared.
- **Exit (P2b):** `./gradlew check` + `tools/check-fast.sh` green; `data → terminal` baseline unchanged at 22.

### P3 — One apply path
- [ ] `nativeSettingsApply` computes the diff and pushes it into the existing producer messages; `LaunchedEffect`-per-setting wiring is deleted.
- [ ] The five config-carrying setters are deleted. Runtime setters stay.
- [ ] Tests: a diff applies only changed fields; a failed apply leaves the previous config and reports; a reload of a file changed by a shell reaches the renderer without a screen recomposition.
- **Exit:** device shows a font size change with the settings screen closed.

### P4 — Generated keys and the schema-driven screen
- [ ] A `drosh-settings` bin emits `SettingsKeys.kt` + `settings-schema.json`; a Gradle task runs it; CI fails on a dirty tree after regeneration.
- [ ] `SettingsViewModel` reduced to the four flows and `set`/`reset`/`reload`/`validate`.
- [ ] Category screens driven by groups; every existing row preserved, with the control kind it already has.
- [ ] Search, per-row reset, "View config" sheet.
- **Exit:** adding a test-only setting touches the schema and nothing else.

### P5 — Diagnostics and provenance in the UI
- [ ] Banner + detail sheet; `explain` on long-press of a row ("set in settings.toml line 41, differs from default").
- [ ] Invalid-key and restart-required states designed, not improvised.
- [ ] The external-change prompt keeps working — it now comes from the engine's changed-keys report instead of a whole-snapshot inequality.
- **Exit:** a hand-broken line is visible in the app, and the rest of the settings still apply.

### P6 — Includes and themes as config files
- [ ] `config-file` with `?`, relative resolution, cycle diagnostics, load-after semantics — Ghostty's, documented as Ghostty documents it.
- [ ] A theme becomes a config file the settings file includes; the theme store writes those files.
- [ ] `state.toml` is included rather than special-cased, and the last `TomlDocument` user (themes, locale reader) moves to the Rust reader, which is what finally deletes `core/toml`.
- **Exit:** `theme = "dracula"` set from a shell changes the palette with no app involvement.

## Global constraints

- Crate root is `native/`. Host tests: `cd native && cargo test --no-default-features` (the engine's Android libraries cannot be linked on the build machine).
- Android root is `android/`. `./gradlew check`, `./gradlew spotlessCheck`, `./gradlew assembleDebug`.
- `tools/check-fast.sh` before every push; `python3 tools/check-jni-symbols.py` must pass — every `external fun` has an export.
- No file over 700 lines; `native/src/jni/*.rs` at or under 120 (`ARCHITECTURE.md` §5).
- One new dependency: `toml_edit`. Justified once, in `Cargo.toml`, in the same comment style as the pinned crates already there. Nothing else is added.
- Module boundaries (`ARCHITECTURE.md` §3) hold: the port lives in `:domain`, the JNI declaration in `:terminal`, the binding in `:app`. `data → terminal` stays at 22.
- Every behaviour change ships with a test that fails without it. Rust tests for the engine; one Kotlin test per adapter behaviour; a Gradle test for the generated-keys drift guard.
- Comments in English, saying *why*. Test names read as rules: `an_unknown_key_is_reported_and_survives_a_write`.

## Review focus

- A key the UI writes but the schema does not know: it must be a diagnostic, never a dropped value.
- A schema default changed in Rust while a UI seed (`stateIn(..., 500)`) still carries the old number — the exact bug this plan exists to kill, reintroduced by habit.
- A write during an external reload losing the external edit: whole-file render must be gone; the patch path tested against a concurrent edit.
- A slider drag writing once per frame; the coalescing has to survive the move, and now it also has to survive a patch.
- A failed `apply` leaving the engine on the new config while the file has the old one, or the reverse.
- `NaN`/`inf` in a float setting, and float formatting churn (`1` rewritten as `1.0` on every load).
- A PIN or an API key reaching the file, which lives in a world-readable rootfs.
- An `AppOnly` key taking effect because a code path read it from the document instead of from app-private storage.
- A cold start where the store is constructed before `System.loadLibrary`.
- `config-file` pointing outside the rootfs (`../..`), which is a way to read the host's files through the app.
- The settings screen recomposing sixty rows on one slider frame.

## Device checklist

- [ ] Cold start to a drawn terminal with settings loaded (no native-library ordering crash).
- [ ] Change every setting once; each takes effect in the class the schema claims.
- [ ] Edit `settings.toml` from the guest shell: value applies, app says so, and a comment written by hand is still there after the next app write.
- [ ] Write a typo key from the shell: app reports it, other settings still apply.
- [ ] Write `auto_lock = "never"` from the shell (and from an agent command): the lock does not change, and the app says why.
- [ ] Drag a pane, then read `settings.toml` in the shell: the file is untouched; `state.toml` changed.
- [ ] Truncate the file mid-write from the shell: app falls back to the backup and says so.
- [ ] Reset the rootfs: settings come back from the backup, and the first write restores the primary.
- [ ] TalkBack through the Settings screen: every row announces its state and its restart class.

## Decisions settled with the maintainer

1. **Android-only settings live in the same schema, applied by Kotlin.** Rust describes `security.block_screenshots`; Rust cannot set the window flag and does not pretend to. A second store reintroduces exactly the two-defaults drift this plan removes.
2. **A per-key `authority` keeps the file from carrying the lock.** The guest shell and the agent can write `settings.toml`, so `auto_lock`, `pin_length` and `block_screenshots` are `AppOnly`: documented in the file as comments, diagnosed when written live, applied from app-private storage. Ghostty's own `config-default-files` is the precedent; the diagnostic is the improvement.
3. **`state.toml` is split in P2a, first within the cutover,** not in P6. A pane drag must stop rewriting the file the user hand-edits, and the justification does not need `config-file` — it is a 14-key move with a one-shot migration.

## Still open

1. **Generated Kotlin keys (build-time codegen + checked-in output + CI drift check) or a runtime descriptor only?** Recommended: generate `SettingsKeys.kt` (keys, defaults, ranges) and the schema asset, hand-write the typed snapshot, and guard it with a parity test. A 75-field generated data class is not reviewable, and the parity test gives the same "the UI forgot a setting" guarantee.
2. **What `apply` targets.** The renderer and the sessions are created by Kotlin and owned by Rust; a diff has to reach whichever of them exist, and a session created after a change has to start from the current config rather than the file's. P3 needs a short design note before it starts, because "apply to live sessions, seed new ones" is the one place where this rewrite can be subtly wrong for a week.
2. **What `apply` targets.** The renderer and the sessions are created by Kotlin and owned by Rust; a diff has to reach whichever of them exist, and a session created after a change has to start from the current config rather than the file's. P3 needs a short design note before it starts, because "apply to live sessions, seed new ones" is the one place where this rewrite can be subtly wrong for a week.

## Next iteration, not this plan

- A guest-side binary (`drosh +validate-config`, `+show-config`) so the shell story matches Ghostty's. Free once the schema and the renderer live in one module, but it needs the rootfs packaging work.
- Moving `ThemeToml` onto the same reader. It becomes a one-line change in P6 rather than a parallel project.

