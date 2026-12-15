//! The renderer that knows the order and the rules, and nothing about the GPU.
//!
//! Ported from Ghostty's `src/renderer/generic.zig` and from
//! `AndroidFrameRenderer.kt`. This is the layer that decides *what* a frame is
//! made of and *in what order* it is painted; the backend behind it knows only
//! how to paint one pass.
//!
//! ## The order, and why it is fixed
//!
//! ```text
//! surface (the terminal's own background)
//!   pictures, layer 1
//!     cell backgrounds and their rules
//!       pictures, layer 2
//!         glyphs
//!           colour glyphs
//!             pictures, layer 3
//!               cursor
//!                 bell flash
//! ```
//!
//! Every step is there because a program can rely on it: a picture behind the
//! background must be visible through the cells, a picture over the text must
//! cover it, and the cursor must be on top of both or a program that draws under
//! the cursor loses the cursor.
//!
//! ## Why an empty frame draws nothing
//!
//! A frame with no changed row would paint the same picture again, and a clear
//! followed by the same picture is how a terminal shows a white flash on every
//! keystroke. So an empty frame returns without touching the backend and the
//! previous picture stays on screen — which is what a phone's compositor would
//! have done anyway, without the work.

pub mod cursor;
pub mod draw;
pub mod image;

use crate::renderer::backend::Backend;
use crate::renderer::cells::Cells;
use crate::renderer::damage::Damage;

use cursor::Cursor;

/// The values a frame is drawn with: what the app asked for, not what the grid
/// holds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct State {
    /// The terminal's own background, the colour of the strip the grid does not
    /// cover. Alpha is zero when the background is transparent.
    pub surface: [f32; 4],
    /// The cursor, or `None` when it is hidden.
    pub cursor: Option<Cursor>,
    /// Whether the colour atlas changed this frame, so the colour-glyph pass has
    /// something new to draw.
    pub color_glyphs: bool,
    /// How strong the bell's flash is, `0.0`..`1.0`. Zero is no flash.
    pub bell_alpha: f32,
    /// The colour the bell's wash is in, from the theme.
    pub bell_colour: [f32; 4],
}

impl Default for State {
    fn default() -> Self {
        Self {
            surface: [0.0, 0.0, 0.0, 1.0],
            cursor: None,
            color_glyphs: false,
            bell_alpha: 0.0,
            // The app's accent, so a bell with no colour of its own is still a
            // flash rather than an invisible one.
            bell_colour: [0.23, 0.51, 0.96, 1.0],
        }
    }
}

/// What one frame drew.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DrawResult {
    /// How many rows the frame marked as changed.
    pub rows: u32,
    /// How many glyphs the text pass drew.
    pub glyphs: u32,
    /// How many bytes of sprite buffer reached the GPU.
    pub uploaded_bytes: usize,
    /// How many draw calls the backend made, all passes together.
    pub draw_calls: u32,
}

impl DrawResult {
    /// Add one pass's cost to the frame's.
    fn add(&mut self, report: crate::renderer::backend::PassReport) {
        self.draw_calls += report.draw_calls;
    }
}

/// The renderer: the state, the buffers and one backend.
pub struct Renderer<B: Backend> {
    /// What the app asked for.
    state: State,
    /// The frame's cells, in the shape the GPU draws them.
    cells: Cells,
    /// Which rows changed since the last frame.
    damage: Damage,
    /// Set when every row has to be built again: a new cell size, a new font, or
    /// a grid whose shape changed.
    rebuild_all: bool,
    /// Set when a cell's *content* changed — as opposed to a row that only has to
    /// be painted again, which is what a blinking cursor marks. A frame whose
    /// cells did not change leaves the glyphs where they are.
    content_dirty: bool,
    /// Set when every row has to be painted again but no cell changed: a
    /// sub-row scroll, a blinking cursor, the bell. The sprites are re-uploaded
    /// as they are and the text pass runs without the row walk that builds
    /// them.
    text_dirty: bool,
    /// The pictures a program drew, and their pixels.
    images: crate::renderer::images::ImageStore,
    /// The graphics API.
    backend: B,
}

impl<B: Backend> Renderer<B> {
    /// A renderer for a `columns` by `rows` grid, drawing through `backend`.
    pub fn new(backend: B, columns: u32, rows: u32) -> Self {
        Self {
            state: State::default(),
            cells: Cells::new(columns, rows),
            damage: Damage::new(rows),
            // The first frame has nothing to reuse, so it builds everything.
            rebuild_all: true,
            content_dirty: true,
            text_dirty: false,
            images: Default::default(),
            // The first draw therefore builds every row, whether the caller
            // marked it or not.
            backend,
        }
    }

