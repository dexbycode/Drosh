//! The surface and the cell that sits in it, in one place.
//!
//! Ported from `android/terminal/.../engine/layout/SizeInfo.kt`. Ghostty's
//! equivalent is `src/renderer/size.zig`, which derives the grid from the
//! surface and the font's cell in the same way.
//!
//! ## Why one type
//!
//! The previous engine kept six independent fields — surface width, surface
//! height, cell width, cell height, columns, rows — and four different callers
//! wrote them. Each write was correct at its own instant and none of them were
//! correct together, so a frame could be built from a surface of one size and a
//! cell of another. That is what "the text is inside itself while the keyboard
//! opens" was.
//!
//! Here the surface and the cell are the only inputs, and everything else —
//! columns, rows, the pixel step, the projection — is derived. A derived value
//! cannot disagree with its source, and there is exactly one place to change
//! when the rule changes.
//!
//! ## What a pinch does
//!
//! A pinch changes the size of the *font*, and the font's size is the cell's
//! size: the grid is laid out again, so the text is bigger and fewer columns
//! fit. That is a zoom, not a picture zoom. Scaling the projection would
//! magnify the whole surface, which is what an image viewer does.

/// The cell one glyph is drawn in, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CellMetrics {
    /// The cell's width, in pixels.
    pub width: f32,
    /// The cell's height, in pixels.
    pub height: f32,
}

impl Default for CellMetrics {
    fn default() -> Self {
        Self { width: 1.0, height: 1.0 }
    }
}

/// The surface and the cell that sits in it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SizeInfo {
    /// The surface, in pixels.
    pub width: u32,
    /// The surface, in pixels.
    pub height: u32,
    /// The cell the font measured, in pixels.
    pub cell_width: f32,
    /// The cell the font measured, in pixels.
    pub cell_height: f32,
    /// The sub-line part of the scroll, in pixels.
    ///
    /// The whole grid is drawn shifted by this, so a drag follows the finger
    /// between rows instead of stepping a line at a time. The frame carries one
    /// extra line above and below the viewport — the render state's overscan —
    /// and those lines fill the strips the shift reveals.
    pub scroll_offset_px: f32,
    /// True while a pinch is in progress.
    ///
    /// A live pinch changes the cell and nothing else: the grid keeps its shape,
    /// so the text grows past the edge of the screen and is cut off. That is
    /// what a zoom looks like, and it is why the zoom does not stutter — the
    /// grid is not reflowed on every step of the gesture.
    pub zooming: bool,
    /// True while the surface is moving and the grid has not caught up.
    ///
    /// A keyboard rising is sixty surface changes in three hundred
    /// milliseconds. Stretching the cells to the new surface on each of them
    /// makes the text grow and shrink under the eyes — the shimmer a terminal
    /// shows while the keyboard animates. The grid keeps the size it has until
    /// the surface stops, and the band that opens is the background.
    pub frozen_grid: bool,
}

impl Default for SizeInfo {
    fn default() -> Self {
        Self {
            width: 0,
            height: 0,
            cell_width: 1.0,
            cell_height: 1.0,
            scroll_offset_px: 0.0,
            zooming: false,
            frozen_grid: false,
        }
    }
}

impl SizeInfo {
    /// A surface of `width` by `height` pixels with a cell of `cell`.
    pub fn new(width: u32, height: u32, cell: CellMetrics) -> Self {
        Self { width, height, cell_width: cell.width, cell_height: cell.height, ..Self::default() }
    }

    /// Columns that fit: a whole number of cells, rounded down.
    ///
    /// Zero when there is no surface to fit them in. A surface reports 0×0
    /// before it is laid out, and answering "two columns" for it — the old
    /// minimum — drew a two-cell grid in the corner of an otherwise empty
    /// window: the black square at the origin. A grid of no cells draws nothing,
    /// which is the truth about a window that has no size yet.
    pub fn columns(&self) -> u32 {
        if self.width == 0 || self.cell_width <= 0.0 {
            return 0;
        }
        ((self.width as f32 / self.cell_width) as u32).max(1)
    }

