//! A wire frame, read as the grid the renderer packs.
//!
//! The engine produces one frame as one flat buffer (`renderer::wire`), and the
//! Kotlin renderer used to turn it into quads. The Rust renderer reads the same
//! buffer, so the cells it draws are the cells the engine resolved: the palette,
//! the inverse rule and the selection are already in the numbers.
//!
//! ## Why a view and not a copy
//!
//! A frame is a few hundred kilobytes and it is rebuilt every time the screen
//! changes. Copying it into the renderer's own grid would be one pass over the
//! whole screen per frame for nothing: the cells are read once per changed row,
//! and a borrow is the whole of what the packer needs.
//!
//! ## What is checked
//!
//! The magic, the version, the header's own length and the cell stride. A frame
//! that fails any of them is not a frame this build understands, and drawing
//! from it would read a cell's bytes as a colour — which is a screen of noise
//! rather than an error in the log.

use super::cells::{CellRecord, GridSource};
use super::wire::{
    ATTR_INVISIBLE, ATTR_OVERLINE, ATTR_STRIKETHROUGH, ATTR_UNDERLINE_SHIFT, CELL_BYTES, CELL_FLAG_GRAPHEME,
    CURSOR_VISIBLE as VISIBLE, DIRTY_FULL, DIRTY_PARTIAL, DIRTY_ROW_BYTES, HEADER_BYTES, MAGIC,
    VERSION,
};

/// The header's fields the renderer reads, decoded once.
struct Header {
    columns: u32,
    /// The viewport's rows, overscan excluded.
    rows: u32,
    /// The rows the frame actually carries, overscan included.
    row_count: u32,
    /// How many captured rows sit above the viewport's first row.
    overscan_above: u32,
    /// The viewport row the first captured row belongs to.
    first_row_y: i32,
    /// How many bytes one cell record is. Older than [`CELL_BYTES`] is refused.
    stride: usize,
    /// Where the first cell record starts.
    cells_at: usize,
    /// `DIRTY_FULL`, `DIRTY_PARTIAL` or `DIRTY_NONE`.
    dirty: u16,
    /// Byte offset of the grapheme table, 0 when the frame has none.
    grapheme_offset: usize,
    /// Byte length of the grapheme table.
    grapheme_bytes: usize,
}

/// One cell of a wire frame, as the renderer reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WireCell {
    /// The cell's base codepoint, or zero for a blank.
    pub codepoint: u32,
    /// The ink, resolved, as `R` in the low byte.
    pub foreground: u32,
    /// The ground, resolved, as `R` in the low byte.
    pub background: u32,
    /// The attribute bits [`super::wire`] defines.
    pub attributes: u32,
    /// 1 narrow, 2 wide, 0 the spacer half of a wide character.
    pub width: u8,
    /// The cell's flags: selected, highlighted, and the rest.
    pub flags: u8,
    /// Byte offset into the frame's grapheme table, or 0 for no cluster.
    pub grapheme_at: u16,
}

impl WireCell {
    /// Whether the cell has a shape, and not just a space's advance.
    pub fn has_glyph(&self) -> bool {
        self.width != 0
            && self.codepoint != 0
            && self.codepoint != u32::from(b' ')
            && self.attributes & ATTR_INVISIBLE == 0
    }

    /// Whether the cell belongs to a grapheme cluster with more than one
    /// codepoint. Such a cell is drawn from its base alone for now.
    pub fn has_grapheme(&self) -> bool {
        self.flags & CELL_FLAG_GRAPHEME != 0
    }

    /// The underline the cell draws, or [`super::cells::TRANSPARENT`].
    ///
    /// The style rides in the alpha byte: the background shader reads it as a
    /// small integer (1 single, 2 double, 3 curly, 4 dotted, 5 dashed) and the
    /// rule's colour is the cell's own ink.
    pub fn underline(&self) -> u32 {
        let style = (self.attributes >> ATTR_UNDERLINE_SHIFT) & 0xf;
        if style != 0 {
            (self.foreground & 0x00ff_ffff) | (style << 24)
        } else {
            super::cells::TRANSPARENT
        }
    }

