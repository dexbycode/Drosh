//! Font shaping and glyph rasterization for the terminal.
//!
//! Inspired by: github.com/ghostty-org/ghostty — `src/font/shaper/harfbuzz.zig`
//! and `src/font/shaper/feature.zig` (the shaper's run iterator and the feature
//! list).
//! Adapted for Drosh — dev.drosh.
//!
//! Changes: Ghostty calls HarfBuzz and FreeType through Zig. Here the same two
//! jobs are done by two pure-Rust crates — `harfrust` for shaping and `swash`
//! for rasterization — so the Android build needs no extra native library
//! beside the engine.
//!
//! ## Why HarfRust and not RustyBuzz
//!
//! `rustybuzz` is archived (the repository was archived on 2026-07-26 and its
//! README points at the fork). HarfRust is that fork: the same shaping
//! algorithm, kept in step with HarfBuzz (v15.1.0 at the version pinned here),
//! and the one that will still take fixes. A terminal's shaping is not a place
//! to carry a dependency nobody maintains.
//!
//! ## Why a font module at all
//!
//! Drawing one glyph per cell is enough for ASCII and most of a shell's
//! output. It is not enough for a ligature (`!=` becoming one glyph), for a
//! combining sequence that changes the base's shape, or for a script such as
//! Arabic or Devanagari where a character's shape depends on its neighbours.
//! Those are the font's decision, made by shaping a whole run of text at once,
//! and they cannot be made from a single codepoint at a time.
//!
//! This module is deliberately free of the terminal and of JNI: it takes text
//! and font bytes, and gives back glyph ids, advances and coverage masks. The
//! renderer decides where the glyphs land on the grid.

pub mod atlas;
/// Colour glyphs: COLR v1 painting, which swash cannot do.
pub mod color_v1;
pub mod codepoint_map;
pub mod deferred;
pub mod discovery;
pub mod shaper;

pub use deferred::{Collection, DeferredFace, FaceId, PRIMARY};

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use harfrust::{
    font::Font, shape as shape_run, Buffer, ClusterLevel, Direction, Feature, ShapeOptions,
    ShaperFont, Tag,
};
use swash::scale::image::Content;
use swash::scale::{Render, ScaleContext, Source, StrikeWith};
use swash::zeno::Format;
use swash::FontRef as SwashFont;

/// The one feature a terminal asks the font for.
///
/// Ghostty's `default_features` is exactly this: standard ligatures on. The
/// font's own defaults are applied by the shaper besides it, which is what
/// makes kerning and the script's required features work.
///
/// Built per call rather than held in a `static`: `Feature::new` is not a const
/// fn, and one four-byte tag is not worth a lazily initialised global.
fn features() -> [Feature; 1] {
    // One when the user wants ligatures, zero when they do not: a feature with
    // value zero is how the shaper is told to leave the font's own `liga`
    // alone, and a terminal that shows `!=` as one glyph is a preference, not
    // a law.
    let on = u32::from(LIGATURES.load(Ordering::Relaxed));
    [Feature::new(Tag::new(b"liga"), on, ..)]
}

/// Whether the shaper may join characters with the font's ligatures.
static LIGATURES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Turn the font's ligatures on or off.
///
/// The shaping cache is dropped: every run shaped with the old setting is an
/// answer to a different question.
pub fn set_ligatures(on: bool) {
    if LIGATURES.swap(on, Ordering::Relaxed) == on {
        return;
    }
    // The generation counter is what a renderer keys its shaped rows on, so the
    // setting reaches the draw path the same way a new face does.
    bump();
}

/// Whether ligatures are on.
pub fn ligatures() -> bool {
    LIGATURES.load(Ordering::Relaxed)
}

/// A glyph the renderer can draw: its id, its place in the run, and its size.
///
/// The positions are in pixels at the size the run was shaped at; the renderer
/// places the glyph on the grid using the cluster its codepoint started in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapedGlyph {
    /// The glyph's id in the face.
    pub glyph_id: u32,
    /// The index of the codepoint in the input this glyph starts at.
    pub cluster: u32,
    /// The glyph's x position: the pen before it, plus its own offset.
    pub offset: f32,
    /// How far the pen advances after the glyph, in pixels.
    pub advance: f32,
}

