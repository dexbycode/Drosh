//! The atlas's packer: a skyline.
//!
//! Ported from `android/terminal/.../font/Skyline.kt`, which was itself taken
//! from Ghostty's `src/font/Atlas.zig` (`reserve`, `fit`, `merge`).
//!
//! ## Why not shelves
//!
//! Shelves fill a row left to right, then the next row under the tallest glyph
//! of the one before. That is easy to reason about and it is what a shelf-packing
//! terminal does, but it has one failure mode a terminal hits: when a shelf
//! cannot fit the next glyph, the whole atlas is thrown away and started over. A
//! pinch re-rasterises at every size it passes through, so the atlas fills, and
//! a reset in the middle of a gesture is a visible stutter.
//!
//! A skyline keeps the free space as spans and puts a glyph wherever it fits
//! lowest. Glyphs are all about the same height, so the spans stay short and the
//! packing stays tight, and a glyph that does not fit *now* can still fit after
//! the next one — the atlas is only full when it is full.
//!
//! ## The invariant
//!
//! The spans are sorted by `x`, and at any row their widths sum to the atlas's
//! width: they tile it. That is what makes `fit_y` terminate, and it is what
//! `merge` restores after an insertion.

/// A reserved rectangle, in texels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    /// The bottom edge, exclusive.
    pub fn bottom(&self) -> u32 {
        self.y + self.height
    }

    /// The right edge, exclusive.
    pub fn right(&self) -> u32 {
        self.x + self.width
    }
}

/// A free span: `width` texels starting at (`x`, `y`).
#[derive(Debug, Clone, Copy)]
struct Node {
    x: u32,
    y: u32,
    width: u32,
}

/// The free space of one atlas texture, as spans.
#[derive(Debug, Clone)]
pub struct Skyline {
    /// The texture's width, in texels.
    width: u32,
    /// The texture's height, in texels.
    height: u32,
    nodes: Vec<Node>,
    used_bottom: u32,
}

impl Skyline {
    /// One empty atlas of `width` by `height` texels.
    pub fn new(width: u32, height: u32) -> Self {
        let mut skyline = Self { width, height, nodes: Vec::new(), used_bottom: 0 };
        skyline.reset();
        skyline
    }

    /// The texture's width, in texels.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// The texture's height, in texels.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// One empty atlas: the same size, no reservations.
    pub fn reset(&mut self) {
        self.nodes.clear();
        self.nodes.push(Node { x: 0, y: 0, width: self.width });
        self.used_bottom = 0;
    }

    /// The lowest row the skyline has reached.
    ///
    /// Not the same as "how full the atlas is": a skyline can have a deep notch
    /// on one side and empty space on the other. It is the bottom of the upload
    /// range, which is what the renderer needs — rows below it never changed.
    pub fn used_bottom(&self) -> u32 {
        self.used_bottom
    }

    /// Reserve a rectangle, or `None` when the atlas cannot fit it.
    ///
    /// The placement is bottom-left: the lowest top edge wins, and a tie goes to
    /// the narrowest span, which leaves the wide spans for the glyphs that need
    /// them.
    pub fn reserve(&mut self, width: u32, height: u32) -> Option<Rect> {
        // A space has an advance and no mask; the atlas must not be asked to
        // find room for a rectangle of nothing.
        if width == 0 && height == 0 {
            return Some(Rect { x: 0, y: 0, width: 0, height: 0 });
        }
        if width > self.width || height > self.height {
            return None;
        }

        let mut best: Option<(usize, u32, u32, u32)> = None;
        for index in 0..self.nodes.len() {
            let Some(y) = self.fit_y(index, width, height) else {
                continue;
            };
            let node_width = self.nodes[index].width;
            let top = y + height;
            let better = match best {
                None => true,
                Some((_, _, best_height, best_width)) => {
                    top < best_height || (top == best_height && node_width < best_width)
                }
            };
            if better {
                best = Some((index, self.nodes[index].x, y, node_width));
            }
        }
        let (best_index, region_x, region_y, _) = best?;

        // The glyph's own span: from its top edge down, as wide as it is. What
        // is left of the span it took over is shrunk, and a span that disappears
        // is dropped.
        self.nodes.insert(best_index, Node { x: region_x, y: region_y + height, width });

        let index = best_index + 1;
        while index < self.nodes.len() {
            let previous = self.nodes[index - 1];
            let node = &mut self.nodes[index];
            if node.x < previous.x + previous.width {
                let shrink = previous.x + previous.width - node.x;
                if node.width <= shrink {
                    self.nodes.remove(index);
                    continue;
                }
                node.x += shrink;
                node.width -= shrink;
            }
            break;
        }
        self.merge();

        if region_y + height > self.used_bottom {
            self.used_bottom = region_y + height;
        }
        Some(Rect { x: region_x, y: region_y, width, height })
    }

    /// The row a rectangle would sit at if it started at the span `index`, or
    /// `None` when it does not fit there.
    ///
    /// A rectangle can straddle several spans, and it sits on the highest of
    /// them: the spans before it are free below that line only if they are no
    /// taller than it.
    fn fit_y(&self, index: usize, width: u32, height: u32) -> Option<u32> {
        let first = self.nodes[index];
        if first.x + width > self.width {
            return None;
        }

        let mut y = first.y;
        let mut cursor = index;
        // Wider than any span, so a span that overlaps the rectangle cannot
        // underflow it; the loop ends when the rectangle is covered.
        let mut left = i64::from(width);
        while left > 0 {
            let node = *self.nodes.get(cursor)?;
            if node.y > y {
                y = node.y;
            }
            if y + height > self.height {
                return None;
            }
            left -= i64::from(node.width);
            cursor += 1;
        }
        Some(y)
    }

