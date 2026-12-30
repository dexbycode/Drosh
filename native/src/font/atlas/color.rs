//! The colour glyph atlas: the texture an emoji or a colour icon is drawn from.
//!
//! Ported from `android/terminal/.../font/ColorAtlas.kt`, which is Ghostty's
//! `src/font/Atlas.zig` colour layer beside `src/font/sprite.zig`.
//!
//! ## Why a second atlas
//!
//! A text glyph is one 8-bit coverage mask tinted by the cell's foreground. A
//! colour glyph carries its own colours, so it needs four bytes per texel and it
//! must not be tinted. Putting both in one texture would mean a format that is
//! wrong for whichever it holds, and a shader branch for every cell.
//!
//! ## The key
//!
//! A colour glyph is rasterised for a codepoint at a cell span (one cell wide,
//! or two for a wide emoji). The same codepoint at a different span is a
//! different picture, so the slot is keyed by both.

use std::collections::HashMap;
use std::ops::Range;

use super::skyline::{Rect, Skyline};

/// A colour glyph's place in the atlas and how it sits on the grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorGlyph {
    /// The slot in the atlas.
    pub rect: Rect,
    /// The glyph's advance, in pixels.
    pub width: f32,
    /// The glyph's height, in pixels.
    pub height: f32,
    /// The glyph's left edge, in pixels from the cell's left.
    pub bearing_x: f32,
    /// The glyph's top edge, in pixels from the cell's top.
    pub bearing_y: f32,
}

/// An RGBA8 bitmap of one colour glyph, as the rasteriser produced it.
#[derive(Debug, Clone)]
pub struct ColorMask {
    pub width: u32,
    pub height: u32,
    pub left: i32,
    pub top: i32,
    /// Four bytes per texel, row-major from the top-left.
    pub rgba: Vec<u8>,
}

/// One atlas texture of RGBA8 glyphs.
#[derive(Debug)]
pub struct ColorAtlas {
    size: u32,
    pixels: Vec<u8>,
    skyline: Skyline,
    slots: HashMap<(u16, u32), ColorGlyph>,
    dirty: Option<(u32, u32)>,
}

impl ColorAtlas {
    /// An empty atlas of `size` by `size` texels.
    pub fn new(size: u32) -> Self {
        Self {
            size,
            pixels: vec![0; (size as usize) * (size as usize) * 4],
            skyline: Skyline::new(size, size),
            slots: HashMap::new(),
            dirty: None,
        }
    }

    /// Whether nothing has been packed yet.
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// The texture's width and height, in texels.
    pub fn size(&self) -> u32 {
        self.size
    }

    /// The texture's pixels, row-major, four bytes per texel.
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

    /// Throw everything away.
    pub fn reset(&mut self) {
        self.skyline.reset();
        self.slots.clear();
        self.pixels.fill(0);
        // The GPU texture still holds the old pixels; the whole texture must
        // be uploaded again.
        self.dirty = Some((0, self.size));
    }

    /// The slot of one face's glyph, uploading it if it is new.
    ///
    /// The key is `(face, glyph)` for the reason the coverage atlas uses it:
    /// two faces number their glyphs independently.
    ///
    /// `None` means the atlas has no room, which is the caller's cue to reset
    /// and try again. A failed reservation is not remembered: room that is
    /// missing now may exist after a reset.
    pub fn glyph(&mut self, key: (u16, u32), mask: &ColorMask) -> Option<ColorGlyph> {
        if let Some(glyph) = self.slots.get(&key) {
            return Some(*glyph);
        }
        if mask.width == 0 || mask.height == 0 || mask.rgba.len() < 4 {
            return None;
        }

        // Transparent gutter, for the same GL_LINEAR bleed reason as the gray
        // atlas.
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
        let glyph = ColorGlyph {
            rect,
            width: mask.width as f32,
            height: mask.height as f32,
            bearing_x: mask.left as f32,
            bearing_y: mask.top as f32,
        };
        self.slots.insert(key, glyph);
        Some(glyph)
    }

    /// Copy a bitmap into the atlas at `rect`, and widen the dirty range.
    fn copy_in(&mut self, rect: Rect, mask: &ColorMask) {
        let size = self.size as usize;
        let width = rect.width as usize;
        for row in 0..rect.height as usize {
            let source = row * width * 4;
            if source + width * 4 > mask.rgba.len() {
                break;
            }
            let destination = ((rect.y as usize + row) * size + rect.x as usize) * 4;
            self.pixels[destination..destination + width * 4]
                .copy_from_slice(&mask.rgba[source..source + width * 4]);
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

    fn mask(width: u32, height: u32, value: u8) -> ColorMask {
        ColorMask {
            width,
            height,
            left: 0,
            top: 0,
            rgba: vec![value; (width as usize) * (height as usize) * 4],
        }
    }

    #[test]
    fn a_colour_glyph_is_placed_once_and_looked_up_after() {
        let mut atlas = ColorAtlas::new(64);
        let first = atlas.glyph((0, 0x1F600), &mask(4, 4, 200)).expect("room");
        let second = atlas.glyph((0, 0x1F600), &mask(4, 4, 200)).expect("cached");

        assert_eq!(first, second);
        let at = ((first.rect.y as usize) * 64 + first.rect.x as usize) * 4;
        assert_eq!(atlas.pixels()[at], 200);
    }

    #[test]
    fn the_same_glyph_number_in_two_faces_is_two_pictures() {
        // Two faces number their glyphs independently: glyph 42 of the emoji
        // face is not glyph 42 of a symbol face, and one slot for both would
        // draw one of them as the other.
        let mut atlas = ColorAtlas::new(64);
        let first = atlas.glyph((0, 42), &mask(4, 4, 1)).expect("room");
        let second = atlas.glyph((1, 42), &mask(8, 4, 2)).expect("room");

        assert_ne!(first.rect, second.rect);
        assert_eq!(second.width, 8.0);
    }

    #[test]
    fn a_failed_reservation_is_not_cached() {
        let mut atlas = ColorAtlas::new(8);
        assert!(atlas.glyph((0, 0x1F600), &mask(16, 16, 255)).is_none());
        assert!(atlas.glyph((0, 0x1F600), &mask(16, 16, 255)).is_none());
        assert_eq!(atlas.dirty_rows(), None);
    }

    #[test]
    fn the_dirty_range_covers_the_rows_that_changed() {
        let mut atlas = ColorAtlas::new(64);
        atlas.glyph((0, 0x1F600), &mask(4, 6, 255)).expect("room");

        assert_eq!(atlas.dirty_rows(), Some(0..8));
    }

    #[test]
    fn clearing_the_dirty_range_leaves_no_upload() {
        let mut atlas = ColorAtlas::new(64);
        atlas.glyph((0, 0x1F600), &mask(4, 4, 255)).expect("room");
        atlas.clear_dirty();

        assert_eq!(atlas.dirty_rows(), None);
    }
}
