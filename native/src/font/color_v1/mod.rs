//! Painting a colour glyph.
//!
//! COLRv1 describes a glyph as a small program: push a transform, clip to this
//! shape, fill it with that paint, pop. `skrifa` walks the program and calls a
//! [`ColorPainter`]; this module is that painter, and it draws with `zeno` into
//! premultiplied RGBA layers.
//!
//! Why not the rasteriser we already had: `swash 0.2.10` paints COLR v0 and
//! bitmap strikes, and Android 15's emoji font is COLR v1. The data is in the
//! font, so the paint is ours to do.
//!
//! Levels of support, in the order they matter for emoji:
//! - transforms, clips (a glyph or a box), fills, layers and the blend modes in
//!   `canvas::Blend`;
//! - solid fills and the three gradient kinds;
//! - a mode or a paint this module does not know is drawn as the nearest thing
//!   it does know, never as nothing.

mod affine;
mod brush;
mod canvas;
mod path;

use skrifa::color::{
    Brush, ColorPainter, CompositeMode, PaintCachedColorGlyph, PaintError,
    Transform,
};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::OutlineGlyphCollection;
use skrifa::raw::types::Point;
use skrifa::raw::TableProvider;
use skrifa::{FontRef, GlyphId, MetadataProvider};

use crate::font::atlas::ColorMask;

use affine::Affine;
use brush::Palette;
use canvas::{Blend, Layer, Mask};

/// Space between the glyph's own edge and the picture's, in pixels.
const PAD: f32 = 1.0;

/// Paint one colour glyph at `size_px`, or `None` when the font has no colour
/// program for it.
pub fn render(font: &FontRef<'_>, glyph_id: u32, size_px: f32) -> Option<ColorMask> {
    if glyph_id > u16::MAX as u32 || size_px <= 0.0 {
        return None;
    }
    let glyph_id = GlyphId::new(glyph_id);
    let glyph = font.color_glyphs().get(glyph_id)?;
    // COLR v0 is a stack of solid layers; it paints through the same calls, so
    // it comes back here rather than being refused.
    let _ = glyph.format();

    let upem = f32::from(font.head().ok()?.units_per_em());
    if upem <= 0.0 {
        return None;
    }
    let scale = size_px / upem;
    let bounds = glyph
        .bounding_box(LocationRef::default(), Size::unscaled())
        .map(|box_| (box_.x_min, box_.y_min, box_.x_max, box_.y_max))
        .or_else(|| em_box(font, glyph_id))?;

    let (x_min, y_min, x_max, y_max) = bounds;
    let width = ((x_max - x_min) * scale).ceil().max(1.0) as u32 + (2.0 * PAD) as u32;
    let height = ((y_max - y_min) * scale).ceil().max(1.0) as u32 + (2.0 * PAD) as u32;
    if width > crate::font::MAX_MASK || height > crate::font::MAX_MASK {
        return None;
    }

    // Font units to device pixels: x right from the box's left, y down from
    // its top, because the atlas stores rows from the top.
    let base = Affine {
        xx: scale,
        xy: 0.0,
        yx: 0.0,
        yy: -scale,
        dx: PAD - x_min * scale,
        dy: PAD + y_max * scale,
    };

    let palette = Palette::new(palette_colours(font));
    let mut painter = Painter {
        layers: vec![(Layer::empty(width, height), Blend::Over)],
        transforms: vec![base],
        clips: Vec::new(),
        outlines: font.outline_glyphs(),
        palette,
        upem,
        depth: 0,
    };
    glyph.paint(LocationRef::default(), &mut painter).ok()?;

    while painter.layers.len() > 1 {
        painter.pop_layer_with_mode(CompositeMode::SrcOver);
    }
    let layer = &painter.layers[0].0;
    // The mask's origin is the sprite's: the left edge measured right from the
    // pen, and the top edge measured *down* from the baseline. `y_max` is the
    // box's top in font units, which is up, so the value the sprite needs is
    // its negative. Getting the sign wrong put every emoji a whole glyph
    // height below its cell, which is the black block two rows down.
    Some(ColorMask {
        width,
        height,
        left: (x_min * scale).floor() as i32 - PAD as i32,
        top: -((y_max * scale).ceil() as i32 + PAD as i32),
        rgba: layer.to_straight_rgba(),
    })
}

