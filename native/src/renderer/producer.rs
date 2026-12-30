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

use std::ffi::c_void;
use std::time::{Duration, Instant};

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

/// How long the bell's flash lasts, in seconds.
///
/// Long enough to see over a keyboard, short enough not to be a colour the
/// terminal now has. The app's Kotlin renderer used the same quarter second.
const BELL_FLASH_SECS: f32 = 0.3;

/// How long one half of a cursor blink lasts, in milliseconds.
const BLINK_HALF_MS: u128 = 500;

/// The frame interval while something is animating.
///
/// The blink's own halves are half a second apart; thirty frames a second is
/// more than enough to land them within a frame of the clock.
const ANIMATION_FRAME_MS: u64 = 33;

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
    /// Whether the engine wants the cursor to blink.
    blinking: bool,
    /// Whether the blink is in its visible half right now.
    blink_on: bool,
    /// When the current blink phase started.
    blink_base: Instant,
    /// When the bell rang, while its flash is still running.
    bell: Option<Instant>,
    /// Overscan rows above the viewport in the last frame.
    overscan_above: u32,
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
            blinking: false,
            blink_on: true,
            blink_base: Instant::now(),
            bell: None,
            overscan_above: 0,
        }
    }

    /// The surface has a new size, in pixels.
    pub fn resize(&mut self, options: Options) -> Result<(), GlError> {
        self.options = options;
        self.renderer.backend_mut().resize(options)
    }

    /// The measured cell changed. Placement follows the measurement, never the
    /// surface divided by the engine's grid: those disagree while a resize is
    /// in flight and stretching the picture to reconcile them is the bug.
    pub fn cell(&mut self, cell: CellMetrics) -> Result<(), GlError> {
        if cell.width <= 0.0 || cell.height <= 0.0 || cell == self.options.cell {
            return Ok(());
        }
        self.options.cell = cell;
        self.glyphs.set_cell(cell);
        self.renderer.backend_mut().resize(self.options)?;
        self.renderer.rebuild();
        Ok(())
    }

    /// Glyphs are rasterised at `size_px` from now on.
    pub fn font(&mut self, size_px: f32) {
        if size_px <= 0.0 || (size_px - self.glyphs.size_px()).abs() < 0.01 {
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

    /// A program rang the bell: the flash starts now.
    pub fn bell(&mut self) {
        self.bell = Some(Instant::now());
        self.renderer.state().bell_alpha = 1.0;
    }

    /// The picture's sub-row shift, in pixels.
    ///
    /// Only the projection changes: the cells did not move, so no row is built
    /// again. Every row is painted, because every row is drawn at the new
    /// offset — a partial redraw would leave the rows it did not name where
    /// they were, which is the picture moving in strips.
    pub fn scroll(&mut self, offset_px: f32) -> Result<(), GlError> {
        if (self.options.scroll_offset_px - offset_px).abs() < 0.01 {
            return Ok(());
        }
        self.options.scroll_offset_px = offset_px;
        self.renderer.backend_mut().resize(self.options)?;
        self.renderer.redraw();
        Ok(())
    }

    /// Paint the whole picture again from the cells the engine has now.
    ///
    /// A selection swaps a cell's colours without the engine marking its row
    /// dirty, and a frame drawn from the renderer's own unchanged cells would
    /// draw the selection the user had a moment ago.
    pub fn repaint(&mut self) {
        self.renderer.rebuild();
    }

    /// Draw into a window that came back, without rebuilding the context.
    ///
    /// # Safety
    ///
    /// `window` must be an `ANativeWindow` the caller owns, as in
    /// `GlBackend::attach`.
    pub unsafe fn attach(&mut self, window: *mut c_void) -> Result<(), GlError> {
        unsafe { self.renderer.backend_mut().attach(window)? };
        self.renderer.backend_mut().resize(self.options)?;
        // The new window has drawn nothing: every row is new to it.
        self.renderer.rebuild();
        Ok(())
    }

    /// How soon a frame of the animation is due, or `None` when nothing moves
    /// on its own.
    pub fn frame_interval(&self) -> Option<Duration> {
        if self.bell.is_some() {
            return Some(Duration::from_millis(ANIMATION_FRAME_MS));
        }
        if self.blinking && self.cursor.is_some() {
            return Some(Duration::from_millis(ANIMATION_FRAME_MS));
        }
        None
    }

    /// Advance the bell's flash and the cursor's blink, and draw the frame they
    /// reached.
    pub fn animate(&mut self) -> Result<Option<DrawResult>, GlError> {
        let now = Instant::now();
        let mut changed = false;

        if let Some(started) = self.bell {
            let elapsed = now.duration_since(started).as_secs_f32();
            if elapsed >= BELL_FLASH_SECS {
                self.bell = None;
                self.renderer.state().bell_alpha = 0.0;
            } else {
                self.renderer.state().bell_alpha = 1.0 - elapsed / BELL_FLASH_SECS;
            }
            changed = true;
        }

        let mut content_changed = false;
        if self.blinking && self.cursor.is_some() {
            let half = now.duration_since(self.blink_base).as_millis() / BLINK_HALF_MS;
            let on = half % 2 == 0;
            if on != self.blink_on {
                self.blink_on = on;
                changed = true;
                if let Some(cursor) = self.cursor {
                    if cursor.shape == CursorShape::Block {
                        // A block inverts its cell's colours, so flipping it
                        // changes the glyph's ink too, not just the background.
                        let row = cursor.row + self.overscan_above as i32;
                        if row >= 0 {
                            self.renderer.mark(row as u32);
                            content_changed = true;
                        }
                    }
                }
            }
            self.show_cursor();
        }

        if !changed {
            return Ok(None);
        }
        if !content_changed {
            self.renderer.redraw();
        }
        let result = self.draw()?;
        self.present()?;
        Ok(Some(result))
    }

    /// Show the cursor, or hide it in the dark half of its blink.
    fn show_cursor(&mut self) {
        let cursor = if self.blink_on { self.cursor } else { None };
        self.renderer.state().cursor = cursor;
    }

    /// The frame's cursor, and whether it blinks, as this frame's state.
    ///
    /// A cursor that moved or changed shape starts its blink visible: a blink
    /// that began in the dark half would draw nothing for half a second after
    /// every keystroke, which reads as a cursor that is gone.
    fn set_cursor(&mut self, cursor: Option<Cursor>, blinking: bool) {
        if cursor != self.cursor || blinking != self.blinking {
            self.cursor = cursor;
            self.blinking = blinking;
            self.blink_on = true;
            self.blink_base = Instant::now();
        }
        self.show_cursor();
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
        match session.with_frame(|bytes, images| self.frame(bytes, images, options)) {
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
    fn frame(
        &mut self,
        bytes: &[u8],
        images: &[u8],
        options: Options,
    ) -> Result<DrawResult, GlError> {
        let Some(grid) = WireGrid::parse(bytes) else {
            return Ok(DrawResult::default());
        };
        self.overscan_above = grid.overscan_above();
        let columns = grid.columns();
        let rows = grid.viewport_rows();
        if columns == 0 || rows == 0 || options.width == 0 || options.height == 0 {
            return Ok(DrawResult::default());
        }

        // The host measured the cell. The renderer uses that measurement
        // unchanged; if the engine's grid still has the old shape, the extra
        // cells are clipped by the projection rather than stretched to fit.
        let cell = options.cell;
        self.glyphs.set_cell(cell);

        // The pictures a program drew: where they are and, when new, their
        // pixels. A frame whose pictures changed is a frame to draw again.
        if self.renderer.images_mut().update_clipped(
            images,
            cell,
            Some((options.width, options.height)),
            options.scroll_offset_px,
        ) {
            self.renderer.redraw();
        }

        // The cursor is the frame's answer, not the app's: the app does not
        // parse frames any more, so the engine's own five values are the only
        // ones that can agree with the cells they point at.
        // The rows first, and the cursor after: `mark_cursor` compares the
        // engine's cursor with the one the last frame drew, and the frame's own
        // cursor is that comparison's answer.
        self.mark_damage(&grid);
        self.mark_cursor(&grid);

        if let Some(cursor) = grid.cursor() {
            self.set_cursor(
                Some(cursor_of(cursor, options.cell.width, options.cell.height)),
                cursor.blinking,
            );
        } else {
            self.set_cursor(None, false);
        }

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
        // The engine's cursor, not the one the last frame drew: in the dark
        // half of a blink the drawn cursor is `None`, and comparing against it
        // would mark the row twice a second for a cursor that never moved.
        let cursor = grid
            .cursor()
            .map(|cursor| cursor_of(cursor, self.options.cell.width, self.options.cell.height));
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
    }
}

/// The frame's cursor as the renderer draws it.
///
/// The engine's numbers are Ghostty's own: 0 is a bar, 1 a block, 2 an
/// underline and 3 a hollow block. They were read as if they started at one,
/// which drew an underline as a bar and a hollow block as an underline.
fn cursor_of(cursor: WireCursor, cell_width: f32, cell_height: f32) -> Cursor {
    let shape = match cursor.style {
        0 => CursorShape::Bar,
        2 => CursorShape::Underline,
        3 => CursorShape::HollowBlock,
        _ => CursorShape::Block,
    };
    Cursor::new_in_cell(
        cursor.column,
        cursor.row,
        shape,
        colour(cursor.colour),
        cell_width,
        cell_height,
    )
}

/// A packed `R, G, B, A` colour as the shaders take it.
fn colour(packed: u32) -> [f32; 4] {
    let channel = |shift: u32| ((packed >> shift) & 0xFF) as f32 / 255.0;
    [channel(0), channel(8), channel(16), channel(24)]
}
