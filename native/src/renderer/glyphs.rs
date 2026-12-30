//! The glyphs of a frame: which mask each cell draws, and where it sits.
//!
//! Ported from `FrameRenderer.putSprite` and `TextAtlas.glyph` in Kotlin. The
//! rule is small and exact: one cell, one mask, the mask's box placed inside the
//! cell by the font's own bearings. Everything that decides *whether* a cell is
//! a glyph at all is in `wire_grid`; this file only turns an answer into the
//! 24-byte record the vertex shader reads.
//!
//! ## Why the atlas is held here and not in the backend
//!
//! A mask is rasterised once and drawn thousands of times, so the atlas has to
//! outlive a frame. It also has to be reset when the font or its size changes,
//! and both of those are the writer's facts. The backend gets the texels as one
//! value in the text pass and owns no glyph state of its own — which is what
//! keeps `renderer/gl` a drawing layer rather than a second font pipeline.
//!
//! ## What is not here yet
//!
//! Ligatures. A shaped run can be several cells wide and its glyphs do not line
//! up with the grid, so a run needs the shaper's whole answer for a row, not one
//! codepoint at a time. Until that lands, each cell is drawn from its own base
//! codepoint: `!=` is two glyphs, which is what a terminal looks like with
//! ligatures off — correct, just not joined.

use std::collections::HashMap;

use super::backend::AtlasUpload;
use super::cells::{GridSource as _, SpriteWriter, SPRITE_BYTES};
use super::size::CellMetrics;
use super::wire_grid::{WireCell, WireGrid};
use crate::font::atlas::{ColorAtlas, GrayAtlas, Rect};
use crate::font::FaceId;

/// The atlas's side, in texels.
///
/// Two thousand and forty-eight is the Kotlin atlas's size and four megabytes:
/// enough for every ASCII glyph at three sizes and the box drawing beside them,
/// and small enough for a phone's texture memory.
const ATLAS_PX: u32 = 2048;

/// The sprite's glyph is a blinking one. Bit zero is the UV inset, which this
/// writer never sets: the mask is drawn from its own rectangle, not from the
/// atlas's edge.
const FLAG_BLINK: u16 = 1 << 1;

/// The sprite's rectangle is in the colour atlas, not the coverage one.
///
/// One sprite list, two atlases: a second copy of the row and damage bookkeeping
/// would be a second place for a damaged row to be missed, and the sprite record
/// already had a flag word.
const FLAG_COLOUR: u16 = 1 << 2;
/// Synthetic bold and italic, drawn by the shader: the face has no separate
/// bold or italic file, so the vertex stage slants the quad and the fragment
/// stage thickens the coverage.
const FLAG_BOLD: u16 = 1 << 3;
const FLAG_ITALIC: u16 = 1 << 4;

/// The colour atlas's side, in texels.
///
/// Smaller than the coverage atlas because a colour glyph is a picture of a few
/// hundred texels with nothing to pack beside it, and four bytes a texel is four
/// times the memory: 1024 is 4 MiB against the coverage atlas's 4 MiB at 2048.
const COLOUR_ATLAS_PX: u32 = 1024;

/// The most cells one shaped run may cover.
///
/// A run is shaped to join characters that belong together, and a line of
/// ninety columns shaped as one run would be re-laid-out whenever one letter in
/// it changed. Sixty-four cells is longer than any ligature a font ships.
const MAX_RUN: usize = 64;

/// How many rows' plans are kept before the map starts over.
const MAX_PLAN_ROWS: usize = 256;

/// How far down its cell the baseline sits, when the font cannot say.
///
/// Only a fallback: the baseline is the face's own ascent, and the cell is the
/// surface divided by its rows, so the two rarely agree to the pixel. The
/// difference is split above and below, which is what puts the text in the
/// middle of its line instead of against the top one.
const BASELINE: f32 = 0.78;

/// One glyph's mask in the atlas, with the numbers the sprite needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Slot {
    /// Where the mask is in the atlas.
    rect: Rect,
    /// The mask's size, in texels.
    width: u16,
    height: u16,
    /// Its left bearing and its top, in pixels from the pen on the baseline.
    left: i16,
    top: i16,
    /// Whether the rectangle is in the colour atlas.
    colour: bool,
}

/// What a row's shaping said about one column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Planned {
    /// The cell draws its own glyph.
    Cell,
    /// A ligature that starts to the left covers this column.
    Covered,
    /// Draw [glyph] of [face] across [span] columns, starting here.
    Ligature {
        face: FaceId,
        glyph: u32,
        span: u16,
    },
}

/// The atlas, the masks and the size they are drawn at.
#[derive(Debug)]
pub struct GlyphWriter {
    atlas: GrayAtlas,
    /// The pictures: an emoji is drawn from here, in its own colours.
    colour: ColorAtlas,
    /// The slot of each glyph that has one. A glyph that did not fit is not
    /// remembered: the atlas may have room for it after a reset.
    ///
    /// Keyed by face and glyph id together. Two faces number their glyphs
    /// independently, so the same number means different pictures: a key that
    /// forgot the face would draw U+4E00 with the shape of `A`.
    slots: HashMap<(FaceId, u32), Slot>,
    /// The cell a sprite is placed in, in pixels.
    cell: CellMetrics,
    /// The size glyphs are rasterised at, in pixels.
    size_px: f32,
    /// What each row's shaping said, per row of the frame.
    ///
    /// Keyed by the face generation and the row: a row shaped once is drawn
    /// from the plan for as long as the faces and the text stay the same, and a
    /// frame that scrolls only shapes the rows that came in.
    plans: HashMap<(u64, u64, u32, u32), Vec<Planned>>,
    /// How many atlases this writer has made. Bumped on every reset, so the
    /// packer can tell that sprites it already wrote point at a rectangle the
    /// new atlas does not hold.
    generation: u64,
}

