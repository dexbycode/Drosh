//! The cells of one frame, in the shape the GPU draws them.
//!
//! Ported from `android/terminal/.../render/Cells.kt`, which follows Ghostty's
//! `src/renderer/cell.zig` and the row buffers in `generic.zig`.
//!
//! ## Why this is its own thing
//!
//! Ghostty's renderer keeps exactly this: a flat array of cell backgrounds and
//! a list of sprites per row. The shape is not decoration — it is what makes a
//! *row* the unit of change. The engine says which of its rows changed, and a
//! row is precisely the piece that can be built on its own, uploaded on its
//! own, and left alone when it did not change.
//!
//! So the storage is per row, not per frame: the background of a row is a
//! contiguous run of records, the sprites of a row are a contiguous run of
//! records, and a row that did not change is a run nobody touches.
//!
//! ## The row space
//!
//! Every index here is the frame's own **captured row** — the first row the
//! engine captured, which is the overscan row above the viewport. The viewport's
//! first row is `overscan_above` captured rows further down. Working in that
//! space is what keeps the arithmetic honest: the record of a cell is at
//! `row * columns + column`, and the byte is that times the record size. There
//! is no place where a viewport row and a captured row can be confused, which is
//! the off-by-one-row that a background drawn from the wrong place looks like.
//!
//! ## What a caller provides
//!
//! This type knows the buffer's shape, not what a cell means. The colours come
//! from [`GridSource`] (one resolved record per cell) and a sprite's bytes come
//! from [`SpriteWriter`] (one record per visible glyph). Both are traits so the
//! packer can be tested with plain numbers and, later, fed from the engine's
//! render state without the packer knowing what an engine is.

use std::ops::Range;

use crate::renderer::backend::AtlasUpload;
use crate::renderer::damage::Damage;

/// `u16 column, u16 gridRow, vec4 colour, vec4 underline, vec4 strikethrough,
/// vec4 overline`.
///
/// A decoration is a rule that belongs to the cell rather than to the character
/// in it, so it travels with the cell's background. A rule the cell does not
/// have is transparent and the shader draws nothing.
pub const BACKGROUND_BYTES: usize = 20;

/// `u16×2 atlasRect, u16×2 glyphSize, i16×2 offset, u16×2 gridPos, vec4 colour,
/// u16 flags, u16 span`.
pub const SPRITE_BYTES: usize = 24;

/// A colour that draws nothing.
pub const TRANSPARENT: u32 = 0;

/// One cell's background and its decoration rules, colours already resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CellRecord {
    /// The colour the cell is painted with.
    pub background: u32,
    /// The underline rule's colour, or [`TRANSPARENT`].
    pub underline: u32,
    /// The strikethrough rule's colour, or [`TRANSPARENT`].
    pub strikethrough: u32,
    /// The overline rule's colour, or [`TRANSPARENT`].
    pub overline: u32,
}

/// The grid a frame describes, as the packer needs it.
///
/// The source is asked only for what the buffers hold: the shape, the row the
/// frame starts at, and one resolved background per cell.
pub trait GridSource {
    /// The grid's width, in cells.
    fn columns(&self) -> u32;
    /// The frame's height, in captured rows, including the overscan rows.
    fn rows(&self) -> u32;
    /// How many captured rows sit above the viewport's first row.
    fn overscan_above(&self) -> u32;
    /// The viewport row the frame's first captured row sits at.
    fn first_row_y(&self) -> i32;
    /// The background record of the cell at `index` (`row * columns + column`).
    fn background(&self, index: u32) -> CellRecord;
    /// The cell's resolved foreground, used to invert the block cursor cell.
    fn foreground(&self, _index: u32) -> u32 { 0 }
    /// 1 narrow, 2 wide, 0 spacer tail.
    fn cell_width(&self, _index: u32) -> u8 { 1 }
}

