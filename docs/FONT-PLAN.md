# Font Stack Plan: fallback, emoji, CJK, ligatures

> **For agentic workers:** this plan is written to be executed task by task.
> Use `docs/RENDERER-PLAN.md` for the shape of a task; the rules below are the
> ones this plan adds.

**Goal:** the terminal draws every character it is given — a CJK glyph from a
CJK face, an emoji as a colour picture, `!=` as one ligature — instead of
drawing nothing when the primary face has no glyph for a codepoint.

**Where we are:** `native/src/font/mod.rs` holds one face, set once from
Android (`set_font`). The draw path (`renderer/glyphs.rs::write_cell`) turns a
cell's codepoint into a glyph id of that face. A codepoint the face lacks draws
empty. The shaper (`font/shaper/`) exists and is exercised by tests, but the
draw path does not call it, so no ligature reaches the screen. `ColorAtlas`
exists and the `Pass::ColorGlyphs` backend pass is a no-op.

**Shape we copy:** Ghostty. Each piece below names the Ghostty file it comes
from, so a disagreement is settled by reading their source.

| Drosh file (new) | Ghostty source | Job |
|---|---|---|
| `font/deferred.rs` | `font/DeferredFace.zig` | one face: bytes, collection index, load on first use |
| `font/group.rs` | `font/Groups.zig` | style → faces, plus the ordered fallback list |
| `font/discovery.rs` | `font/discovery.zig` | find faces on the system; here `/system/fonts`, not fontconfig |
| `font/codepoint_map.rs` | `font/CodepointMap.zig` | codepoint → face, learned once, negative answers cached |
| `font/presentation.rs` | `font/emoji.zig` | text vs emoji rendering, U+FE0E / U+FE0F |
| `font/shaper/run.rs` (grow) | `shaper/RunIterator.zig` | split a row where the face, style or cluster changes |

## Global Constraints

- Crate root is `native/`. Host checks: `cd native && cargo test --no-default-features`.
- Nothing in `font/` may know about the terminal, GL or JNI. It takes text and
  face bytes and returns glyph ids, advances and masks.
- No file over 700 lines. `unsafe` stays in `renderer/gl/` and `jni/`.
- Comments in English, and they say *why*.
- Test names are sentences: `a_cjk_cell_is_drawn_from_the_cjk_face`.
- A face is loaded lazily. A frame that needs no CJK must not pay for the CJK
  face — it is 16 MiB of mapping.
- Nothing is removed from the current draw path until the new one draws the
  same picture in a host test.

## Decided: the rasteriser is `swash`

`ab_glyph` reads outlines only, and it cannot open a face inside a collection
(`.ttc`) — Android's CJK and emoji fonts are collections. `swash` (`=0.2.10`)
reads outlines, embedded bitmaps, COLR layers and collections, which is the set
of jobs Ghostty gives FreeType. It replaced `ab_glyph` in Task 1; shaping stays
with `harfrust`.

---

### Task 1: A face is data, not a global

**Files:** create `native/src/font/deferred.rs`, modify `native/src/font/mod.rs`

**Produces:**
- `pub struct DeferredFace { bytes: Vec<u8>, index: u32 }` with
  `fn load(&self) -> Option<Face>`, `Face` holding the parsed collection entry.
- `FontBook` loses its global `FONT` singleton and becomes `Collection`, holding
  `primary: Face` and `fallback: Vec<DeferredFace>`.

**Why:** today every call in `glyphs.rs` goes through a `OnceLock` of one face.
A fallback list cannot be a lock: the face that covers a codepoint is found by
asking faces, and `&self` is what the draw path has.

**Test:** `a_collection_keeps_the_primary_face_first` and
`a_deferred_face_loads_once_and_only_when_asked`.

### Task 2: Which face covers which codepoint

**Files:** create `native/src/font/codepoint_map.rs`

**Produces:** `CodepointMap::face_for(&mut self, cp: u32) -> Option<FaceId>` —
asks the primary first, then the fallback list in order, then remembers the
answer, including "none". Answering "none" twice for the same codepoint must
not re-walk the list; a screen of tofu is the cost of not caching it.

**Test:** `a_codepoint_the_primary_lacks_is_found_in_the_fallback` and
`a_missing_codepoint_is_not_searched_twice`.

### Task 3: Find the fallback faces on Android

