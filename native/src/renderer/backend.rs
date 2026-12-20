//! The graphics API seam.
//!
//! Ghostty writes its renderer once and binds it to a graphics API with
//! `GenericRenderer(OpenGL)` — one code base, two backends, no `#ifdef` in the
//! drawing code. Rust has no comptime type parameter, so the same seam is a
//! trait: `Renderer<B: Backend>` holds the state, the atlas and the shaper and
//! asks the backend for a surface, a pipeline and a present.
//!
//! ## Why the seam exists at all
//!
//! Android has one graphics API worth targeting, so a trait for a single
//! implementation looks like an abstraction with no customer. It has two. The
//! PNG preview is a second backend — the same cells, the same atlas, drawn to a
//! buffer instead of a surface — and today that path (`renderer/snapshot.rs`)
//! carries its own copy of the cell rules. Two copies are two answers, and the
//! wrong one is invisible until a preview disagrees with the screen. The trait
//! is what makes the second copy unnecessary.
//!
//! ## What a backend is asked for
//!
//! Not a frame: a **pass**. The generic layer decides what is drawn and in what
//! order — Ghostty's `generic.zig` rules — and a backend knows only how to draw
//! one pass. That split is what makes the order testable with a backend that
//! records the passes instead of drawing them, which is the only way to check
//! "a cursor blink must not redraw the text" without a GPU.

use std::ops::Range;

use super::cells::Cells;
use super::damage::Damage;
use super::generic::cursor::Cursor;
use super::size::CellMetrics;

/// The size and scale a backend draws into.
///
/// The pixel size and the display scale travel together because every
/// measurement in the renderer is in device pixels, and a surface that reports
/// one without the other gives cell widths that are right on one phone and half
/// on the next.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Options {
    /// The surface width, in device pixels.
    pub width: u32,
    /// The surface height, in device pixels.
    pub height: u32,
    /// Device pixels per logical pixel. Used for hairlines, not for layout.
    pub scale: f32,
    /// The cell the font measured, in pixels.
    ///
    /// A backend draws in cells: the projection maps pixels, and the cell is what
    /// turns a grid position into pixels. It travels with the surface because the
    /// two are read together, and a backend that guessed one from the other would
    /// put every glyph a fraction off its cell on the phone whose font differs from
    /// the one it was written on.
    pub cell: CellMetrics,
    /// The picture's sub-row shift, in pixels. The whole grid is drawn moved
    /// down by this, so a drag follows the finger between rows instead of
    /// stepping a line at a time.
    pub scroll_offset_px: f32,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            width: 0,
            height: 0,
            scale: 1.0,
            cell: CellMetrics::default(),
            scroll_offset_px: 0.0,
        }
    }
}

/// Where a picture sits relative to the text.
///
/// Ghostty's order, and the Kotlin renderer's: a program can put a picture under
/// the cell backgrounds, between the backgrounds and the glyphs, or over the
/// glyphs. Drawn in any other order, a background of a full-screen program covers
/// the picture a program drew behind it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageLayer {
    /// Under everything the terminal draws.
    BelowBackground,
    /// Over the backgrounds, under the glyphs.
    BelowText,
    /// Over the glyphs, under the cursor.
    AboveText,
}

/// The glyph atlas, as the text pass needs it.
///
/// The atlas is the rasteriser's, not the backend's: the masks are made by the
/// glyph writer that also knows which cells are letters, and a backend that
/// owned them would have to know what a font is. So the whole thing crosses as
/// a value — the texture's side, the rows that changed, every texel — and the
/// backend uploads it and samples it.
///
/// `scale` is how much larger the masks were rasterised than the font is: one
/// today, because the rasteriser draws at the font's own size.
pub struct AtlasUpload<'a> {
    /// The texture's side, in texels: it is square.
    pub size: u32,
    /// How much larger the masks were rasterised than the font is.
    pub scale: f32,
    /// The rows that changed since the last upload, or `None` when nothing did.
    pub dirty: Option<Range<u32>>,
    /// Every texel, row-major.
    pub pixels: &'a [u8],
    /// Bytes per texel: one for coverage, four for a colour atlas.
    pub channels: u8,
}