/// Writes one sprite into a 24-byte record.
///
/// Returns how many cells the sprite covers: 0 for a blank cell, 1 for a normal
/// glyph, and N for a shaped ligature that spans N cells. The packer uses the
/// count to keep a row's sprites contiguous while a run occupies the cells it
/// replaces.
pub trait SpriteWriter {
    /// The colour atlas, when the writer has one: the sprites whose flag says
    /// they are pictures come from here, and the rest from [`Self::atlas`].
    fn colour_atlas(&self) -> Option<AtlasUpload<'_>> {
        None
    }

    /// Write one sprite for the cell at `index` into `out` (exactly
    /// [`SPRITE_BYTES`] long). Returns the number of cells it covers.
    fn write(&mut self, out: &mut [u8], index: u32, column: u32, grid_row: i32) -> u32;

    /// Write every sprite for one cell. Most cells produce one; a combining
    /// cluster produces one per shaped mark. The default keeps single-sprite
    /// writers unchanged.
    fn write_all(&mut self, out: &mut Vec<u8>, index: u32, column: u32, grid_row: i32) -> u32 {
        let mut record = [0u8; SPRITE_BYTES];
        let covered = self.write(&mut record, index, column, grid_row);
        if covered > 0 {
            out.extend_from_slice(&record);
        }
        covered
    }

    /// The glyph atlas the sprites' texels come from, or `None` when the
    /// writer draws without one — a test's writer, or a frame with no glyphs.
    fn atlas(&self) -> Option<crate::renderer::backend::AtlasUpload<'_>> {
        None
    }

    /// Which atlas the sprites written so far point into.
    ///
    /// A writer that runs out of room throws its atlas away and starts a new
    /// one, and every sprite written before that moment points at a rectangle
    /// that no longer holds its glyph. The packer asks again after a pass: a
    /// changed number means the pass has to start over, and a writer with no
    /// atlas of its own keeps the default.
    fn generation(&self) -> u64 {
        0
    }

    /// Tell the writer which cells the block cursor inverts.
    fn set_cursor(&mut self, _cursor: Option<crate::renderer::generic::cursor::Cursor>, _columns: u32) {}
}

/// The cell buffers of one frame.
#[derive(Debug)]
pub struct Cells {
    columns: u32,
    rows: u32,
    overscan_above: u32,
    first_row_y: i32,

    /// One record per cell, in the frame's cell order.
    backgrounds: Vec<u8>,
    /// One record per visible glyph, packed in row order.
    sprites: Vec<u8>,
    /// A scratch row for sprites; `sprites` is filled from it.
    sprite_scratch: Vec<u8>,

    /// Where each row's sprites start, in bytes.
    row_start: Vec<usize>,
    /// How many sprites each row holds, as the last build left them.
    row_sprites: Vec<u32>,

    /// Whether the whole buffer has been built at least once.
    ///
    /// The per-row starts are only meaningful after a full pass: a row built
    /// alone needs the start of the row before it, and before the first pass
    /// there is no such start.
    sprites_complete: bool,

    sprite_count: u32,
    upload_from: usize,
    upload_to: usize,
    sprites_rebuilt: bool,
}

impl Cells {
    /// Empty buffers for a `columns` by `rows` grid.
    pub fn new(columns: u32, rows: u32) -> Self {
        Self {
            columns,
            rows,
            overscan_above: 0,
            first_row_y: 0,
            backgrounds: vec![0; (columns as usize) * (rows as usize) * BACKGROUND_BYTES],
            sprites: vec![0; (columns as usize) * (rows as usize) * SPRITE_BYTES],
            sprite_scratch: Vec::new(),
            row_start: vec![0; rows as usize],
            row_sprites: vec![0; rows as usize],
            sprites_complete: false,
            sprite_count: 0,
            upload_from: 0,
            upload_to: 0,
            sprites_rebuilt: false,
        }
    }

    /// The frame's width, in cells.
    pub fn columns(&self) -> u32 {
        self.columns
    }

    /// The frame's height, in captured rows.
    pub fn rows(&self) -> u32 {
        self.rows
    }

