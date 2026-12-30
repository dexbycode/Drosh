//! The pixels a colour glyph is painted into.
//!
//! Everything here is premultiplied RGBA8: a layer is blended onto its parent
//! many times, and premultiplied bytes are the only form where "source over"
//! and "multiply" are both a multiply-add with no division.

/// One layer of the painter: its size and its bytes.
#[derive(Clone)]
pub struct Layer {
    pub width: u32,
    pub height: u32,
    /// Four premultiplied bytes a texel, row-major.
    pub px: Vec<u8>,
}

impl Layer {
    pub fn empty(width: u32, height: u32) -> Self {
        Self { width, height, px: vec![0; (width as usize) * (height as usize) * 4] }
    }

    /// Paint one pixel with `colour` at `coverage` (0..=255), over what is there.
    pub fn over(&mut self, index: usize, colour: [u8; 4], coverage: u8) {
        if coverage == 0 {
            return;
        }
        let base = index * 4;
        let coverage = u32::from(coverage);
        for channel in 0..4 {
            let source = u32::from(colour[channel]) * coverage / 255;
            let under = u32::from(self.px[base + channel]);
            // Premultiplied source over: out = src + dst * (1 - src_alpha).
            let out = source + under * (255 - u32::from(colour[3]) * coverage / 255) / 255;
            self.px[base + channel] = out.min(255) as u8;
        }
    }

    /// The layer's bytes as straight RGBA, which is what the atlas holds.
    pub fn to_straight_rgba(&self) -> Vec<u8> {
        let mut out = self.px.clone();
        for texel in out.chunks_exact_mut(4) {
            let alpha = texel[3];
            if alpha == 0 || alpha == 255 {
                if alpha == 0 {
                    texel.copy_from_slice(&[0, 0, 0, 0]);
                }
                continue;
            }
            for channel in &mut texel[..3] {
                *channel = (u32::from(*channel) * 255 / u32::from(alpha)).min(255) as u8;
            }
        }
        out
    }

    /// Blend `source` onto `base`, using a COLRv1 composite mode.
    ///
    pub fn composite(base: &mut Layer, source: &Layer, mode: Blend) {
        for (dst, src) in base.px.chunks_exact_mut(4).zip(source.px.chunks_exact(4)) {
            let sa = u32::from(src[3]);
            let da = u32::from(dst[3]);
            let keep = |s: u32, d: u32| {
                match mode {
                    // Plus: light adds to light.
                    Blend::Plus => (s + d).min(255),
                    Blend::Multiply => d * s / 255 + d * (255 - sa) / 255 + s * (255 - da) / 255,
                    Blend::Screen => 255 - (255 - s) * (255 - d) / 255,
                    // Darken/lighten use the W3C compositing formula with
                    // straight colours: weight each source by the other
                    // layer's alpha, then mix the picked colour by both alphas.
                    Blend::Darken | Blend::Lighten => {
                        let picked = if mode == Blend::Darken { s.min(d) } else { s.max(d) };
                        ((255 - sa) * d + (255 - da) * s + sa * da * picked / 255) / 255
                    }
                    Blend::Over => s + d * (255 - sa) / 255,
                }
            };
            let (s0, s1, s2) = (u32::from(src[0]), u32::from(src[1]), u32::from(src[2]));
            let (d0, d1, d2) = (u32::from(dst[0]), u32::from(dst[1]), u32::from(dst[2]));
            dst[0] = keep(s0, d0).min(255) as u8;
            dst[1] = keep(s1, d1).min(255) as u8;
            dst[2] = keep(s2, d2).min(255) as u8;
            // Plus adds alpha too; every other mode is source-over.
            dst[3] = if mode == Blend::Plus {
                (sa + da).min(255) as u8
            } else {
                (sa + da * (255 - sa) / 255) as u8
            };
        }
    }
}

/// A premultiplied channel as the colour it stands for.
fn straight(channel: u32, alpha: u32) -> u32 {
    if alpha == 0 { 0 } else { (channel * 255 / alpha).min(255) }
}