/// An eight-bit coverage mask.
#[derive(Clone, Debug)]
pub struct GlyphMask {
    /// The mask's width in texels.
    pub width: u32,
    /// The mask's height in texels.
    pub height: u32,
    /// The mask's left edge, in texels, measured right from the glyph's pen
    /// origin. Negative when the outline starts left of the pen.
    pub left: i32,
    /// The mask's top edge, in texels, measured down from the glyph's pen
    /// origin. Negative when the outline rises above the pen.
    pub top: i32,
    /// One byte per texel, row-major from the top-left.
    pub coverage: Vec<u8>,
}

/// What the rasteriser made of one glyph.
///
/// A glyph is usually coverage: one byte per texel, tinted by the cell's colour.
/// An emoji is not — it is a picture, and tinting it would turn a face into a
/// shadow of itself. The two are different atlases, so the caller has to know
/// which one it is holding.
#[derive(Clone, Debug)]
pub enum GlyphImage {
    /// Coverage: draw it in the cell's colour.
    Gray(GlyphMask),
    /// A picture: draw its own colours.
    Colour(crate::font::atlas::ColorMask),
}

/// A font that can shape runs and rasterize their glyphs.
pub struct FontBook {
    /// The font's bytes. Leaked on purpose: both handles below borrow them for
    /// the process's lifetime, and a font loaded once and used for every frame
    /// is exactly the case where a leak is bounded and simpler than a
    /// self-referential struct.
    bytes: &'static [u8],
    /// The face's index inside those bytes: zero for a plain font file, and
    /// the entry's number when the file is a collection (`.ttc`).
    index: u32,
    /// The shaping face, at the font's default instance.
    font: Font,
    /// The same face for metrics and rasterization.
    view: SwashFont<'static>,
    /// The face's metrics, in font units, taken once at load.
    metrics: swash::Metrics,
    /// The same metrics per glyph: the advances, in font units.
    glyphs: swash::GlyphMetrics<'static>,
    /// The scaler's context: hinting and outline caches, and the scratch space
    /// a mask is built in. Held rather than made per glyph — a frame asks for
    /// hundreds of glyphs, and a fresh context per call would rebuild every
    /// cache for each one.
    scaler: Mutex<ScaleContext>,
}

impl FontBook {
    /// Parse a font's first face.
    pub fn load(bytes: &[u8]) -> Result<Self, FontError> {
        Self::load_index(bytes, 0)
    }

    /// Parse one face of a font, or one entry of a collection.
    pub fn load_index(bytes: &[u8], index: u32) -> Result<Self, FontError> {
        let owned: &'static [u8] = Box::leak(bytes.to_vec().into_boxed_slice());
        // `Blob::Static` borrows the slice rather than copying it, so the
        // shaper and the scaler are two views of the one allocation.
        let base = Font::new(owned, index).ok_or(FontError::Face)?;
        let font = base.instance_builder().build();
        let view = SwashFont::from_index(owned, index as usize).ok_or(FontError::Face)?;
        let metrics = view.metrics(&[]);
        let glyphs = view.glyph_metrics(&[]);
        Ok(Self {
            bytes: owned,
            index,
            font,
            view,
            metrics,
            glyphs,
            scaler: Mutex::new(ScaleContext::new()),
        })
    }

    /// The face's design size, in font units.
    pub fn units_per_em(&self) -> u16 {
        self.metrics.units_per_em
    }

    /// The index of this face inside the file it was read from.
    pub fn index(&self) -> u32 {
        self.index
    }

    /// The face's glyph id for one character, or `None` for a character it has
    /// no outline for.
    ///
    /// Glyph 0 is the face's "missing glyph" and is not an answer: a preview
    /// that drew every unknown character as a box would look broken rather
    /// than blank, so the caller falls through to drawing nothing.
    pub fn glyph_id(&self, character: char) -> Option<u32> {
        let id = self.view.charmap().map(character);
        if id == 0 {
            None
        } else {
            Some(u32::from(id))
        }
    }