    /// The strikethrough the cell draws, or [`super::cells::TRANSPARENT`].
    pub fn strikethrough(&self) -> u32 {
        if self.attributes & ATTR_STRIKETHROUGH != 0 {
            self.foreground & 0x00ff_ffff | 0xff00_0000
        } else {
            super::cells::TRANSPARENT
        }
    }

    /// The overline the cell draws, or [`super::cells::TRANSPARENT`].
    pub fn overline(&self) -> u32 {
        if self.attributes & ATTR_OVERLINE != 0 {
            self.foreground & 0x00ff_ffff | 0xff00_0000
        } else {
            super::cells::TRANSPARENT
        }
    }
}

/// The cursor the frame carries.
///
/// The engine answers where the cursor is, what shape it has and what colour it
/// was given. The Kotlin renderer read the same five values from the same
/// header; the app does not parse frames any more, so the renderer takes them
/// from here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WireCursor {
    /// The cell's column.
    pub column: u32,
    /// The cell's row, in viewport rows.
    pub row: i32,
    /// The engine's visual style, in Ghostty's numbers: 0 bar, 1 block,
    /// 2 underline, 3 hollow block.
    pub style: u16,
    /// The cursor's own colour, or the frame's ink when the terminal set none.
    pub colour: u32,
    /// Whether the engine wants the cursor to blink.
    pub blinking: bool,
}

/// One frame, borrowed, as the grid the renderer packs.
pub struct WireGrid<'a> {
    frame: &'a [u8],
    header: Header,
}

impl<'a> WireGrid<'a> {
    /// Read a frame's header, or refuse the buffer.
    ///
    /// The version is checked and not ignored: the cell layout is the header's
    /// promise, and a frame of another version carrying the same magic would be
    /// read with the wrong field offsets.
    pub fn parse(frame: &'a [u8]) -> Option<Self> {
        if frame.len() < HEADER_BYTES {
            return None;
        }
        if u32_at(frame, 0)? != MAGIC || u16_at(frame, 4)? != VERSION {
            return None;
        }
        let header_bytes = usize::from(u16_at(frame, 6)?);
        if header_bytes < HEADER_BYTES || header_bytes > frame.len() {
            return None;
        }
        let stride = u32_at(frame, 36)? as usize;
        if stride < CELL_BYTES {
            return None;
        }
        let columns = u32::from(u16_at(frame, 12)?);
        let rows = u32::from(u16_at(frame, 14)?);
        let row_count = u32::from(u16_at(frame, 16)?);
        if columns == 0 || rows == 0 || row_count == 0 {
            return None;
        }
        // A frame shorter than its own header claims is refused rather than
        // read: the cells past the end would be another message's memory.
        let cells = (row_count as usize).checked_mul(columns as usize)?;
        if header_bytes.checked_add(cells.checked_mul(stride)?)? > frame.len() {
            return None;
        }
        Some(Self {
            frame,
            header: Header {
                columns,
                rows,
                row_count,
                overscan_above: i16_at(frame, 18)?.max(0) as u32,
                first_row_y: i32::from(i16_at(frame, 80)?),
                stride,
                cells_at: header_bytes,
                dirty: u16_at(frame, 30)?,
                grapheme_offset: u32_at(frame, 84)? as usize,
                grapheme_bytes: u32_at(frame, 88)? as usize,
            },
        })
    }

    /// The grid's width, in cells.
    pub fn columns(&self) -> u32 {
        self.header.columns
    }

    /// The viewport's height, in rows, without the overscan rows.
    pub fn viewport_rows(&self) -> u32 {
        self.header.rows
    }

    /// The rows the frame carries, overscan included.
    pub fn captured_rows(&self) -> u32 {
        self.header.row_count
    }

    /// Whether every row changed: a resize, a full redraw, or a viewport move.
    pub fn dirty_full(&self) -> bool {
        self.header.dirty == DIRTY_FULL
    }

    /// Whether some rows changed without the screen being rebuilt.
    pub fn dirty_partial(&self) -> bool {
        self.header.dirty == DIRTY_PARTIAL
    }

