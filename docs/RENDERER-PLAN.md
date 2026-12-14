# Rust Renderer Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Move the whole terminal renderer out of Kotlin and into `native/`, so the renderer is one language, one font pipeline and one set of rules — the shape Ghostty has, with Rust in place of Zig.

**Architecture:** A `Backend` trait is the graphics API seam (Ghostty's `GenericRenderer(OpenGL)`); a generic `Renderer<B>` holds the state, the atlas and the shaper and draws through the trait. The first backend is OpenGL ES 3.0 on EGL, owned entirely by Rust. Kotlin keeps only the `Surface` lifecycle and input, and calls `draw()`.

**Tech Stack:** Rust 2021, `glow` 0.18, `khronos-egl` 6.0, `ndk` 0.9, `ab_glyph` (pinned, already present), `harfrust` (pinned, already present), JNI 0.21.

**Spec:** This plan is the spec. The design review that precedes it is the conversation record; the enforced boundaries are `docs/ARCHITECTURE.md`.

## Global Constraints

- Crate root is `native/`. Build and test with `cd native && cargo test --no-default-features`.
- Host tests must not need the engine. Anything touching `ghostty`, `pty` or JNI stays behind `#[cfg(feature = "engine")]`.
- No new dependency in a task whose tests run on the host.
- Rasterisation is `ab_glyph` (`=0.2.32`). Shaping is `harfrust` (`=0.16.0`). Do not add `harfbuzz_rs`, `swash` or `rustybuzz`.
- No file over 700 lines (`docs/ARCHITECTURE.md`).
- `unsafe` appears only in `native/src/renderer/gl/` and `native/src/jni/`.
- Comments in English, and they say *why*, not *what* — the standard set by `native/src/renderer/cell.rs`.
- Test names are sentences that state the rule, e.g. `a_full_atlas_refuses_the_next_glyph`.
- Nothing is deleted from `android/terminal` until the Rust path draws the same picture on a device.

## Review Focus

- Two atlas rectangles overlap, or one lands outside the texture: a letter draws with a piece of another letter in it, or the upload reads garbage. No crash. The packer's tests must pin both.
- A damaged row is missed, so a stale line stays on screen until something else touches it.
- The cursor blinks but its row is not marked dirty, so the cursor appears frozen.
- A glyph larger than the atlas is reserved, giving a rectangle clipped at the texture edge.
- A frame with no damage still uploads and draws, which is the battery cost this whole design exists to remove.

---

### Task 1: The backend seam

**Files:**
- Create: `native/src/renderer/backend.rs`
- Modify: `native/src/renderer/mod.rs`

**Interfaces:**
- Consumes: nothing.
- Produces:
  - `pub struct Options { pub width: u32, pub height: u32, pub scale: f32 }`
  - `pub trait Backend { type Error; fn resize(&mut self, opts: Options) -> Result<(), Self::Error>; fn present(&mut self) -> Result<(), Self::Error>; }`
  - `pub struct NullBackend` (test only, `#[cfg(test)]`)

- [x] **Step 1: Write the failing test**

In `backend.rs`, a `#[cfg(test)] mod tests` with:

```rust
#[test]
fn a_backend_reports_the_size_it_was_asked_for() {
    let mut backend = NullBackend::default();
    backend.resize(Options { width: 1080, height: 2400, scale: 2.75 }).unwrap();
    assert_eq!(backend.options().width, 1080);
    assert_eq!(backend.options().scale, 2.75);
}
```

- [x] **Step 2: Run it and see it fail**

Run: `cd native && cargo test --no-default-features a_backend_reports_the_size`
Expected: FAIL — `unresolved import renderer::backend`.

- [x] **Step 3: Write `backend.rs` and register the module**

`Options` derives `Debug, Clone, Copy, PartialEq`. `NullBackend` stores `Options` and counts `present` calls. Add `pub mod backend;` to `renderer/mod.rs` next to the other engine-free modules.

- [x] **Step 4: Run the test**

Run: `cd native && cargo test --no-default-features a_backend_reports_the_size`
Expected: PASS.

- [x] **Step 5: Commit**

```bash
git add native/src/renderer/backend.rs native/src/renderer/mod.rs
git commit -m "feat(native): add the renderer's backend seam"
```

---

### Task 2: Row damage

**Files:**
- Create: `native/src/renderer/damage.rs`
- Modify: `native/src/renderer/mod.rs`

**Interfaces:**
- Consumes: nothing.
- Produces:
  - `pub struct Damage { rows: Vec<u64>, height: u32 }`
  - `Damage::new(height: u32)`, `resize(&mut self, height: u32)`, `mark(&mut self, row: u32)`, `mark_all(&mut self)`, `clear(&mut self)`, `is_set(&self, row: u32) -> bool`, `is_empty(&self) -> bool`, `rows(&self) -> impl Iterator<Item = u32> + '_`, `count(&self) -> usize`

- [x] **Step 1: Write the failing tests**

```rust
#[test]
fn a_marked_row_is_the_only_row_reported() { /* mark(3); collect == vec![3] */ }
#[test]
fn marking_the_same_row_twice_reports_it_once() { /* mark(3) twice; count() == 1 */ }
#[test]
fn a_row_outside_the_grid_is_ignored() { /* mark(99) on height 24; is_empty() */ }
#[test]
fn clearing_leaves_nothing_to_draw() { /* mark_all; clear; is_empty() */ }
#[test]
fn a_shrunk_grid_forgets_the_rows_it_lost() { /* height 24 -> 10 after mark(20); is_empty() */ }
```

- [x] **Step 2: Run them and see them fail**

Run: `cd native && cargo test --no-default-features damage`
Expected: FAIL — module not found.

- [x] **Step 3: Implement `Damage`**

One `u64` per 64 rows, `mark` sets the bit, `rows()` walks the words with `trailing_zeros`. `resize` truncates or grows, and rows past the new height are dropped so a shrunken grid cannot report rows that no longer exist.

- [x] **Step 4: Run the tests**

Run: `cd native && cargo test --no-default-features damage`
Expected: PASS, five tests.

- [x] **Step 5: Commit**

```bash
git add native/src/renderer/damage.rs native/src/renderer/mod.rs
git commit -m "feat(native): add row damage tracking"
```

---

### Task 3: The atlas packer

**Files:**
- Create: `native/src/font/atlas/mod.rs`, `native/src/font/atlas/skyline.rs`
- Modify: `native/src/font/mod.rs`

**Interfaces:**
- Consumes: nothing.
- Produces:
  - `pub struct Skyline { width: u32, height: u32 }`
  - `Skyline::new(width: u32, height: u32)`, `reset(&mut self)`, `used_bottom(&self) -> u32`, `reserve(&mut self, width: u32, height: u32) -> Option<Rect>`
  - `pub struct Rect { pub x: u32, pub y: u32, pub width: u32, pub height: u32 }`

- [x] **Step 1: Port the eight tests from `SkylineTest.kt`**

Same names, same assertions, in `skyline.rs`: origin placement, refusal of an oversized glyph, a full atlas, the notch beside a deeper glyph, a wide glyph stacking on a narrow one, 500 deterministic reservations with a pairwise-overlap check, reset, and the empty reservation. Convert the LCG to `u64` with wrapping arithmetic so the sequence matches the Kotlin test.

- [x] **Step 2: Run them and see them fail**

Run: `cd native && cargo test --no-default-features skyline`
Expected: FAIL — module not found.

- [x] **Step 3: Implement the packer**

Port `Skyline.kt` rule for rule: spans sorted by `x` that tile the row, lowest-top placement with a narrowest-span tie-break, shrink of the span that was taken over, `merge()` joining equal rows, and `used_bottom`. Keep the Kotlin doc comment's reasoning about why a skyline replaced shelves.

- [x] **Step 4: Run the tests**

Run: `cd native && cargo test --no-default-features skyline`
Expected: PASS, eight tests.

- [x] **Step 5: Commit**

```bash
git add native/src/font/atlas native/src/font/mod.rs
git commit -m "feat(native): port the atlas skyline packer"
```

---

### Task 4: The grayscale atlas layer

**Files:**
- Create: `native/src/font/atlas/gray.rs`
- Modify: `native/src/font/atlas/mod.rs`

**Interfaces:**
- Consumes: `Skyline`, `Rect` (Task 3); `crate::font::GlyphMask` (exists, `font/mod.rs:74`).
- Produces:
  - `pub struct GrayAtlas` with `new(size: u32)`, `reset(&mut self)`, `upload(&mut self) -> Rect` (texture size), `dirty_rows(&self) -> Option<Range<u32>>`, `clear_dirty(&mut self)`, `pixels(&self) -> &[u8]`
  - `GrayAtlas::glyph(&mut self, glyph_id: u32, mask: &GlyphMask) -> Option<Rect>`

- [x] **Step 1: Write the failing tests**

```rust
#[test]
fn a_glyph_is_placed_once_and_looked_up_after() { /* same glyph_id => same Rect, pixels non-zero */ }
#[test]
fn a_failed_reservation_is_not_cached() { /* atlas 8x8, mask 16x16 => None, second call None */ }
#[test]
fn the_dirty_range_covers_the_rows_that_changed() { /* first glyph => dirty_rows == Some(0..mask_h) */ }
#[test]
fn clearing_the_dirty_range_leaves_no_upload() { /* clear_dirty => dirty_rows == None */ }
```

- [x] **Step 2: Run them and see them fail**

Run: `cd native && cargo test --no-default-features gray`
Expected: FAIL.

- [x] **Step 3: Implement the layer**

`HashMap<u32, Rect>` for glyph id to slot; `reserve` on the skyline; copy the mask into the pixel buffer at the slot; track the highest written row for the dirty range. This is the GPU-upload unit: one buffer, one range.

- [x] **Step 4: Run the tests**

Run: `cd native && cargo test --no-default-features gray`
Expected: PASS, four tests.

- [x] **Step 5: Commit**

```bash
git add native/src/font/atlas/gray.rs native/src/font/atlas/mod.rs
git commit -m "feat(native): add the grayscale glyph atlas"
```

---

### Task 5: The colour atlas layer

**Files:**
- Create: `native/src/font/atlas/color.rs`
- Modify: `native/src/font/atlas/mod.rs`

**Interfaces:**
- Consumes: `Skyline`, `Rect` (Task 3).
- Produces:
  - `pub struct ColorGlyph { pub rect: Rect, pub width: f32, pub height: f32, pub bearing_x: f32, pub bearing_y: f32 }`
  - `pub struct ColorAtlas` with the same lifecycle as `GrayAtlas`, keyed by `(codepoint, span)`.

- [x] **Step 1: Write the failing tests** — a colour glyph is placed once, a wider glyph gets its own slot, a failed reservation is retried rather than cached as `None`.

- [x] **Step 2: Run them and see them fail** — `cd native && cargo test --no-default-features color`.

- [x] **Step 3: Implement it** — RGBA8 buffer, RGBA skyline, key `(codepoint, span)` from `ColorAtlas.kt:113`.

- [x] **Step 4: Run the tests** — PASS.

- [x] **Step 5: Commit.**

---

### Task 6: Cell records

**Files:**
- Create: `native/src/renderer/cells.rs`
- Modify: `native/src/renderer/mod.rs`

**Interfaces:**
- Consumes: `Damage` (Task 2), `crate::renderer::cell::{CellColors, colors}` (exists).
- Produces:
  - `pub const BACKGROUND_BYTES: usize = 20;` `pub const SPRITE_BYTES: usize = 24;` `pub const TRANSPARENT: u32 = 0;`
  - `pub struct Cells` with `new(columns: u32, rows: u32)`, `resize(&impl GridSource)`, `build_backgrounds(&impl GridSource, &Damage)`, `build_sprites(&Damage, &mut impl SpriteWriter, rebuild_all: bool)`, `backgrounds() -> &[u8]`, `sprites() -> &[u8]`, `sprite_upload() -> Range<usize>`, `sprite_count() -> u32`, `sprites_rebuilt() -> bool`
  - `pub struct CellRecord { background, underline, strikethrough, overline: u32 }`
  - `pub trait GridSource { fn columns(&self) -> u32; fn rows(&self) -> u32; fn overscan_above(&self) -> u32; fn first_row_y(&self) -> i32; fn background(&self, index: u32) -> CellRecord; }`
  - `pub trait SpriteWriter { fn write(&mut self, out: &mut [u8], index: u32, column: u32, grid_row: i32) -> u32; }`

- [x] **Step 1: Write the failing tests** — a row is packed at `row * columns * CELL`, an unchanged row is not rewritten, a resized grid rebuilds every row, a cursor row is packed with the cursor bit.

- [x] **Step 2: Run them and see them fail.**

- [x] **Step 3: Implement** — port `Cells.kt` (`buildBackgroundRow`, `buildSprites`, `rebuildFrom`, `writeRow`), with `GridSource` in place of the JNI `Frame`.

- [x] **Step 4: Run the tests** — PASS.

- [x] **Step 5: Commit.**

---

### Task 7: Size and metrics

**Files:**
- Create: `native/src/renderer/size.rs`
- Modify: `native/src/renderer/mod.rs`

**Interfaces:**
- Consumes: nothing.
- Produces:
  - `pub struct CellMetrics { pub width: f32, pub height: f32 }`
  - `pub struct SizeInfo` with `new(width: u32, height: u32, cell: CellMetrics)`, `columns() -> u32`, `rows() -> u32`, `is_empty() -> bool`, `step_x()/step_y() -> f32`, `padding_right()/padding_bottom() -> f32`, `projection() -> [f32; 4]`, `with_cell(CellMetrics) -> Self`, `with_zoom_cell(CellMetrics) -> Self`, `with_surface(width, height) -> Self`, `same_grid_as(&SizeInfo) -> bool`

- [x] **Step 1: Write the failing tests** — a viewport divides into whole cells with the remainder as padding, a smaller viewport gives fewer rows, a zero viewport gives an empty grid rather than a division by zero, a cell larger than the surface gives one column, a pinch keeps the grid shape, a surface change drops the sub-row shift.
- [x] **Step 2–4:** implement, run, pass.
- [x] **Step 5: Commit.**

---

### Task 8: The shaper run cache

**Files:**
- Create: `native/src/font/shaper/mod.rs`, `native/src/font/shaper/run.rs`, `native/src/font/shaper/cache.rs`
- Modify: `native/src/font/mod.rs`

**Interfaces:**
- Consumes: `crate::font::ShapedGlyph` (exists).
- Produces:
  - `pub struct Run { pub start: u32, pub end: u32, pub codepoints: Vec<u32> }` with `length()`, `text()`, `is_shapable()`
  - `pub fn split(codepoints: &[u32], styles: Option<&[u32]>, cursor: i32) -> Vec<Run>`
  - `pub fn is_emoji(codepoint: u32) -> bool`, `pub fn can_shape(&[u32]) -> bool`, `pub fn is_trigger(u32) -> bool`, `pub fn run_length(from: u32, limit: u32, joinable: impl FnMut(u32) -> bool) -> u32`, `pub const MAX_CELLS: usize = 32`
  - `pub struct RunKey { pub text: String, pub size_bits: u32 }` with `new(text, size_px)`
  - `pub struct ShapedRun { pub glyphs: Vec<ShapedGlyph>, pub width: f32 }` with `from_glyphs(Vec<ShapedGlyph>)`, `empty(cells, advance)`
  - `pub struct RunCache` with `new(cap)`, `get(&RunKey) -> Option<&ShapedRun>`, `get_or_shape(RunKey, impl FnOnce(&RunKey) -> Vec<ShapedGlyph>) -> &ShapedRun`, `len()`, `is_empty()`, `clear()`

- [x] **Step 1: Write the failing tests** — the same key shapes once (counted through the closure), a different size is a different run, the cache evicts the least recently used past the cap, a blank splits a row, the cursor splits the run around it, `fl`/`st` are broken on purpose, the emoji ranges are sorted and answer by block.
- [x] **Step 2–4:** implement, run, pass.
- [x] **Step 5: Commit.**

---

### Task 9: EGL and the GL device

**Decisions (approved 2026-12-12):**
- Rust owns the EGL context and the render thread. Kotlin passes a `Surface` and lifecycle events; it never touches GL.
- A transparent background works from the first commit: config asks for alpha 8, the draw enables blending, and Kotlin sets the view format to TRANSLUCENT.
- Pacing is `eglSwapInterval(1)` now. `AChoreographer` replaces it in Task 12 if profiling asks for it.

**Files:**
- Create: `native/src/renderer/gl/mod.rs`, `config.rs`, `egl.rs`, `device.rs`, `target.rs`
- Modify: `native/src/renderer/mod.rs`, `native/Cargo.toml`

**Interfaces:**
- Consumes: `Backend`, `Options` (Task 1).
- Produces:
  - `pub struct GlConfig { red, green, blue, alpha, depth, stencil, es_major, es_minor: u8, transparent: bool }` with `terminal()`, `with_transparent(bool)`, `uses_es3()`
  - `pub struct GlBackend` with `impl Backend`, `new(GlConfig) -> Result<Self, GlError>`, `unsafe attach(*mut c_void)`, `detach()`, `gl() -> &glow::Context`, `driver() -> &DriverInfo`
  - `pub struct DriverInfo { version, renderer, vendor: String }`
  - `pub enum GlError { Load, Egl(egl::Error, &'static str), Config, Context, Surface, Gl(String) }`

- [x] **Step 1: Add the dependencies** — `glow = "0.18"`, `khronos-egl = "6.0"` (dynamic), `libloading = "0.8"`, all under `[target.'cfg(target_os = "android")'.dependencies]`.
- [x] **Step 2: Write the failing host test** — `GlConfig::terminal()` asks for ES 3.0, alpha 8, depth 0 and stencil 0; `with_transparent(false)` sets alpha 0; a config with no alpha does not claim transparency. No EGL call, so it runs on the host.
- [x] **Step 3: Implement `config.rs`, then `egl.rs`, `device.rs`, `target.rs`** — dynamic `libEGL.so`, `EGL_PLATFORM_ANDROID_KHR` display, ES3 config with `EGL_OPENGL_ES3_BIT`, context at client version 3, `glow::Context::from_loader_function(eglGetProcAddress)`, `eglSwapInterval(1)`, `eglSwapBuffers`. Every step names itself in its `GlError`, so a black screen says which call refused.
- [x] **Step 4: Type-check for the target** — `cd native && cargo check --target aarch64-linux-android --no-default-features` must pass; this is the only check this machine can do for Android code.
- [ ] **Step 5: Verify on a device** — black screen, `driver()` in logcat, 60 fps. **Not done: no device here.**
- [x] **Step 6: Commit.**

---

### Task 10: Pipelines and shaders

**Files:**
- Create: `native/src/renderer/gl/{pipeline,buffer,texture,sampler,shaders}.rs`, `native/src/renderer/shaders/glsl/{common.glsl,cell_bg.v.glsl,cell_bg.f.glsl,cell_text.v.glsl,cell_text.f.glsl,image.v.glsl,image.f.glsl,cursor.v.glsl,cursor.f.glsl,full_screen.v.glsl,bg_color.f.glsl}`
- Delete (Kotlin, after Task 13): `render/Shaders.kt`

**Interfaces:**
- Produces: `pub struct Pipeline { program: glow::Program, uniforms: Vec<(&'static str, glow::UniformLocation)> }` with `Pipeline::new(&Arc<glow::Context>, &ProgramSource) -> Result<Pipeline, GlError>`, `bind()`, `apply(&Uniforms)`, `set_vec4(name, [f32; 4])`, `set_float(name, f32)`; `pub struct Texture` with `new(&Arc<glow::Context>, w, h, Format)`, `upload(&mut self, rect: Rect, data: &[u8])`, `bind()`; `pub struct Buffer`/`VertexArray` with `Drop`; `pub struct Sampler` with `atlas()`/`picture()`.
- Produces (host): `uniforms_for(&Attributes) -> Uniforms`, `ProgramSource` and the five pass constants, `assemble(&str) -> String`.

**Decisions:**
- `#version 300 es` and the shared helpers are put in front of every stage by `assemble()`, because GLSL ES 3.0 has no `#include` and `#version` must be the first line. The `.glsl` files are bodies, with their precision lines.
- Every GL object holds an `Arc<glow::Context>` so it can delete itself in `Drop`; `GlBackend` hands one out with `gl_handle()`.
- A pass lists the uniforms it cannot draw without; `Pipeline::new` refuses to start if one is missing, so a renamed uniform is a startup log line and not a picture drawn with a zero in it.
- Filtering is a sampler, not a texture property, and it follows the Kotlin renderer: `LINEAR` for the glyph atlas, `NEAREST` for pictures.

- [x] **Step 1: Move the GLSL out of `Shaders.kt` into the `.glsl` files**, split by pass, with `include_str!`. Keep the GLES precision lines. The signed grid row is decoded by one helper in `common.glsl`, used by both vertex stages that read a cell.
- [x] **Step 2: Write the failing test** — `uniforms_for(&Attributes) -> Uniforms` is checked for the cell size, the projection and the atlas values; the sources are checked for one `#version` (from the assembly), a float precision in every fragment stage, and every required uniform named in its stage. Shader compilation itself is device-only.
- [x] **Step 3: Implement** compile-with-log, uniform lookup, VAO/VBO RAII with `Drop`, and the samplers (`LINEAR` for the grayscale atlas, `NEAREST` for pictures).
- [ ] **Step 4: Verify on a device** — the shaders compile on the target GPU; log the driver string. **Not done: no device here.**
- [x] **Step 5: Commit.**

---

### Task 11: Draw order

**Files:**
- Create: `native/src/renderer/generic/{mod,draw,cursor,image}.rs`
- Port from: `render/FrameRenderer.kt` (`draw`, `drawBackgrounds`, `drawForegrounds`, `drawCursor`, `drawBellFlash`, `drawImages`, `ligatureRunAt`, `isShapable`)

**Interfaces:**
- Consumes: Tasks 2–8, 10.
- Produces: `pub struct Renderer<B: Backend> { state: State, cells: Cells, damage: Damage, rebuild_all: bool, content_dirty: bool, backend: B }` with `Renderer::draw(&mut self, &impl GridSource, &mut impl SpriteWriter) -> Result<DrawResult, B::Error>`; `pub struct DrawResult { pub rows, glyphs, uploaded_bytes, draw_calls }`; `pub struct State { surface, cursor, color_glyphs, bell_alpha }`.
- Produces (seam): `Backend::draw(&mut self, Pass<'_>) -> Result<PassReport, Self::Error>`, with `Pass::{Surface, Images{layer}, Backgrounds{cells, damage}, Text{cells, upload}, ColorGlyphs, Cursor{cursor}, Bell{alpha}}` and `ImageLayer::{BelowBackground, BelowText, AboveText}`.

**Decisions:**
- A backend is asked for a **pass**, not a frame: the order is the generic layer's, the drawing is the backend's. That is what makes the order testable with a backend that records passes.
- Content damage is separate from row damage. A blinking bar or underline cursor marks its row for the background pass and nothing else, so the glyphs are not rebuilt for a picture that cannot have changed. A block cursor swaps the cell's colours, so its row is marked as content.
- A frame with no damage and no rebuild draws nothing at all, surface included: a clear followed by the same picture is the white flash on every keystroke.
- The first frame builds every row, because there is nothing to reuse.
- The pictures keep Ghostty's three layers: below the backgrounds, below the text, above the text.

- [x] **Step 1: Write the failing test** — with a `RecordingBackend`, a frame with no damage draws nothing; a cursor-only frame draws one cursor pass and no text pass; a full frame draws the passes in order; damage does not outlive its frame.
- [x] **Step 2–4:** implement the pass order surface → pictures(1) → backgrounds → pictures(2) → text → pictures(3) → colour glyphs → cursor → bell, and make the tests pass.
- [x] **Step 5a: Wire the passes to GL** — `renderer/gl/passes.rs`. Drawn: the surface (one triangle over the viewport), the cell backgrounds (one instanced quad per cell, from the 20-byte records) and the cursor (one quad, filled or hollow). `Options` now carries the cell, because a backend that guessed it from the surface would put every glyph a fraction off its cell.
- [x] **Step 5b: The text pass.** `Pass::Text` carries the glyph atlas (`AtlasUpload`: side, scale, dirty rows, every texel), `renderer/glyphs.rs` rasterises a cell's glyph into the atlas and writes its 24-byte sprite, and `passes.rs` uploads the changed atlas rows and the changed sprites and draws one instanced quad per sprite. `renderer/wire_grid.rs` reads the engine's frame as a `GridSource`, so the cells are the engine's own resolved colours. **Still open: colour glyphs, pictures and the bell.** Their data is not ported, and their passes draw nothing.
- [ ] **Step 5c: Verify on a device** — the surface colour, a grid of cells and a cursor on a phone. **Not done: no device here.**
- [x] **Step 6: Commit.**

---

### Task 12: The render thread

**Files:**
- Create: `native/src/renderer/thread.rs`, `message.rs`, `health.rs`

**Interfaces:**
- Produces: `pub enum Message { Resize(Options), Rebuild, State(State), Draw, Shutdown }`, `RenderThread::spawn<T: Target>(target) -> io::Result<RenderThread>`, `post(&self, Message) -> bool`, `health(&self) -> Health`, `join(self)`.
- Produces: `pub trait Target { resize, rebuild, set_state, draw -> DrawResult, present }`, `pub struct Mailbox` (`push`, `pop`, `dropped`), `pub struct Health` (`frames`, `draws`, `errors`, `dropped`, `uploads`, `last_frame_nanos`).

**Decisions:**
- `Font`, `Palette` and `Cursor` folded into `Rebuild` and `State(State)`: the renderer takes one settings value, so one message carries the colour, the cursor and the bell. Two messages for one picture is a torn frame waiting to happen.
- The thread draws into a `Target`, not into a `Backend`: drawing a frame needs the grid and the backend together, and the thread is the only place that pair exists. Task 13's JNI layer supplies the target.
- The mailbox is plain data with its own rules, so folding and dropping are tested without spawning a thread: two `Draw`s in a row wake the thread once, a full mailbox drops the oldest `Draw`, a `Shutdown` is never dropped.
- A failed frame is counted, logged and forgotten; the loop keeps going, because a terminal that stops drawing is gone.

- [x] **Step 1: Write the failing test** — a posted `Message::Draw` runs exactly one draw and one present; a `Shutdown` ends the loop and joins; messages are done in the order they were posted; a failed draw does not stop the thread; a full mailbox drops the oldest `Draw` rather than blocking the UI thread.
- [x] **Step 2–4:** implement with `Mutex<Mailbox>` + `Condvar`, one draw per wake, counters in atomics.
- [x] **Step 5: Commit.**

---

### Task 13: The JNI surface

**Files:**
- Create: `native/src/jni/renderer.rs`
- Modify: `native/src/jni/mod.rs`, `android/terminal/.../NativeRenderer.kt`

**Interfaces:**
- Produces the eight functions named in the design review: `nativeRendererCreate`, `Resize`, `Draw`, `SetFont`, `SetPalette`, `SetCursor`, `SurfaceLost`, `Destroy`, declared in Kotlin as `NativeRenderer` (`dev.drosh.terminal.engine.native`).

**Decisions:**
- The handle is a `Box<RendererHandle>`: the render thread plus the `ANativeWindow` reference plus the app's `State`. Every state call sends the whole `State`, so a cursor call cannot blank the background it was set with.
- The EGL context is created on the render thread, on the first message that needs it, not in `create`. A context belongs to the thread that makes it current.
- `Message::SurfaceLost` and `Target::surface_lost` are new: the window goes, the context and the atlas stay.
- `Message::Rebuild` now carries the font's pixel size, and `Target::rebuild` takes it: a rebuild that had to be told the size separately could read the new font with the old size.
- The frame producer is `renderer/producer.rs`: it takes the session's handle, asks `SessionHandle::with_frame` for one frame (the terminal's lock is held for the begin phase only), derives the cell from the surface and the grid the engine returned, marks the rows the frame says changed, and draws through `Renderer<GlBackend>`.
- `ANativeWindow_fromSurface` needs `libandroid.so`, so `build.rs` links it for Android targets.