    /// How many pixels one font unit is, at [size_px].
    ///
    /// The font's own units are the only ones the face knows; every number
    /// below is a unit count multiplied by this. Size means pixels per em, the
    /// way Android's text size and the cell both mean it.
    fn unit(&self, size_px: f32) -> f32 {
        let upem = self.metrics.units_per_em;
        if upem == 0 {
            return 0.0;
        }
        size_px / f32::from(upem)
    }

    /// How far above the baseline the face reaches at [size_px].
    ///
    /// A coverage mask is positioned from the pen on the baseline; without the
    /// ascent there is nothing to turn a cell's top edge into a baseline.
    pub fn ascent(&self, size_px: f32) -> f32 {
        self.metrics.ascent * self.unit(size_px)
    }

    /// How far the face's line box reaches below the baseline, as a positive
    /// number of pixels. A descent is stored as a negative number.
    pub fn descent(&self, size_px: f32) -> f32 {
        -self.metrics.descent * self.unit(size_px)
    }

    /// Shape one run of text at [size_px].
    ///
    /// A run is one line of the viewport: shaping across a line break would
    /// let a ligature join two screen rows, which the grid cannot draw.
    ///
    /// The shaper works in font units and has no size of its own, so the
    /// advances and offsets are scaled by the caller — the same manual step
    /// Ghostty does with HarfBuzz's 26.6 fixed point.
    pub fn shape(&self, text: &str, size_px: f32) -> Vec<ShapedGlyph> {
        if size_px <= 0f32 || text.is_empty() {
            return Vec::new();
        }

        let shaper = ShaperFont::new(&self.font);
        let mut buffer = Buffer::new();
        // The cluster is the codepoint's index in the run, not its byte offset:
        // the renderer uses it as the cell the glyph belongs to, and a byte
        // offset would put every glyph after a multi-byte character one cell
        // too far right.
        for (index, codepoint) in text.chars().enumerate() {
            buffer.push(codepoint as u32, index as u32);
        }
        // A terminal's grid is strictly increasing in X. Ghostty forces LTR
        // for the same reason and says so: RTL in a terminal is not drawn.
        // Setting it before the guess means the guess leaves it alone.
        buffer.set_direction(Direction::LeftToRight);
        buffer.set_cluster_level(ClusterLevel::Characters);
        buffer.guess_segment_properties();

        let features = features();
        let options = ShapeOptions::new().features(&features);
        if let Err(error) = shape_run(&shaper, &mut buffer, options) {
            log::warn!("drosh-native: shaping refused a run: {error}");
            return Vec::new();
        }

        let infos = buffer.glyph_infos();
        let positions = buffer.glyph_positions();
        let scale = self.unit(size_px);

        let mut out = Vec::with_capacity(infos.len());
        let mut pen = 0f32;
        for (info, position) in infos.iter().zip(positions.iter()) {
            let advance = position.x_advance as f32 * scale;
            let offset = (pen + position.x_offset as f32 * scale).round();
            out.push(ShapedGlyph {
                glyph_id: info.glyph_id,
                cluster: info.cluster,
                offset,
                advance,
            });
            pen += advance;
        }
        out
    }

    /// How far the pen moves after one glyph at [size_px], in pixels.
    ///
    /// This is the number a cell has to match: a glyph drawn wider than its
    /// cell spills into the next one, and the spill of a whole line is the
    /// last column running off the screen.
    pub fn advance(&self, glyph_id: u32, size_px: f32) -> Option<f32> {
        if glyph_id > u16::MAX as u32 || size_px <= 0f32 {
            return None;
        }
        // In font units, scaled by the em: the same arithmetic the shaper does
        // for [`FontBook::shape`], so one glyph's advance and a shaped run's
        // advance cannot disagree.
        let units = self.glyphs.advance_width(glyph_id as u16);
        let advance = units * self.unit(size_px);
        if advance > 0.0 {
            Some(advance)
        } else {
            None
        }
    }