    /// The captured rows that changed, in the frame's own row space.
    ///
    /// A full frame carries no per-row answer worth reading: every row is new,
    /// and the caller marks them all.
    pub fn dirty_rows(&self) -> impl Iterator<Item = u32> + '_ {
        let frame = self.frame;
        let count = self.header.row_count.min((DIRTY_ROW_BYTES * 8) as u32);
        (0..count).filter(move |row| {
            let at = 48 + (*row as usize) / 8;
            frame
                .get(at)
                .map(|byte| byte & (1 << (*row % 8)) != 0)
                .unwrap_or(false)
        })
    }

    /// The cursor, when the frame carries one that is on the screen.
    ///
    /// A cursor the engine hid, or one outside the viewport, is not drawn: a
    /// block in the corner is worse than no block.
    pub fn cursor(&self) -> Option<WireCursor> {
        let flags = u16_at(self.frame, 28)?;
        if flags & VISIBLE == 0 {
            return None;
        }
        let column = u32::from(u16_at(self.frame, 22)?);
        let row = i32::from(u16_at(self.frame, 24)?);
        if column >= self.header.columns || row >= self.header.rows as i32 {
            return None;
        }
        Some(WireCursor {
            column,
            row,
            style: u16_at(self.frame, 26)?,
            colour: u32_at(self.frame, 44)?,
            blinking: flags & super::wire::CURSOR_BLINKING != 0,
        })
    }

    /// Extra codepoints of the grapheme cluster at a table byte offset.
    pub fn grapheme(&self, at: u16) -> Vec<u32> {
        if at == 0 || self.header.grapheme_bytes == 0 {
            return Vec::new();
        }
        let table = self.header.grapheme_offset;
        if table < HEADER_BYTES || table + self.header.grapheme_bytes > self.frame.len() {
            return Vec::new();
        }
        let mut offset = table + usize::from(at);
        let end = table + self.header.grapheme_bytes;
        let Some(count) = u32_at(self.frame, offset) else { return Vec::new() };
        offset += 4;
        let count = (count as usize).min(32);
        if offset + count * 4 > end {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(count);
        for index in 0..count {
            if let Some(cp) = u32_at(self.frame, offset + index * 4) {
                out.push(cp);
            }
        }
        out
    }

    /// The cell at `index` (`row * columns + column`), or `None` past the frame.
    pub fn cell(&self, index: u32) -> Option<WireCell> {
        let columns = self.header.columns;
        let row = index / columns;
        let column = index % columns;
        if row >= self.header.row_count {
            return None;
        }
        let at = self.header.cells_at
            + (row as usize * columns as usize + column as usize) * self.header.stride;
        if at + CELL_BYTES > self.frame.len() {
            return None;
        }
        Some(WireCell {
            codepoint: u32_at(self.frame, at)?,
            foreground: u32_at(self.frame, at + 4)?,
            background: u32_at(self.frame, at + 8)?,
            attributes: u32_at(self.frame, at + 12)?,
            width: *self.frame.get(at + 16)?,
            flags: *self.frame.get(at + 17)?,
            grapheme_at: u16_at(self.frame, at + 18)?,
        })
    }
}

impl GridSource for WireGrid<'_> {
    fn columns(&self) -> u32 {
        self.header.columns
    }

    fn rows(&self) -> u32 {
        self.header.row_count
    }

    fn overscan_above(&self) -> u32 {
        self.header.overscan_above
    }

    fn first_row_y(&self) -> i32 {
        self.header.first_row_y
    }

    /// The cell's ground and the rules it draws.
    ///
    /// The decoration colours are the cell's own ink, which is what the frame's
    /// resolved foreground is: a line drawn under red text is red, and the
    /// renderer does not have to remember that rule twice.
    fn background(&self, index: u32) -> CellRecord {
        match self.cell(index) {
            Some(cell) => CellRecord {
                background: cell.background,
                underline: cell.underline(),
                strikethrough: cell.strikethrough(),
                overline: cell.overline(),
            },
            None => CellRecord::default(),
        }
    }

    fn foreground(&self, index: u32) -> u32 {
        self.cell(index).map(|cell| cell.foreground).unwrap_or(0)
    }

    fn cell_width(&self, index: u32) -> u8 {
        self.cell(index).map(|cell| cell.width).unwrap_or(1)
    }
}

fn u16_at(frame: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(frame.get(at..at + 2)?.try_into().ok()?))
}

