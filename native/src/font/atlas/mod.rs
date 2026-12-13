//! The glyph atlas: where a rasterised glyph lives in the texture.
//!
//! Split the way Ghostty splits it (`src/font/Atlas.zig`): the packer finds
//! space, the layer owns the pixels. The packer knows nothing about glyphs, so
//! it can be tested with numbers; the layer knows nothing about packing, so it
//! can be tested with a buffer.

pub mod color;
pub mod gray;
pub mod skyline;

pub use color::{ColorAtlas, ColorGlyph, ColorMask};
pub use gray::GrayAtlas;
pub use skyline::{Rect, Skyline};