    /// Rasterize one glyph, as a picture when the face has one.
    ///
    /// The colour sources are asked first and the coverage path is the fallback:
    /// a face can hold some glyphs as bitmaps and the rest as outlines, and a
    /// single font family may mix both.
    pub fn rasterize_image(&self, glyph_id: u32, size_px: f32) -> Option<GlyphImage> {
        if let Some(mask) = self.rasterize_colour(glyph_id, size_px) {
            return Some(GlyphImage::Colour(mask));
        }
        if let Some(mask) = self.paint_colour_v1(glyph_id, size_px) {
            return Some(GlyphImage::Colour(mask));
        }
        self.rasterize(glyph_id, size_px).map(GlyphImage::Gray)
    }

    /// Paint a COLR v1 glyph, which swash cannot.
    ///
    /// The face is parsed again here rather than kept beside the swash handle:
    /// `skrifa` and `swash` read the same bytes through different types, and a
    /// parse is a handful of table headers, not a copy of the font.
    fn paint_colour_v1(&self, glyph_id: u32, size_px: f32) -> Option<crate::font::atlas::ColorMask> {
        let font = skrifa::FontRef::from_index(self.bytes, self.index).ok()?;
        crate::font::color_v1::render(&font, glyph_id, size_px)
    }

    /// Rasterize one glyph as an RGBA picture, when the face holds it as one.
    fn rasterize_colour(
        &self,
        glyph_id: u32,
        size_px: f32,
    ) -> Option<crate::font::atlas::ColorMask> {
        if glyph_id > u16::MAX as u32 || size_px <= 0f32 {
            return None;
        }
        // A panic elsewhere must not make this face undrawable: the scaler is a
        // cache, and a poisoned lock still holds a usable one.
        let mut scaler = self.scaler.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut scaler = scaler.builder(self.view).size(size_px).hint(false).build();
        let render = Render::new(&[
            Source::ColorBitmap(StrikeWith::BestFit),
            Source::ColorOutline(0),
        ]);
        let image = render.render(&mut scaler, glyph_id as u16)?;
        if image.content != Content::Color {
            // An outline asked for as RGBA is a mask with three identical
            // channels; that is coverage, and the grey path draws it.
            return None;
        }
        let width = image.placement.width;
        let height = image.placement.height;
        if width == 0 || height == 0 || width > MAX_MASK || height > MAX_MASK {
            return None;
        }
        if image.data.len() < (width * height * 4) as usize {
            return None;
        }
        Some(crate::font::atlas::ColorMask {
            width,
            height,
            left: image.placement.left,
            // Measured down from the baseline, the way a mask is placed.
            top: -image.placement.top,
            rgba: image.data[..(width * height * 4) as usize].to_vec(),
        })
    }

    /// Rasterize one glyph at [size_px] into an alpha mask.
    ///
    /// The size is used as given, not rounded: the mask is drawn at the size it
    /// was rasterised at, so the coverage is computed on the same pixel grid the
    /// screen has. Rounding moved the glyph's advance away from the cell it has
    /// to fit, and the whole line drifted right by that fraction.
    pub fn rasterize(&self, glyph_id: u32, size_px: f32) -> Option<GlyphMask> {
        if glyph_id > u16::MAX as u32 || size_px <= 0f32 {
            return None;
        }
        // A panic elsewhere must not make this face undrawable: the scaler is a
        // cache, and a poisoned lock still holds a usable one.
        let mut scaler = self.scaler.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut scaler = scaler.builder(self.view).size(size_px).hint(false).build();
        // A face may hold a glyph as an outline, as a bitmap strike, or as a
        // colour bitmap — an emoji font has no outlines at all. Asking for all
        // three in that order is what draws an emoji at all; the answer is
        // coverage for now, so a colour emoji is drawn as its silhouette until
        // the colour pass takes the RGBA image.
        let mut render = Render::new(&[
            Source::ColorBitmap(StrikeWith::BestFit),
            Source::Bitmap(StrikeWith::BestFit),
            Source::Outline,
        ]);
        render.format(Format::Alpha);
        let image = render.render(&mut scaler, glyph_id as u16)?;
        if image.content != Content::Mask {
            // A colour bitmap is four bytes per texel, and taking the first
            // third of them as coverage drew the top-left corner of an RGBA
            // buffer as an alpha mask: not a silhouette, a smear.
            return None;
        }

        let width = image.placement.width;
        let height = image.placement.height;
        if width == 0 || height == 0 || width > MAX_MASK || height > MAX_MASK {
            return None;
        }
        if image.data.len() < (width * height) as usize {
            return None;
        }

        Some(GlyphMask {
            width,
            height,
            left: image.placement.left,
            // Swash measures the top edge up from the baseline; a mask is
            // placed down from it, the way the cell's rows run.
            top: -image.placement.top,
            coverage: image.data[..(width * height) as usize].to_vec(),
        })
    }
}