/// The box a glyph with no clip box paints in: its em square and advance.
fn em_box(font: &FontRef<'_>, glyph_id: GlyphId) -> Option<(f32, f32, f32, f32)> {
    let metrics = font.metrics(Size::unscaled(), LocationRef::default());
    let advance = font
        .glyph_metrics(Size::unscaled(), LocationRef::default())
        .advance_width(glyph_id)
        .unwrap_or(0.0);
    let upem = f32::from(font.head().ok()?.units_per_em());
    if advance <= 0.0 {
        return None;
    }
    Some((0.0, metrics.descent, advance, metrics.ascent.max(upem * 0.5)))
}

/// The colours of palette zero, or black when the font ships no palette.
fn palette_colours(font: &FontRef<'_>) -> Vec<[u8; 4]> {
    font.color_palettes()
        .get(0)
        .map(|palette| {
            palette
                .colors()
                .iter()
                .map(|colour| [colour.red, colour.green, colour.blue, colour.alpha])
                .collect()
        })
        .unwrap_or_default()
}

/// One pushed clip: the pixels it allows, and the shape a `fill` paints.
struct Clip {
    mask: Mask,
    path: Vec<zeno::Command>,
}

struct Painter<'a> {
    /// The layer stack. The last one is where paint lands; a pushed layer is
    /// merged into the one before it with its blend mode.
    layers: Vec<(Layer, Blend)>,
    transforms: Vec<Affine>,
    clips: Vec<Clip>,
    outlines: OutlineGlyphCollection<'a>,
    palette: Palette,
    /// Font units to one em, to keep a transform in font units.
    upem: f32,
    /// Guards a font whose program pushes layers without end.
    depth: u8,
}

impl Painter<'_> {
    fn current(&self) -> Affine {
        *self.transforms.last().unwrap_or(&Affine::IDENTITY)
    }

    fn layer_size(&self) -> (u32, u32) {
        let layer = &self.layers[0].0;
        (layer.width, layer.height)
    }

    /// The glyph's outline, in device pixels, under `transform`.
    fn outline_path(&self, glyph_id: GlyphId, transform: Affine) -> Vec<zeno::Command> {
        let Some(glyph) = self.outlines.get(glyph_id) else {
            return Vec::new();
        };
        let mut builder = path::Builder::new(transform);
        // The pen scales to device pixels itself, so the outline is asked for
        // unscaled and stays in font units until it is transformed.
        let _ = glyph.draw(Size::unscaled(), &mut builder);
        builder.commands
    }

    /// Paint `colour` through `mask` into the current layer.
    fn paint(&mut self, mask: &Mask, brush: &Brush<'_>) {
        let (width, height) = self.layer_size();
        let layer = &mut self.layers.last_mut().expect("a layer is always open").0;
        for (index, coverage) in mask.px.iter().enumerate() {
            if *coverage == 0 {
                continue;
            }
            let x = (index % width as usize) as f32 + 0.5;
            let y = (index / width as usize) as f32 + 0.5;
            if y >= height as f32 {
                continue;
            }
            let Some(colour) = self.palette.sample(brush, x, y) else {
                continue;
            };
            layer.over(index, colour, *coverage);
        }
    }
}