**Files:** create `native/src/font/discovery.rs`, modify `native/src/jni/font.rs`

**Design:** Android ships its fonts in `/system/fonts`, which the app can read.
Discovery reads a fixed, ordered name list and keeps the ones that exist:
`NotoSansCJK-Regular.ttc`, `NotoSansCJKJP-Regular.otf`,
`NotoColorEmoji.ttf`, `NotoSansSymbols2-Regular.ttf`,
`NotoSansArabic-Regular.ttf`, and so on. A file that is a collection is read
through its index, one entry per face. The app's own typeface stays primary.

**Why not fontconfig:** Ghostty uses it on Linux because there is no fixed
layout to read. Android has one, and pulling fontconfig into the NDK build buys
a C dependency for a directory listing.

**Test:** `discovery_keeps_the_names_it_knows_and_skips_the_rest`, with a
temporary directory of empty files standing in for `/system/fonts`.

### Task 4: Sprites are (face, glyph), not codepoint

**Files:** modify `native/src/renderer/glyphs.rs`

**Change:** `GlyphWriter`'s slot key becomes `GlyphKey { face: FaceId, glyph:
u32 }`, the atlas key with it, and `write_cell` asks the codepoint map for the
face before it asks for a glyph id. The baseline is computed from the face that
drew the cell, so a CJK glyph sits on the same line as the Latin text next to it.

**Review focus:** two faces can have the same glyph id. A key that forgets the
face draws U+4E00 with the shape of `A`. The test must pin that.

**Test:** `two_faces_with_the_same_glyph_id_get_two_sprites` and
`a_cjk_cell_is_drawn_from_the_cjk_face`.

### Task 5: Shaped runs, so ligatures reach the screen

**Files:** modify `native/src/font/shaper/run.rs`, `native/src/renderer/glyphs.rs`

**Change:** a row is turned into runs before it is drawn: a run breaks at a
style change, at a face change, and where the shaper's existing policy already
splits. Each run is shaped with `harfrust` (`liga` on, as `font/mod.rs` already
does), and the resulting glyphs are placed one per cell. A run whose glyph count
does not match its cell count is drawn unshaped, so a ligature can never slide a
line sideways.

**Why now:** the shaper exists and nothing calls it. A ligature is the visible
half of that gap; Arabic joining is the other half, and it comes free.

**Test:** `a_ligature_that_fits_its_cells_is_drawn_as_one_glyph` and
`a_run_that_does_not_fit_its_cells_is_drawn_cell_by_cell`.

### Task 6a: An emoji is a bitmap, not an outline

**Done.** `rasterize` asks for a colour bitmap strike, then a plain bitmap
strike, then an outline, and turns whichever it gets into a coverage mask. An
emoji face has no outlines at all, so asking for outlines drew an emoji cell as
nothing. The test uses `testdata/one-emoji.ttf`, a one-glyph subset that keeps
the bitmap table.

An emoji now draws as its silhouette. Colour is Task 6b.

### Task 6b: Colour glyphs

**Done (host-tested, not seen on a device).** `font::rasterize_image` answers
with `GlyphImage::Colour`, `GlyphWriter` packs it into `ColorAtlas`, the sprite's
`FLAG_COLOUR` bit says which atlas its rectangle is in, and the text pass binds
a second texture on sampler unit one with its own size uniform. `Pass::ColorGlyphs`
is gone: one draw, one sprite list, a branch per sprite in the shader.

**Files:** `native/src/renderer/glyphs.rs`, `native/src/renderer/cells.rs`,
`native/src/renderer/gl/passes.rs`, `native/src/renderer/shaders/`

**Change:** a glyph whose mask comes back as RGBA is packed into `ColorAtlas`
instead of `GrayAtlas`, the cell is written into a second sprite buffer, and
`Pass::ColorGlyphs` — which the backend currently answers with an empty report —
draws it with its own pipeline and sampler.

**Why it is its own task:** it needs a texture, a shader, a pass and a sprite
buffer that does not exist yet, and none of it can be checked without a device.
Landing it beside the font work would put an unverifiable GL change in the same
commit as a verified font one.

**Test:** a colour mask goes to the colour atlas, not the grey one (host, with
the same emoji fixture).

#### Design decisions for 6b (checked against Ghostty's `renderer/generic`)

1. **Two atlases, one sprite list.** Ghostty keeps a separate sprite list per
   pass. Here the sprite record already carries `flags`, so one bit says which
   atlas the rectangle is in and one buffer serves both. Reason: the row and
   damage machinery in `cells.rs` is per-row bookkeeping, and a second copy of
   it is a second place for a damaged row to be missed.
2. **The shader branches once per sprite, not per fragment.** The branch is on
   a flat varying, so every fragment of a quad takes the same path and the cost
   is one texture fetch either way. `cell_text.f.glsl` gains `uColorAtlas` and
   picks `texture(uColorAtlas, uv).rgba` when the flag is set, instead of
   tinting by the cell's colour (which would turn an emoji into a silhouette).
3. **The rasteriser answers with an enum, not an option.**
   `font::rasterize_image` returns `GlyphImage::Gray(GlyphMask)` or
   `GlyphImage::Colour(ColorMask)`; `rasterize` stays as the grey-only entry
   point so nothing that means "coverage" silently starts getting colour.
4. **`ColorAtlas` keys on `(face, glyph)`** like the grey one, and grows a
   `dirty_rows` in the same shape, so the two uploads are the same code path.
5. **The span of a colour glyph is the cell's own width** (usually two for an
   emoji): the shader's squeeze already fits a wide glyph to its columns, and a
   colour glyph is drawn from its own bitmap, not from the pen.

#### COLRv1: the emoji Android actually ships

`/system/fonts/NotoColorEmoji.ttf` on Android 15 is COLR **version 1**: a
`COLR`/`CPAL` pair over `glyf` outlines that are empty, and no `CBDT` strike.
`swash 0.2.10` paints COLR v0 and bitmap strikes, so it answered `None` for both
the picture and the mask, and an emoji cell drew nothing.

**Done:** `font/color_v1/` is our own painter. `skrifa 0.44` walks the paint
program and calls a `ColorPainter`; the painter applies transforms, keeps a clip
mask per pushed clip (a glyph or a box, intersected with the one below it), fills
with `zeno` into premultiplied RGBA layers, and merges a layer with its blend
mode (`Over`, `Plus`, `Multiply`, `Screen`, `Darken`, `Lighten`; anything else is
drawn as `Over`). Solid fills and the three gradients are supported. The result
is a `ColorMask`, so the rest of the pipeline — colour atlas, `FLAG_COLOUR`,
second sampler — is unchanged. Both crates were already in the lock file through
`swash`; they are now named dependencies.

Test: a real grinning face from the device font paints in more than four opaque
colours, and a text glyph of that font paints nothing. Both tests skip when the
machine has no colour font, which is why the device checklist still matters.

### Task 7: The knob and the docs

**Done.** `font::set_ligatures(false)` turns the font's ligatures off and the
row planner stops joining, and the setting now reaches it on the Rust path:
`DroshSettings.terminal.ligatures` → `TerminalViewModel` → the host's
`LaunchedEffect` → `TerminalSurface.setLigatures` → `RenderCommand.Ligatures` →
`NativeRenderer.nativeSetLigatures` → `Message::Ligatures` → `Producer` →
`font::set_ligatures`, then a rebuild so every row is shaped again with the new
answer. A waiting toggle is folded on the mailbox, so a drag of the switch
leaves one rebuild and not ten. The docs row for the font stack is in
`ARCHITECTURE.md`.

## Device checklist (owner: the user)

1. `echo 你好世界` — CJK draws, one cell per wide character, no tofu.
2. `printf '\U0001F600\U0001F44D\n'` — two colour emoji, aligned to the row.
3. `echo 'a != b => c'` with ligatures on — `!=` and `=>` join; with them off,
   the characters separate, and the columns do not move between the two states.
4. `echo -e '❤\uFE0E ❤\uFE0F'` — the first is a text heart, the second a colour one.
5. A long CJK line at the right edge does not clip; a tabbed `列` stays aligned
   with the Latin line above it after a pinch-to-zoom.

## Out of scope

- Downloading fonts. The system's faces and the app's own are the whole list.
- Per-script font choice beyond the ordered list (a user preference per family).
- Emoji as SVG-in-OpenType when the system font is COLR v1 with gradients.
- The exotic half of COLR v1: `PaintCachedColorGlyph`, `CompositeMode` values
  beyond the six in `canvas::Blend` (drawn as `Over`), and non-affine sweeps.
  Emoji do not use them; a font that does draws, just not exactly.
