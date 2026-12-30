//! The grayscale glyph atlas: the texture a text glyph is drawn from.
//!
//! Ported from `android/terminal/.../font/TextAtlas.kt`, which is Ghostty's
//! `src/font/Atlas.zig` grayscale layer.
//!
//! ## Why a layer and not a texture in the renderer
//!
//! A glyph is rasterised once, at one size, and drawn thousands of times. The
//! atlas is what makes that a texture read instead of a rasterisation, and the
//! renderer must not be able to upload a glyph into a slot it did not reserve —
//! which is what a separate type buys: the only way to get a rectangle is to
//! hand over a mask, and the only way to draw one is to ask for the rectangle.
//!
//! ## The upload range
//!
//! The atlas is a single texture, so one dirty row range covers every glyph
//! added since the last frame. Text is added a few glyphs at a time, so that
//! range is small and the upload is a fraction of the texture.

use std::collections::HashMap;
use std::ops::Range;

use super::skyline::{Rect, Skyline};
use crate::font::GlyphMask;

/// One atlas texture of 8-bit coverage masks.
#[derive(Debug)]
pub struct GrayAtlas {
    /// The texture's width and height: it is square.
    size: u32,
    /// One byte per texel, row-major.
    pixels: Vec<u8>,
    /// Where the free space is.
    skyline: Skyline,
    /// The slot of each glyph that has one. A glyph whose mask did not fit is
    /// not remembered: the next frame may have made room by resetting.
    slots: HashMap<(u16, u32), Rect>,
    /// The rows added since the last upload, as a half-open range.
    dirty: Option<(u32, u32)>,
}

impl GrayAtlas {
    /// An empty atlas of `size` by `size` texels.
    pub fn new(size: u32) -> Self {
        Self {
            size,
            pixels: vec![0; (size as usize) * (size as usize)],
            skyline: Skyline::new(size, size),
            slots: HashMap::new(),
            dirty: None,
        }
    }

    /// The texture's width and height, in texels.
    pub fn size(&self) -> u32 {
        self.size
    }

    /// The texture's pixels, row-major, one byte per texel.
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// The rows that changed since the last upload, or `None` when nothing did.
    pub fn dirty_rows(&self) -> Option<Range<u32>> {
        self.dirty.map(|(top, bottom)| top..bottom)
    }

    /// The upload happened: nothing is dirty any more.
    pub fn clear_dirty(&mut self) {
        self.dirty = None;
    }

    /// Throw everything away: the size changed, or the atlas is full.
    pub fn reset(&mut self) {
        self.skyline.reset();
        self.slots.clear();
        self.pixels.fill(0);
        // Every row is dirty: the pixels on the GPU are still the old atlas's,
        // and a row that is not uploaded keeps drawing a glyph that is no
        // longer here. A reset is one upload of the whole texture, once.
        self.dirty = Some((0, self.size));
    }

    /// The slot of `glyph_id`, rasterising it into the atlas if it is new.
    ///
    /// `None` means the atlas has no room for this mask, which is the caller's
    /// cue to reset and try again — not an error. A mask larger than the whole
    /// texture never fits, and asking again is equally pointless, but the caller
    /// cannot tell the two apart from the outside and a full atlas is the common
    /// case.
    pub fn glyph(&mut self, key: (u16, u32), mask: &GlyphMask) -> Option<Rect> {
        if let Some(rect) = self.slots.get(&key) {
            return Some(*rect);
        }
        if mask.width == 0 || mask.height == 0 || mask.coverage.is_empty() {
            // A glyph with an advance and no outline (a space). It has no slot
            // to draw from, and reserving a rectangle of nothing would waste a
            // span for every space in the text.
            return None;
        }

        // One transparent texel around every mask: GL_LINEAR samples the
        // neighbouring texel at glyph edges, and synthetic bold/italic sample
        // past the edge. Edge-to-edge packing made that neighbour the next
        // glyph.
        const PAD: u32 = 1;
        let reserved = self
            .skyline
            .reserve(mask.width + PAD * 2, mask.height + PAD * 2)?;
        let rect = Rect {
            x: reserved.x + PAD,
            y: reserved.y + PAD,
            width: mask.width,
            height: mask.height,
        };
        self.copy_in(rect, mask);
        self.slots.insert(key, rect);
        Some(rect)
    }