impl GlyphWriter {
    /// A writer that draws in `cell` at `size_px`.
    pub fn new(cell: CellMetrics, size_px: f32) -> Self {
        Self {
            atlas: GrayAtlas::new(ATLAS_PX),
            colour: ColorAtlas::new(COLOUR_ATLAS_PX),
            slots: HashMap::new(),
            cell,
            size_px,
            plans: HashMap::new(),
            generation: 0,
        }
    }

    /// The cell a sprite is placed in. A new cell moves every sprite, so the
    /// caller rebuilds the grid besides it.
    ///
    /// A new width also changes the size a mask is rasterised at (see
    /// [`GlyphWriter::draw_size`]), so the masks are thrown away: the old ones
    /// were fitted to the old cell.
    pub fn set_cell(&mut self, cell: CellMetrics) {
        if (cell.width - self.cell.width).abs() > 0.01 {
            self.reset();
        }
        self.cell = cell;
    }

    /// The size glyphs are rasterised at, in pixels.
    ///
    /// A new size is a new set of masks: the old ones are the old size, and
    /// drawing them at the new one is text that grows blurry rather than large.
    pub fn set_size(&mut self, size_px: f32) {
        if (size_px - self.size_px).abs() < 0.01 {
            return;
        }
        self.size_px = size_px;
        self.reset();
        // A new size is a new spacing between cells: a ligature that fitted
        // the old one may not fit the new one.
        self.plans.clear();
    }

    /// Throw every mask away: a new font, a new size, or a full atlas.
    pub fn reset(&mut self) {
        self.recycle_atlas();
        crate::font::clear_cache();
    }

    /// An empty atlas, and a new generation for it.
    fn recycle_atlas(&mut self) {
        self.atlas.reset();
        self.colour.reset();
        self.slots.clear();
        self.plans.clear();
        self.generation = self.generation.wrapping_add(1);
    }

    /// Which atlas the sprites point into. See [`SpriteWriter::generation`].
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// The size glyphs are rasterised at.
    pub fn size_px(&self) -> f32 {
        self.size_px
    }

