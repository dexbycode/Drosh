//! What colour a pixel is: a solid from the palette, or a gradient.
//!
//! A COLRv1 fill names either a palette entry or a gradient whose geometry is
//! in font units. The painter hands this module the geometry already in device
//! pixels, so the only work left is the gradient itself.

use skrifa::color::{Brush, ColorStop, Extend};

/// The font's colours: CPAL palette zero, straight RGBA.
pub struct Palette {
    colours: Vec<[u8; 4]>,
}

impl Palette {
    pub fn new(colours: Vec<[u8; 4]>) -> Self {
        Self { colours }
    }

    fn get(&self, index: u16) -> [u8; 4] {
        self.colours.get(usize::from(index)).copied().unwrap_or([0, 0, 0, 255])
    }

    /// The colour of a solid fill, premultiplied.
    fn solid(&self, index: u16, alpha: f32) -> [u8; 4] {
        let mut colour = self.get(index);
        let alpha = (f32::from(colour[3]) * alpha.clamp(0.0, 1.0)).round().clamp(0.0, 255.0) as u8;
        colour[3] = alpha;
        premultiply(colour)
    }

    /// The colour a pixel takes from `brush`, premultiplied. `None` when the
    /// pixel is outside a gradient that does not repeat.
    pub fn sample(&self, brush: &Brush<'_>, x: f32, y: f32) -> Option<[u8; 4]> {
        match brush {
            Brush::Solid { palette_index, alpha } => Some(self.solid(*palette_index, *alpha)),
            Brush::LinearGradient { p0, p1, color_stops, extend } => {
                let (dx, dy) = (p1.x - p0.x, p1.y - p0.y);
                let length = dx * dx + dy * dy;
                let t = if length <= f32::EPSILON {
                    0.0
                } else {
                    ((x - p0.x) * dx + (y - p0.y) * dy) / length
                };
                self.gradient(color_stops, *extend, t)
            }
            Brush::RadialGradient { c0, r0, c1, r1, color_stops, extend } => {
                let distance = ((x - c0.x).powi(2) + (y - c0.y).powi(2)).sqrt();
                let spread = ((c1.x - c0.x).powi(2) + (c1.y - c0.y).powi(2)).sqrt();
                // Concentric circles are the common case and the exact one; a
                // pair that drifts apart is close enough with its outer radius.
                let span = if spread < 0.01 { r1 - r0 } else { spread + r1 - r0 };
                let t = if span.abs() <= f32::EPSILON { 0.0 } else { (distance - r0) / span };
                self.gradient(color_stops, *extend, t)
            }
            Brush::SweepGradient { c0, start_angle, end_angle, color_stops, extend } => {
                let angle = (y - c0.y).atan2(x - c0.x).to_degrees();
                let span = end_angle - start_angle;
                let t = if span.abs() <= f32::EPSILON {
                    0.0
                } else {
                    (angle - start_angle) / span
                };
                self.gradient(color_stops, *extend, t)
            }
        }
    }

    fn gradient(&self, stops: &[ColorStop], extend: Extend, t: f32) -> Option<[u8; 4]> {
        if stops.is_empty() {
            return None;
        }
        let t = match extend {
            Extend::Repeat => t - t.floor(),
            Extend::Reflect => {
                let wrapped = (t.rem_euclid(2.0) - 1.0).abs();
                1.0 - wrapped
            }
            // Pad, and any extension this version does not name: hold the end.
            _ => t.clamp(0.0, 1.0),
        };
        let (low, high) = bracket(stops, t);
        let (a, b) = (&stops[low], &stops[high]);
        let span = b.offset - a.offset;
        let mix = if span.abs() <= f32::EPSILON { 0.0 } else { (t - a.offset) / span };
        let mut colour = [0u8; 4];
        for channel in 0..4 {
            let from = f32::from(self.get(a.palette_index)[channel]) * a.alpha.clamp(0.0, 1.0);
            let to = f32::from(self.get(b.palette_index)[channel]) * b.alpha.clamp(0.0, 1.0);
            colour[channel] = (from + (to - from) * mix).round().clamp(0.0, 255.0) as u8;
        }
        Some(premultiply(colour))
    }
}

/// The two stops `t` lies between, with the ends held for `t` outside them.
fn bracket(stops: &[ColorStop], t: f32) -> (usize, usize) {
    let mut low = 0;
    for (index, stop) in stops.iter().enumerate() {
        if stop.offset <= t {
            low = index;
        }
    }
    let high = (low + 1).min(stops.len() - 1);
    (low, high)
}

/// Straight RGBA as premultiplied bytes, which is what a layer holds.
fn premultiply(colour: [u8; 4]) -> [u8; 4] {
    let alpha = u32::from(colour[3]);
    [
        (u32::from(colour[0]) * alpha / 255) as u8,
        (u32::from(colour[1]) * alpha / 255) as u8,
        (u32::from(colour[2]) * alpha / 255) as u8,
        colour[3],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use skrifa::raw::types::Point;

    fn palette() -> Palette {
        Palette::new(vec![[0, 0, 0, 255], [255, 0, 0, 255], [255, 255, 255, 255]])
    }

    fn stops() -> [ColorStop; 2] {
        [
            ColorStop { offset: 0.0, palette_index: 0, alpha: 1.0 },
            ColorStop { offset: 1.0, palette_index: 2, alpha: 1.0 },
        ]
    }

    #[test]
    fn a_solid_fill_is_its_palette_entry() {
        let brush = Brush::Solid { palette_index: 1, alpha: 1.0 };
        let colour = palette().sample(&brush, 0.0, 0.0).unwrap();

        assert_eq!(colour, [255, 0, 0, 255]);
    }

    #[test]
    fn half_alpha_is_premultiplied() {
        let brush = Brush::Solid { palette_index: 1, alpha: 0.5 };
        let colour = palette().sample(&brush, 0.0, 0.0).unwrap();

        assert_eq!(colour[3], 128);
        assert!((127..=128).contains(&colour[0]), "red is halved: {}", colour[0]);
    }

    #[test]
    fn a_linear_gradient_is_read_between_its_ends() {
        let stops = stops();
        let brush = Brush::LinearGradient {
            p0: Point::new(0.0, 0.0),
            p1: Point::new(10.0, 0.0),
            color_stops: &stops,
            extend: Extend::Pad,
        };
        let palette = palette();

        assert_eq!(palette.sample(&brush, 0.0, 0.0).unwrap(), [0, 0, 0, 255]);
        let middle = palette.sample(&brush, 5.0, 0.0).unwrap();
        assert!((125..=130).contains(&middle[0]), "half way: {:?}", middle);
        // Past the end the last stop is held, not wrapped.
        assert_eq!(palette.sample(&brush, 40.0, 0.0).unwrap(), [255, 255, 255, 255]);
    }

    #[test]
    fn a_repeating_gradient_wraps() {
        let stops = stops();
        let brush = Brush::LinearGradient {
            p0: Point::new(0.0, 0.0),
            p1: Point::new(10.0, 0.0),
            color_stops: &stops,
            extend: Extend::Repeat,
        };

        assert_eq!(palette().sample(&brush, 10.0, 0.0).unwrap(), [0, 0, 0, 255]);
    }

    #[test]
    fn a_zero_length_gradient_does_not_divide_by_zero() {
        let stops = stops();
        let brush = Brush::LinearGradient {
            p0: Point::new(4.0, 4.0),
            p1: Point::new(4.0, 4.0),
            color_stops: &stops,
            extend: Extend::Pad,
        };

        assert!(palette().sample(&brush, 9.0, 9.0).is_some());
    }
}