    /// The backgrounds, one [`BACKGROUND_BYTES`] record per cell.
    pub fn backgrounds(&self) -> &[u8] {
        &self.backgrounds
    }

    /// The sprites, packed in row order.
    pub fn sprites(&self) -> &[u8] {
        &self.sprites
    }

    /// How many sprites the buffer holds, all rows together.
    pub fn sprite_count(&self) -> u32 {
        self.sprite_count
    }

    /// Whether the last [`Cells::build_sprites`] wrote anything.
    pub fn sprites_rebuilt(&self) -> bool {
        self.sprites_rebuilt
    }

    /// The byte range the last sprite build wrote, for one upload.
    ///
    /// A row that kept its count is written where it was, so the bytes between
    /// it and the bottom of the screen are unchanged and do not have to be
    /// uploaded. This range is what the renderer hands to the texture upload.
    pub fn sprite_upload(&self) -> Range<usize> {
        self.upload_from..self.upload_to
    }

    /// The byte a cell's background record starts at.
    pub fn background_at(&self, row: u32, column: u32) -> usize {
        ((row * self.columns + column) as usize) * BACKGROUND_BYTES
    }

    /// Make the storage fit the frame's shape.
    ///
    /// A different shape means the whole grid is new: the buffers are made
    /// again, and the next sprite build is a full one. The same shape keeps the
    /// buffers, because the frame's cells are still where they were.
    pub fn resize(&mut self, source: &impl GridSource) {
        let columns = source.columns();
        let rows = source.rows();
        self.overscan_above = source.overscan_above();
        self.first_row_y = source.first_row_y();
        if columns == self.columns && rows == self.rows {
            return;
        }

        self.columns = columns;
        self.rows = rows;
        let cells = (columns as usize) * (rows as usize);
        self.backgrounds = vec![0; cells * BACKGROUND_BYTES];
        // One sprite per cell is the most a row can have: a wide character
        // covers two cells and is drawn as one glyph, so the count is under
        // `columns` in practice and exactly `columns` at worst.
        self.sprites = vec![0; cells * SPRITE_BYTES];
        self.sprite_scratch = vec![0; (columns as usize) * SPRITE_BYTES];
        self.row_start = vec![0; rows as usize];
        self.row_sprites = vec![0; rows as usize];
        self.sprites_complete = false;
        self.sprite_count = 0;
        self.upload_from = 0;
        self.upload_to = 0;
        self.sprites_rebuilt = false;
    }

    /// Build the backgrounds of the rows `damage` marks.
    ///
    /// A row that is not marked keeps the records it has: the buffers are the
    /// same ones from frame to frame, and the engine guaranteed that the row's
    /// cells did not change.
    pub fn build_backgrounds(&mut self, source: &impl GridSource, damage: &Damage) {
        let columns = self.columns as usize;
        if columns == 0 {
            return;
        }
        for row in damage.rows() {
            if row >= self.rows {
                continue;
            }
            let grid_row = (row as i32 + self.first_row_y) as u16;
            for column in 0..columns {
                let index = row as usize * columns + column;
                let record = source.background(index as u32);
                let at = index * BACKGROUND_BYTES;
                let out = &mut self.backgrounds[at..at + BACKGROUND_BYTES];
                out[0..2].copy_from_slice(&(column as u16).to_le_bytes());
                out[2..4].copy_from_slice(&grid_row.to_le_bytes());
                out[4..8].copy_from_slice(&record.background.to_le_bytes());
                out[8..12].copy_from_slice(&record.underline.to_le_bytes());
                out[12..16].copy_from_slice(&record.strikethrough.to_le_bytes());
                out[16..20].copy_from_slice(&record.overline.to_le_bytes());
            }
        }
    }

