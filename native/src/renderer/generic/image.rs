//! The pictures a program drew, in the order they are painted.
//!
//! Ported from `sortedImages` and `drawImages` in `AndroidFrameRenderer.kt`,
//! which follow Ghostty's `src/renderer/image.zig`.
//!
//! ## The order
//!
//! A picture has two numbers that decide where it sits: its **layer**, which is
//! one of three places relative to the text, and its **z**, which orders the
//! pictures inside a layer. The pair is the whole rule, and the layers are drawn
//! around the text rather than all together: a picture below the background would
//! otherwise cover the cell it is meant to be seen through.
//!
//! ## Why the sort lives here
//!
//! The order is a rule and not a detail of the GL pass: two pictures in the same
//! layer with different z are drawn in a different order, and the difference is
//! which one the user sees. A rule that the pass owned would be a rule that has to
//! be found by reading the drawing code.

pub use crate::renderer::backend::ImageLayer;

/// One picture, as the draw needs it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageDraw {
    /// The engine's id for the picture, for the backend's texture cache.
    pub id: u32,
    /// Under the backgrounds, under the text, or over the text.
    pub layer: ImageLayer,
    /// The order inside a layer: higher is later, and so on top.
    pub z: i32,
}

impl ImageLayer {
    /// Where the layer sits, low to high.
    fn rank(self) -> u8 {
        match self {
            Self::BelowBackground => 0,
            Self::BelowText => 1,
            Self::AboveText => 2,
        }
    }
}

/// Put the pictures in the order they are painted.
///
/// Layer first, then z, and the sort is stable so two pictures that agree on both
/// keep the order the program sent them in: a program that drew A and then B
/// expects B on top, and a sort that says otherwise is a picture that flickers
/// between frames.
pub fn sort_for_draw(images: &mut [ImageDraw]) {
    images.sort_by_key(|image| (image.layer.rank(), image.z));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(id: u32, layer: ImageLayer, z: i32) -> ImageDraw {
        ImageDraw { id, layer, z }
    }

    #[test]
    fn the_layers_are_drawn_in_their_own_order() {
        // Sent in the order a program drew them, which is not the order they are
        // painted in.
        let mut images = [
            image(1, ImageLayer::AboveText, 0),
            image(2, ImageLayer::BelowBackground, 0),
            image(3, ImageLayer::BelowText, 0),
        ];
        sort_for_draw(&mut images);

        let order: Vec<u32> = images.iter().map(|image| image.id).collect();
        assert_eq!(order, vec![2, 3, 1]);
    }

    #[test]
    fn a_higher_z_is_painted_later() {
        let mut images = [image(1, ImageLayer::BelowText, 5), image(2, ImageLayer::BelowText, -1)];
        sort_for_draw(&mut images);

        assert_eq!(images.map(|image| image.id), [2, 1]);
    }

    #[test]
    fn two_pictures_that_agree_keep_the_order_they_arrived_in() {
        // Stable: the second picture sent is on top, because the program drew it
        // second. A sort that swapped them would flicker.
        let mut images = [image(1, ImageLayer::AboveText, 0), image(2, ImageLayer::AboveText, 0)];
        sort_for_draw(&mut images);

        assert_eq!(images.map(|image| image.id), [1, 2]);
    }
}
