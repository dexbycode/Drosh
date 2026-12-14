//! A texture, and the rectangle of it that was written.
//!
//! Ported from `android/terminal/.../engine/gl/GlTexture.kt`. The Kotlin class
//! owns a name and nothing else; so does this one. What a texel means — a glyph's
//! coverage, an emoji, a picture — is the renderer's business, and a texture that
//! knew it would be a texture per pass.
//!
//! ## Why the storage is allocated once
//!
//! `glTexStorage2D` makes storage that cannot change size, which is what lets the
//! driver put the atlas wherever it likes with no per-level checks. A re-upload of
//! one glyph is then `glTexSubImage2D` into a rectangle that already exists, and
//! nothing else in the texture moves.
//!
//! ## Where the filtering lives
//!
//! Not here. A sampler object says how the texels are read, and one sampler is
//! shared by every pass that reads the same way — [`super::sampler`]. A texture
//! that owned its own filter would make "this glyph is drawn soft and that
//! picture sharp" a texture property rather than a sampler one, and the same
//! glyphs would need two textures.

use std::sync::Arc;

use glow::HasContext as _;

use super::device::GlError;
use crate::font::atlas::Rect;

/// What one texel holds.
///
/// Two formats, because the renderer stores two things: a glyph's coverage, which
/// is one byte, and a picture, which is four.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// `GL_R8`: one byte of coverage per texel.
    Gray,
    /// `GL_RGBA8`: a picture's four channels.
    Rgba,
}

impl Format {
    /// The internal format the storage is made with.
    fn internal(self) -> i32 {
        match self {
            Self::Gray => glow::R8 as i32,
            Self::Rgba => glow::RGBA8 as i32,
        }
    }

    /// The format the uploaded bytes are in.
    fn external(self) -> u32 {
        match self {
            Self::Gray => glow::RED,
            Self::Rgba => glow::RGBA,
        }
    }

    /// How many bytes one texel is.
    pub fn pixel_bytes(self) -> usize {
        match self {
            Self::Gray => 1,
            Self::Rgba => 4,
        }
    }
}

/// One 2D texture.
pub struct Texture {
    gl: Arc<glow::Context>,
    id: glow::Texture,
    size: [u32; 2],
    format: Format,
}

impl Texture {
    /// Allocate `width` by `height` texels of `format`, with no contents.
    pub fn new(gl: &Arc<glow::Context>, width: u32, height: u32, format: Format) -> Result<Self, GlError> {
        let id = unsafe { gl.create_texture() }
            .map_err(|error| GlError::Gl(format!("create texture: {error}")))?;
        let texture = Self { gl: Arc::clone(gl), id, size: [width, height], format };
        texture.bind();
        unsafe {
            gl.tex_storage_2d(glow::TEXTURE_2D, 1, format.internal() as u32, width as i32, height as i32);
        }
        Ok(texture)
    }

    /// Make this the texture unit 0 reads.
    pub fn bind(&self) {
        self.bind_to(0);
    }

    /// Make this the texture the given unit reads.
    pub fn bind_to(&self, unit: u32) {
        unsafe {
            self.gl.active_texture(glow::TEXTURE0 + unit);
            self.gl.bind_texture(glow::TEXTURE_2D, Some(self.id));
        }
    }

    /// Write `data` into `rect`.
    ///
    /// `data` is one tightly packed row after another: an atlas row and a picture
    /// row are not padded to four bytes, so the unpack alignment is set to one
    /// here rather than left to whatever the last upload wanted.
    pub fn upload(&mut self, rect: Rect, data: &[u8]) -> Result<(), GlError> {
        let [width, height] = self.size;
        if rect.right() > width || rect.bottom() > height {
            return Err(GlError::Gl(format!(
                "texture upload of {}x{} at ({}, {}) into {width}x{height}",
                rect.width, rect.height, rect.x, rect.y
            )));
        }
        let expected = rect.width as usize * rect.height as usize * self.format.pixel_bytes();
        if data.len() != expected {
            return Err(GlError::Gl(format!(
                "texture upload of {} bytes for a rectangle of {expected}",
                data.len()
            )));
        }

        self.bind();
        unsafe {
            // One byte is the alignment of a row, not four: `GL_R8` rows of an odd
            // width are not padded, and reading them as padded shifts every glyph
            // after the first by a texel.
            self.gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            self.gl.tex_sub_image_2d(
                glow::TEXTURE_2D,
                0,
                rect.x as i32,
                rect.y as i32,
                rect.width as i32,
                rect.height as i32,
                self.format.external(),
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(data)),
            );
        }
        Ok(())
    }

    /// The texture's size, in texels.
    pub fn size(&self) -> [u32; 2] {
        self.size
    }

    /// What one texel holds.
    pub fn format(&self) -> Format {
        self.format
    }

    /// The texture's GL name, for a call this wrapper does not cover.
    pub fn id(&self) -> glow::Texture {
        self.id
    }
}

impl Drop for Texture {
    fn drop(&mut self) {
        unsafe { self.gl.delete_texture(self.id) };
    }
}