    /// The atlas as the text pass takes it.
    pub fn atlas(&self) -> AtlasUpload<'_> {
        AtlasUpload {
            channels: 1,
            size: self.atlas.size(),
            // The masks are rasterised at the font's own size, so a texel is a
            // pixel and nothing is scaled on the way to the screen.
            scale: 1.0,
            dirty: self.atlas.dirty_rows(),
            pixels: self.atlas.pixels(),
        }
    }

    /// The colour atlas, when a picture was rasterised into it.
    pub fn colour_atlas(&self) -> Option<AtlasUpload<'_>> {
        if self.colour.is_empty() {
            return None;
        }
        Some(AtlasUpload {
            channels: 4,
            size: self.colour.size(),
            // A colour bitmap is drawn at the size it was rasterised at, so a
            // texel is a pixel: the same rule as the coverage atlas.
            scale: 1.0,
            dirty: self.colour.dirty_rows(),
            pixels: self.colour.pixels(),
        })
    }

    /// The atlases' rows are on the GPU; the next frame uploads only new ones.
    pub fn clear_dirty(&mut self) {
        self.atlas.clear_dirty();
        self.colour.clear_dirty();
    }

    /// Whether the atlas has anything to draw at all.
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// The slot of `glyph_id`, rasterising it into the atlas when it is new.
    ///
    /// A full atlas is reset and tried once more: the glyphs the old screen used
    /// are not the ones this frame needs, and refusing to draw anything because
    /// the atlas filled up is a screen that goes blank after a long session.
    fn slot(&mut self, face: FaceId, glyph_id: u32) -> Option<Slot> {
        let key = (face, glyph_id);
        if let Some(slot) = self.slots.get(&key) {
            return Some(*slot);
        }
        let mut retried = false;
        let size_px = self.draw_size(face, glyph_id);
        loop {
            match crate::font::rasterize_image_in(face, glyph_id, size_px)? {
                crate::font::GlyphImage::Colour(mask) => {
                    if let Some(packed) = self.colour.glyph((face, glyph_id), &mask) {
                        let slot = Slot {
                            rect: packed.rect,
                            width: mask.width.min(u16::MAX as u32) as u16,
                            height: mask.height.min(u16::MAX as u32) as u16,
                            left: mask.left.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16,
                            top: mask.top.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16,
                            colour: true,
                        };
                        self.slots.insert(key, slot);
                        return Some(slot);
                    }
                }
                crate::font::GlyphImage::Gray(mask) => {
                    if let Some(rect) = self.atlas.glyph((face, glyph_id), &mask) {
                        let slot = Slot {
                            rect,
                            width: mask.width.min(u16::MAX as u32) as u16,
                            height: mask.height.min(u16::MAX as u32) as u16,
                            left: mask.left.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16,
                            top: mask.top.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16,
                            colour: false,
                        };
                        self.slots.insert(key, slot);
                        return Some(slot);
                    }
                }
            }
            if retried {
                return None;
            }
            // The atlas is full, or the mask is larger than the whole texture.
            // One reset distinguishes them: a mask that never fits fails the
            // second time and the caller draws nothing for that cell.
            retried = true;
            self.recycle_atlas();
        }
    }

    /// The size a glyph is rasterised at so that its own advance is the cell's
    /// width.
    ///
    /// The cell is the engine's — the surface divided by its columns — and the
    /// advance is the font's. When the two disagree the glyphs are wider than
    /// the cells they sit in, and the last column of a long line runs past the
    /// edge of the screen. Fitting the mask to the cell makes the two agree for
    /// any face and any size, instead of trusting them to agree.
    ///
    /// Only a small correction is applied: a ratio far from one is a cell
    /// measured with something else, and shrinking the text to it would trade
    /// one wrong picture for another.
    fn draw_size(&self, _face: FaceId, _glyph_id: u32) -> f32 {
        // Glyphs are rasterised at the font's size. Scaling each glyph by
        // cell.width / advance shrank two-cell CJK, emoji and ligature glyphs
        // to half size and gave fallback glyphs arbitrary sizes. Placement in
        // the cell is the sprite's job, not the rasteriser's.
        self.size_px
    }

    /// A stable fingerprint of a row's cells, including grapheme clusters.
    ///
    /// Plans used to be keyed only by row number, so scrolling or editing a
    /// row reused the previous row's ligature plan. The fingerprint is part of
    /// the key, so a content change shapes the row again.
    fn row_key(&self, grid: &WireGrid<'_>, row: u32) -> u64 {
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        let columns = grid.columns();
        let base = row * columns;
        for column in 0..columns {
            let Some(cell) = grid.cell(base + column) else { break };
            for value in [
                cell.codepoint,
                cell.attributes,
                u32::from(cell.width),
                u32::from(cell.flags),
                u32::from(cell.grapheme_at),
            ] {
                hash ^= u64::from(value);
                hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        hash
    }

    /// What the shaping of [row] said about [column].
    fn planned(&mut self, grid: &WireGrid<'_>, row: u32, column: u32) -> Planned {
        let key = (
            crate::font::generation(),
            self.row_key(grid, row),
            u32::from(crate::font::ligatures()),
            row,
        );
        if !self.plans.contains_key(&key) {
            if self.plans.len() > MAX_PLAN_ROWS {
                self.plans.clear();
            }
            let plan = self.build(grid, row);
            self.plans.insert(key, plan);
        }
        self.plans
            .get(&key)
            .and_then(|plan| plan.get(column as usize))
            .copied()
            .unwrap_or(Planned::Cell)
    }

    /// Shape a row once and remember what it means for each column.
    ///
    /// A run is the longest stretch of cells that can be shaped together: the
    /// same face, the same style, and a glyph each. The shaper's answer is used
    /// only when it *tiles* the run — every glyph's advance is a whole number of
    /// cells and the cell count adds up. A run that does not tile is drawn cell
    /// by cell, which is what the terminal did before shaping: a ligature is
    /// worth drawing, and a line sliding sideways is not.
    fn build(&self, grid: &WireGrid<'_>, row: u32) -> Vec<Planned> {
        let columns = grid.columns();
        let mut plan = vec![Planned::Cell; columns as usize];
        if columns == 0 || self.cell.width <= 0.0 {
            return plan;
        }
        if !crate::font::ligatures() {
            // Nothing to plan: every cell draws its own glyph.
            return plan;
        }
        let base = row * columns;
        let mut column = 0u32;
        while column < columns {
            let start = column;
            let mut face = None;
            let mut attributes = 0u32;
            let mut text = String::new();
            while column < columns && text.chars().count() < MAX_RUN {
                let Some(cell) = grid.cell(base + column) else {
                    break;
                };
                // One cell per character: a wide character and the spacer
                // beside it are the engine's, not a ligature's.
                if cell.width != 1 || !cell.has_glyph() {
                    break;
                }
                let Some(character) = char::from_u32(cell.codepoint) else {
                    break;
                };
                if character.is_control() || character == ' ' {
                    break;
                }
                let Some(cell_face) = crate::font::face_for(character) else {
                    break;
                };
                match face {
                    None => {
                        face = Some(cell_face);
                        attributes = cell.attributes;
                    }
                    Some(run_face) if run_face != cell_face || attributes != cell.attributes => break,
                    Some(_) => {}
                }
                text.push(character);
                column += 1;
            }
            let Some(face) = face else {
                // A cell nothing covers: step past it, or the walk stops here.
                column = start + 1;
                continue;
            };
            let cells = (column - start) as u16;
            if cells >= 2 {
                self.mark(&mut plan, start, face, &text, cells);
            }
        }
        plan
    }

    /// Mark the columns a shaped run tiles, when it tiles them.
    fn mark(&self, plan: &mut [Planned], start: u32, face: FaceId, text: &str, cells: u16) {
        let shaped = crate::font::shape_in(face, text, self.size_px);
        tile(plan, start, face, &shaped, cells, self.cell.width);
    }

    /// Where the baseline sits in the cell, in pixels from the cell's top.
    ///
    /// The face's ascent, plus half of the room the cell has left over its own
    /// line box. The remainder is shared so the text is centred when the row is
    /// taller than the font, which the app's row height always is.
    fn baseline(&self, face: FaceId) -> f32 {
        let Some(ascent) = crate::font::ascent_in(face, self.size_px) else {
            return self.cell.height * BASELINE;
        };
        let descent = crate::font::descent_in(face, self.size_px).unwrap_or(0.0);
        let spare = self.cell.height - (ascent + descent);
        // Put most of the spare room below the baseline: centring the line box
        // left the glyphs a little too low in the row.
        ascent + spare * 0.25
    }

    /// Write one cell's sprite and say how many cells it covers.
    fn write_cell(
        &mut self,
        grid: &WireGrid<'_>,
        out: &mut [u8],
        index: u32,
        column: u32,
        grid_row: i32,
        inverted: bool,
    ) -> u32 {
        let Some(mut cell) = grid.cell(index) else {
            return 0;
        };
        if inverted {
            std::mem::swap(&mut cell.foreground, &mut cell.background);
        }
        if !cell.has_glyph() {
            return 0;
        }
        let Some(character) = char::from_u32(cell.codepoint) else {
            return 0;
        };
        if character.is_control() {
            return 0;
        }
        // What the row's shaping said about this column: a ligature starts
        // here, covers this cell, or the cell draws its own glyph.
        let row = index / grid.columns().max(1);
        match self.planned(grid, row, column) {
            Planned::Covered => return 0,
            Planned::Ligature { face, glyph, span } => {
                return self.draw(out, cell, face, glyph, span, column, grid_row);
            }
            Planned::Cell => {}
        }
        // The face is asked first: the app's own face has no Han character, and
        // the glyph id that follows belongs to whichever face answered.
        let Some(face) = crate::font::face_for(character) else {
            return 0;
        };
        let span = if cell.width >= 2 { 2u16 } else { 1u16 };
        // A grapheme cluster is shaped as one run; a precomposed cluster
        // becomes its single glyph, and a combining sequence uses the base
        // glyph the shaper puts first.
        if cell.grapheme_at != 0 {
            let cluster: String = grid
                .grapheme(cell.grapheme_at)
                .into_iter()
                .filter_map(char::from_u32)
                .collect();
            if !cluster.is_empty() {
                let shaped = crate::font::shape_in(face, &cluster, self.size_px);
                if let Some(glyph) = shaped.first() {
                    return self.draw(out, cell, face, glyph.glyph_id, span, column, grid_row);
                }
            }
        }
        let Some(glyph_id) = crate::font::glyph_in(face, character) else {
            return 0;
        };
        self.draw(out, cell, face, glyph_id, span, column, grid_row)
    }

    /// Write every sprite for a cell, drawing every glyph of a combining
    /// cluster instead of dropping everything after the first.
    fn write_cell_all(
        &mut self,
        grid: &WireGrid<'_>,
        out: &mut Vec<u8>,
        index: u32,
        column: u32,
        grid_row: i32,
        inverted: bool,
    ) -> u32 {
        let Some(mut cell) = grid.cell(index) else { return 0 };
        if inverted {
            std::mem::swap(&mut cell.foreground, &mut cell.background);
        }
        if !cell.has_glyph() {
            return 0;
        }
        let Some(character) = char::from_u32(cell.codepoint) else { return 0 };
        if character.is_control() {
            return 0;
        }
        let row = index / grid.columns().max(1);
        if !matches!(self.planned(grid, row, column), Planned::Cell) {
            let mut one = [0u8; SPRITE_BYTES];
            let covered = self.write_cell(grid, &mut one, index, column, grid_row, inverted);
            if covered > 0 {
                out.extend_from_slice(&one);
            }
            return covered;
        }
        let Some(face) = crate::font::face_for(character) else { return 0 };
        let span = if cell.width >= 2 { 2u16 } else { 1u16 };
        if cell.grapheme_at != 0 {
            let cluster: String = grid
                .grapheme(cell.grapheme_at)
                .into_iter()
                .filter_map(char::from_u32)
                .collect();
            if !cluster.is_empty() {
                let shaped = crate::font::shape_in(face, &cluster, self.size_px);
                if !shaped.is_empty() {
                    let mut wrote = false;
                    for glyph in &shaped {
                        let Some(slot) = self.slot(face, glyph.glyph_id) else { continue };
                        self.push_record(out, cell, face, slot, span, column, grid_row, glyph.offset);
                        wrote = true;
                    }
                    if wrote {
                        return u32::from(span);
                    }
                }
            }
        }
        let Some(glyph_id) = crate::font::glyph_in(face, character) else { return 0 };
        let Some(slot) = self.slot(face, glyph_id) else { return 0 };
        self.push_record(out, cell, face, slot, span, column, grid_row, 0.0);
        u32::from(span)
    }

    #[allow(clippy::too_many_arguments)]
    fn push_record(
        &self,
        out: &mut Vec<u8>,
        cell: WireCell,
        face: FaceId,
        slot: Slot,
        span: u16,
        column: u32,
        grid_row: i32,
        x_shift: f32,
    ) {
        let baseline = self.baseline(face);
        let left = f32::from(slot.left) + x_shift;
        let top = baseline + f32::from(slot.top);
        let mut flags = if cell.attributes & super::wire::ATTR_BLINK != 0 { FLAG_BLINK } else { 0 };
        if slot.colour { flags |= FLAG_COLOUR; }
        if cell.attributes & super::wire::ATTR_BOLD != 0 { flags |= FLAG_BOLD; }
        if cell.attributes & super::wire::ATTR_ITALIC != 0 { flags |= FLAG_ITALIC; }
        let mut record = [0u8; SPRITE_BYTES];
        put_u16(&mut record, 0, slot.rect.x as u16);
        put_u16(&mut record, 2, slot.rect.y as u16);
        put_u16(&mut record, 4, slot.width);
        put_u16(&mut record, 6, slot.height);
        put_i16(&mut record, 8, round_i16(left));
        put_i16(&mut record, 10, round_i16(top));
        put_u16(&mut record, 12, column as u16);
        put_i16(&mut record, 14, grid_row.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16);
        record[16..20].copy_from_slice(&cell.foreground.to_le_bytes());
        put_u16(&mut record, 20, flags);
        put_u16(&mut record, 22, span);
        out.extend_from_slice(&record);
    }

    /// Write one glyph's sprite and say how many cells it covers.
    fn draw(
        &mut self,
        out: &mut [u8],
        cell: WireCell,
        face: FaceId,
        glyph_id: u32,
        span: u16,
        column: u32,
        grid_row: i32,
    ) -> u32 {
        let Some(slot) = self.slot(face, glyph_id) else {
            return 0;
        };

        // The baseline is the face's ascent, and whatever the cell has spare
        // over the face's line box is split above and below it. A fixed
        // fraction of the cell put every line a little too high or too low,
        // depending on the face and on how many pixels the row height rounded
        // to.
        let baseline = self.baseline(face);
        let left = f32::from(slot.left);
        let top = baseline + f32::from(slot.top);

        let mut flags = if cell.attributes & super::wire::ATTR_BLINK != 0 {
            FLAG_BLINK
        } else {
            0
        };
        if slot.colour {
            // The shader takes this sprite's texels as its own colour, not as
            // coverage tinted by the cell.
            flags |= FLAG_COLOUR;
        }
        if cell.attributes & super::wire::ATTR_BOLD != 0 {
            flags |= FLAG_BOLD;
        }
        if cell.attributes & super::wire::ATTR_ITALIC != 0 {
            flags |= FLAG_ITALIC;
        }

        put_u16(out, 0, slot.rect.x as u16);
        put_u16(out, 2, slot.rect.y as u16);
        put_u16(out, 4, slot.width);
        put_u16(out, 6, slot.height);
        put_i16(out, 8, round_i16(left));
        put_i16(out, 10, round_i16(top));
        put_u16(out, 12, column as u16);
        put_i16(out, 14, grid_row.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16);
        out[16..20].copy_from_slice(&cell.foreground.to_le_bytes());
        put_u16(out, 20, flags);
        put_u16(out, 22, span);
        u32::from(span)
    }
}

/// One frame's glyphs: the writer, and the frame the cells are read from.
///
/// The pair is what the packer asks: the writer owns the atlas across frames,
/// and the frame is borrowed for one draw.
pub struct Glyphs<'a, 'b, 'f> {
    writer: &'a mut GlyphWriter,
    grid: &'b WireGrid<'f>,
    inverted: Option<(u32, u32)>,
}

