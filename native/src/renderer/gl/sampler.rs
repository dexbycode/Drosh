//! How a texture is read: filtering and wrapping, held apart from the texture.
//!
//! ## Why this is its own object
//!
//! Filtering is a property of *how* a texture is sampled, not of what it holds.
//! The glyph atlas is read `LINEAR`: a mask drawn at another size — a pinch, a
//! fractional cell step — is interpolated rather than pixel-doubled, and nearest
//! doubled every stroke, which is text that grew bolder as it grew bigger. A
//! kitty picture is read `NEAREST`, because a picture is a picture and nothing in
//! it should be softened. Both are the same texture object format, so the choice
//! belongs to the sampler and the drawing code picks one per pass.
//!
//! A sampler object also survives the texture: a picture that is destroyed and
//! another that is made in its place read the same way without setting a
//! parameter again.

use std::sync::Arc;

use glow::HasContext as _;

use super::device::GlError;

/// How texels are blended when a sample lands between them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    /// The nearest texel, with no blending. For pictures.
    Nearest,
    /// The four surrounding texels, weighted. For glyph masks.
    Linear,
}

impl Filter {
    fn gl(self) -> i32 {
        match self {
            Self::Nearest => glow::NEAREST as i32,
            Self::Linear => glow::LINEAR as i32,
        }
    }
}

/// How a sample outside the texture is answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wrap {
    /// The edge texel, repeated. Every texture here: an atlas's edge is its own
    /// glyph, and repeating across the seam draws the wrong one.
    Clamp,
    /// The texture again, for a pattern that tiles.
    Repeat,
}

impl Wrap {
    fn gl(self) -> i32 {
        match self {
            Self::Clamp => glow::CLAMP_TO_EDGE as i32,
            Self::Repeat => glow::REPEAT as i32,
        }
    }
}

/// One sampler object.
pub struct Sampler {
    gl: Arc<glow::Context>,
    id: glow::Sampler,
    filter: Filter,
}

impl Sampler {
    /// Make a sampler that reads with `filter` and `wrap`.
    pub fn new(gl: &Arc<glow::Context>, filter: Filter, wrap: Wrap) -> Result<Self, GlError> {
        let id = unsafe { gl.create_sampler() }
            .map_err(|error| GlError::Gl(format!("create sampler: {error}")))?;
        unsafe {
            // Both minification and magnification: a glyph mask is drawn larger
            // than it was rasterised (a pinch) and smaller (a small font at a
            // large atlas scale), and it is softened the same way in both.
            gl.sampler_parameter_i32(id, glow::TEXTURE_MIN_FILTER, filter.gl());
            gl.sampler_parameter_i32(id, glow::TEXTURE_MAG_FILTER, filter.gl());
            gl.sampler_parameter_i32(id, glow::TEXTURE_WRAP_S, wrap.gl());
            gl.sampler_parameter_i32(id, glow::TEXTURE_WRAP_T, wrap.gl());
        }
        Ok(Self { gl: Arc::clone(gl), id, filter })
    }

    /// The sampler the glyph atlas is read with.
    ///
    /// Linear, because a terminal's text is drawn at fractions of the mask's own
    /// size — the cell step is the font's, not the rasteriser's — and nearest
    /// made every stroke bolder as the font grew.
    pub fn atlas(gl: &Arc<glow::Context>) -> Result<Self, GlError> {
        Self::new(gl, Filter::Linear, Wrap::Clamp)
    }

    /// The sampler a picture is read with: sharp, and clamped at its edges.
    pub fn picture(gl: &Arc<glow::Context>) -> Result<Self, GlError> {
        Self::new(gl, Filter::Nearest, Wrap::Clamp)
    }

    /// Use this sampler for `unit`.
    pub fn bind(&self, unit: u32) {
        unsafe { self.gl.bind_sampler(unit, Some(self.id)) };
    }

    /// The filtering this sampler applies.
    pub fn filter(&self) -> Filter {
        self.filter
    }
}

impl Drop for Sampler {
    fn drop(&mut self) {
        unsafe { self.gl.delete_sampler(self.id) };
    }
}
