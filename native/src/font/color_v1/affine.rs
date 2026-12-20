//! The 2D transform a colour glyph is painted through.
//!
//! COLRv1 hands out transforms in font units. The painter keeps one matrix that
//! takes a font unit to a device pixel, so a clip path and a fill are drawn in
//! the same space no matter how many `push_transform` calls sit between them.

/// A transform: `x' = xx*x + xy*y + dx`, `y' = yx*x + yy*y + dy`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine {
    pub xx: f32,
    pub yx: f32,
    pub xy: f32,
    pub yy: f32,
    pub dx: f32,
    pub dy: f32,
}

impl Affine {
    pub const IDENTITY: Self = Self { xx: 1.0, yx: 0.0, xy: 0.0, yy: 1.0, dx: 0.0, dy: 0.0 };

    /// `self` applied after `other`: a point goes through `other` first.
    pub fn then(&self, other: &Self) -> Self {
        Self {
            xx: self.xx * other.xx + self.xy * other.yx,
            xy: self.xx * other.xy + self.xy * other.yy,
            yx: self.yx * other.xx + self.yy * other.yx,
            yy: self.yx * other.xy + self.yy * other.yy,
            dx: self.xx * other.dx + self.xy * other.dy + self.dx,
            dy: self.yx * other.dx + self.yy * other.dy + self.dy,
        }
    }

    pub fn apply(&self, x: f32, y: f32) -> (f32, f32) {
        (self.xx * x + self.xy * y + self.dx, self.yx * x + self.yy * y + self.dy)
    }

    /// The same transform without its translation, for points that are a
    /// direction rather than a place.
    pub fn apply_vector(&self, x: f32, y: f32) -> (f32, f32) {
        (self.xx * x + self.xy * y, self.yx * x + self.yy * y)
    }

    /// The transform that undoes this one, used to read a gradient in the space
    /// it was written in.
    pub fn inverse(&self) -> Option<Self> {
        let det = self.xx * self.yy - self.xy * self.yx;
        if det.abs() < 1e-9 {
            return None;
        }
        let inv = 1.0 / det;
        let xx = self.yy * inv;
        let xy = -self.xy * inv;
        let yx = -self.yx * inv;
        let yy = self.xx * inv;
        Some(Self {
            xx,
            xy,
            yx,
            yy,
            dx: -(xx * self.dx + xy * self.dy),
            dy: -(yx * self.dx + yy * self.dy),
        })
    }
}

impl Default for Affine {
    fn default() -> Self {
        Self::IDENTITY
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_transform_and_its_inverse_are_the_identity() {
        let t = Affine { xx: 2.0, yx: 0.5, xy: -1.0, yy: 3.0, dx: 7.0, dy: -2.0 };
        let back = t.inverse().unwrap().then(&t);
        let (x, y) = back.apply(11.0, -4.0);

        assert!((x - 11.0).abs() < 1e-4);
        assert!((y + 4.0).abs() < 1e-4);
    }

    #[test]
    fn the_first_transform_is_the_inner_one() {
        let scale = Affine { xx: 2.0, yy: 2.0, ..Affine::IDENTITY };
        let shift = Affine { dx: 10.0, ..Affine::IDENTITY };
        // A point scaled, then moved: 1 becomes 2 becomes 12.
        let (x, _) = shift.then(&scale).apply(1.0, 0.0);

        assert_eq!(x, 12.0);
    }

    #[test]
    fn a_singular_transform_has_no_inverse() {
        let flat = Affine { xx: 0.0, yy: 0.0, ..Affine::IDENTITY };
        assert!(flat.inverse().is_none());
    }
}