impl<'a, 'b, 'f> Glyphs<'a, 'b, 'f> {
    /// The glyphs of `grid`, drawn with `writer`.
    pub fn new(writer: &'a mut GlyphWriter, grid: &'b WireGrid<'f>) -> Self {
        Self { writer, grid, inverted: None }
    }
}

impl SpriteWriter for Glyphs<'_, '_, '_> {
    fn write(&mut self, out: &mut [u8], index: u32, column: u32, grid_row: i32) -> u32 {
        debug_assert_eq!(out.len(), SPRITE_BYTES);
        let inverted = matches!(self.inverted, Some((start, len)) if index >= start && index < start + len);
        self.writer.write_cell(self.grid, out, index, column, grid_row, inverted)
    }

    fn write_all(&mut self, out: &mut Vec<u8>, index: u32, column: u32, grid_row: i32) -> u32 {
        let inverted = matches!(self.inverted, Some((start, len)) if index >= start && index < start + len);
        self.writer.write_cell_all(self.grid, out, index, column, grid_row, inverted)
    }

    fn set_cursor(
        &mut self,
        cursor: Option<crate::renderer::generic::cursor::Cursor>,
        columns: u32,
    ) {
        let Some(cell) = cursor.and_then(|cursor| {
            cursor.inverted_cell(columns, self.grid.overscan_above())
        }) else {
            self.inverted = None;
            return;
        };
        let column = cell % columns.max(1);
        let mut head = cell;
        if self.grid.cell(cell).map(|c| c.width) == Some(0) && column > 0 {
            head = cell - 1;
        }
        let width = if self.grid.cell(head).map(|c| c.width).unwrap_or(1) >= 2 { 2 } else { 1 };
        self.inverted = Some((head, width));
    }

    fn atlas(&self) -> Option<AtlasUpload<'_>> {
        // A frame that rasterised nothing has nothing to upload, and a texture
        // made for it would be a megabyte of zeroes.
        if self.writer.is_empty() {
            return None;
        }
        Some(self.writer.atlas())
    }

    fn generation(&self) -> u64 {
        self.writer.generation()
    }
}

