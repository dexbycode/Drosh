//! The cursor, as the rectangle the shader draws.
//!
//! Ported from `drawCursor` in `AndroidFrameRenderer.kt`, which follows Ghostty's
//! `src/renderer/generic.zig`: the cursor is one quad in cell units, and its
//! shape decides which sub-rectangle of the cell that quad covers.
//!
//! ## Why the shape is arithmetic and not a shader branch
//!
//! A bar and an underline are the same quad at a different place and size. Doing
//! the difference here means one shader draws every shape, and the branch that
//! used to be in the fragment stage — which costs on every phone's GPU, once per
//! pixel — becomes four numbers on the CPU, once per frame.
//!
//! ## Why a block cursor is also a cell
//!
//! The block cursor is not drawn over the cell, it *is* the cell: the cell's
//! colours are swapped so the character shows through as the background. So the
//! same shape answers two questions — where the quad goes, and which cell has to
//! be drawn inverted — and both answers come from one type.

/// A cursor's width or height, as a fraction of the cell.
///
/// The bar and the underline are this thick. Thin enough to read as a line beside
/// the text and thick enough to see on a phone; the same value the Kotlin
/// renderer draws.
pub const THICKNESS: f32 = 0.06;

/// How the cursor is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorShape {
    /// The whole cell, in the cursor's colour, with the cell's own colours
    /// swapped.
    Block,
    /// The whole cell, outlined: the text under it stays readable.
    HollowBlock,
    /// A vertical bar at the cell's left edge.
    Bar,
    /// A horizontal bar at the cell's bottom edge.
    Underline,
}

/// A cursor, ready to draw.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cursor {
    /// The cell's column.
    pub column: u32,
    /// The cell's row, in viewport rows. Negative is the overscan row above the
    /// viewport, which a cursor never sits on but a scroll can show.
    pub row: i32,
    /// How it is drawn.
    pub shape: CursorShape,
    /// Its colour, as `rgba` in `0.0`..`1.0`.
    pub colour: [f32; 4],
    /// `(x, y, width, height)`, in cells: the quad the cursor shader draws.
    pub rect: [f32; 4],
    /// True when the quad is a frame rather than a filled box.
    pub hollow: bool,
    /// The frame's thickness on X and Y, in cells. Zero for a filled cursor.
    pub edge: [f32; 2],
}

impl Cursor {
    /// A cursor of `shape` at `column`, `row`, in `colour`.
    pub fn new(column: u32, row: i32, shape: CursorShape, colour: [f32; 4]) -> Self {
        Self::new_in_cell(column, row, shape, colour, 1.0, 1.0)
    }

    /// A cursor whose thickness is a common pixel width on both axes.
    pub fn new_in_cell(
        column: u32,
        row: i32,
        shape: CursorShape,
        colour: [f32; 4],
        cell_width: f32,
        cell_height: f32,
    ) -> Self {
        let x = column as f32;
        let y = row as f32;
        let w = cell_width.max(1.0);
        let h = cell_height.max(1.0);
        let thickness_px = w.min(h) * THICKNESS;
        let tx = (thickness_px / w).min(0.25);
        let ty = (thickness_px / h).min(0.25);
        let (rect, hollow, edge) = match shape {
            CursorShape::Block | CursorShape::HollowBlock => {
                ([x, y, 1.0, 1.0], shape == CursorShape::HollowBlock, [tx, ty])
            }
            CursorShape::Bar => ([x, y, tx, 1.0], false, [0.0, 0.0]),
            CursorShape::Underline => ([x, y + 1.0 - ty, 1.0, ty], false, [0.0, 0.0]),
        };
        Self { column, row, shape, colour, rect, hollow, edge }
    }

    /// The cell whose colours are swapped for a block cursor, as
    /// `row * columns + column`.
    ///
    /// Nothing for a shape that is drawn over the text rather than through it:
    /// a bar and an underline leave the cell's colours alone, and swapping them
    /// for either would blink the whole cell a different colour.
    ///
    /// Nothing for a cursor on a row that does not exist — the overscan row above
    /// the viewport — because a cell index there is not part of the grid and
    /// would swap the cell at the end of the last row instead.
    pub fn inverted_cell(&self, columns: u32, overscan_above: u32) -> Option<u32> {
        if self.shape != CursorShape::Block || self.row < 0 || self.column >= columns {
            return None;
        }
        let row = self.row as u32 + overscan_above;
        Some(row * columns + self.column)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cursor(shape: CursorShape) -> Cursor {
        Cursor::new(3, 2, shape, [1.0, 1.0, 1.0, 1.0])
    }

    #[test]
    fn a_block_cursor_covers_its_whole_cell() {
        assert_eq!(cursor(CursorShape::Block).rect, [3.0, 2.0, 1.0, 1.0]);
        assert!(!cursor(CursorShape::Block).hollow);
    }

    #[test]
    fn a_bar_is_thin_and_as_tall_as_the_cell() {
        let bar = cursor(CursorShape::Bar);

        assert_eq!(bar.rect[2], THICKNESS);
        assert_eq!(bar.rect[3], 1.0);
        assert_eq!(bar.rect[0], 3.0, "the bar sits at the cell's left edge");
    }

    #[test]
    fn an_underline_hangs_from_the_bottom_of_the_cell() {
        let underline = cursor(CursorShape::Underline);

        assert_eq!(underline.rect[1] + underline.rect[3], 3.0, "the line's bottom is the cell's bottom");
        assert_eq!(underline.rect[2], 1.0, "and it is as wide as the cell");
    }

    #[test]
    fn a_hollow_cursor_is_a_frame_with_a_thickness() {
        let hollow = cursor(CursorShape::HollowBlock);

        assert!(hollow.hollow);
        assert_eq!(hollow.edge, [THICKNESS, THICKNESS]);
        assert_eq!(hollow.rect, cursor(CursorShape::Block).rect);
    }

    #[test]
    fn only_a_block_cursor_swaps_the_cells_colours() {
        // A bar or an underline over the text leaves the text's colours alone; a
        // block cursor is the cell, so the cell is drawn inverted.
        assert_eq!(cursor(CursorShape::Block).inverted_cell(80, 0), Some(2 * 80 + 3));
        assert_eq!(cursor(CursorShape::Bar).inverted_cell(80, 0), None);
        assert_eq!(cursor(CursorShape::Underline).inverted_cell(80, 0), None);
        assert_eq!(cursor(CursorShape::HollowBlock).inverted_cell(80, 0), None);
    }

    #[test]
    fn a_block_cursor_is_indexed_with_the_captured_overscan_rows() {
        let block = Cursor::new(3, 2, CursorShape::Block, [0.0; 4]);
        assert_eq!(block.inverted_cell(80, 1), Some(3 * 80 + 3));
    }

    #[test]
    fn a_cursor_outside_the_grid_inverts_nothing() {
        // The overscan row above the viewport: its cell index belongs to no row
        // the user can see.
        assert_eq!(Cursor::new(3, -1, CursorShape::Block, [0.0; 4]).inverted_cell(80, 0), None);
        // A column past the last one is a cursor that has not been reflowed yet.
        assert_eq!(Cursor::new(80, 0, CursorShape::Block, [0.0; 4]).inverted_cell(80, 0), None);
    }
}
