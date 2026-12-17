# Modifier Key Row (MKR) Rewrite Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Move the whole extra-key row out of Kotlin and into `native/`, so the catalog, the sticky-modifier machine and the key-to-bytes resolution are one language and one set of rules. Kotlin keeps only the drawing, the gestures and the transport write.

**Architecture:** `native/src/keys/` owns the row as data plus policy: the catalog (which keys, in which groups, with which labels and styles), the per-session sticky modifiers (Ctrl, Alt, Shift) and the press resolution that turns a key id and a gesture into bytes through the session's own encoder. A thin JNI surface exposes it as `NativeKeyRow`. Kotlin gets a pure-Kotlin port (`:domain`) implemented in `:terminal`, and `:ui` renders the catalog. The live bar is never editable: reordering happens in a dedicated settings editor and is persisted as TOML.

**Tech Stack:** Rust 2021, `serde`/`serde_json` (already present), JNI 0.21, Ghostty VT encoder. Kotlin: Compose, `kotlinx.serialization` (already present in `:domain`, `:terminal`, `:ui`), existing TOML settings store.

**Spec:** This plan is the spec. The enforced boundaries are `docs/ARCHITECTURE.md` §2, §2.1, §3 and §4.2.

## Decisions

| Decision | Value |
|---|---|
| Modifiers | `Ctrl`, `Alt`, `Shift` (bitmask, not booleans) |
| Gestures | `Tap` = arm/disarm, `LongPress` = lock. **No combo popup.** |
| Sticky state | Per session, inside the Rust `Session`; cleared when the session drops |
| Byte production | Rust (the engine's encoder) |
| Byte destination | Kotlin (the focused pane's writer; PTY today, SSH transport later) |
| Layout persistence | TOML `[input.keyrow]`, written by Kotlin, validated by Rust |
| Row editing | Dedicated settings editor with drag-and-drop; the live bar is never editable |

## Global Constraints

- Crate root is `native/`. Test with `cd native && cargo test --no-default-features`.
- **Verification is Rust-only.** No Kotlin/Gradle test suite is a gate for this work, and no new Kotlin tests are added. Rust unit tests are the only automated verification. Kotlin is verified by the Gradle build (it compiles) and the device checklist at the end of this document. Existing Kotlin input tests are deleted with the classes they test.
- Host tests must not need the engine. Everything that touches `ghostty`, PTY or JNI stays behind `#[cfg(feature = "engine")]`, except `jni/`, which is engine-only by construction.
- No new dependency: the Rust half uses `serde`/`serde_json` already in the crate; the Kotlin half uses `kotlinx.serialization`, already in `:domain`, `:terminal` and `:ui`.
- No file over 700 lines; `native/src/jni/*.rs` stays at or under 120 lines (`docs/ARCHITECTURE.md` §5).
- `unsafe` only where it already is: the engine bindings and `native/src/jni/`.
- Every Kotlin `external fun` has a matching Rust `Java_...` export (`tools/check-jni-symbols.py`).
- Comments in English and they say *why*, not *what*.
- Test names are sentences that state the rule, e.g. `a_duplicate_slug_keeps_the_first_group_position`.
- Nothing in `android/` is deleted until the new row renders and types on a device.

## Review Focus

- A sticky modifier survives a session switch or leaks between two panes.
- A layout with an unknown or duplicated slug throws away the whole row instead of the bad entry.
- Long-press locks, but a tap on a locked key leaves it armed and the highlight lies.
- `Ctrl` armed and a character typed on the soft keyboard sends the character, not the control byte.
- A removed modifier stays armed invisibly and fires on the next key in another session.
- The row writes bytes to a pane the user is no longer looking at.
- The editor persists a layout Rust rejected, so the next launch shows something the user never chose.

## Ownership

| Concern | Owner | Why |
|---|---|---|
| Catalog: keys, slugs, labels, kinds, styles, groups, repeat | Rust (`native/src/keys/`) | one source of truth; validation and migration in one place |
| Sticky modifiers | Rust, per session | panes cannot poison each other; state dies with the session |
| Press resolution and sticky consumption | Rust | policy; the encoder is already there |
| Bytes | Rust (the engine's encoder) | kitty and DECCKM are the terminal's rules |
| Where bytes go | Kotlin | the session owns its transport; SSH can be fixed later |
| Pixels, gestures, animation, a11y, haptics | Kotlin (`:ui`) | platform work |
| Persistence (settings.toml, backup) | Kotlin (`:data`) | file ownership |
| Layout validation | Rust | corrupt TOML degrades to a known-good catalog |

---

### Task 1: The Rust model, catalog and sticky machine

**Files:**
- Create: `native/src/keys/mod.rs`
- Create: `native/src/keys/catalog.rs`
- Create: `native/src/keys/modifiers.rs`
- Create: `native/src/keys/press.rs`
- Modify: `native/src/lib.rs` (add `pub mod keys;`, engine-independent)

- [x] Define `Modifier` (`Ctrl`, `Alt`, `Shift`) and `Modifiers(u8)` with `contains`, `insert`, `remove`, `union`; no duplicated ctrl/alt code paths.
- [x] Define `Sticky { Off, Armed, Locked }` and a `StickySet` holding one per modifier; implement `tap`, `lock`, `clear` and `consume` exactly as the table below.
- [x] Test the full transition table: three states by three events, plus that `consume` on a locked modifier returns `true` and leaves it locked.
- [x] Define `KeyKind` (`Modifier`, `Text`, `Nav`, `Function`), `KeyStyle` (`Default`, `Modifier`, `Function`) and `KeySpec { id, slug, label, kind, style, repeatable }`.
- [x] Define `KeyRowCatalog { schema, keys, groups, repeat }` with `serde::Serialize`, and the default layout: `Esc · Ctrl · Alt · Shift · Tab | ← ↓ ↑ → | Home End PgUp PgDn | BkSPC Enter Space | F1…F12`.
- [x] Pin the identity rules with tests: ids are unique and ascend in table order, slugs are unique, every id in `groups` resolves, and new keys may only be appended (a test that asserts the full id list so a renumber is a failure).
- [x] Implement `apply_layout(request: LayoutRequest) -> Result<KeyRowCatalog, LayoutError>`: unknown slug dropped with a warning, duplicate slug keeps the first, empty group dropped, an empty layout rejected, group count and key count limited, unknown schema rejected.
- [x] Test `apply_layout` for every rule, including a layout that differs from the default only by order, and a round-trip through JSON.
- [x] Define `Gesture { Tap, LongPress }`, `Resolved { Modifier { .. }, Key { key, mods } }` and the `KeyEncoder` trait.
- [x] Implement `resolve(catalog, sticky, key_id, gesture) -> Resolved` as a pure function: a modifier key updates `StickySet` and produces no bytes; any other key ORs the armed modifiers, consumes them, and returns the key.
- [x] Test the resolution table: arm then type; arm then lock; lock then type twice; two modifiers armed at once; a tap on a locked modifier.

**Verification:** `cd native && cargo test --no-default-features`.

### Task 2: The JNI surface and the session's sticky state

**Files:**
- Create: `native/src/keys/dispatch.rs` (`#[cfg(feature = "engine")]`)
- Create: `native/src/jni/keys.rs` (≤120 lines)
- Modify: `native/src/session.rs` (hold a `StickySet`; add the layout snapshot read)
- Modify: `native/src/jni/mod.rs` (add `pub mod keys;`)
- Modify: `native/src/jni/input.rs` (fold sticky into `encodeWriteKey`)
- Modify: `native/src/lib.rs`

- [x] Add `KeyRowState` to `Session`: a `StickySet` that the encoder paths share.
- [x] Move the Android-key-code-to-`GhosttyKey` mapping out of Kotlin's `InputDispatcher` into `keys/dispatch.rs`; map `Nav` and `Function` directly to the engine's key enum.
- [x] Implement `encode_resolved(session, resolved, out) -> usize`: `Modifier` yields zero bytes; `Text` uses `KEY_UNIDENTIFIED` with the character and modifiers; `Nav`/`Function` use the key enum. The engine decides the wire format.
- [x] Make `encodeWriteKey` apply the session's sticky modifiers to `metaState` and consume them, so a physical key press uses and clears the row's state in one crossing.
- [x] Store the active catalog behind `RwLock<Arc<KeyRowCatalog>>`; `apply_layout` swaps the `Arc`, the encode paths clone it and release the lock before taking the session lock. Document the order: catalog read, then session lock; never the reverse.
- [x] Add `NativeKeyRow`: `nativeCatalog`, `nativeApplyLayout`, `nativePress`, `nativeText`, `nativeModifiers`, `nativeResetModifiers`. Handles are validated; no `unwrap` or panic crosses the boundary.
- [x] `nativePress` encodes into the caller's `ByteArray` and returns the length; it does not write. `nativeText` writes raw UTF-8 when no modifier is armed, and encodes through the engine with the armed modifiers when one is (newline to carriage return as today), consuming them.
- [x] Keep `nativePress` and `nativeText` from holding the session lock while touching JVM memory; encode under the lock, copy out after.
- [x] Bound the output buffers: a key sequence is capped at the existing 256-byte ceiling; a refused sequence returns a negative code rather than a partial write.

**Verification:** `cargo test --no-default-features`; `python3 tools/check-jni-symbols.py`; native CI build (`native.yml`).

### Task 3: The domain port and the live row

**Files:**
- Create: `android/domain/src/main/kotlin/dev/drosh/domain/input/keyrow/KeyRowCatalog.kt`
- Create: `android/domain/src/main/kotlin/dev/drosh/domain/input/keyrow/KeyRowPort.kt`
- Delete: `android/domain/src/main/kotlin/dev/drosh/domain/input/ExtraKey.kt`
- Delete: `android/domain/src/main/kotlin/dev/drosh/domain/input/ExtraKeyBarLayout.kt`
- Delete: `android/domain/src/main/kotlin/dev/drosh/domain/input/InputIntent.kt`
- Delete: `android/domain/src/main/kotlin/dev/drosh/domain/input/StickyModifierState.kt`
- Delete: `android/domain/src/main/kotlin/dev/drosh/domain/input/SendKeyIntentUseCase.kt`
- Create: `android/terminal/src/main/kotlin/dev/drosh/terminal/engine/native/NativeKeyRow.kt`
- Create: `android/terminal/src/main/kotlin/dev/drosh/terminal/engine/input/KeyRowStateTracker.kt`
- Create: `android/terminal/src/main/kotlin/dev/drosh/terminal/session/input/TerminalKeyRow.kt`
- Modify: `android/terminal/src/main/kotlin/dev/drosh/terminal/session/TerminalSessionCoordinator.kt` (reset modifiers across panes)
- Delete: `android/terminal/src/main/kotlin/dev/drosh/terminal/session/ExtraKeyState.kt`
- Delete: `android/terminal/src/main/kotlin/dev/drosh/terminal/session/input/InputDispatcher.kt`
- Delete: `android/terminal/src/main/kotlin/dev/drosh/terminal/session/input/InputModifiers.kt`
- Delete: `android/terminal/src/main/kotlin/dev/drosh/terminal/session/input/SessionWriter.kt`
- Delete: `android/terminal/src/main/kotlin/dev/drosh/terminal/session/input/TerminalWriter.kt`
- Delete: `android/terminal/src/main/kotlin/dev/drosh/terminal/session/input/TerminalSendKeyIntentUseCase.kt`
- Delete: `android/terminal/src/main/kotlin/dev/drosh/terminal/engine/input/ExtraKeysView.kt`
- Create: `android/ui/src/main/kotlin/dev/drosh/ui/input/ModifierKeyRow.kt`
- Create: `android/ui/src/main/kotlin/dev/drosh/ui/input/KeyCap.kt`
- Modify: `android/ui/src/main/kotlin/dev/drosh/ui/input/InputBarViewModel.kt`
- Delete: `android/ui/src/main/kotlin/dev/drosh/ui/input/FlatKeyBar.kt`
- Delete: `android/ui/src/main/kotlin/dev/drosh/ui/input/ModifierPopup.kt`
- Modify: `android/features/terminal/src/main/kotlin/dev/drosh/feature/terminal/TerminalReadyScreen.kt`
- Modify: `android/data/src/main/kotlin/dev/drosh/data/di/TerminalInputModule.kt`
- Modify: `android/data/src/main/kotlin/dev/drosh/data/di/BindingsModule.kt`

- [ ] Define the `@Serializable` catalog DTOs in `:domain` (`KeyRowCatalog`, `KeySpec`, `KeyKind`, `KeyStyle`, `RepeatSpec`) with a tolerant `fromJson` that rejects an unknown schema.
- [ ] Define `KeyRowPort`: `catalog: StateFlow<KeyRowCatalog>`, `modifiers: StateFlow<KeyModifiers>`, `press(keyId, gesture)`, `applyLayout(groups)`, `resetLayout()`, `refresh()`.
- [ ] Implement `NativeKeyRow` with the `NativeLibraries.ensureLoaded()` guard on every public call.
- [ ] Implement `KeyRowStateTracker` (engine half, JNI only): holds the last `modifiers` mask and refreshes it by handle. It knows no session type.
- [ ] Implement `TerminalKeyRow`: resolve the focused pane's handle, call `nativePress`, write the returned bytes through the pane; observe `focusedPane` and refresh; on `applyLayout` reset modifiers for every engine pane.
- [ ] Update `TerminalSurface.sendKey` to refresh the tracker after `encodeWriteKey` (the sticky state may have been consumed by a physical key).
- [ ] Rebuild the live row from the catalog: groups, dividers, edge fade, horizontal scroll; no hard-coded key list, no `ExtraKey`, no `InputIntent`.
- [ ] Implement `KeyCap` gestures: tap sends `Tap`; a modifier's long-press sends `LongPress`; non-modifier keys have no long-press. Repeat only when the catalog says `repeatable`, using the catalog's initial delay and period.
- [ ] Paint the three sticky states (off, armed, locked) from `modifiers`, and give every key `contentDescription`, `stateDescription`, `Role.Button`, and modifier `customActions` for lock/unlock.
- [ ] Shrink `InputBarViewModel` to visibility, hardware/IME presence and the catalog/modifiers flows; delete `onIntent`, `translateCtrlChar` and the `Ctrl+C` special case.
- [ ] Delete the Kotlin input tests that belong to the removed classes; add no replacement suite.

**Verification:** `cd android && ./gradlew :domain:compileDebugKotlin :terminal:compileDebugKotlin :ui:compileDebugKotlin :features:terminal:compileDebugKotlin` compiles; `./gradlew checkModuleBoundaries`; device checklist items 1–8.

### Task 4: TOML persistence for the layout

**Files:**
- Modify: `android/domain/src/main/kotlin/dev/drosh/domain/settings/DroshSettings.kt` (`InputSettings.keyRow`)
- Modify: `android/data/src/main/kotlin/dev/drosh/data/settings/toml/DroshSettingsToml.kt`
- Modify: `android/data/src/main/kotlin/dev/drosh/data/settings/toml/TomlSettingsStore.kt` (only if a key is missing)
- Modify: `android/data/src/main/kotlin/dev/drosh/data/backup/AppDataBackup.kt`
- Modify: `android/domain/src/main/kotlin/dev/drosh/domain/input/InputPreferencesRepository.kt`
- Modify: `android/data/src/main/kotlin/dev/drosh/data/input/SettingsInputPreferencesRepository.kt`
- Modify: `android/ui/src/main/kotlin/dev/drosh/ui/input/InputBarViewModel.kt`

- [ ] Add `KeyRowSettings(groups: List<List<String>>? = null, density: KeyRowDensity = Comfortable, style: KeyRowStyle = Flat, haptics: Boolean = true)` to `InputSettings`; `null` groups mean "the Rust default".
- [ ] Read and write `[input.keyrow]` in `DroshSettingsToml`: `groups` as an array of arrays of slugs, plus `density`, `style`, `haptics`, `schema`. Unknown style falls back to `flat`; unknown density falls back to `comfortable`.
- [ ] Carry the same fields through `AppDataBackup` so a restore brings the layout back; note the backup version bump in the commit message if the schema version moves.
- [ ] Expose `keyRowLayout`, `keyRowDensity`, `keyRowStyle`, `keyRowHaptics` flows and setters on `InputPreferencesRepository`.
- [ ] On start and whenever the persisted layout changes, apply it through `KeyRowPort.applyLayout`; persist only the canonical groups Rust returned.
- [ ] On a settings reload caused by an external TOML edit, re-apply the layout and do not write back (no loop).
- [ ] Delete the old `extra_keys_bar_visible` DataStore-only leftovers if any remain unused.

**Verification:** `./gradlew :data:compileDebugKotlin :ui:compileDebugKotlin`; device checklist item 9.

```toml
[input.keyrow]
schema = 1
density = "comfortable"   # comfortable | compact
style = "flat"            # v1 accepts flat; unknown falls back to flat
haptics = true
groups = [
  ["esc", "ctrl", "alt", "shift", "tab"],
  ["up", "left", "down", "right"],
  ["home", "end", "page_up", "page_down"],
  ["backspace", "enter", "space"],
  ["f1","f2","f3","f4","f5","f6","f7","f8","f9","f10","f11","f12"],
]
```

### Task 5: The editor (drag and drop)

**Files:**
- Create: `android/ui/src/main/kotlin/dev/drosh/ui/settings/keyrow/KeyRowEditorScreen.kt`
- Create: `android/ui/src/main/kotlin/dev/drosh/ui/settings/keyrow/KeyRowEditorViewModel.kt`
- Create: `android/ui/src/main/kotlin/dev/drosh/ui/settings/keyrow/KeyRowEditorState.kt` (pure list reducer)
- Modify: `android/ui/src/main/kotlin/dev/drosh/ui/settings/SettingsCategoryScreens.kt`
- Modify: `android/app/src/main/kotlin/dev/drosh/MainActivity.kt` (route)
- Modify: `android/ui/src/main/kotlin/dev/drosh/ui/settings/SettingsViewModel.kt` (only if the row needs a new state)

- [ ] Build the editor as a separate screen: live read-only preview on top, groups below, palette sheet for adding keys, "reset to default" at the bottom.
- [ ] Reorder within a group by dragging a dedicated handle (never the key body), with haptics on each position change; recompute the target index from the drag position.
- [ ] Reorder across groups through an accessible action menu ("move to group N"); do not implement cross-row dragging in v1.
- [ ] Add "remove" per key and "add" from the palette; the palette is the catalog's keys minus the keys already placed.
- [ ] Keep `KeyRowEditorState` a pure reducer over `List<List<String>>` (`moveWithin`, `moveToGroup`, `add`, `remove`, `reset`), fully dependent on Rust's `applyLayout` for validation.
- [ ] Apply each accepted change immediately through `KeyRowPort.applyLayout`, then persist the canonical result; no Save/Cancel.
- [ ] Expose TalkBack actions for move left/right, move to group and remove; the drag handle is not the only way to reorder.
- [ ] Wire the settings row "Extra key row" to the editor and register the route in `MainActivity`.

**Verification:** `./gradlew :ui:compileDebugKotlin :app:assembleDebug`; device checklist items 10–12.

### Task 6: Remove the old input path

**Files:**
- Delete: `android/terminal/src/test/kotlin/dev/drosh/terminal/session/input/InputDispatcherTest.kt`
- Delete: `android/terminal/src/test/kotlin/dev/drosh/terminal/session/input/InputDispatcherWriterTest.kt`
- Modify: `android/data/src/main/kotlin/dev/drosh/data/backup/AppDataBackup.kt` (if old keys remain)
- Modify: `android/domain/src/main/kotlin/dev/drosh/domain/input/SubmitRawByteUseCase.kt` (only if it has no remaining consumer)
- Modify: `android/data/src/main/kotlin/dev/drosh/data/input/TerminalSubmitRawByteUseCase.kt`
- Modify: `android/data/src/main/kotlin/dev/drosh/data/di/BindingsModule.kt`
- Modify: `docs/ARCHITECTURE.md`

- [ ] Delete the classes, tests and DI providers that no longer have a caller; confirm with a repository-wide search before each deletion.
- [ ] Remove `SubmitRawByteUseCase` and its binding if `InputBarViewModel` was its last consumer.
- [ ] Update the ARCHITECTURE boundary table and the JNI surface list so the enforced rules match the new tree.
- [ ] Grep for `ExtraKey`, `InputIntent`, `StickyModifierState`, `InputDispatcher`, `ExtraKeyState`, `FlatKeyBar`, `ModifierPopup` and confirm zero hits outside this plan.

**Verification:** `./gradlew checkModuleBoundaries`; `tools/check-fast.sh`; a full app build.

### Task 7: IME text through the row

**Files:**
- Modify: `android/terminal/src/main/kotlin/dev/drosh/terminal/engine/surface/TerminalSurface.kt` (`commitText`)
- Modify: `android/terminal/src/main/kotlin/dev/drosh/terminal/session/input/TerminalKeyRow.kt` (expose the text path)
- Modify: `android/ui/src/main/kotlin/dev/drosh/ui/input/InputBarViewModel.kt` (only if the tracker needs a nudge)

- [ ] Route `commitText` through `nativeText` instead of writing raw UTF-8, so an armed modifier applies to what the soft keyboard types.
- [ ] Keep the no-modifier path byte-identical to today: plain UTF-8 with newline replaced by carriage return.
- [ ] Refresh the modifier flow after the call; an armed Ctrl must clear from the row once consumed.
- [ ] Delete the Kotlin control-character table (`translateCtrlChar`) and the `Ctrl+C` special case if they survived Task 3.

**Verification:** `./gradlew :terminal:compileDebugKotlin`; device checklist items 2 and 6.

### Task 8: Styles and density

**Files:**
- Modify: `android/theme/src/main/kotlin/dev/drosh/theme/` (add `KeyRowTokens`)
- Modify: `android/ui/src/main/kotlin/dev/drosh/ui/input/ModifierKeyRow.kt`
- Modify: `android/ui/src/main/kotlin/dev/drosh/ui/input/KeyCap.kt`
- Modify: `android/ui/src/main/kotlin/dev/drosh/ui/settings/keyrow/KeyRowEditorScreen.kt` (density/haptics toggles)

- [ ] Define `KeyRowTokens`: bar height, key height, key min width, group gap, corner radius, sticky armed/locked washes; keep colours in the theme, not in Rust.
- [ ] Map `density` to the two token sets (`comfortable` 48/56 dp, `compact` 40/48 dp) and keep a 48 dp touch target when the visual key is smaller.
- [ ] Animate the sticky wash and the press feedback; respect the system animation scale.
- [ ] Accept `style = "flat"` and fall back to `flat` for anything else; leave `glass` documented but unimplemented.
- [ ] Add density and haptics controls to the editor (they persist through Task 4's settings).

**Verification:** `./gradlew :theme:compileDebugKotlin :ui:compileDebugKotlin`; device checklist items 13–14.

### Task 9: Documentation

**Files:**
- Create: `docs/KEYROW.md`
- Modify: `docs/ARCHITECTURE.md` (§2, §2.1, §4.2)
- Modify: `CHANGELOG.md`

- [ ] Write `docs/KEYROW.md`: ownership, catalog schema and slug-stability rule, the sticky transition table, gestures, the editor and its accessibility path, the TOML schema and validation/migration rules, style tokens, performance notes, the removal list, and the deferred ideas (`Fn` layer, user combos, per-key width/labels, glass style).
- [ ] Add `keys` to the ARCHITECTURE module table, `NativeKeyRow.kt` to the JNI surface list, and the row policy to the Rust/Kotlin ownership table.
- [ ] Add the user-facing entries to `CHANGELOG.md`.
- [ ] Cross-link this plan from `KEYROW.md` as the implementation record.

**Verification:** `tools/check-fast.sh`; read the rendered Markdown once.

---

## Sticky transition table (the contract)

| State | Tap | Long-press | Consume by another key |
|---|---|---|---|
| Off | Armed | Locked | — (false) |
| Armed | Off | Locked | Off (true) |
| Locked | Off | Locked | stays Locked (true) |

Modifier presses never consume another modifier. Armed bits are ORed into the encoder's modifiers. Only a press consumes; a release does not.

## JNI surface

| Function | Frequency | Contract |
|---|---|---|
| `nativeCatalog(): String` | once | initial catalog JSON |
| `nativeApplyLayout(json: String): String` | editing | validate, swap the `Arc`, return the canonical catalog |
| `nativePress(handle, keyId, gesture, out): Int` | row tap | resolve + encode; bytes into `out`, length returned |
| `nativeText(handle, text, out): Int` | IME | raw UTF-8 when no modifier is armed, engine-encoded when one is |
| `nativeModifiers(handle): Int` | UI | armed/locked bit mask |
| `nativeResetModifiers(handle)` | layout change, reset | clear the session's sticky set |

## Verification

**Automated (the only automated gate):**

```
cd native && cargo test --no-default-features
python3 tools/check-jni-symbols.py
```

**Build (compilation only, not tests):**

```
cd android && ./gradlew checkModuleBoundaries
cd android && ./gradlew assembleDebug
tools/check-fast.sh
```

**Device checklist (Kotlin behaviour is verified here):**

1. Row tap sends the key; `Esc`, `Tab`, arrows, `Home`/`End`, `PgUp`/`PgDn`, `Backspace`, `Enter`, `Space`, `F1`–`F12`.
2. `Ctrl` armed then a letter typed on the soft keyboard sends the control byte.
3. `Ctrl` armed then a physical key uses it once and clears the highlight.
4. Long-press `Ctrl` locks it; a tap clears the lock; the highlight matches each state.
5. `Ctrl` + `Alt` + `Shift` armed together; `Shift` + arrow selects in a shell prompt.
6. Arrows follow `DECCKM` in `vim`; a kitty-protocol program (`fish` with `kitten`) gets its form.
7. Two panes keep separate sticky state; switching panes changes the painted state.
8. Closing a session leaves no armed modifier behind.
9. An external TOML edit (a shell rewriting `settings.toml`) reloads the layout without a restart or a write-back loop.
10. Drag a key within its group; the change survives a restart.
11. Remove every key from a group; the group disappears; removing the last group is refused.
12. Reorder and add keys with TalkBack only.
13. `compact` density fits the row above the keyboard with a 48 dp touch target.
14. Haptics respect the toggle.
15. A backup and restore brings the custom layout back.

## Deferred

- `Fn` layer (a layer is a different concept from a sticky modifier).
- User-defined combos and the long-press popup (removed on purpose).
- Per-key width and custom labels.
- `glass` bar style.
- SSH input transport (the row leaves the write in Kotlin so this can be fixed at one point).