    /// Rows that fit. Zero before the surface exists, for [`SizeInfo::columns`]'
    /// reason.
    pub fn rows(&self) -> u32 {
        if self.height == 0 || self.cell_height <= 0.0 {
            return 0;
        }
        ((self.height as f32 / self.cell_height) as u32).max(1)
    }

    /// Whether the surface has no size yet.
    pub fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }

    /// How far apart cells are placed, in pixels: the cell itself.
    ///
    /// A terminal does not stretch its grid to the window. The cell is the size
    /// the font drew, and the grid is a whole number of them; what does not fit
    /// in the last row or column is the terminal's own background. Dividing the
    /// surface by the cells that fit made every cell a hair taller and a hair
    /// wider than the glyph inside it, so a full-screen program's blocks left a
    /// seam between rows.
    pub fn step_x(&self) -> f32 {
        self.cell_width
    }

    /// The vertical step: the cell's height, for [`SizeInfo::step_x`]' reason.
    pub fn step_y(&self) -> f32 {
        self.cell_height
    }

    /// The pixels left over on the right, drawn as background.
    pub fn padding_right(&self) -> f32 {
        (self.width as f32 - self.columns() as f32 * self.cell_width).max(0.0)
    }

    /// The pixels left over at the bottom, drawn as background.
    pub fn padding_bottom(&self) -> f32 {
        (self.height as f32 - self.rows() as f32 * self.cell_height).max(0.0)
    }

    /// The projection, as `(x0, y0, sx, sy)` for `clip = xy + zw * pixel`.
    ///
    /// A plain pixel-to-clip map with no scale in it: the picture is the size
    /// the surface is, and the text is the size the font is.
    ///
    /// The scroll term moves the grid by the sub-line remainder. Clip y grows
    /// upward, so a positive remainder — the content moving down, the user
    /// dragging back into the history — is a subtraction.
    pub fn projection(&self) -> [f32; 4] {
        let width = self.width.max(1) as f32;
        let height = self.height.max(1) as f32;
        [
            -1.0,
            1.0 - 2.0 * self.scroll_offset_px / height,
            2.0 / width,
            -2.0 / height,
        ]
    }

    /// The same size at another font cell, committed: the grid is laid out.
    pub fn with_cell(self, cell: CellMetrics) -> Self {
        Self {
            cell_width: cell.width,
            cell_height: cell.height,
            zooming: false,
            frozen_grid: false,
            ..self
        }
    }

    /// The same size at another font cell, mid-pinch: the grid does not move.
    pub fn with_zoom_cell(self, cell: CellMetrics) -> Self {
        Self {
            cell_width: cell.width,
            cell_height: cell.height,
            zooming: true,
            frozen_grid: true,
            ..self
        }
    }

    /// The surface changed size.
    ///
    /// The sub-row shift goes with it: the shift is measured in the old cell's
    /// pixels, and a surface that changed has a different grid under it. A shift
    /// that outlives the resize leaves the picture a fraction of a row above
    /// where it belongs — with the keyboard opening, the terminal sits a little
    /// high and never quite comes back.
    pub fn with_surface(self, width: u32, height: u32) -> Self {
        Self { width, height, scroll_offset_px: 0.0, ..self }
    }

    /// True when the grid this describes is the same shape as `other`'s.
    pub fn same_grid_as(&self, other: &SizeInfo) -> bool {
        self.columns() == other.columns() && self.rows() == other.rows()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell(width: f32, height: f32) -> CellMetrics {
        CellMetrics { width, height }
    }

    #[test]
    fn a_viewport_divides_into_whole_cells() {
        let size = SizeInfo::new(1000, 2000, cell(10.0, 20.0));

        assert_eq!(size.columns(), 100);
        assert_eq!(size.rows(), 100);
        assert_eq!(size.padding_right(), 0.0);
        assert_eq!(size.padding_bottom(), 0.0);
    }

    #[test]
    fn the_remainder_is_background_not_a_stretched_cell() {
        // 1005 / 10 = 100.5: 100 cells fit and the half cell is background. A
        // grid stretched to the window would make every cell 10.05 wide and put
        // the glyph a fraction off its cell.
        let size = SizeInfo::new(1005, 2005, cell(10.0, 20.0));

        assert_eq!(size.columns(), 100);
        assert_eq!(size.rows(), 100);
        assert_eq!(size.padding_right(), 5.0);
        assert_eq!(size.padding_bottom(), 5.0);
        assert_eq!(size.step_x(), 10.0);
        assert_eq!(size.step_y(), 20.0);
    }

    #[test]
    fn a_smaller_viewport_gives_fewer_rows() {
        let tall = SizeInfo::new(1000, 2000, cell(10.0, 20.0));
        let short = tall.with_surface(1000, 1000);

        assert_eq!(short.rows(), 50);
        assert_eq!(short.columns(), 100);
    }

    #[test]
    fn a_viewport_with_no_size_has_no_grid() {
        let size = SizeInfo::new(0, 0, cell(10.0, 20.0));

        assert_eq!(size.columns(), 0);
        assert_eq!(size.rows(), 0);
        assert!(size.is_empty());
    }

    #[test]
    fn a_cell_larger_than_the_surface_still_gives_one_column() {
        // A font zoomed past the window: one cell, clipped, rather than zero
        // cells and a blank screen.
        let size = SizeInfo::new(8, 8, cell(20.0, 20.0));

        assert_eq!(size.columns(), 1);
        assert_eq!(size.rows(), 1);
    }

    #[test]
    fn a_pinch_changes_the_cell_and_keeps_the_grid_shape() {
        let committed = SizeInfo::new(1000, 2000, cell(10.0, 20.0));
        let pinched = committed.with_zoom_cell(cell(20.0, 40.0));

        // Mid-pinch the grid is still the committed one: the columns are what
        // the *surface* divides into at the new cell, but the frozen flag says
        // the layout has not been redone.
        assert!(pinched.zooming);
        assert!(pinched.frozen_grid);
        assert!(!committed.with_cell(cell(20.0, 40.0)).frozen_grid);
        assert_eq!(committed.with_cell(cell(20.0, 40.0)).columns(), 50);
    }

    #[test]
    fn a_surface_change_drops_the_sub_row_shift() {
        let dragged = SizeInfo { scroll_offset_px: 7.5, ..SizeInfo::new(1000, 2000, cell(10.0, 20.0)) };
        let resized = dragged.with_surface(1000, 1500);

        assert_eq!(resized.scroll_offset_px, 0.0);
    }

    #[test]
    fn the_projection_maps_pixels_to_clip_space() {
        let size = SizeInfo::new(1000, 2000, cell(10.0, 20.0));
        let [x0, y0, sx, sy] = size.projection();

        // The surface's top-left corner is (-1, 1) in clip space, and the map
        // is linear from there.
        assert_eq!(x0 + sx * 0.0, -1.0);
        assert_eq!(y0 + sy * 0.0, 1.0);
        assert_eq!(x0 + sx * 1000.0, 1.0);
        assert_eq!(y0 + sy * 2000.0, -1.0);
    }

    #[test]
    fn a_sub_row_scroll_moves_the_picture_down() {
        let size = SizeInfo { scroll_offset_px: 10.0, ..SizeInfo::new(1000, 2000, cell(10.0, 20.0)) };
        let [_, y0, _, _] = size.projection();

        // Clip y grows upward, so moving the content down is a smaller y0.
        assert!(y0 < 1.0);
    }

    #[test]
    fn two_sizes_are_the_same_grid_when_their_columns_and_rows_match() {
        let a = SizeInfo::new(1000, 2000, cell(10.0, 20.0));
        let b = SizeInfo::new(1005, 2005, cell(10.0, 20.0));
        let c = SizeInfo::new(1000, 2000, cell(11.0, 20.0));

        assert!(a.same_grid_as(&b));
        assert!(!a.same_grid_as(&c));
    }
}