/// What went wrong while loading a font.
#[derive(Debug)]
pub enum FontError {
    /// The bytes are not a font the parser understands.
    Face,
}

/// The process-wide faces.
///
/// A Drosh session draws with one primary face and a list of fallbacks that
/// answer for the codepoints it lacks. The collection is one lock rather than
/// one per face: a frame walks faces rarely, and a face is parsed under the
/// same lock that guards the list.
static FONT: OnceLock<Mutex<Collection>> = OnceLock::new();

/// How many times the face has been replaced.
///
/// A preview caches its picture keyed by the frame; a new face changes what the
/// same frame looks like, so the counter is part of that key. Without it a font
/// the user installed would not appear until the screen changed.
static FONT_GENERATION: AtomicU64 = AtomicU64::new(0);

/// The current face's generation. See [`FONT_GENERATION`].
pub fn generation() -> u64 {
    FONT_GENERATION.load(Ordering::Relaxed)
}

fn faces() -> &'static Mutex<Collection> {
    FONT.get_or_init(|| Mutex::new(Collection::new()))
}

/// Run [body] on the faces, or [fallback] when the lock is poisoned.
///
/// A poisoned lock means another thread panicked mid-frame. The faces are still
/// the faces — nothing is half-written, because every mutation is one
/// assignment under this lock — so the state is recovered rather than lost.
fn with_faces<T>(body: impl FnOnce(&mut Collection) -> T) -> T {
    match faces().lock() {
        Ok(mut guard) => body(&mut guard),
        Err(poisoned) => body(&mut poisoned.into_inner()),
    }
}

/// Replace the terminal's primary font, or clear every face with an empty byte
/// slice.
///
pub fn set_font(bytes: &[u8]) -> bool {
    set_font_from(bytes, std::path::Path::new(discovery::SYSTEM_FONT_DIR))
}

/// Install the primary face, taking the fallbacks from [font_dir].
///
/// The directory is a parameter so a test can install a face with no system
/// fonts behind it: a test that asks for an emoji must not pick up whatever
/// the machine happens to ship.
pub fn set_font_from(bytes: &[u8], font_dir: &std::path::Path) -> bool {
    let mut guard = match faces().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if bytes.is_empty() {
        guard.clear();
    } else if let Err(error) = guard.set_primary(bytes, 0) {
        log::warn!("drosh-native: the terminal font could not be loaded: {error:?}");
        return false;
    }
    drop(guard);
    // A new primary starts a new list: the old fallbacks were chosen for the
    // old face, and a user who changes font twice would otherwise grow the
    // list twice.
    clear_fallbacks();
    // The device's own faces answer for the codepoints the app's face lacks.
    install_system_fallbacks(font_dir);
    // A new face is a new set of glyph ids; the old answers are wrong now.
    bump();
    true
}

/// Register a fallback face: the bytes of a font file, and the index of the
/// face inside it.
///
/// The bytes are parsed on the first codepoint that needs them, so a list of
/// faces that no frame uses costs only its bytes. Returns the face's id, or
/// `None` when there is no primary face to fall back from.
pub fn add_fallback(bytes: &[u8], index: u32) -> Option<FaceId> {
    let mut guard = match faces().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if guard.primary().is_none() {
        return None;
    }
    let id = guard.add_fallback(DeferredFace::from_slice(bytes, index));
    bump();
    Some(id)
}