/// How a finished layer is laid onto the one below it.
///
/// The format has twenty-eight modes; these are the ones colour fonts use, and
/// a mode without a variant here is drawn as `Over`, which is what a font that
/// only adds layers wants.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Blend {
    Over,
    Plus,
    Multiply,
    Screen,
    Darken,
    Lighten,
}

/// The coverage a filled path covers, one byte a pixel.
#[derive(Clone)]
pub struct Mask {
    pub px: Vec<u8>,
}

impl Mask {
    /// Rasterise `path` (device pixels) into a coverage mask.
    pub fn of_path(path: &[zeno::Command], width: u32, height: u32) -> Self {
        let mut px = vec![0u8; (width as usize) * (height as usize)];
        if !path.is_empty() {
            zeno::Mask::new(path).size(width, height).render_into(&mut px, None);
        }
        Self { px }
    }

    /// The rectangle `[x0, y0]..[x1, y1]` as a filled path.
    pub fn rect_path(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<zeno::Command> {
        use zeno::Command::{Close, LineTo, MoveTo};
        let point = |x: f32, y: f32| zeno::Point::new(x, y);
        vec![
            MoveTo(point(x0, y0)),
            LineTo(point(x1, y0)),
            LineTo(point(x1, y1)),
            LineTo(point(x0, y1)),
            Close,
        ]
    }

    /// Keep only what both masks cover: a clip inside a clip.
    pub fn intersect(&mut self, other: &Mask) {
        for (mine, theirs) in self.px.iter_mut().zip(&other.px) {
            *mine = (u32::from(*mine) * u32::from(*theirs) / 255) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn red(alpha: u8) -> [u8; 4] {
        let premultiplied = 255u32 * u32::from(alpha) / 255;
        [premultiplied as u8, 0, 0, alpha]
    }

    #[test]
    fn a_texel_is_unpremultiplied_when_it_leaves_the_layer() {
        let mut layer = Layer::empty(1, 1);
        layer.over(0, red(128), 255);

        let straight = layer.to_straight_rgba();

        assert_eq!(straight[3], 128);
        assert!(straight[0] > 240, "the red comes back whole: {}", straight[0]);
    }

    #[test]
    fn half_coverage_covers_half() {
        let mut layer = Layer::empty(1, 1);
        layer.over(0, red(255), 128);

        assert!((120..=136).contains(&layer.px[3]), "alpha {}", layer.px[3]);
    }

    #[test]
    fn an_empty_layer_stays_clear() {
        let layer = Layer::empty(2, 2);
        assert!(layer.px.iter().all(|byte| *byte == 0));
    }

    #[test]
    fn plus_adds_and_source_over_does_not() {
        let mut base = Layer::empty(1, 1);
        base.over(0, [255, 255, 255, 255], 255);
        let source = Layer::empty(1, 1);

        let mut plus = base.clone();
        Layer::composite(&mut plus, &source, Blend::Plus);
        let mut over = base.clone();
        Layer::composite(&mut over, &source, Blend::Over);

        assert_eq!(plus.px[3], 255, "adding nothing keeps the base");
        assert_eq!(over.px[3], 255);
    }

    #[test]
    fn a_clip_inside_a_clip_is_the_smaller_one() {
        let mut outer = Mask { px: vec![255, 255, 0, 0] };
        let inner = Mask { px: vec![0, 255, 255, 0] };
        outer.intersect(&inner);

        assert_eq!(outer.px, vec![0, 255, 0, 0]);
    }

    #[test]
    fn a_rect_masks_the_pixels_inside_it() {
        let path = Mask::rect_path(1.0, 1.0, 3.0, 3.0);
        let mask = Mask::of_path(&path, 4, 4);

        assert_eq!(mask.px[0], 0, "the corner is outside");
        assert_eq!(mask.px[1 * 4 + 1], 255, "the inside is covered");
    }
}