    /// Join the spans that ended up at the same row.
    fn merge(&mut self) {
        let mut index = 0;
        while index + 1 < self.nodes.len() {
            if self.nodes[index].y == self.nodes[index + 1].y {
                let next_width = self.nodes[index + 1].width;
                self.nodes[index].width += next_width;
                self.nodes.remove(index + 1);
                continue;
            }
            index += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A packer has two ways to be wrong and both are silent: two glyphs can be
    /// given overlapping rectangles (one mask is drawn over another, and a
    /// letter appears with a piece of a different letter in it), or a rectangle
    /// can be handed back outside the texture (the upload writes past the atlas
    /// and the driver reads garbage). Neither shows up as a crash, so these
    /// tests are the only thing that says they cannot happen.
    #[test]
    fn the_first_reservation_is_at_the_origin() {
        let mut skyline = Skyline::new(100, 100);
        let rect = skyline.reserve(10, 10).expect("an empty atlas has room");

        assert_eq!(rect, Rect { x: 0, y: 0, width: 10, height: 10 });
        assert_eq!(skyline.used_bottom(), 10);
    }

    #[test]
    fn a_glyph_that_does_not_fit_is_refused() {
        let mut skyline = Skyline::new(100, 100);

        assert!(skyline.reserve(101, 1).is_none());
        assert!(skyline.reserve(1, 101).is_none());
    }

    #[test]
    fn a_full_atlas_refuses_the_next_glyph() {
        let mut skyline = Skyline::new(100, 100);

        assert_eq!(skyline.reserve(100, 100).expect("one glyph fits").y, 0);
        assert!(skyline.reserve(1, 1).is_none());
    }

    #[test]
    fn a_glyph_fills_the_notch_beside_a_deeper_one() {
        // The whole point of a skyline over a shelf: the second glyph does not
        // have to wait for a new row, it goes beside the first.
        let mut skyline = Skyline::new(100, 100);
        let first = skyline.reserve(60, 10).expect("room");
        let second = skyline.reserve(40, 10).expect("room");

        assert_eq!(first.y, 0);
        assert_eq!(second.x, 60);
        assert_eq!(second.y, 0);
    }

    #[test]
    fn a_wide_glyph_goes_on_top_of_a_narrow_one() {
        let mut skyline = Skyline::new(100, 100);
        let first = skyline.reserve(60, 10).expect("room");
        let second = skyline.reserve(60, 10).expect("room");

        // Same span, so the second sits on the first's top edge.
        assert_eq!(first.y, 0);
        assert_eq!(second.y, 10);
    }

    #[test]
    fn reservations_never_overlap_and_stay_inside_the_texture() {
        const WIDTH: u32 = 256;
        const HEIGHT: u32 = 256;
        let mut skyline = Skyline::new(WIDTH, HEIGHT);
        let mut placed: Vec<Rect> = Vec::new();

        // Deterministic, so a failure is reproducible: the same sizes in the
        // same order every run. A pinch walks through sizes like this.
        let mut seed: u64 = 123456789;
        while placed.len() < 500 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let width = 1 + ((seed >> 33) % 40) as u32;
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let height = 1 + ((seed >> 33) % 40) as u32;
            let Some(rect) = skyline.reserve(width, height) else {
                break;
            };
            placed.push(rect);
        }

        assert!(placed.len() > 50, "the atlas should have taken more than a handful");
        for rect in &placed {
            assert!(rect.x as u64 + rect.width as u64 <= WIDTH as u64, "x inside: {rect:?}");
            assert!(rect.y as u64 + rect.height as u64 <= HEIGHT as u64, "y inside: {rect:?}");
        }
        // Pairwise disjoint: a few thousand pairs, which is nothing next to the
        // cost of getting this wrong on a device.
        for (i, a) in placed.iter().enumerate() {
            for b in &placed[i + 1..] {
                let overlaps = a.x < b.right()
                    && b.x < a.right()
                    && a.y < b.bottom()
                    && b.y < a.bottom();
                assert!(!overlaps, "overlap: {a:?} and {b:?}");
            }
        }
    }

    #[test]
    fn a_reset_empties_the_atlas() {
        let mut skyline = Skyline::new(100, 100);
        skyline.reserve(100, 100);
        assert_eq!(skyline.used_bottom(), 100);

        skyline.reset();

        assert_eq!(skyline.used_bottom(), 0);
        let rect = skyline.reserve(100, 100).expect("room again");
        assert_eq!(rect.x, 0);
        assert_eq!(rect.y, 0);
    }

    #[test]
    fn an_empty_reservation_is_free_and_takes_nothing() {
        let mut skyline = Skyline::new(100, 100);
        let rect = skyline.reserve(0, 0).expect("nothing always fits");

        assert_eq!(rect.width, 0);
        assert_eq!(rect.height, 0);
        assert_eq!(skyline.used_bottom(), 0);
    }
}
