# The modifier key row

The row of keys above the keyboard — Esc, Ctrl, the arrows, the function keys —
lives in Rust. This document is the record of that: what each side owns, the
catalog it is built from, the sticky-modifier rules, how it is edited and
stored, and what was removed. The implementation record is
[`KEYROW-PLAN.md`](KEYROW-PLAN.md).

## Ownership

| Concern | Owner | Why |
|---|---|---|
| The catalog: keys, slugs, labels, kinds, styles, groups, repeat | Rust (`native/src/keys/`) | one source of truth; validation and migration in one place |
| Sticky modifiers (Ctrl, Alt, Shift) | Rust, per `Session` | panes cannot poison each other; state dies with the session |
| Press resolution and sticky consumption | Rust | policy; the encoder is already there |
| The bytes | Rust, through the engine's encoder | kitty and `DECCKM` are the terminal's rules |
| Where the bytes go | Kotlin (`:terminal`) | the session owns its transport |
| Pixels, gestures, animation, accessibility, haptics | Kotlin (`:ui`) | platform work |
| Persistence (`settings.toml`, backup) | Kotlin (`:data`) | file ownership |
| Layout validation | Rust | a corrupt file degrades to a known-good catalog |

The live bar is read-only. Reordering happens on its own settings screen.

## The catalog

`native/src/keys/catalog.rs` defines the catalog and its default. A catalog is:

```
{ schema: 1,
  keys: [ { id, slug, label, kind, style, repeatable, text? }, ... ],
  groups: [ [id, ...], ... ],
  repeat: { initial_delay_ms, period_ms } }
```

- `keys` is the palette — every key the row can show. It does not change with a
  stored layout.
- `groups` is the arrangement, as key ids.
- `kind` is `modifier`, `text`, `nav` or `function`; `style` is `default`,
  `modifier` or `function`. A `text` key carries the character it types in
  `text`, because the label a user reads ("Space") is not the character sent.

### The slug-stability rule

A key's **slug** is its identity across the boundary and in `settings.toml`. An
**id** is its identity inside one catalog build. The rule:

- ids ascend in table order and are **only ever appended to**. A test pins the
  full id list, so a renumber is a test failure, not a silent change.
- slugs are unique and never change meaning. A layout stored months ago names
  the same keys.

Stored layouts are groups of slugs, never ids, so renumbering cannot rewrite a
user's layout.

### Default groups

`Esc · Ctrl · Alt · Shift · Tab` · `↑ ← ↓ →` · `Home End PgUp PgDn` ·
`BkSPC Enter Space` · `F1…F12`.

## Sticky modifiers

Three modifiers, one machine, in `native/src/keys/modifiers.rs`. These are the
only transitions:

| State | Tap | Long-press | Consume by another key |
|---|---|---|---|
| Off | Armed | Locked | — (false) |
| Armed | Off | Locked | Off (true) |
| Locked | Off | Locked | stays Locked (true) |

A modifier press never consumes another modifier. Armed bits are ORed into the
encoder's modifiers. An Armed modifier is spent by the next key; a Locked one
survives every key until it is tapped off. Only a press consumes; a release does
not.

### Gestures

| Gesture | Modifier | Any other key |
|---|---|---|
| Tap | arm / disarm (Off→Armed→Off) | press |
| Long-press | lock | (no separate meaning) |

## Resolution and bytes

`native/src/keys/press.rs` resolves a press into either a modifier change (no
bytes) or a key with the armed modifiers (`Resolved::Key { key, mods }`). It is
pure and host-tested. `native/src/keys/dispatch.rs` turns that into bytes through
the session's own encoder: a `text` key is `KEY_UNIDENTIFIED` with its character
and modifiers, a `nav`/`function` key is the engine's key enum. The engine
decides the wire format, so `DECCKM` and the kitty protocol are handled once.

A physical key goes through `encodeWriteKey`, which folds the session's sticky
modifiers into its meta state and consumes them in the same crossing — the row
and the keyboard share one state machine.

## The JNI surface

`native/src/jni/keys.rs` is the boundary; it holds no policy. The Kotlin side is
`engine/native/NativeKeyRow.kt`.

| Function | Frequency | Contract |
|---|---|---|
| `nativeCatalog(): String` | once | the catalog JSON |
| `nativeApplyLayout(json): String?` | editing | validate, swap the active catalog, return the canonical JSON or null |
| `nativePress(handle, keyId, gesture, out): Int` | row tap | resolve + encode; bytes into `out`, length returned |
| `nativeText(handle, text, out): Int` | IME | raw UTF-8 when no modifier is armed, engine-encoded when one is |
| `nativeModifiers(handle): Int` | UI | the paint mask: two bits per modifier, `00` off, `01` armed, `10` locked |
| `nativeResetModifiers(handle)` | layout change | clear the session's sticky set |