/// Register the faces the system ships, after the primary.
///
/// Called when the app installs its own font: the fallback list is not a
/// preference yet, so a session gets the faces the device has without asking.
/// Nothing is read here — discovery lists names, and a face is parsed when a
/// codepoint first needs it — so this costs a handful of `stat` calls.
///
/// Returns how many faces were registered.
pub fn install_system_fallbacks(dir: &std::path::Path) -> usize {
    let candidates = discovery::candidates(dir);
    if candidates.is_empty() {
        return 0;
    }
    let mut guard = match faces().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if guard.primary().is_none() {
        return 0;
    }
    if guard.len() > 1 {
        // Already installed: a font change must not add the device's list a
        // second time, or the search would ask the same face twice per glyph.
        return 0;
    }
    let mut added = 0;
    for candidate in candidates {
        guard.add_fallback(deferred::DeferredFace::from_file(candidate.path, candidate.index));
        added += 1;
    }
    if added > 0 {
        bump();
    }
    added
}

/// How many faces are registered, the primary included.
pub fn face_count() -> usize {
    with_faces(|faces| faces.len())
}

/// Whether a registered face has been parsed yet.
pub fn face_loaded(id: FaceId) -> bool {
    with_faces(|faces| faces.is_loaded(id))
}

/// Drop every fallback, keeping the primary face.
pub fn clear_fallbacks() {
    // Rebuilding the collection is simpler than a truncate that has to keep
    // slot zero's book: take the primary's bytes out, then put them back.
    let mut guard = match faces().lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let primary = guard.deferred(PRIMARY).cloned();
    guard.clear();
    if let Some(face) = primary {
        if let Err(error) = guard.set_primary_face(face) {
            log::warn!("drosh-native: the primary face could not be restored: {error:?}");
        }
    }
    bump();
}

/// A change of faces changes every cached answer.
fn bump() {
    FONT_GENERATION.fetch_add(1, Ordering::Relaxed);
    clear_cache();
}

/// Whether a font has been installed.
pub fn has_font() -> bool {
    with_faces(|faces| faces.primary().is_some())
}

/// Shape a line with the primary face.
pub fn shape(text: &str, size_px: f32) -> Vec<ShapedGlyph> {
    with_faces(|faces| match faces.primary() {
        Some(font) => font.shape(text, size_px),
        None => Vec::new(),
    })
}

/// Rasterize a glyph with the primary face.
pub fn rasterize(glyph_id: u32, size_px: f32) -> Option<GlyphMask> {
    with_faces(|faces| {
        faces.primary()?.rasterize(glyph_id, size_px)
    })
}

/// Shape a line with one face.
pub fn shape_in(face: FaceId, text: &str, size_px: f32) -> Vec<ShapedGlyph> {
    with_faces(|faces| match faces.face(face) {
        Some(font) => font.shape(text, size_px),
        None => Vec::new(),
    })
}

/// Rasterize one glyph of one face, as a picture when it has one.
pub fn rasterize_image_in(face: FaceId, glyph_id: u32, size_px: f32) -> Option<GlyphImage> {
    with_faces(|faces| faces.face(face)?.rasterize_image(glyph_id, size_px))
}

/// The face that covers [character], or `None` when none does.
///
/// The answer is remembered per codepoint (see [`Collection::face_for`]): a
/// frame asks this once per cell, and the walk that answers it happens once
/// per character the session ever prints.
pub fn face_for(character: char) -> Option<FaceId> {
    with_faces(|faces| faces.face_for(character))
}

/// One face's glyph id for a character, when that face covers it.
pub fn glyph_in(face: FaceId, character: char) -> Option<u32> {
    with_faces(|faces| faces.face(face)?.glyph_id(character))
}

/// Rasterize a glyph of one face at [size_px].
pub fn rasterize_in(face: FaceId, glyph_id: u32, size_px: f32) -> Option<GlyphMask> {
    with_faces(|faces| faces.face(face)?.rasterize(glyph_id, size_px))
}