- [x] **Step 1: Write the declaration check** — `tools/check-jni-symbols.py` passes: 89 symbols line up (was 81).
- [x] **Step 2: Implement** with `catch_unwind` on every entry point and `ANativeWindow_fromSurface`, and wire `draw` and `setFont` to the frame producer. The Rust file cannot be compiled on this machine: the `engine` feature needs the NDK sysroot for bindgen, and there is no NDK here. **The producer and the JNI file are compiled by CI only.**
- [ ] **Step 3: Verify on a device** — the terminal draws through the new path behind a build flag. **Not done: no device.**
- [x] **Step 4: Commit.**

---

### Task 14: Remove the Kotlin renderer

**Files:**
- Delete: `render/{FrameRenderer,RenderThread,Shaders,Cells,EglCore,ScreenBackgroundPass,RenderClock,FrameReport}.kt`, `font/{TextAtlas,ColorAtlas,Skyline,RunSplitter,LigaturePolicy,Emoji,GlyphMask,GlyphMetrics}.kt`, `gl/*`, `protocol/*`, `native/NativeFont.kt`
- Modify: `TerminalSurface.kt`, `docs/ARCHITECTURE.md`

- [ ] **Step 1:** delete only after the device check in Task 13 passes on a real terminal session.
- [ ] **Step 2:** update `docs/ARCHITECTURE.md`'s renderer section and module map.
- [ ] **Step 3:** `cd android && ./gradlew :terminal:test spotlessCheck` and `cd native && cargo test --no-default-features`.
- [ ] **Step 4: Commit.**