    /// Copy a mask into the atlas at `rect`, and widen the dirty range.
    fn copy_in(&mut self, rect: Rect, mask: &GlyphMask) {
        let size = self.size as usize;
        let width = rect.width as usize;
        for row in 0..rect.height as usize {
            let source = row * width;
            if source + width > mask.coverage.len() {
                break;
            }
            let destination = (rect.y as usize + row) * size + rect.x as usize;
            self.pixels[destination..destination + width]
                .copy_from_slice(&mask.coverage[source..source + width]);
        }

        let top = rect.y.saturating_sub(1);
        let bottom = rect.bottom().saturating_add(1).min(self.size);
        self.dirty = Some(match self.dirty {
            None => (top, bottom),
            Some((dirty_top, dirty_bottom)) => (dirty_top.min(top), dirty_bottom.max(bottom)),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A mask of `width` by `height` texels, filled with `value`.
    fn mask(width: u32, height: u32, value: u8) -> GlyphMask {
        GlyphMask {
            width,
            height,
            left: 0,
            top: 0,
            coverage: vec![value; (width as usize) * (height as usize)],
        }
    }

    #[test]
    fn a_glyph_is_placed_once_and_looked_up_after() {
        let mut atlas = GrayAtlas::new(64);
        let first = atlas.glyph((0, 7), &mask(4, 4, 200)).expect("an empty atlas has room");
        let second = atlas.glyph((0, 7), &mask(4, 4, 200)).expect("a cached glyph");

        assert_eq!(first, second);
        // The mask reached the texture, at the slot it was given.
        let at = (first.y as usize) * 64 + first.x as usize;
        assert_eq!(atlas.pixels()[at], 200);
    }

    #[test]
    fn a_failed_reservation_is_not_cached() {
        // A mask wider than the texture never fits; asking twice must not leave
        // a slot behind that points at nothing.
        let mut atlas = GrayAtlas::new(8);
        assert!(atlas.glyph((0, 9), &mask(16, 16, 255)).is_none());
        assert!(atlas.glyph((0, 9), &mask(16, 16, 255)).is_none());
        assert_eq!(atlas.dirty_rows(), None);
    }

    #[test]
    fn a_glyph_with_no_outline_gets_no_slot() {
        // A space: an advance, no mask, and no texel to draw from.
        let mut atlas = GrayAtlas::new(64);
        assert!(atlas.glyph((0, 3), &mask(0, 0, 0)).is_none());
        assert_eq!(atlas.dirty_rows(), None);
    }

    #[test]
    fn the_dirty_range_covers_the_rows_that_changed() {
        let mut atlas = GrayAtlas::new(64);
        atlas.glyph((0, 1), &mask(4, 6, 255)).expect("room");

        assert_eq!(atlas.dirty_rows(), Some(0..8));
    }

    #[test]
    fn a_second_glyph_extends_the_dirty_range_and_never_shrinks_it() {
        let mut atlas = GrayAtlas::new(64);
        atlas.glyph((0, 1), &mask(4, 6, 255)).expect("room");
        atlas.glyph((0, 2), &mask(60, 10, 255)).expect("room");

        let rows = atlas.dirty_rows().expect("something changed");
        assert!(rows.start <= 6, "the first glyph's rows must stay in the range");
        assert!(rows.end >= 6, "the second glyph's rows must be in the range");
    }

    #[test]
    fn clearing_the_dirty_range_leaves_no_upload() {
        let mut atlas = GrayAtlas::new(64);
        atlas.glyph((0, 1), &mask(4, 4, 255)).expect("room");
        atlas.clear_dirty();

        assert_eq!(atlas.dirty_rows(), None);
    }

    #[test]
    fn a_reset_forgets_the_glyphs_and_the_pixels() {
        let mut atlas = GrayAtlas::new(64);
        atlas.glyph((0, 1), &mask(4, 4, 255)).expect("room");

        atlas.reset();

        // The reset clears the pixels, so the whole texture has to go to the GPU
        // once: the texels it holds now are the old atlas's glyphs.
        assert_eq!(atlas.dirty_rows(), Some(0..64));
        assert!(atlas.pixels().iter().all(|texel| *texel == 0));
        let rect = atlas.glyph((0, 1), &mask(4, 4, 255)).expect("room again");
        assert_eq!((rect.x, rect.y), (1, 1));
    }
}