The active catalog is an `Arc` behind an `RwLock`. The order is fixed: the
catalog is snapshotted **before** the session lock is taken, never the reverse.
`nativePress` and `nativeText` encode under the session lock and copy out after
it is dropped, so JVM memory is never touched while holding it. A sequence is
capped at 256 bytes; a refusal is a negative code, never a partial write.

## The editor

The row is edited on `ui/settings/keyrow/KeyRowEditorScreen.kt`, reached from
Settings → Keyboard → "Extra key row". The live bar is never editable.

- A read-only preview sits on top, drawn by the same `ModifierKeyRow` as the
  live bar.
- Each group is a list; a key is reordered by dragging its **handle**, never its
  body. The target index is recomputed from the drag distance and the row
  height, with haptics on every position change.
- Keys move between groups through the accessible action menu ("Move to group
  N"); cross-row dragging is not implemented in v1.
- "Remove" drops a key; an empty group disappears; removing the last group is
  refused. A palette sheet adds catalog keys the row does not already place.
- Density and haptics are edited here too.

Every accepted change is sent to Rust at once and the canonical arrangement it
returns is what is shown and persisted. There is no Save button.

### Accessibility

Every key on the live bar is a button to TalkBack: `contentDescription`, a
`stateDescription` for a modifier ("off" / "armed for the next key" / "locked"),
and `customActions` to lock or unlock. In the editor, every key exposes "Move
up", "Move down", "Move to group N" and "Remove", so the drag handle is never
the only way to reorder — device checklist item 12 is done with TalkBack only.
The visual key may be smaller than its 48 dp touch target; the target does not
shrink with the row.

## Storage

Written by Kotlin in `settings.toml` under `[input.keyrow]`, validated by Rust:

```toml
[input.keyrow]
schema = 1
density = "comfortable"   # comfortable | compact
style = "flat"            # v1 accepts flat; anything else falls back to flat
haptics = true
groups = [["esc", "ctrl", "alt", "shift", "tab"], ["up", "left", "down", "right"], ["home", "end", "page_up", "page_down"], ["backspace", "enter", "space"], ["f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "f10", "f11", "f12"]]
```

`groups` is an array of arrays of slugs. The writer emits it on one line; the
reader is the same minimal TOML reader the rest of the file uses. `null` groups
(the section absent) mean "Rust's default", so an update that improves the
default row reaches a user who never edited it.

### Validation and migration

Rust is the only validator. `apply_layout` rejects an unknown `schema` whole,
drops an unknown slug with a warning, keeps the first of a duplicate slug, drops
an empty group, refuses an empty layout, and bounds the group and key counts.
Kotlin persists **only** the canonical arrangement Rust returned, so a layout
Rust refused is never written. On start, and whenever the file changes (a shell
editing it, a restore), the stored layout is re-applied; the editor is the only
writer, so reacting to the file cannot feed itself.

The backup carries the same fields (`keyrow_layout`, `keyrow_density`,
`keyrow_style`, `keyrow_haptics`), so a restore brings the layout back.

## Style tokens

`android/theme/.../KeyRowTokens.kt` holds the geometry: bar height, key height,
key min width, gaps, corner radius and the wash alphas. Colours stay in the
theme — an armed or locked wash is the accent at a token alpha. Two sets:

| Density | Bar | Key | Touch target |
|---|---|---|---|
| `comfortable` | 56 dp | 48 dp | 48 dp |
| `compact` | 48 dp | 40 dp | 48 dp |

`style` accepts `flat`; anything else falls back to flat. `glass` is documented
here and not implemented.

## Performance

The catalog is read once and swapped only on an edit. A press is one JNI
crossing: encode into a 256-byte stack buffer, drop the lock, copy the bytes
into the caller's array, and let Kotlin write them to the pane. No `String`
crosses for a physical key. The sticky mask is a single `Int`.

## Removal list

Deleted with the old row: `ExtraKey`, `ExtraKeyBarLayout`, `InputIntent`,
`StickyModifierState`, `SendKeyIntentUseCase`, `SubmitRawByteUseCase`,
`ExtraKeyState`, `InputDispatcher`, `InputModifiers`, `TerminalWriter`,
`SessionWriter`, `TerminalSendKeyIntentUseCase`, `ExtraKeysView`, `FlatKeyBar`,
`ModifierPopup`, and the two `InputDispatcher` test suites. `NativeInput.encode`
(the two-crossing key path) is unused by the row; a physical key uses
`encodeWriteKey`.

## Deferred

- An `Fn` layer — a layer is a different concept from a sticky modifier.
- User-defined combos and the long-press popup (removed on purpose).
- Per-key width and custom labels.
- The `glass` bar style.
- SSH input transport (the row leaves the write in Kotlin so this can be fixed
  at one point).
