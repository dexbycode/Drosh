//! The frame producer: the engine's frame, drawn by the renderer.
//!
//! This is the one piece that needs both sides. The engine hands over a frame as
//! a flat buffer ([`super::frame`]), the renderer packs it into cells and draws
//! it through the backend ([`super::generic`]), and the glyphs come from the
//! atlas the writer fills. Nothing here decides what the screen looks like: the
//! colours are the engine's, the glyphs are the font's, and the order is the
//! generic renderer's.
//!
//! ## Why the frame's lock is taken and released inside one call
//!
//! The terminal's lock is the one the program on the other end waits on. The
//! engine's update has two phases: the first reads the terminal, the second works
//! on the render state alone. [`SessionHandle::with_frame`] holds the terminal's
//! lock for the first phase only, so a keystroke never waits for a glyph to be
//! rasterised.
//!
//! ## Why the cell is derived from the frame
//!
//! The grid's shape is the engine's: the host laid it out from this surface and
//! this font, and it resized the terminal to match. So the cell is the surface
//! divided by the grid the engine returned — not a second measurement that could
//! disagree with the first by a fraction of a pixel on every column.

use jni::sys::jlong;

use super::backend::{Backend as _, Options};
use super::cells::GridSource as _;
use super::generic::cursor::{Cursor, CursorShape};
use super::generic::{DrawResult, Renderer, State};
use super::glyphs::{GlyphWriter, Glyphs};
use super::size::CellMetrics;
use super::wire_grid::{WireCursor, WireGrid};
use super::gl::{GlBackend, GlError};
use crate::jni::session_handle;

/// One session's renderer, and everything a frame needs.
pub struct Producer {
    /// The session whose frames are drawn, as the handle Kotlin holds.
    session: jlong,
    /// The generic renderer, with the GL backend behind it.
    renderer: Renderer<GlBackend>,
    /// The atlas and the glyphs' own facts, kept across frames.
    glyphs: GlyphWriter,
    /// The surface and the cell it is drawn in.
    options: Options,
    /// The cursor the last frame drew, so a move can mark both rows.
    cursor: Option<Cursor>,
}

impl Producer {
    /// A producer that draws `session`'s frames through `backend`.
    ///
    /// The grid's shape is not known until the first frame: the engine answers
    /// with the columns and rows it actually has, and a renderer built for a
    /// guess at them would draw the first frame into the wrong buffers.
    pub fn new(session: jlong, backend: GlBackend, size_px: f32) -> Self {
        Self {
            session,
            renderer: Renderer::new(backend, 0, 0),
            glyphs: GlyphWriter::new(CellMetrics::default(), size_px),
            options: Options::default(),
            cursor: None,
        }
    }

    /// The surface has a new size, in pixels.
    pub fn resize(&mut self, options: Options) -> Result<(), GlError> {
        self.options = options;
        self.renderer.backend_mut().resize(options)
    }

    /// Glyphs are rasterised at `size_px` from now on.
    pub fn font(&mut self, size_px: f32) {
        if size_px <= 0.0 {
            return;
        }
        self.glyphs.set_size(size_px);
        // A new size is every sprite in a new place: the cell moved and the
        // masks are new.
        self.renderer.rebuild();
    }

    /// Whether adjacent cells may shape into the font's ligatures.
    ///
    /// The setting lives in the font, which every renderer shapes through, so
    /// the switch is thrown there and kept here only as a rebuild: a row shaped
    /// with the old answer is a row that has to be shaped again.
    pub fn ligatures(&mut self, enabled: bool) {
        crate::font::set_ligatures(enabled);
        self.renderer.rebuild();
    }

    /// The app's own settings: the surface colour, the cursor.
    pub fn state(&mut self) -> &mut State {
        self.renderer.state()
    }

    /// Draw one frame.
    pub fn draw(&mut self) -> Result<DrawResult, GlError> {
        let Some(session) = session_handle(self.session) else {
            return Err(GlError::Gl(
                "the renderer's session is gone, so there is no frame to draw".to_owned(),
            ));
        };
        let options = self.options;
        // `with_frame` answers `None` when the engine has no grid yet — a
        // surface that arrived before the first layout. That is not a failure:
        // there is nothing to draw and the next draw will have it.
        match session.with_frame(|bytes| self.frame(bytes, options)) {
            Some(result) => result,
            None => Ok(DrawResult::default()),
        }
    }