/// One face's advance for a glyph at [size_px], in pixels.
pub fn advance_in(face: FaceId, glyph_id: u32, size_px: f32) -> Option<f32> {
    with_faces(|faces| faces.face(face)?.advance(glyph_id, size_px))
}

/// One face's ascent at [size_px], in pixels above the baseline.
pub fn ascent_in(face: FaceId, size_px: f32) -> Option<f32> {
    with_faces(|faces| faces.face(face).map(|book| book.ascent(size_px)))
}

/// One face's descent at [size_px], in pixels below the baseline.
pub fn descent_in(face: FaceId, size_px: f32) -> Option<f32> {
    with_faces(|faces| faces.face(face).map(|book| book.descent(size_px)))
}

/// The primary face's advance for one glyph at [size_px], in pixels.
pub fn advance(glyph_id: u32, size_px: f32) -> Option<f32> {
    with_faces(|faces| {
        faces.primary()?.advance(glyph_id, size_px)
    })
}

/// The primary face's ascent at [size_px], in pixels above the baseline.
pub fn ascent(size_px: f32) -> Option<f32> {
    with_faces(|faces| faces.primary().map(|book| book.ascent(size_px)))
}

/// The primary face's descent at [size_px], in pixels below the baseline.
pub fn descent(size_px: f32) -> Option<f32> {
    with_faces(|faces| {
        faces.primary().map(|book| book.descent(size_px))
    })
}

/// The primary face's glyph id for one character, or `None` when no face is
/// installed or it has no outline for it.
pub fn glyph_id(character: char) -> Option<u32> {
    with_faces(|faces| faces.primary()?.glyph_id(character))
}

/// A guard against a font whose outline would need an unreasonable mask.
pub(crate) const MAX_MASK: u32 = 512;

/// A small shaping cache: the same rows are drawn every frame, and shaping a
/// run is more expensive than looking up its answer.
static SHAPE_CACHE: OnceLock<Mutex<HashMap<(u32, String), Vec<ShapedGlyph>>>> = OnceLock::new();

/// Shape a line, remembering the answer until [clear_cache].
pub fn shape_cached(text: &str, size_px: f32) -> Vec<ShapedGlyph> {
    let key = (size_px.to_bits(), text.to_string());
    let cache = SHAPE_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(found) = guard.get(&key) {
            return found.clone();
        }
    }
    let shaped = shape(text, size_px);
    if let Ok(mut guard) = cache.lock() {
        // A bounded cache: a terminal that shows a lot of different lines
        // must not grow one entry per line forever.
        if guard.len() > 4096 {
            guard.clear();
        }
        guard.insert(key, shaped.clone());
    }
    shaped
}

/// Drop the shaping cache after a font or a size change.
pub fn clear_cache() {
    if let Some(cache) = SHAPE_CACHE.get() {
        if let Ok(mut guard) = cache.lock() {
            guard.clear();
        }
    }
}

/// The process-wide face collection is one object per test binary, so a test
/// that installs a face must not run beside another one that installs a
/// different face. Tests that touch it take this first.
#[cfg(test)]
static TEST_LOCK: Mutex<()> = Mutex::new(());