/// Mark the columns a shaped run covers, when it covers them exactly.
///
/// A ligature is one glyph with the advance of two cells, so its sprite is two
/// cells wide and the cell beside it draws nothing. That is only safe when the
/// run *tiles*: every glyph's advance is a whole number of cells, and the cells
/// add up to the run. A run that does not tile — a shaper that returns more
/// glyphs than cells, or an advance that is half a cell — is left to the
/// per-cell path, which draws each character where its own cell is. A ligature
/// is worth having; a line that shifts by half a cell is not.
fn tile(
    plan: &mut [Planned],
    start: u32,
    face: FaceId,
    shaped: &[crate::font::ShapedGlyph],
    cells: u16,
    cell_width: f32,
) -> bool {
    if shaped.is_empty() || shaped.len() == usize::from(cells) || cell_width <= 0.0 {
        // One glyph per cell is what the unshaped path draws anyway.
        return false;
    }
    let mut total = 0u16;
    let mut spans = Vec::with_capacity(shaped.len());
    for glyph in shaped {
        let span = (glyph.advance / cell_width).round().max(1.0);
        if span > f32::from(cells) {
            return false;
        }
        // A glyph within a quarter cell of its span is that span. Further off is
        // a glyph the grid cannot hold, and stretching it over whole cells would
        // move the rest of the line.
        if (glyph.advance - span * cell_width).abs() > 0.25 * cell_width {
            return false;
        }
        let span = span as u16;
        total += span;
        spans.push(span);
    }
    if total != cells {
        return false;
    }
    let mut at = start;
    for (glyph, span) in shaped.iter().zip(spans) {
        let Some(cell) = plan.get_mut(at as usize) else {
            return false;
        };
        *cell = Planned::Ligature {
            face,
            glyph: glyph.glyph_id,
            span,
        };
        for covered in 1..span {
            let column = at + u32::from(covered);
            if let Some(cell) = plan.get_mut(column as usize) {
                *cell = Planned::Covered;
            }
        }
        at += u32::from(span);
    }
    true
}