    /// Build the sprites of the rows `damage` marks.
    ///
    /// A row's sprites are packed behind the rows before it, so a row that
    /// changes *size* moves every sprite after it. A row that keeps its count is
    /// written where it already was, and the rows below it are left alone: the
    /// cursor's inversion, a colour change and a letter replaced by another
    /// letter are all the same size, and none of them is a reason to rebuild
    /// half the screen.
    ///
    /// `rebuild_all` builds every row from the top: a new cell size, or a grid
    /// whose shape changed. The per-row starts are not known until a full pass
    /// has run.
    pub fn build_sprites(
        &mut self,
        damage: &Damage,
        writer: &mut impl SpriteWriter,
        rebuild_all: bool,
    ) {
        self.sprites_rebuilt = false;
        if self.rows == 0 {
            return;
        }
        if rebuild_all || !self.sprites_complete {
            let end = self.rebuild_from(0, 0, writer);
            self.sprite_count = (end / SPRITE_BYTES) as u32;
            self.upload_from = 0;
            self.upload_to = end;
            self.sprites_rebuilt = true;
            return;
        }

        let mut upload_from = usize::MAX;
        let mut upload_to = 0;
        let mut row = 0;
        while row < self.rows {
            if !damage.is_set(row) {
                row += 1;
                continue;
            }
            let start = self.row_start[row as usize];
            let count = self.write_row(row, start, writer);
            if count != self.row_sprites[row as usize] {
                // The row changed size: every row after it moves, so the tail is
                // rebuilt from this row's new end. The rows before it kept their
                // starts, and their bytes are still where they were.
                self.row_sprites[row as usize] = count;
                let end = self.rebuild_from(row + 1, start + count as usize * SPRITE_BYTES, writer);
                self.sprite_count = (end / SPRITE_BYTES) as u32;
                self.upload_from = upload_from.min(start);
                self.upload_to = end;
                self.sprites_rebuilt = true;
                return;
            }
            self.row_sprites[row as usize] = count;
            upload_from = upload_from.min(start);
            upload_to = upload_to.max(start + count as usize * SPRITE_BYTES);
            row += 1;
        }

        if upload_from == usize::MAX {
            return;
        }
        self.upload_from = upload_from;
        self.upload_to = upload_to;
        self.sprites_rebuilt = true;
    }

    /// Build every row from `first_row`, packed from `start`.
    ///
    /// Returns the byte just past the last sprite written.
    fn rebuild_from(&mut self, first_row: u32, start: usize, writer: &mut impl SpriteWriter) -> usize {
        let mut at = start;
        for row in first_row..self.rows {
            self.row_start[row as usize] = at;
            let count = self.write_row(row, at, writer);
            self.row_sprites[row as usize] = count;
            at += count as usize * SPRITE_BYTES;
        }
        self.sprites_complete = true;
        at
    }