    /// The app's settings, to change between frames.
    pub fn state(&mut self) -> &mut State {
        &mut self.state
    }

    /// The app's settings as they are.
    pub fn settings(&self) -> &State {
        &self.state
    }

    /// The frame's cells, as the last draw left them.
    pub fn cells(&self) -> &Cells {
        &self.cells
    }

    /// The backend, for a call the renderer does not own.
    pub fn backend(&self) -> &B {
        &self.backend
    }

    /// The pictures a program drew, to be replaced by the frame's own.
    pub fn images_mut(&mut self) -> &mut crate::renderer::images::ImageStore {
        &mut self.images
    }

    /// The backend, to be changed.
    pub fn backend_mut(&mut self) -> &mut B {
        &mut self.backend
    }

    /// Mark a row as changed: its cells and its glyphs both have to be built
    /// again.
    pub fn mark(&mut self, row: u32) {
        self.damage.mark(row);
        self.content_dirty = true;
    }

    /// Mark every row as changed.
    pub fn mark_all(&mut self) {
        self.damage.mark_all();
        self.content_dirty = true;
    }

    /// Mark a row that has to be drawn again but whose cells did not change.
    ///
    /// A bar or an underline cursor over a row is this: the row is painted again,
    /// and the glyphs in it are the same glyphs. A block cursor is *not* this —
    /// it swaps the cell's colours, so its row is changed and the caller marks it
    /// with [`Renderer::mark`].
    pub fn mark_cursor_row(&mut self, row: u32) {
        self.damage.mark(row);
    }

    /// Paint every row again on the next draw, without building its glyphs.
    ///
    /// A sub-row scroll and a blinking cursor move the picture, not the cells.
    /// The sprites are where they were; only the projection changed, so the
    /// text pass has to run again and the rows do not have to be walked.
    pub fn redraw(&mut self) {
        self.damage.mark_all();
        self.text_dirty = true;
    }

    /// Build every row again on the next draw: a new cell size, a new font.
    ///
    /// The sprite buffer is packed by row, so a different cell size moves every
    /// sprite on the screen, not only the ones whose cells changed.
    pub fn rebuild(&mut self) {
        self.rebuild_all = true;
        self.content_dirty = true;
    }