## Self-Review

- **Coverage:** every Kotlin file listed in the review's migration table has a task that owns it (Tasks 2–8, 11–14). `FrameReport` folds into `health.rs` (Task 12), `RenderClock` into `thread.rs` (Task 12), `SizeInfo` into Task 7.
- **Order:** Tasks 1–8 are host-testable and need no device; 9–14 need a phone. Nothing depends on a later task.
- **Types:** `Rect`, `Options`, `Damage`, `Cells`, `GridSource`, `RunKey`, `DrawResult`, `Message` are defined once, in the task that first needs them, and referenced by the same name afterwards.
- **Open by design:** the exact shader bodies are not in this plan; they are moved verbatim from `Shaders.kt` in Task 10 so the picture cannot change.

## After the plan: the fixes the phone asked for

A device session found six things the plan's tasks did not name. All are in
`native/src/renderer` and the Kotlin path that drives it.

| Symptom | Cause | Fix |
|---|---|---|
| An emoji drew a black block two rows below its cell | `color_v1` returned the box's *top* as a positive distance, as if it were measured down from the baseline; the sprite places it down from the baseline | The top is now negative (`-y_max`), the same convention `GlyphMask` uses from swash; a test holds it |
| The screen flashed black while the keyboard opened and closed | The surface being lost destroyed the render thread and its GL context, and the new surface built a new one | `Message::Attach` re-attaches a new `ANativeWindow` to the live context; the atlas and the programs stay. The target owns the window reference and releases it on the render thread |
| The cursor was invisible, and never blinked | Nothing on the native path ever woke the thread for the cursor, and the frame's blinking flag was read and dropped | `WireCursor` carries `blinking`; the render thread waits with a timeout while something animates (`Target::frame_interval`, `Target::animate`), and `Producer` blinks and fades on its own clock |
| A bell on an empty prompt beeped | Bash/readline rings the terminal's bell for a backspace with nothing to delete; the app played every BEL aloud | The bell is heard only when the app is not on screen; on screen it is the flash and the buzz |
| Scrolling moved the text a row at a time and jittered | `RenderCommand.ScrollOffset` was ignored, and a shift repainted nothing | `Message::ScrollOffset` reaches `Options::scroll_offset_px`, the projection moves the grid by it, and `Renderer::redraw` repaints every row without rebuilding its sprites |
| A selection or a highlight did not appear | `invalidateFull` asked for a frame; the engine had marked no row dirty, so the frame drew nothing | `Message::Repaint` rebuilds the rows from the cells the engine has now |

Still not drawn on the Rust path: the kitty graphics pictures (`Pass::Images`
returns an empty report; the engine's image buffer is not read yet) and the tint
a search match is drawn in.