    /// Write one row's sprites, starting at `start`. Returns how many sprites
    /// the row holds.
    fn write_row(&mut self, row: u32, start: usize, writer: &mut impl SpriteWriter) -> u32 {
        let columns = self.columns;
        if columns == 0 {
            return 0;
        }
        let grid_row = row as i32 + self.first_row_y;
        let base = row * columns;

        // The scratch row is moved out and back rather than borrowed beside
        // `self.sprites`: filling the scratch and copying it into the buffer are
        // both writes to `self`, and the packer's job is small enough that an
        // allocation per row is the wrong trade.
        let mut scratch = std::mem::take(&mut self.sprite_scratch);
        scratch.clear();

        let mut column = 0;
        while column < columns {
            let index = base + column;
            let covered = writer.write_all(&mut scratch, index, column, grid_row);
            if covered == 0 {
                column += 1;
                continue;
            }
            column += covered;
        }

        let len = scratch.len();
        if start + len > self.sprites.len() {
            self.sprites.resize(start + len, 0);
        }
        self.sprites[start..start + len].copy_from_slice(&scratch[..len]);
        self.sprite_scratch = scratch;
        (len / SPRITE_BYTES) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A grid of plain cells, so the packer's rules can be checked without an
    /// engine. `colour` is the record every cell answers with.
    struct TestGrid {
        columns: u32,
        rows: u32,
        overscan_above: u32,
        first_row_y: i32,
        colour: u32,
    }

    impl TestGrid {
        fn new(columns: u32, rows: u32) -> Self {
            Self { columns, rows, overscan_above: 0, first_row_y: 0, colour: 0x11 }
        }
    }

    impl GridSource for TestGrid {
        fn columns(&self) -> u32 {
            self.columns
        }
        fn rows(&self) -> u32 {
            self.rows
        }
        fn overscan_above(&self) -> u32 {
            self.overscan_above
        }
        fn first_row_y(&self) -> i32 {
            self.first_row_y
        }
        fn background(&self, _index: u32) -> CellRecord {
            CellRecord { background: self.colour, ..CellRecord::default() }
        }
    }

    /// Writes one sprite per cell, with the cell's index in the first two bytes.
    /// A cell whose index is in `blank` writes nothing, as a space does.
    struct TestWriter {
        blank: Vec<u32>,
        written: u32,
    }

    impl SpriteWriter for TestWriter {
        fn write(&mut self, out: &mut [u8], index: u32, column: u32, _grid_row: i32) -> u32 {
            if self.blank.contains(&index) {
                return 0;
            }
            self.written += 1;
            out[0..2].copy_from_slice(&(column as u16).to_le_bytes());
            out[2..4].copy_from_slice(&(index as u16).to_le_bytes());
            1
        }
    }

    fn damage_all(rows: u32) -> Damage {
        let mut damage = Damage::new(rows);
        damage.mark_all();
        damage
    }

    #[test]
    fn a_row_is_packed_at_its_own_offset() {
        let grid = TestGrid { columns: 4, rows: 3, overscan_above: 1, first_row_y: -1, colour: 0xABCD };
        let mut cells = Cells::new(4, 3);
        cells.resize(&grid);
        cells.build_backgrounds(&grid, &damage_all(3));

        let at = cells.background_at(1, 2);
        assert_eq!(at, (1 * 4 + 2) * BACKGROUND_BYTES);
        let record = &cells.backgrounds()[at..at + BACKGROUND_BYTES];
        assert_eq!(u16::from_le_bytes([record[0], record[1]]), 2);
        // The row a cell belongs to is the *grid* row, and the first captured
        // row is one above the viewport.
        assert_eq!(i16::from_le_bytes([record[2], record[3]]), 0);
        assert_eq!(u32::from_le_bytes([record[4], record[5], record[6], record[7]]), 0xABCD);
    }

    #[test]
    fn an_unchanged_row_is_not_rewritten() {
        let mut grid = TestGrid::new(4, 3);
        let mut cells = Cells::new(4, 3);
        cells.resize(&grid);
        cells.build_backgrounds(&grid, &damage_all(3));

        grid.colour = 0x22;
        let mut damage = Damage::new(3);
        damage.mark(1);
        cells.build_backgrounds(&grid, &damage);

        let untouched = cells.background_at(0, 0);
        assert_eq!(
            u32::from_le_bytes([
                cells.backgrounds()[untouched + 4],
                cells.backgrounds()[untouched + 5],
                cells.backgrounds()[untouched + 6],
                cells.backgrounds()[untouched + 7],
            ]),
            0x11,
        );
        let changed = cells.background_at(1, 0);
        assert_eq!(
            u32::from_le_bytes([
                cells.backgrounds()[changed + 4],
                cells.backgrounds()[changed + 5],
                cells.backgrounds()[changed + 6],
                cells.backgrounds()[changed + 7],
            ]),
            0x22,
        );
    }

    #[test]
    fn a_resized_grid_is_built_from_the_top() {
        let grid = TestGrid::new(4, 3);
        let mut cells = Cells::new(4, 3);
        cells.resize(&grid);
        let mut writer = TestWriter { blank: Vec::new(), written: 0 };
        cells.build_sprites(&damage_all(3), &mut writer, false);
        assert!(cells.sprites_rebuilt());

        let taller = TestGrid::new(4, 5);
        cells.resize(&taller);
        let mut damage = Damage::new(5);
        damage.mark(4);
        let mut writer = TestWriter { blank: Vec::new(), written: 0 };
        cells.build_sprites(&damage, &mut writer, false);

        // A shape change is a new grid: every row is built, not just row 4.
        assert_eq!(cells.sprite_count(), 4 * 5);
        assert_eq!(cells.rows(), 5);
    }

    #[test]
    fn sprites_of_a_row_start_where_the_row_before_ended() {
        let grid = TestGrid::new(3, 3);
        let mut cells = Cells::new(3, 3);
        cells.resize(&grid);
        let mut writer = TestWriter { blank: vec![1, 2, 4, 5], written: 0 };
        cells.build_sprites(&damage_all(3), &mut writer, false);

        // Row 0 holds one sprite, row 1 one, row 2 three: 5 in total.
        assert_eq!(cells.sprite_count(), 5);
        let sprites = cells.sprites();
        // The last row's first sprite starts at byte 2 * SPRITE_BYTES.
        let at = 2 * SPRITE_BYTES;
        assert_eq!(u16::from_le_bytes([sprites[at], sprites[at + 1]]), 0);
        assert_eq!(u16::from_le_bytes([sprites[at + 2], sprites[at + 3]]), 6);
    }

    #[test]
    fn a_row_that_keeps_its_count_is_uploaded_alone() {
        let grid = TestGrid::new(3, 4);
        let mut cells = Cells::new(3, 4);
        cells.resize(&grid);
        let mut writer = TestWriter { blank: Vec::new(), written: 0 };
        cells.build_sprites(&damage_all(4), &mut writer, false);

        let mut damage = Damage::new(4);
        damage.mark(2);
        cells.build_sprites(&damage, &mut writer, false);

        // Only row 2's three sprites move, so one row's worth of bytes is
        // uploaded rather than the grid's.
        let upload = cells.sprite_upload();
        assert_eq!(upload.start, 2 * 3 * SPRITE_BYTES);
        assert_eq!(upload.end, 3 * 3 * SPRITE_BYTES);
    }

    #[test]
    fn a_row_that_changes_size_moves_every_row_after_it() {
        let grid = TestGrid::new(3, 4);
        let mut cells = Cells::new(3, 4);
        cells.resize(&grid);
        let mut writer = TestWriter { blank: Vec::new(), written: 0 };
        cells.build_sprites(&damage_all(4), &mut writer, false);
        let before = cells.sprite_count();

        // Row 1 loses a sprite: the rows below it close the gap, so the upload
        // has to reach the bottom of the grid.
        writer.blank = vec![3];
        let mut damage = Damage::new(4);
        damage.mark(1);
        cells.build_sprites(&damage, &mut writer, false);

        assert_eq!(cells.sprite_count(), before - 1);
        assert_eq!(cells.sprite_upload().end, (before as usize - 1) * SPRITE_BYTES);
    }

    #[test]
    fn no_damage_writes_nothing() {
        let grid = TestGrid::new(3, 3);
        let mut cells = Cells::new(3, 3);
        cells.resize(&grid);
        let mut writer = TestWriter { blank: Vec::new(), written: 0 };
        cells.build_sprites(&damage_all(3), &mut writer, false);

        let damage = Damage::new(3);
        cells.build_sprites(&damage, &mut writer, false);

        assert!(!cells.sprites_rebuilt());
    }

    #[test]
    fn an_empty_grid_builds_nothing() {
        let grid = TestGrid::new(0, 0);
        let mut cells = Cells::new(0, 0);
        cells.resize(&grid);
        let mut writer = TestWriter { blank: Vec::new(), written: 0 };
        cells.build_sprites(&Damage::new(0), &mut writer, false);

        assert_eq!(cells.sprite_count(), 0);
        assert!(!cells.sprites_rebuilt());
    }
}