    /// Show what the last draw produced.
    pub fn present(&mut self) -> Result<(), B::Error> {
        self.backend.present()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::backend::{Options, Pass, PassReport};
    use crate::renderer::cells::{CellRecord, GridSource, SpriteWriter};

    /// A backend that records the passes it was asked for, in order.
    struct RecordingBackend {
        passes: Vec<&'static str>,
        glyphs: u32,
    }

    impl Backend for RecordingBackend {
        type Error = std::convert::Infallible;

        fn resize(&mut self, _options: Options) -> Result<(), Self::Error> {
            Ok(())
        }

        fn draw(&mut self, pass: Pass<'_>) -> Result<PassReport, Self::Error> {
            self.passes.push(pass.name());
            match pass {
                Pass::Text { .. } => Ok(PassReport { draw_calls: 1, drawn: self.glyphs }),
                // The surface and the layers are draws even when they have
                // nothing in them; that is the backend's own business.
                Pass::Surface { .. } | Pass::Images { .. } => {
                    Ok(PassReport { draw_calls: 0, drawn: 0 })
                }
                _ => Ok(PassReport { draw_calls: 1, drawn: 1 }),
            }
        }

        fn present(&mut self) -> Result<(), Self::Error> {
            Ok(())
        }
    }

    fn renderer() -> Renderer<RecordingBackend> {
        Renderer::new(RecordingBackend { passes: Vec::new(), glyphs: 0 }, 4, 3)
    }

    /// A grid of plain cells; nothing here is about the colour rules.
    struct Grid;

    impl GridSource for Grid {
        fn columns(&self) -> u32 {
            4
        }
        fn rows(&self) -> u32 {
            3
        }
        fn overscan_above(&self) -> u32 {
            0
        }
        fn first_row_y(&self) -> i32 {
            0
        }
        fn background(&self, _index: u32) -> CellRecord {
            CellRecord { background: 0xCC, ..CellRecord::default() }
        }
    }

    /// One glyph per cell, so the text pass has something to draw.
    struct Glyphs;

    impl SpriteWriter for Glyphs {
        fn write(&mut self, out: &mut [u8], index: u32, column: u32, _row: i32) -> u32 {
            out[0..2].copy_from_slice(&(column as u16).to_le_bytes());
            out[2..4].copy_from_slice(&(index as u16).to_le_bytes());
            1
        }
    }

    #[test]
    fn a_frame_paints_its_passes_in_one_order() {
        let mut renderer = renderer();
        renderer.state().cursor = Some(crate::renderer::generic::cursor::Cursor::new(
            1,
            0,
            crate::renderer::generic::cursor::CursorShape::Bar,
            [1.0; 4],
        ));
        renderer.mark_all();

        renderer.draw(&Grid, &mut Glyphs).unwrap();

        assert_eq!(
            renderer.backend().passes,
            vec!["surface", "images", "backgrounds", "images", "text", "images", "cursor"],
            "the order is the picture: pictures wrap the backgrounds and the text"
        );
    }

    #[test]
    fn a_frame_with_no_change_draws_nothing() {
        let mut renderer = renderer();
        // The first frame draws everything, because it has nothing to reuse.
        renderer.mark_all();
        renderer.draw(&Grid, &mut Glyphs).unwrap();
        renderer.backend_mut().passes.clear();

        let result = renderer.draw(&Grid, &mut Glyphs).unwrap();

        // Not a clear and not a repaint: the previous picture stays on screen,
        // which is what stops a keystroke from flashing the screen white.
        assert!(renderer.backend().passes.is_empty());
        assert_eq!(result, DrawResult::default());
    }

    #[test]
    fn a_cursor_blink_does_not_draw_the_text_again() {
        let mut renderer = renderer();
        renderer.state().cursor = Some(crate::renderer::generic::cursor::Cursor::new(
            1,
            1,
            crate::renderer::generic::cursor::CursorShape::Bar,
            [1.0; 4],
        ));
        renderer.mark_all();
        renderer.draw(&Grid, &mut Glyphs).unwrap();
        renderer.backend_mut().passes.clear();

        renderer.mark_cursor_row(1);
        renderer.draw(&Grid, &mut Glyphs).unwrap();

        let passes = &renderer.backend().passes;
        assert!(passes.contains(&"cursor"), "the cursor is the thing that changed");
        assert!(!passes.contains(&"text"), "the glyphs did not change, so the text pass is skipped");
        assert_eq!(passes.iter().filter(|pass| **pass == "backgrounds").count(), 1);
    }

    #[test]
    fn a_frame_reports_what_it_uploaded_and_drew() {
        let mut renderer = renderer();
        renderer.backend_mut().glyphs = 12;
        renderer.mark_all();

        let result = renderer.draw(&Grid, &mut Glyphs).unwrap();

        // Three rows of four cells, one sprite each.
        assert_eq!(result.rows, 3);
        assert_eq!(result.glyphs, 12);
        assert!(result.uploaded_bytes > 0, "the sprite range the backend uploads");
    }

    #[test]
    fn a_redraw_paints_the_text_again_without_rebuilding_it() {
        let mut renderer = renderer();
        renderer.mark_all();
        renderer.draw(&Grid, &mut Glyphs).unwrap();
        renderer.backend_mut().passes.clear();

        // A sub-row scroll or a blinking cursor: the cells did not change, and
        // the picture is drawn again at a new offset.
        renderer.redraw();
        renderer.draw(&Grid, &mut Glyphs).unwrap();

        let passes = &renderer.backend().passes;
        assert!(passes.contains(&"text"), "the glyphs are drawn again: {passes:?}");
        assert!(passes.contains(&"backgrounds"), "and so are the backgrounds: {passes:?}");
    }

    #[test]
    fn a_bell_flash_is_drawn_over_everything() {
        let mut renderer = renderer();
        renderer.mark_all();
        renderer.state().bell_alpha = 0.5;
        renderer.state().bell_colour = [1.0, 0.0, 0.0, 1.0];

        renderer.draw(&Grid, &mut Glyphs).unwrap();

        let passes = &renderer.backend().passes;
        assert_eq!(passes.last(), Some(&"bell"), "the flash is last: {passes:?}");
    }

    #[test]
    fn damage_does_not_outlive_the_frame_it_was_drawn_in() {
        let mut renderer = renderer();
        renderer.mark_all();
        renderer.draw(&Grid, &mut Glyphs).unwrap();

        // The next frame has no damage of its own, so it draws nothing.
        renderer.backend_mut().passes.clear();
        renderer.draw(&Grid, &mut Glyphs).unwrap();

        assert!(renderer.backend().passes.is_empty());
    }
}