fn put_u16(out: &mut [u8], at: usize, value: u16) {
    out[at..at + 2].copy_from_slice(&value.to_le_bytes());
}

fn put_i16(out: &mut [u8], at: usize, value: i16) {
    out[at..at + 2].copy_from_slice(&value.to_le_bytes());
}

/// Round a float to the nearest `i16`, saturating rather than wrapping.
fn round_i16(value: f32) -> i16 {
    value.round().clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::wire::{CELL_BYTES, HEADER_BYTES, MAGIC, VERSION};

    const FONT_BYTES: &[u8] =
        include_bytes!("../../../android/terminal/engine/src/main/res/font/jetbrains_mono_nerd.ttf");

    fn install_font() {
        assert!(crate::font::set_font(FONT_BYTES));
    }

    /// A one-row frame whose cells are the arguments.
    fn row(codepoints: &[u32]) -> Vec<u8> {
        let columns = codepoints.len() as u16;
        let mut frame = vec![0u8; HEADER_BYTES + codepoints.len() * CELL_BYTES];
        frame[0..4].copy_from_slice(&MAGIC.to_le_bytes());
        frame[4..6].copy_from_slice(&VERSION.to_le_bytes());
        frame[6..8].copy_from_slice(&(HEADER_BYTES as u16).to_le_bytes());
        frame[12..14].copy_from_slice(&columns.to_le_bytes());
        frame[14..16].copy_from_slice(&1u16.to_le_bytes());
        frame[16..18].copy_from_slice(&1u16.to_le_bytes());
        frame[32..36].copy_from_slice(&(columns as u32).to_le_bytes());
        frame[36..40].copy_from_slice(&(CELL_BYTES as u32).to_le_bytes());
        frame[40..44].copy_from_slice(&(columns as u32 * CELL_BYTES as u32).to_le_bytes());
        for (index, codepoint) in codepoints.iter().enumerate() {
            let at = HEADER_BYTES + index * CELL_BYTES;
            frame[at..at + 4].copy_from_slice(&codepoint.to_le_bytes());
            frame[at + 4..at + 8].copy_from_slice(&0xffff_ffffu32.to_le_bytes());
            frame[at + 8..at + 12].copy_from_slice(&0xff00_0000u32.to_le_bytes());
            frame[at + 16] = 1;
        }
        frame
    }

    fn cell() -> CellMetrics {
        CellMetrics { width: 12.0, height: 24.0 }
    }

    #[test]
    fn a_glyph_is_rasterised_at_the_font_size_not_the_cell_width() {
        let _fonts = crate::font::test_lock();
        install_font();
        let id = crate::font::glyph_id('M').unwrap();
        let writer = GlyphWriter::new(CellMetrics { width: 10.0, height: 24.0 }, 20.0);

        assert_eq!(writer.draw_size(crate::font::PRIMARY, id), 20.0);
    }

    #[test]
    fn a_cell_nothing_like_the_font_is_not_shrunk_to_it() {
        let _fonts = crate::font::test_lock();
        install_font();
        let id = crate::font::glyph_id('M').unwrap();
        // A cell twice the font's advance is a measurement from another place,
        // not a font to fit.
        let writer = GlyphWriter::new(CellMetrics { width: 40.0, height: 24.0 }, 20.0);

        assert_eq!(writer.draw_size(crate::font::PRIMARY, id), 20.0);
    }

    // Two subset faces from `testdata/`: one has `A`, the other has `Ω`. Each
    // face numbers its own glyphs, and both number them from one.
    const ONE_LETTER: &[u8] = include_bytes!("../../testdata/one-letter.ttf");
    const ONE_OMEGA: &[u8] = include_bytes!("../../testdata/one-omega.ttf");
    const ONE_B: &[u8] = include_bytes!("../../testdata/one-b.ttf");

    fn install_two_faces() {
        assert!(crate::font::set_font(ONE_LETTER));
        assert!(crate::font::add_fallback(ONE_OMEGA, 0).is_some());
    }

    #[test]
    fn two_faces_with_the_same_glyph_id_get_two_sprites() {
        let _fonts = crate::font::test_lock();
        assert!(crate::font::set_font(ONE_LETTER));
        let other = crate::font::add_fallback(ONE_B, 0).expect("a second face");

        let mut writer = GlyphWriter::new(cell(), 20.0);

        // Glyph 1 of the primary is an `A`; glyph 1 of the fallback is a `B`.
        // The writer is asked for both by number, which is what the atlas key
        // has to distinguish.
        let first = writer.slot(crate::font::PRIMARY, 1).expect("the A");
        let second = writer.slot(other, 1).expect("the B");

        assert_eq!(
            writer.slots.len(),
            2,
            "one key for two faces would hand the B the A's rectangle"
        );
        assert_ne!(
            (first.rect.x, first.rect.y),
            (second.rect.x, second.rect.y),
            "each face got its own rectangle"
        );
    }

    #[test]
    fn a_row_plan_key_changes_when_the_row_content_changes() {
        let _fonts = crate::font::test_lock();
        install_font();
        let writer = GlyphWriter::new(cell(), 20.0);
        let first = row(&[u32::from('a'), u32::from('b')]);
        let second = row(&[u32::from('c'), u32::from('b')]);
        let first = WireGrid::parse(&first).unwrap();
        let second = WireGrid::parse(&second).unwrap();

        assert_ne!(writer.row_key(&first, 0), writer.row_key(&second, 0));
    }

    #[test]
    fn a_codepoint_the_primary_lacks_is_drawn_from_the_fallback() {
        let _fonts = crate::font::test_lock();
        install_two_faces();
        let frame = row(&[u32::from('Ω')]);
        let grid = WireGrid::parse(&frame).unwrap();
        let mut writer = GlyphWriter::new(cell(), 20.0);
        let mut glyphs = Glyphs::new(&mut writer, &grid);
        let mut out = [0u8; SPRITE_BYTES];

        let covered = glyphs.write(&mut out, 0, 0, 0);

        assert_eq!(covered, 1, "the fallback drew the cell");
        let face = crate::font::face_for('Ω').expect("the fallback answered");
        assert_ne!(face, crate::font::PRIMARY, "the primary has no omega");
        assert!(
            writer.slots.contains_key(&(face, crate::font::glyph_in(face, 'Ω').unwrap())),
            "the mask in the writer is the fallback's"
        );
    }

    fn shaped(glyphs: &[(u32, f32)]) -> Vec<crate::font::ShapedGlyph> {
        let mut pen = 0f32;
        glyphs
            .iter()
            .map(|(glyph_id, advance)| {
                let glyph = crate::font::ShapedGlyph {
                    glyph_id: *glyph_id,
                    cluster: 0,
                    offset: pen,
                    advance: *advance,
                };
                pen += advance;
                glyph
            })
            .collect()
    }

    #[test]
    fn a_ligature_that_covers_two_cells_is_drawn_once() {
        // `!=` shaped as one glyph that advances two 12px cells.
        let mut plan = vec![Planned::Cell; 4];

        let tiled = tile(
            &mut plan,
            1,
            crate::font::PRIMARY,
            &shaped(&[(42, 24.0)]),
            2,
            12.0,
        );

        assert!(tiled, "one glyph over two whole cells tiles them");
        assert_eq!(
            plan[1],
            Planned::Ligature {
                face: crate::font::PRIMARY,
                glyph: 42,
                span: 2
            }
        );
        assert_eq!(plan[2], Planned::Covered, "the second cell draws nothing");
        assert_eq!(plan[0], Planned::Cell);
        assert_eq!(plan[3], Planned::Cell);
    }

    #[test]
    fn a_run_that_does_not_tile_is_drawn_cell_by_cell() {
        // Two glyphs over two cells is the ordinary case: nothing to join.
        let mut plan = vec![Planned::Cell; 2];
        assert!(!tile(
            &mut plan,
            0,
            crate::font::PRIMARY,
            &shaped(&[(42, 12.0), (43, 12.0)]),
            2,
            12.0
        ));

        // A glyph a cell and a half wide fits neither one cell nor two.
        let mut plan = vec![Planned::Cell; 2];
        assert!(!tile(
            &mut plan,
            0,
            crate::font::PRIMARY,
            &shaped(&[(42, 18.0)]),
            2,
            12.0
        ));
        assert_eq!(plan, vec![Planned::Cell; 2], "a bad run leaves no trace");
    }

    #[test]
    fn a_ligature_covering_more_cells_than_the_run_is_refused() {
        let mut plan = vec![Planned::Cell; 2];
        // One glyph three cells wide over a two-cell run would draw over the
        // cell beside it.
        assert!(!tile(
            &mut plan,
            0,
            crate::font::PRIMARY,
            &shaped(&[(42, 36.0)]),
            2,
            12.0
        ));
    }

    const ONE_EMOJI: &[u8] = include_bytes!("../../testdata/one-emoji.ttf");

    #[test]
    fn a_picture_goes_to_the_colour_atlas_and_a_letter_does_not() {
        let _fonts = crate::font::test_lock();
        assert!(crate::font::set_font_from(FONT_BYTES, std::path::Path::new("/nonexistent")));
        let face = crate::font::add_fallback(ONE_EMOJI, 0).expect("the emoji face");
        let emoji = crate::font::glyph_in(face, '😀').unwrap();
        let letter = crate::font::glyph_in(crate::font::PRIMARY, 'A').unwrap();

        let mut writer = GlyphWriter::new(cell(), 20.0);
        let picture = writer.slot(face, emoji).expect("the emoji has a picture");
        let coverage = writer.slot(crate::font::PRIMARY, letter).expect("an A");

        assert!(picture.colour, "an emoji is drawn from the colour atlas");
        assert!(!coverage.colour, "a letter is coverage, not a picture");
        let atlas = writer.colour_atlas().expect("the picture's atlas");
        assert_eq!(atlas.channels, 4, "four bytes a texel");
    }

    #[test]
    fn a_picture_sprite_says_which_atlas_it_is_in() {
        let _fonts = crate::font::test_lock();
        // No system fonts: the emoji face below must be the one that draws.
        assert!(crate::font::set_font_from(FONT_BYTES, std::path::Path::new("/nonexistent")));
        crate::font::add_fallback(ONE_EMOJI, 0).expect("the emoji face");

        let frame = row(&[u32::from('😀')]);
        let grid = WireGrid::parse(&frame).unwrap();
        let mut writer = GlyphWriter::new(cell(), 20.0);
        let mut glyphs = Glyphs::new(&mut writer, &grid);
        let mut out = [0u8; SPRITE_BYTES];

        let covered = glyphs.write(&mut out, 0, 0, 0);

        assert_eq!(covered, 1, "the emoji drew its cell");
        let flags = u16::from_le_bytes([out[20], out[21]]);
        assert_eq!(flags & FLAG_COLOUR, FLAG_COLOUR, "the shader reads the colour atlas");
    }

    #[test]
    fn a_letter_writes_one_sprite_with_a_mask_in_it() {
        let _fonts = crate::font::test_lock();
        install_font();
        let frame = row(&[u32::from(b'A')]);
        let grid = WireGrid::parse(&frame).unwrap();
        let mut writer = GlyphWriter::new(cell(), 20.0);
        let mut glyphs = Glyphs::new(&mut writer, &grid);
        let mut out = [0u8; SPRITE_BYTES];

        let covered = glyphs.write(&mut out, 0, 0, 0);

        assert_eq!(covered, 1);
        let width = u16::from_le_bytes([out[4], out[5]]);
        let height = u16::from_le_bytes([out[6], out[7]]);
        assert!(width > 0 && height > 0, "the sprite carries the mask's size");
        // The atlas rectangle is inside the atlas.
        let at_x = u16::from_le_bytes([out[0], out[1]]);
        let at_y = u16::from_le_bytes([out[2], out[3]]);
        assert!(u32::from(at_x) + u32::from(width) <= 2048);
        assert!(u32::from(at_y) + u32::from(height) <= 2048);
        assert_eq!(u16::from_le_bytes([out[12], out[13]]), 0, "the cell's column");
    }

    #[test]
    fn a_space_writes_no_sprite() {
        let _fonts = crate::font::test_lock();
        install_font();
        let frame = row(&[u32::from(b' '), 0]);
        let grid = WireGrid::parse(&frame).unwrap();
        let mut writer = GlyphWriter::new(cell(), 20.0);
        let mut glyphs = Glyphs::new(&mut writer, &grid);
        let mut out = [0u8; SPRITE_BYTES];

        assert_eq!(glyphs.write(&mut out, 0, 0, 0), 0);
        assert_eq!(glyphs.write(&mut out, 1, 1, 0), 0);
        assert!(writer.is_empty(), "nothing was rasterised");
    }

    #[test]
    fn the_same_letter_is_rasterised_once() {
        let _fonts = crate::font::test_lock();
        install_font();
        let frame = row(&[u32::from(b'i'), u32::from(b'i')]);
        let grid = WireGrid::parse(&frame).unwrap();
        let mut writer = GlyphWriter::new(cell(), 20.0);
        let mut glyphs = Glyphs::new(&mut writer, &grid);
        let mut first = [0u8; SPRITE_BYTES];
        let mut second = [0u8; SPRITE_BYTES];

        glyphs.write(&mut first, 0, 0, 0);
        glyphs.write(&mut second, 1, 1, 0);

        // The same mask, drawn twice: one rectangle in the atlas.
        assert_eq!(first[0..8], second[0..8]);
    }

    #[test]
    fn the_atlas_reports_the_rows_a_new_glyph_wrote() {
        let _fonts = crate::font::test_lock();
        install_font();
        let frame = row(&[u32::from(b'B')]);
        let grid = WireGrid::parse(&frame).unwrap();
        let mut writer = GlyphWriter::new(cell(), 20.0);
        {
            let mut glyphs = Glyphs::new(&mut writer, &grid);
            let mut out = [0u8; SPRITE_BYTES];
            glyphs.write(&mut out, 0, 0, 0);
        }

        let atlas = writer.atlas();
        assert_eq!(atlas.size, 2048);
        assert!(atlas.pixels.len() == 2048 * 2048);
        assert!(atlas.dirty.is_some(), "the glyph's rows have to be uploaded");

        writer.clear_dirty();
        assert!(writer.atlas().dirty.is_none());
    }

    #[test]
    fn an_emoji_reaches_the_colour_atlas_in_its_own_colours() {
        let _fonts = crate::font::test_lock();
        install_font();
        let Ok(bytes) = std::fs::read("/system/fonts/NotoColorEmoji.ttf") else {
            return;
        };
        crate::font::add_fallback(&bytes, 0).expect("a fallback face");
        let frame = row(&[0x1F600]);
        let grid = WireGrid::parse(&frame).unwrap();
        let mut writer = GlyphWriter::new(cell(), 20.0);
        let mut out = [0u8; SPRITE_BYTES];
        {
            let mut glyphs = Glyphs::new(&mut writer, &grid);
            assert!(glyphs.write(&mut out, 0, 0, 0) > 0);
        }
        let flags = u16::from_le_bytes([out[20], out[21]]);
        assert_eq!(flags & FLAG_COLOUR, FLAG_COLOUR, "the sprite names the colour atlas");
        let x = u16::from_le_bytes([out[0], out[1]]) as usize;
        let y = u16::from_le_bytes([out[2], out[3]]) as usize;
        let w = u16::from_le_bytes([out[4], out[5]]) as usize;
        let h = u16::from_le_bytes([out[6], out[7]]) as usize;
        assert!(w > 4 && h > 4, "{w}x{h}");
        let atlas = writer.colour_atlas().expect("a colour atlas");
        assert!(atlas.dirty.is_some(), "the picture's rows have to be uploaded");
        let side = atlas.size as usize;
        let mut opaque = 0;
        let mut colours = std::collections::HashSet::new();
        for row in y..(y + h) {
            for column in x..(x + w) {
                let at = (row * side + column) * 4;
                let texel = &atlas.pixels[at..at + 4];
                if texel[3] > 200 {
                    opaque += 1;
                    colours.insert([texel[0], texel[1], texel[2]]);
                }
            }
        }
        assert!(opaque > 20, "the picture is opaque somewhere: {opaque}");
        assert!(colours.len() > 2, "and painted in more than one colour: {}", colours.len());
    }

    #[test]
    fn a_frame_with_no_glyphs_hands_the_pass_no_atlas() {
        let _fonts = crate::font::test_lock();
        install_font();
        let frame = row(&[u32::from(b' ')]);
        let grid = WireGrid::parse(&frame).unwrap();
        let mut writer = GlyphWriter::new(cell(), 20.0);
        let glyphs = Glyphs::new(&mut writer, &grid);

        assert!(glyphs.atlas().is_none());
    }
}
