//! A glyph's outline as a filled path in device pixels.
//!
//! COLRv1 paints with glyph outlines: a clip is one glyph's shape, a fill is
//! another. The painter needs both in the same space, so the pen below applies
//! the painter's matrix while it collects the contours.

use skrifa::outline::OutlinePen;

use super::affine::Affine;

/// Collects one glyph's contours as `zeno` commands, already transformed.
pub struct Builder {
    pub commands: Vec<zeno::Command>,
    transform: Affine,
}

impl Builder {
    pub fn new(transform: Affine) -> Self {
        Self { commands: Vec::new(), transform }
    }

    fn point(&self, x: f32, y: f32) -> zeno::Point {
        let (x, y) = self.transform.apply(x, y);
        zeno::Point::new(x, y)
    }
}

impl OutlinePen for Builder {
    fn move_to(&mut self, x: f32, y: f32) {
        self.commands.push(zeno::Command::MoveTo(self.point(x, y)));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.commands.push(zeno::Command::LineTo(self.point(x, y)));
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.commands.push(zeno::Command::QuadTo(self.point(cx0, cy0), self.point(x, y)));
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.commands.push(zeno::Command::CurveTo(
            self.point(cx0, cy0),
            self.point(cx1, cy1),
            self.point(x, y),
        ));
    }

    fn close(&mut self) {
        self.commands.push(zeno::Command::Close);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_contour_is_collected_in_device_pixels() {
        let scale = Affine { xx: 2.0, yy: 2.0, dx: 1.0, dy: 1.0, ..Affine::IDENTITY };
        let mut builder = Builder::new(scale);

        builder.move_to(0.0, 0.0);
        builder.line_to(3.0, 4.0);
        builder.close();

        let expected = vec![
            zeno::Command::MoveTo(zeno::Point::new(1.0, 1.0)),
            zeno::Command::LineTo(zeno::Point::new(7.0, 9.0)),
            zeno::Command::Close,
        ];
        assert_eq!(builder.commands, expected);
    }
}