fn i16_at(frame: &[u8], at: usize) -> Option<i16> {
    Some(i16::from_le_bytes(frame.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(frame: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(frame.get(at..at + 4)?.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::wire::{
        ATTR_BOLD, ATTR_STRIKETHROUGH, ATTR_UNDERLINE_SHIFT, CELL_FLAG_GRAPHEME,
    };

    /// A frame of `columns` × `rows` cells, every cell a blank with `colour`.
    fn frame(columns: u16, rows: u16, colour: u32) -> Vec<u8> {
        let cells = usize::from(columns) * usize::from(rows);
        let mut frame = vec![0u8; HEADER_BYTES + cells * CELL_BYTES];
        frame[0..4].copy_from_slice(&MAGIC.to_le_bytes());
        frame[4..6].copy_from_slice(&VERSION.to_le_bytes());
        frame[6..8].copy_from_slice(&(HEADER_BYTES as u16).to_le_bytes());
        frame[12..14].copy_from_slice(&columns.to_le_bytes());
        frame[14..16].copy_from_slice(&rows.to_le_bytes());
        frame[16..18].copy_from_slice(&rows.to_le_bytes());
        frame[30..32].copy_from_slice(&super::super::wire::DIRTY_NONE.to_le_bytes());
        frame[32..36].copy_from_slice(&(cells as u32).to_le_bytes());
        frame[36..40].copy_from_slice(&(CELL_BYTES as u32).to_le_bytes());
        frame[40..44].copy_from_slice(&(cells as u32 * CELL_BYTES as u32).to_le_bytes());
        for cell in 0..cells {
            let at = HEADER_BYTES + cell * CELL_BYTES;
            frame[at..at + 4].copy_from_slice(&u32::from(b' ').to_le_bytes());
            frame[at + 4..at + 8].copy_from_slice(&0xffff_ffffu32.to_le_bytes());
            frame[at + 8..at + 12].copy_from_slice(&colour.to_le_bytes());
            frame[at + 16] = 1;
        }
        frame
    }

    fn cell_at(frame: &mut [u8], index: usize) -> &mut [u8] {
        let at = HEADER_BYTES + index * CELL_BYTES;
        &mut frame[at..at + CELL_BYTES]
    }

    #[test]
    fn a_frame_is_read_as_the_grid_it_describes() {
        let bytes = frame(4, 3, 0xff11_2233);
        let grid = WireGrid::parse(&bytes).expect("a frame parses");

        assert_eq!(grid.columns(), 4);
        assert_eq!(grid.viewport_rows(), 3);
        assert_eq!(grid.captured_rows(), 3);
        assert_eq!(grid.cell(0).unwrap().background, 0xff11_2233);
    }

    #[test]
    fn a_buffer_that_is_not_a_frame_is_refused() {
        assert!(WireGrid::parse(&[]).is_none());
        assert!(WireGrid::parse(&[0u8; 200]).is_none());

        // The right magic at the wrong version is another layout, not this one.
        let mut old = frame(2, 2, 0);
        old[4..6].copy_from_slice(&(VERSION + 1).to_le_bytes());
        assert!(WireGrid::parse(&old).is_none());
    }

    #[test]
    fn a_frame_cut_short_of_its_own_cells_is_refused() {
        let mut short = frame(4, 4, 0);
        short.truncate(HEADER_BYTES + CELL_BYTES);
        assert!(WireGrid::parse(&short).is_none());
    }

    #[test]
    fn a_cells_own_ink_is_the_colour_of_its_rules() {
        let mut bytes = frame(2, 1, 0xff00_0000);
        let cell = cell_at(&mut bytes, 0);
        cell[4..8].copy_from_slice(&0xffff_0000u32.to_le_bytes());
        let attributes = ATTR_BOLD | (1 << ATTR_UNDERLINE_SHIFT) | ATTR_STRIKETHROUGH;
        cell[12..16].copy_from_slice(&attributes.to_le_bytes());

        let grid = WireGrid::parse(&bytes).unwrap();
        let record = grid.background(0);

        assert_eq!(record.underline, 0x01ff_0000);
        assert_eq!(record.strikethrough, 0xffff_0000);
    }

    #[test]
    fn a_cell_with_no_rule_draws_none() {
        let bytes = frame(2, 1, 0xff00_0000);
        let grid = WireGrid::parse(&bytes).unwrap();

        assert_eq!(grid.background(0).underline, crate::renderer::cells::TRANSPARENT);
        assert_eq!(grid.background(0).strikethrough, crate::renderer::cells::TRANSPARENT);
        assert_eq!(grid.background(0).overline, crate::renderer::cells::TRANSPARENT);
    }

    #[test]
    fn a_space_and_an_invisible_cell_have_no_glyph() {
        assert!(!WireCell { width: 1, codepoint: u32::from(b' '), ..WireCell::default() }
            .has_glyph());
        assert!(!WireCell {
            width: 1,
            codepoint: u32::from(b'a'),
            attributes: ATTR_INVISIBLE,
            ..WireCell::default()
        }
        .has_glyph());
        assert!(WireCell { width: 1, codepoint: u32::from(b'a'), ..WireCell::default() }
            .has_glyph());
    }

    #[test]
    fn the_dirty_bitmap_names_the_rows_it_was_written_with() {
        let mut bytes = frame(2, 4, 0);
        bytes[30..32].copy_from_slice(&super::super::wire::DIRTY_PARTIAL.to_le_bytes());
        bytes[48] = 0b0000_0101;

        let grid = WireGrid::parse(&bytes).unwrap();
        let rows: Vec<u32> = grid.dirty_rows().collect();

        assert_eq!(rows, vec![0, 2]);
    }

    #[test]
    fn the_cursor_is_read_from_the_header_and_kept_inside_the_grid() {
        let mut bytes = frame(4, 3, 0);
        bytes[22..24].copy_from_slice(&2u16.to_le_bytes());
        bytes[24..26].copy_from_slice(&1u16.to_le_bytes());
        bytes[26..28].copy_from_slice(&2u16.to_le_bytes());
        bytes[28..30].copy_from_slice(&super::super::wire::CURSOR_VISIBLE.to_le_bytes());
        bytes[44..48].copy_from_slice(&0xff11_2233u32.to_le_bytes());

        let grid = WireGrid::parse(&bytes).unwrap();
        let cursor = grid.cursor().expect("a visible cursor is drawn");

        assert_eq!((cursor.column, cursor.row, cursor.style), (2, 1, 2));
        assert_eq!(cursor.colour, 0xff11_2233);

        // A hidden cursor, or one outside the grid, is not drawn at all.
        bytes[28..30].copy_from_slice(&0u16.to_le_bytes());
        assert!(WireGrid::parse(&bytes).unwrap().cursor().is_none());

        bytes[28..30].copy_from_slice(&super::super::wire::CURSOR_VISIBLE.to_le_bytes());
        bytes[24..26].copy_from_slice(&9u16.to_le_bytes());
        assert!(WireGrid::parse(&bytes).unwrap().cursor().is_none());
    }

    #[test]
    fn the_first_grapheme_cluster_is_not_confused_with_the_no_cluster_sentinel() {
        let mut bytes = frame(2, 1, 0);
        let table = bytes.len();
        bytes.extend_from_slice(&0u32.to_le_bytes()); // sentinel at offset 0
        bytes.extend_from_slice(&2u32.to_le_bytes());
        bytes.extend_from_slice(&u32::from('e').to_le_bytes());
        bytes.extend_from_slice(&0x0301u32.to_le_bytes());
        bytes[84..88].copy_from_slice(&(table as u32).to_le_bytes());
        bytes[88..92].copy_from_slice(&(4u32 + 12u32).to_le_bytes());
        let cell = cell_at(&mut bytes, 0);
        cell[17] = CELL_FLAG_GRAPHEME;
        cell[18..20].copy_from_slice(&4u16.to_le_bytes());

        let grid = WireGrid::parse(&bytes).unwrap();
        assert_eq!(grid.grapheme(grid.cell(0).unwrap().grapheme_at), vec![u32::from('e'), 0x0301]);
    }

    #[test]
    fn a_grapheme_cell_says_so() {
        let mut bytes = frame(2, 1, 0);
        cell_at(&mut bytes, 0)[17] = CELL_FLAG_GRAPHEME;

        let grid = WireGrid::parse(&bytes).unwrap();

        assert!(grid.cell(0).unwrap().has_grapheme());
    }
}