    /// Show what the last draw produced.
    pub fn present(&mut self) -> Result<(), GlError> {
        self.renderer.present()
    }

    /// Let go of the window surface. The context, the programs and the atlas
    /// stay: a surface that comes back is a keyboard opening, not a new session.
    pub fn detach(&mut self) {
        self.renderer.backend_mut().detach();
    }

    /// One frame, from the engine's own bytes.
    fn frame(&mut self, bytes: &[u8], options: Options) -> Result<DrawResult, GlError> {
        let Some(grid) = WireGrid::parse(bytes) else {
            return Ok(DrawResult::default());
        };
        let columns = grid.columns();
        let rows = grid.viewport_rows();
        if columns == 0 || rows == 0 || options.width == 0 || options.height == 0 {
            return Ok(DrawResult::default());
        }

        // The grid's shape is the engine's, so the cell is the surface divided
        // by it. A cell measured from the font would be a second answer to a
        // question the engine already answered.
        let cell = CellMetrics {
            width: options.width as f32 / columns as f32,
            height: options.height as f32 / rows as f32,
        };
        if cell != self.options.cell {
            self.options.cell = cell;
            self.renderer.backend_mut().resize(self.options)?;
            // Every sprite is placed from the cell, so a new cell moves all of
            // them, not only the ones whose cells changed.
            self.renderer.rebuild();
        }
        self.glyphs.set_cell(cell);

        // The cursor is the frame's answer, not the app's: the app does not
        // parse frames any more, so the engine's own five values are the only
        // ones that can agree with the cells they point at.
        let mut state = *self.renderer.state();
        state.cursor = grid.cursor().map(cursor_of);
        *self.renderer.state() = state;

        self.mark_damage(&grid);
        self.mark_cursor(&grid);

        let mut glyphs = Glyphs::new(&mut self.glyphs, &grid);
        let result = self.renderer.draw(&grid, &mut glyphs)?;

        // The text pass uploaded the atlas's new rows; the next frame needs only
        // what was added after this one. A frame that drew no text uploaded
        // nothing, and its rows stay dirty for the frame that does.
        if result.uploaded_bytes > 0 {
            self.glyphs.clear_dirty();
        }
        Ok(result)
    }

    /// Mark the rows the engine says changed.
    ///
    /// A full frame is every row: a resize, a full redraw or a viewport move
    /// makes the per-row answer meaningless.
    fn mark_damage(&mut self, grid: &WireGrid<'_>) {
        if grid.dirty_full() {
            self.renderer.mark_all();
            return;
        }
        if !grid.dirty_partial() {
            return;
        }
        for row in grid.dirty_rows() {
            // The rows are the frame's own — the captured rows, overscan
            // included — which is the space the damage array is in.
            self.renderer.mark(row);
        }
    }

    /// Mark the rows a cursor move touched.
    ///
    /// A bar or an underline changes what is painted, not what the cells hold,
    /// so its row is drawn again and its glyphs are left alone. A block cursor
    /// swaps the cell's colours, which is a change of content.
    fn mark_cursor(&mut self, grid: &WireGrid<'_>) {
        let cursor = self.renderer.settings().cursor;
        if cursor == self.cursor {
            return;
        }
        let overscan = grid.overscan_above() as i32;
        for old in [self.cursor, cursor].into_iter().flatten() {
            let row = old.row + overscan;
            if row < 0 {
                continue;
            }
            if old.shape == CursorShape::Block || old.shape == CursorShape::HollowBlock {
                self.renderer.mark(row as u32);
            } else {
                self.renderer.mark_cursor_row(row as u32);
            }
        }
        self.cursor = cursor;
    }
}

/// The frame's cursor as the renderer draws it.
fn cursor_of(cursor: WireCursor) -> Cursor {
    let shape = match cursor.style {
        2 => CursorShape::Bar,
        3 => CursorShape::Underline,
        4 => CursorShape::HollowBlock,
        _ => CursorShape::Block,
    };
    Cursor::new(cursor.column, cursor.row, shape, colour(cursor.colour))
}

/// A packed `R, G, B, A` colour as the shaders take it.
fn colour(packed: u32) -> [f32; 4] {
    let channel = |shift: u32| ((packed >> shift) & 0xFF) as f32 / 255.0;
    [channel(0), channel(8), channel(16), channel(24)]
}