/// One pass a backend can draw.
///
/// Every variant borrows what it draws from, so a pass cannot outlive the frame
/// it was built for and a backend cannot keep last frame's cells by mistake.
pub enum Pass<'a> {
    /// The whole surface in one colour: the terminal's background. Drawn before
    /// anything else, so the strip the grid does not cover is the background
    /// rather than whatever the last frame left there.
    Surface {
        /// The colour, as `rgba` in `0.0`..`1.0`. Alpha is zero for a
        /// transparent background.
        colour: [f32; 4],
    },
    /// The pictures a program drew, for one layer.
    Images {
        /// Which layer's pictures.
        layer: ImageLayer,
        /// Every picture of the frame, in paint order.
        images: &'a [super::images::ImageDraw],
    },
    /// The cell backgrounds and their decoration rules.
    Backgrounds {
        /// The buffered cells.
        cells: &'a Cells,
        /// Which rows changed, so a backend that keeps per-row buffers knows
        /// what to upload.
        damage: &'a Damage,
    },
    /// The glyphs, from the grayscale atlas.
    Text {
        /// The buffered cells; the sprites are in row order.
        cells: &'a Cells,
        /// The byte range of the sprite buffer that changed, for the upload.
        upload: Range<usize>,
        /// The atlas the sprites' texels come from, or `None` when the writer
        /// has no atlas — a frame with no glyphs needs none.
        atlas: Option<AtlasUpload<'a>>,
        /// The colour atlas, for the sprites drawn from a picture rather than
        /// from coverage. A sprite's flag says which of the two it is.
        colour: Option<AtlasUpload<'a>>,
    },
    /// The cursor, as one quad in cell units.
    Cursor {
        /// Where and how it is drawn.
        cursor: &'a Cursor,
    },
    /// The bell's flash, over everything.
    Bell {
        /// How strong the flash is this frame, `0.0`..`1.0`.
        alpha: f32,
        /// The colour the wash is in: the app's accent, from the theme.
        colour: [f32; 4],
    },
}

impl Pass<'_> {
    /// The pass's name, for a log line or a test that records passes.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Surface { .. } => "surface",
            Self::Images { .. } => "images",
            Self::Backgrounds { .. } => "backgrounds",
            Self::Text { .. } => "text",
            Self::Cursor { .. } => "cursor",
            Self::Bell { .. } => "bell",
        }
    }
}

/// What one pass cost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PassReport {
    /// How many draw calls the pass made.
    pub draw_calls: u32,
    /// How many instances it drew: glyphs, cells or quads.
    pub drawn: u32,
}

/// A graphics API the renderer can draw through.
///
/// The associated `Error` is the backend's own, because a GL error and a PNG
/// encode error have nothing in common and flattening them into one enum makes
/// the message worse for both. The drawing code only ever asks whether a call
/// succeeded.
pub trait Backend {
    /// What went wrong in this backend.
    type Error;

    /// Take a new surface size. Called on the render thread, never mid-frame.
    fn resize(&mut self, options: Options) -> Result<(), Self::Error>;

    /// Draw one pass.
    ///
    /// Called in the order the renderer decides, on the thread that owns the
    /// context. A backend that has no pipeline for a pass reports nothing rather
    /// than failing: the picture a pass would have drawn is a pass the backend
    /// does not have.
    fn draw(&mut self, pass: Pass<'_>) -> Result<PassReport, Self::Error>;

    /// Show what was drawn since the last present.
    fn present(&mut self) -> Result<(), Self::Error>;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A backend that draws nothing, so the seam's own rules can be checked
    /// without a GPU. Every other test in the renderer uses this.
    #[derive(Default)]
    struct NullBackend {
        options: Options,
        presents: u32,
    }

    impl NullBackend {
        fn options(&self) -> Options {
            self.options
        }
    }

    impl Backend for NullBackend {
        type Error = std::convert::Infallible;

        fn resize(&mut self, options: Options) -> Result<(), Self::Error> {
            self.options = options;
            Ok(())
        }

        /// Draws nothing, on purpose: this backend exists so the renderer's own
        /// rules can be checked on a machine with no GPU.
        fn draw(&mut self, _pass: Pass<'_>) -> Result<PassReport, Self::Error> {
            Ok(PassReport::default())
        }

        fn present(&mut self) -> Result<(), Self::Error> {
            self.presents += 1;
            Ok(())
        }
    }

    #[test]
    fn a_backend_reports_the_size_it_was_asked_for() {
        let mut backend = NullBackend::default();
        let options = Options { width: 1080, height: 2400, scale: 2.75, ..Options::default() };
        backend.resize(options).unwrap();

        assert_eq!(backend.options().width, 1080);
        assert_eq!(backend.options().scale, 2.75);
    }

    #[test]
    fn a_new_size_replaces_the_old_one_rather_than_adding_to_it() {
        let mut backend = NullBackend::default();
        backend.resize(Options { width: 100, height: 100, scale: 1.0, ..Options::default() }).unwrap();
        backend.resize(Options { width: 200, height: 50, scale: 3.0, ..Options::default() }).unwrap();

        assert_eq!(
            backend.options(),
            Options { width: 200, height: 50, scale: 3.0, ..Options::default() }
        );
    }
}