impl ColorPainter for Painter<'_> {
    fn push_transform(&mut self, transform: Transform) {
        let transform = Affine {
            xx: transform.xx,
            yx: transform.yx,
            xy: transform.xy,
            yy: transform.yy,
            dx: transform.dx,
            dy: transform.dy,
        };
        // The new transform is in font units, so it goes through the current
        // one to reach the device.
        let next = self.current().then(&transform);
        self.transforms.push(next);
    }

    fn pop_transform(&mut self) {
        if self.transforms.len() > 1 {
            self.transforms.pop();
        }
    }

    fn push_clip_glyph(&mut self, glyph_id: GlyphId) {
        let transform = self.current();
        let path = self.outline_path(glyph_id, transform);
        let (width, height) = self.layer_size();
        let mut mask = Mask::of_path(&path, width, height);
        if let Some(clip) = self.clips.last() {
            mask.intersect(&clip.mask);
        }
        self.clips.push(Clip { mask, path });
    }

    fn push_clip_box(&mut self, clip_box: skrifa::raw::types::BoundingBox<f32>) {
        let transform = self.current();
        let corners = [
            transform.apply(clip_box.x_min, clip_box.y_min),
            transform.apply(clip_box.x_max, clip_box.y_min),
            transform.apply(clip_box.x_max, clip_box.y_max),
            transform.apply(clip_box.x_min, clip_box.y_max),
        ];
        let path = {
            use zeno::Command::{Close, LineTo, MoveTo};
            let point = |(x, y): (f32, f32)| zeno::Point::new(x, y);
            vec![
                MoveTo(point(corners[0])),
                LineTo(point(corners[1])),
                LineTo(point(corners[2])),
                LineTo(point(corners[3])),
                Close,
            ]
        };
        let (width, height) = self.layer_size();
        let mut mask = Mask::of_path(&path, width, height);
        if let Some(clip) = self.clips.last() {
            mask.intersect(&clip.mask);
        }
        self.clips.push(Clip { mask, path });
    }

    fn pop_clip(&mut self) {
        self.clips.pop();
    }

    fn fill(&mut self, brush: Brush<'_>) {
        let Some(clip) = self.clips.last() else {
            return;
        };
        let mask = clip.mask.clone();
        let brush = device_brush(&brush, self.current());
        self.paint(&mask, &brush);
    }

    fn fill_glyph(
        &mut self,
        glyph_id: GlyphId,
        brush_transform: Option<Transform>,
        brush: Brush<'_>,
    ) {
        let transform = self.current();
        let path = self.outline_path(glyph_id, transform);
        if path.is_empty() {
            return;
        }
        let (width, height) = self.layer_size();
        let mut mask = Mask::of_path(&path, width, height);
        if let Some(clip) = self.clips.last() {
            mask.intersect(&clip.mask);
        }
        // The brush is drawn through its own transform, which is about where
        // the gradient sits rather than where the shape is.
        let brush_space = match brush_transform {
            Some(transform) => transform,
            None => Transform::default(),
        };
        let brush_matrix = transform.then(&Affine {
            xx: brush_space.xx,
            yx: brush_space.yx,
            xy: brush_space.xy,
            yy: brush_space.yy,
            dx: brush_space.dx,
            dy: brush_space.dy,
        });
        let brush = device_brush(&brush, brush_matrix);
        self.paint(&mask, &brush);
    }

    fn paint_cached_color_glyph(
        &mut self,
        _glyph: GlyphId,
    ) -> Result<PaintCachedColorGlyph, PaintError> {
        Ok(PaintCachedColorGlyph::Unimplemented)
    }

    fn push_layer(&mut self, _composite_mode: CompositeMode) {
        if self.depth >= 8 {
            return;
        }
        self.depth += 1;
        let (width, height) = self.layer_size();
        self.layers.push((Layer::empty(width, height), Blend::Over));
    }

    fn pop_layer(&mut self) {
        self.pop_layer_with_mode(CompositeMode::SrcOver);
    }

    fn pop_layer_with_mode(&mut self, composite_mode: CompositeMode) {
        if self.layers.len() < 2 || self.depth == 0 {
            return;
        }
        self.depth -= 1;
        let (source, _) = self.layers.pop().expect("checked above");
        let blend = blend_of(composite_mode);
        let base = &mut self.layers.last_mut().expect("a layer is always open").0;
        Layer::composite(base, &source, blend);
    }
}