/// Serialise a test that installs a face. See [`TEST_LOCK`].
#[cfg(test)]
pub fn test_lock() -> std::sync::MutexGuard<'static, ()> {
    TEST_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    // The app's bundled font, reached from the Rust crate through the shared
    // workspace. It is only embedded in the test binary, never in the APK.
    const FONT_BYTES: &[u8] =
        include_bytes!("../../../android/terminal/engine/src/main/res/font/jetbrains_mono_nerd.ttf");

    const ONE_EMOJI: &[u8] = include_bytes!("../../testdata/one-emoji.ttf");

    #[test]
    fn an_emoji_from_a_colour_v1_face_becomes_a_picture() {
        let path = crate::font::discovery::SYSTEM_FONT_DIR.to_owned() + "/NotoColorEmoji.ttf";
        let Ok(bytes) = std::fs::read(&path) else {
            // A machine without the device's emoji font: the paint is covered
            // by `font::color_v1`'s own test, which skips the same way.
            return;
        };
        let _fonts = test_lock();
        assert!(set_font(FONT_BYTES));
        let face = add_fallback(&bytes, 0).expect("the emoji face");
        let glyph = glyph_in(face, '😀').expect("a grinning face");

        match rasterize_image_in(face, glyph, 24.0) {
            Some(GlyphImage::Colour(mask)) => {
                assert!(mask.width > 8 && mask.height > 8);
                assert!(mask.rgba.chunks_exact(4).any(|texel| texel[3] > 200));
            }
            // swash may answer first; either way the cell must not be empty.
            Some(GlyphImage::Gray(mask)) => assert!(mask.width > 0),
            None => panic!("an emoji cell drew nothing"),
        }
    }

    #[test]
    fn a_font_loads_and_reports_its_design_size() {
        let book = FontBook::load(FONT_BYTES).expect("the bundled font must load");
        assert!(book.units_per_em() > 0);
    }

    #[test]
    fn a_glyph_advance_matches_the_shaped_run() {
        let book = FontBook::load(FONT_BYTES).unwrap();
        let id = book.glyph_id('M').unwrap();

        let advance = book.advance(id, 20f32).unwrap();
        let shaped = book.shape("M", 20f32)[0].advance;

        assert!((advance - shaped).abs() < 0.01, "{advance} against the shaper's {shaped}");
        // JetBrains Mono advances 0.6em, so the pen moves 12px at 20px.
        assert!((advance - 12.0).abs() < 0.1, "{advance} is not 0.6em of 20px");
    }

    #[test]
    fn a_mask_is_rasterised_at_the_font_size() {
        let book = FontBook::load(FONT_BYTES).unwrap();
        let id = book.glyph_id('M').unwrap();

        let small = book.rasterize(id, 20f32).unwrap();
        let large = book.rasterize(id, 40f32).unwrap();

        // Twice the size, twice the ink. A mask that grows by the face's
        // height-to-em ratio instead would be the font drawn 24% small.
        let ratio = large.height as f32 / small.height as f32;
        assert!((ratio - 2.0).abs() < 0.15, "the mask grew by {ratio}, not 2");
    }

    #[test]
    fn shaping_a_single_character_gives_one_glyph() {
        let book = FontBook::load(FONT_BYTES).unwrap();
        let shaped = book.shape("A", 16f32);
        assert_eq!(shaped.len(), 1);
        assert_eq!(shaped[0].cluster, 0);
        assert!(shaped[0].advance > 0f32);
    }

    #[test]
    fn shaping_a_longer_run_advances_the_pen() {
        let book = FontBook::load(FONT_BYTES).unwrap();
        let shaped = book.shape("hello", 16f32);
        assert_eq!(shaped.len(), 5);
        assert!(shaped[4].offset > shaped[0].offset);
    }

    #[test]
    fn a_cluster_is_the_codepoint_index_not_the_byte_offset() {
        // `push_str` would give clusters 0, 1, 3 — the byte offsets of
        // "a", "→", "b". The renderer reads a cluster as a cell, so the
        // difference is a glyph drawn one column too far right.
        let book = FontBook::load(FONT_BYTES).unwrap();
        let shaped = book.shape("a\u{2192}b", 16f32);
        assert_eq!(shaped.len(), 3);
        let clusters: Vec<u32> = shaped.iter().map(|glyph| glyph.cluster).collect();
        assert_eq!(clusters, vec![0, 1, 2]);
    }

    #[test]
    fn rasterizing_a_glyph_gives_a_mask() {
        let book = FontBook::load(FONT_BYTES).unwrap();
        let shaped = book.shape("A", 20f32);
        let mask = book
            .rasterize(shaped[0].glyph_id, 20f32)
            .expect("an A has an outline");
        assert!(mask.width > 0 && mask.height > 0);
        assert_eq!(
            mask.coverage.len(),
            mask.width as usize * mask.height as usize
        );
        assert!(mask.coverage.iter().any(|byte| *byte > 0));
    }
}