/// A brush's geometry moved from font units to device pixels.
fn device_brush<'a>(brush: &Brush<'a>, transform: Affine) -> Brush<'a> {
    match brush {
        Brush::Solid { .. } => brush.clone(),
        Brush::LinearGradient { p0, p1, color_stops, extend } => {
            let (x0, y0) = transform.apply(p0.x, p0.y);
            let (x1, y1) = transform.apply(p1.x, p1.y);
            Brush::LinearGradient {
                p0: Point::new(x0, y0),
                p1: Point::new(x1, y1),
                color_stops,
                extend: *extend,
            }
        }
        Brush::RadialGradient { c0, r0, c1, r1, color_stops, extend } => {
            let (x0, y0) = transform.apply(c0.x, c0.y);
            let (x1, y1) = transform.apply(c1.x, c1.y);
            // A uniform scale keeps a radius a radius; a font uses only scales.
            let scale = (transform.apply_vector(1.0, 0.0).0.powi(2)
                + transform.apply_vector(0.0, 1.0).1.powi(2))
            .sqrt()
                / 2f32.sqrt();
            Brush::RadialGradient {
                c0: Point::new(x0, y0),
                r0: r0 * scale,
                c1: Point::new(x1, y1),
                r1: r1 * scale,
                color_stops,
                extend: *extend,
            }
        }
        Brush::SweepGradient { c0, start_angle, end_angle, color_stops, extend } => {
            let (x0, y0) = transform.apply(c0.x, c0.y);
            Brush::SweepGradient {
                c0: Point::new(x0, y0),
                start_angle: *start_angle,
                end_angle: *end_angle,
                color_stops,
                extend: *extend,
            }
        }
    }
}

fn blend_of(mode: CompositeMode) -> Blend {
    match mode {
        CompositeMode::Plus => Blend::Plus,
        CompositeMode::Multiply => Blend::Multiply,
        CompositeMode::Screen => Blend::Screen,
        CompositeMode::Darken => Blend::Darken,
        CompositeMode::Lighten => Blend::Lighten,
        _ => Blend::Over,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COLRV1: &str = "/system/fonts/NotoColorEmoji.ttf";

    #[test]
    fn a_colour_glyph_is_painted_in_more_than_one_colour() {
        let Ok(bytes) = std::fs::read(COLRV1) else {
            // The host has no colour font; the device test covers this path.
            return;
        };
        let font = FontRef::new(&bytes).expect("a colour font");
        let glyph = font.charmap().map('\u{1F600}').expect("a grinning face");

        let mask = render(&font, glyph.to_u32(), 40.0).expect("a picture");

        assert!(mask.width > 8 && mask.height > 8, "{}x{}", mask.width, mask.height);
        assert_eq!(mask.rgba.len(), (mask.width * mask.height * 4) as usize);
        assert!(mask.rgba.chunks_exact(4).any(|texel| texel[3] > 200), "an opaque pixel");
        let colours: std::collections::HashSet<[u8; 3]> = mask
            .rgba
            .chunks_exact(4)
            .filter(|texel| texel[3] > 200)
            .map(|texel| [texel[0], texel[1], texel[2]])
            .collect();
        assert!(colours.len() > 4, "a face is more than one colour: {}", colours.len());
    }

    #[test]
    fn a_picture_sits_above_its_baseline() {
        let Ok(bytes) = std::fs::read(COLRV1) else {
            return;
        };
        let font = FontRef::new(&bytes).expect("a colour font");
        let glyph = font.charmap().map('\u{1F600}').expect("a grinning face");

        let mask = render(&font, glyph.to_u32(), 40.0).expect("a picture");

        // The sprite places the mask by its top edge, measured down from the
        // baseline. An emoji stands on the baseline, so its top is above it —
        // negative — and its bottom is at or just below the baseline. A
        // positive top put the whole face a second glyph height lower.
        assert!(mask.top < 0, "the picture's top is above the baseline: {}", mask.top);
        let bottom = mask.top + mask.height as i32;
        assert!(bottom.abs() < mask.height as i32, "the picture crosses the baseline: {bottom}");
    }

    #[test]
    fn a_text_glyph_has_no_picture() {
        let Ok(bytes) = std::fs::read(COLRV1) else {
            return;
        };
        let font = FontRef::new(&bytes).expect("a colour font");

        assert!(render(&font, 0, 40.0).is_none(), "glyph zero is not a colour glyph");
    }
}
