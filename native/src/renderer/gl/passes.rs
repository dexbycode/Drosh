//! The passes, drawn with GL.
//!
//! The renderer's rules — what a frame is made of and in what order — live in
//! `renderer/generic`. This file is the other half of the seam: one function per
//! pass, each of which knows the program, the buffer and the uniforms its pass
//! needs and nothing about the order they are called in.
//!
//! ## What is drawn today
//!
//! | pass | state |
//! |---|---|
//! | surface | drawn: one triangle over the viewport |
//! | backgrounds | drawn: one instanced quad per cell |
//! | text | drawn: one instanced quad per sprite, from the glyph atlas |
//! | cursor | drawn: one quad, filled or hollow |
//! | bell | drawn: the surface triangle, in the flash colour |
//! | pictures | drawn: one quad per placement, from a texture per picture |
//!
//! A pass that cannot draw says so where it can: the text pass refuses when it
//! has sprites but no atlas, because a frame of glyphs drawn from an unbound
//! texture is a picture that looks like a bug in the font. The rest draw nothing,
//! which is what a backend without the program for them does.
//!
//! ## Why the buffers are one per pass
//!
//! A vertex array is the description of a record's layout, and two passes read two
//! different records: a background is 20 bytes and a sprite is 24. One array for
//! both would have to be rebuilt whenever the pass changed, which is once per
//! frame and once per row in the middle of one.

use std::ops::Range;
use std::sync::Arc;

use glow::HasContext as _;

use super::buffer::{Buffer, VertexArray};
use super::device::GlError;
use super::pipeline::Pipeline;
use super::sampler::Sampler;
use super::shaders::{self, Attributes, Uniforms};
use super::texture::{Format, Texture};
use crate::font::atlas::Rect;
use crate::renderer::backend::{AtlasUpload, ImageLayer, Options, Pass, PassReport};
use crate::renderer::images::{ImageDraw, ImageTexture};
use crate::renderer::cells::{Cells, BACKGROUND_BYTES, SPRITE_BYTES};
use crate::renderer::damage::Damage;
use crate::renderer::size::SizeInfo;

/// The programs and buffers every pass draws with.
pub struct Passes {
    /// The full-screen triangle, in one colour.
    surface: Pipeline,
    /// The cell backgrounds and their decoration rules.
    cells: Pipeline,
    /// The cursor's quad.
    cursor: Pipeline,
    /// The glyphs, from the atlas.
    text: Pipeline,
    /// The background records, as the GPU reads them.
    background_buffer: Buffer,
    /// The background record's layout.
    background_array: VertexArray,
    /// The sprite records, which are the glyph pass's vertices.
    text_buffer: Buffer,
    /// The sprite record's layout.
    text_array: VertexArray,
    /// A vertex array with no attributes, for the passes that generate their
    /// vertices from `gl_VertexID`.
    empty_array: VertexArray,
    /// How many background bytes the buffer holds, so an unchanged grid is not
    /// uploaded again.
    background_bytes: usize,
    /// How many sprite bytes the buffer holds.
    sprite_bytes: usize,
    /// The glyph atlas's texture, made for the atlas the writer hands over.
    atlas_texture: Option<Texture>,
    /// How the atlas is read: soft, clamped at its edge.
    atlas_sampler: Sampler,
    /// The pictures: a second texture, bound beside the coverage atlas in the
    /// text pass. A sprite's flag says which of the two it is drawn from.
    colour_texture: Option<Texture>,
    /// The function table, for the objects made after `new`.
    gl: Arc<glow::Context>,
    /// The pictures a program drew.
    pictures: Pipeline,
    /// One quad per picture, rewritten for each placement.
    picture_buffer: Buffer,
    /// The quad's layout: the destination rectangle and the source rectangle.
    picture_array: VertexArray,
    /// How a picture is read: sharp, clamped at its edge.
    picture_sampler: Sampler,
    /// One texture per (image id, generation).
    picture_textures: std::collections::HashMap<(u32, u64), Texture>,
}

impl Passes {
    /// Compile the programs and make the buffers.
    ///
    /// Called once per context, on the thread that draws: every call here needs a
    /// current context, and a context is current on one thread.
    pub fn new(gl: &std::sync::Arc<glow::Context>) -> Result<Self, GlError> {
        let surface = Pipeline::new(gl, &shaders::FULL_SCREEN)?;
        let cells = Pipeline::new(gl, &shaders::CELL_BG)?;
        let cursor = Pipeline::new(gl, &shaders::CURSOR)?;
        let text = Pipeline::new(gl, &shaders::CELL_TEXT)?;

        let background_buffer = Buffer::new(gl, glow::ARRAY_BUFFER)?;
        let background_array = VertexArray::new(gl)?;
        background_buffer.bind();
        // The record's layout, from `cells::BACKGROUND_BYTES`: `uvec2 gridPos`,
        // three normalized `vec4` colours. The colours are four bytes each and read
        // as `0.0`..`1.0`, which is what makes the record compact.
        let stride = BACKGROUND_BYTES as i32;
        background_array.integer(0, 2, glow::UNSIGNED_SHORT, stride, 0);
        for (index, offset) in [(1, 4), (2, 8), (3, 12), (4, 16)] {
            background_array.float(index, 4, glow::UNSIGNED_BYTE, true, stride, offset);
        }

        // The sprite record's layout, from `cells::SPRITE_BYTES` and from the
        // vertex shader's own attribute list: the rectangle in the atlas, the
        // mask's size, its offset in the cell, the cell it belongs to, its
        // colour, its flags and the cells it spans.
        let text_buffer = Buffer::new(gl, glow::ARRAY_BUFFER)?;
        let text_array = VertexArray::new(gl)?;
        text_buffer.bind();
        let sprite_stride = SPRITE_BYTES as i32;
        text_array.integer(0, 2, glow::UNSIGNED_SHORT, sprite_stride, 0);
        text_array.integer(1, 2, glow::UNSIGNED_SHORT, sprite_stride, 4);
        text_array.integer(2, 2, glow::SHORT, sprite_stride, 8);
        text_array.integer(3, 2, glow::UNSIGNED_SHORT, sprite_stride, 12);
        text_array.float(4, 4, glow::UNSIGNED_BYTE, true, sprite_stride, 16);
        text_array.integer(5, 1, glow::UNSIGNED_SHORT, sprite_stride, 20);
        text_array.integer(6, 1, glow::UNSIGNED_SHORT, sprite_stride, 22);

        let atlas_sampler = Sampler::atlas(gl)?;
        let empty_array = VertexArray::new(gl)?;

        // The pictures: two vec4 per vertex — where it goes and what part of
        // the texture it shows — and the same four corners for all of them.
        let pictures = Pipeline::new(gl, &shaders::IMAGE)?;
        let picture_buffer = Buffer::new(gl, glow::ARRAY_BUFFER)?;
        let picture_array = VertexArray::new(gl)?;
        picture_buffer.bind();
        picture_array.float(0, 4, glow::FLOAT, false, 32, 0);
        picture_array.float(1, 4, glow::FLOAT, false, 32, 16);
        let picture_sampler = Sampler::picture(gl)?;

        // The terminal draws over its own background, and a transparent background
        // has to let the picture behind it through: one blend function for every
        // pass, set once with the context.
        unsafe {
            gl.enable(glow::BLEND);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
            // No depth buffer is asked for, and a terminal is drawn in painter's
            // order: the later pass covers the earlier one.
            gl.disable(glow::DEPTH_TEST);
        }

        Ok(Self {
            surface,
            cells,
            cursor,
            text,
            background_buffer,
            background_array,
            text_buffer,
            text_array,
            empty_array,
            background_bytes: 0,
            sprite_bytes: 0,
            atlas_texture: None,
            atlas_sampler,
            colour_texture: None,
            gl: Arc::clone(gl),
            pictures,
            picture_buffer,
            picture_array,
            picture_sampler,
            picture_textures: std::collections::HashMap::new(),
        })
    }

    /// Draw one pass.
    pub fn draw(
        &mut self,
        gl: &glow::Context,
        options: Options,
        pass: Pass<'_>,
    ) -> Result<PassReport, GlError> {
        let uniforms = self.uniforms(options);
        match pass {
            Pass::Surface { colour } => {
                // Clear once, before the surface pass. A transparent surface
                // blends over the previous frame; without this, pixels the
                // new frame does not cover keep stale content (ghosting).
                unsafe {
                    gl.clear_color(0.0, 0.0, 0.0, 0.0);
                    gl.clear(glow::COLOR_BUFFER_BIT);
                }
                Ok(self.surface(gl, colour, &uniforms))
            }
            Pass::Backgrounds { cells, damage } => self.backgrounds(gl, cells, damage, &uniforms),
            Pass::Cursor { cursor } => Ok(self.cursor(gl, cursor, &uniforms)),
            Pass::Text { cells, upload, atlas, colour } => {
                self.text(gl, options, cells, &upload, atlas, colour)
            }
            Pass::Bell { alpha, colour } => Ok(self.bell(gl, colour, alpha, &uniforms)),
            Pass::Images { layer, images } => self.images(gl, layer, images, &uniforms),
        }
    }

    /// The values one frame shares: the projection and the cell's size.
    fn uniforms(&self, options: Options) -> Uniforms {
        let size = SizeInfo {
            scroll_offset_px: options.scroll_offset_px,
            ..SizeInfo::new(options.width, options.height, options.cell)
        };
        shaders::uniforms_for(&Attributes { size, ..Attributes::default() })
    }

    /// One quad per picture of one layer.
    ///
    /// The pixels go up once per (image, generation): a frame that moves a
    /// picture only rewrites the quad's rectangle. A picture whose part is
    /// outside the surface is clipped by the projection — the quad is simply
    /// outside the clip volume, or cut by it.
    fn images(
        &mut self,
        gl: &glow::Context,
        layer: ImageLayer,
        images: &[ImageDraw],
        uniforms: &Uniforms,
    ) -> Result<PassReport, GlError> {
        // Drop textures for pictures/generations no longer in the frame;
        // otherwise every kitty redraw leaves its old GPU texture behind.
        let live: std::collections::HashSet<(u32, u64)> =
            images.iter().map(|image| (image.id, image.generation)).collect();
        self.picture_textures.retain(|key, _| live.contains(key));

        let mut draw_calls = 0;
        let mut drawn = 0;
        for image in images.iter().filter(|image| image.layer == layer) {
            let key = (image.id, image.generation);
            if !self.picture_textures.contains_key(&key) {
                let texture = self.upload_picture(&image.texture)?;
                self.picture_textures.insert(key, texture);
            }

            // Four vertices, the same pair of rectangles: the vertex shader
            // takes the corner from gl_VertexID.
            let mut quad = [0f32; 32];
            for vertex in 0..4 {
                quad[vertex * 8..vertex * 8 + 4].copy_from_slice(&image.rect);
                quad[vertex * 8 + 4..vertex * 8 + 8].copy_from_slice(&image.source);
            }
            // SAFETY: `quad` is 32 f32, 128 bytes, and the slice borrows it
            // only for the call.
            let bytes: &[u8] =
                unsafe { std::slice::from_raw_parts(quad.as_ptr() as *const u8, 128) };
            self.picture_buffer.upload(bytes);

            self.pictures.bind();
            self.pictures.apply(uniforms);
            self.picture_buffer.bind();
            self.picture_array.bind();
            if let Some(texture) = self.picture_textures.get(&key) {
                texture.bind();
            }
            self.picture_sampler.bind(0);
            unsafe { gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4) };
            draw_calls += 1;
            drawn += 1;
        }
        Ok(PassReport { draw_calls, drawn })
    }

    /// Make the GPU texture for one picture and send its pixels.
    fn upload_picture(&self, source: &ImageTexture) -> Result<Texture, GlError> {
        let mut texture =
            Texture::new(&self.gl, source.width.max(1), source.height.max(1), Format::Rgba)?;
        let rect = Rect {
            x: 0,
            y: 0,
            width: source.width.max(1),
            height: source.height.max(1),
        };
        if rect.right() <= source.width.max(1)
            && rect.bottom() <= source.height.max(1)
            && source.pixels.len() == 4 * source.width as usize * source.height as usize
        {
            texture.upload(rect, &source.pixels)?;
        }
        Ok(texture)
    }

    /// The terminal's own background, over the whole surface.
    ///
    /// A clear would do the same in less code, and a clear is what the Kotlin
    /// renderer falls back to. The triangle is kept because it is the pass a
    /// transparent background has to use: `glClear` writes the colour buffer
    /// whether or not the surface has alpha, and every driver then treats the
    /// result differently.
    fn surface(&self, gl: &glow::Context, colour: [f32; 4], uniforms: &Uniforms) -> PassReport {
        self.surface.bind();
        self.surface.apply(uniforms);
        self.surface.set_vec4("uColor", colour);
        self.empty_array.bind();
        unsafe { gl.draw_arrays(glow::TRIANGLES, 0, 3) };
        PassReport { draw_calls: 1, drawn: 1 }
    }

    /// One quad per cell, in the cell's own background colour.
    fn backgrounds(
        &mut self,
        gl: &glow::Context,
        cells: &Cells,
        damage: &Damage,
        uniforms: &Uniforms,
    ) -> Result<PassReport, GlError> {
        let instances = cells.columns() * cells.rows();
        if instances == 0 {
            return Ok(PassReport::default());
        }

        // The whole buffer, not the damaged rows: a row's records sit at a fixed
        // place in it, and one upload of the grid is one driver call where a
        // per-row upload is one per row.
        if !damage.is_empty() || self.background_bytes != cells.backgrounds().len() {
            self.background_buffer.upload(cells.backgrounds());
            self.background_bytes = cells.backgrounds().len();
        }

        self.cells.bind();
        self.cells.apply(uniforms);
        self.background_buffer.bind();
        self.background_array.bind();
        unsafe { gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, instances as i32) };
        Ok(PassReport { draw_calls: 1, drawn: instances })
    }

    /// One instanced quad per glyph, sampled from the atlas.
    ///
    /// The sprites are the pass's vertices: a sprite record is a glyph's
    /// rectangle in the atlas, its size, where it sits in its cell and what
    /// colour it is. So there is no vertex buffer per frame — only the records
    /// the packer wrote — and a row that did not change is not uploaded again.
    fn text(
        &mut self,
        gl: &glow::Context,
        options: Options,
        cells: &Cells,
        upload: &Range<usize>,
        atlas: Option<AtlasUpload<'_>>,
        colour: Option<AtlasUpload<'_>>,
    ) -> Result<PassReport, GlError> {
        let instances = cells.sprite_count();
        if instances == 0 {
            return Ok(PassReport::default());
        }
        let Some(atlas) = atlas else {
            return Err(GlError::Gl(
                "the text pass has sprites but no glyph atlas".to_owned(),
            ));
        };

        self.upload_atlas(&atlas, false)?;
        let colour_px = match &colour {
            Some(colour) => {
                self.upload_atlas(colour, true)?;
                colour.size
            }
            None => 0,
        };
        self.upload_sprites(cells, upload)?;

        // The atlas's own numbers, not the frame's: the mask's size and the
        // amount it was scaled are what turn a texel into a pixel.
        let size = SizeInfo {
            scroll_offset_px: options.scroll_offset_px,
            ..SizeInfo::new(options.width, options.height, options.cell)
        };
        let uniforms = shaders::uniforms_for(&Attributes {
            size,
            atlas_px: atlas.size,
            colour_atlas_px: colour_px,
            atlas_scale: atlas.scale,
            blink_alpha: 1.0,
        });

        self.text.bind();
        self.text.apply(&uniforms);
        self.text_buffer.bind();
        self.text_array.bind();
        if let Some(texture) = self.atlas_texture.as_ref() {
            texture.bind();
        }
        self.atlas_sampler.bind(0);
        // The colour atlas goes to unit one. A frame with no pictures still
        // binds what it has, so the sampler is never left pointing at nothing:
        // a sampler with no texture is undefined behaviour, not a black texel.
        match self.colour_texture.as_ref().or(self.atlas_texture.as_ref()) {
            Some(texture) => texture.bind_to(1),
            None => return Ok(PassReport::default()),
        }
        self.atlas_sampler.bind(1);
        unsafe { gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, instances as i32) };
        Ok(PassReport { draw_calls: 1, drawn: instances })
    }

    /// Send the atlas rows that changed to the texture.
    ///
    /// The atlas is four megabytes; uploading all of it whenever a glyph was
    /// added is a frame's worth of bandwidth for a few hundred bytes, and every
    /// size change would pay it again. So only the rows that changed go up.
    fn upload_atlas(&mut self, atlas: &AtlasUpload<'_>, colour: bool) -> Result<(), GlError> {
        let side = atlas.size;
        if side == 0 {
            return Err(GlError::Gl("the glyph atlas has no size".to_owned()));
        }
        let format = if colour { Format::Rgba } else { Format::Gray };
        let channels = usize::from(atlas.channels.max(1));
        // The texture follows the atlas's size: a reset atlas is the same size,
        // and a size that changed is a texture that cannot hold the masks.
        let slot = if colour { &mut self.colour_texture } else { &mut self.atlas_texture };
        let needs_texture = match slot.as_ref() {
            Some(texture) => texture.size() != [side, side],
            None => true,
        };
        if needs_texture {
            *slot = Some(Texture::new(&self.gl, side, side, format)?);
            let unit = if colour { 1 } else { 0 };
            self.atlas_sampler.bind(unit);
            if let Some(texture) = slot.as_ref() {
                texture.bind_to(unit);
            }
        }

        let Some(ref rows) = atlas.dirty else {
            return Ok(());
        };
        if rows.start >= rows.end || rows.end > side {
            return Ok(());
        }
        let start = rows.start as usize * side as usize * channels;
        let end = rows.end as usize * side as usize * channels;
        let Some(data) = atlas.pixels.get(start..end) else {
            return Err(GlError::Gl(format!(
                "the atlas has {} texels, not {end}",
                atlas.pixels.len()
            )));
        };
        let rect = Rect { x: 0, y: rows.start, width: side, height: rows.end - rows.start };
        match slot.as_mut() {
            Some(texture) => texture.upload(rect, data),
            None => Ok(()),
        }
    }

    /// Send the sprite records, whole the first time and by range after.
    fn upload_sprites(&mut self, cells: &Cells, upload: &Range<usize>) -> Result<(), GlError> {
        let sprites = cells.sprites();
        if self.sprite_bytes != sprites.len() {
            // A new grid shape is a new buffer: the records are at new places,
            // and a partial write into the old buffer would leave the rest of
            // the screen where it was.
            self.text_buffer.upload(sprites);
            self.sprite_bytes = sprites.len();
            return Ok(());
        }
        if upload.start >= upload.end || upload.end > sprites.len() {
            return Ok(());
        }
        self.text_buffer.upload_at(upload.start, &sprites[upload.clone()])
    }

    /// The bell's flash: the surface's own triangle, in the flash colour.
    ///
    /// The same program as the surface, because the flash is the surface:
    /// one colour over the whole viewport, drawn after the text so it washes
    /// what the user is reading rather than being covered by it.
    fn bell(
        &self,
        gl: &glow::Context,
        colour: [f32; 4],
        alpha: f32,
        uniforms: &Uniforms,
    ) -> PassReport {
        self.surface.bind();
        self.surface.apply(uniforms);
        self.surface.set_vec4("uColor", [colour[0], colour[1], colour[2], colour[3] * alpha]);
        self.empty_array.bind();
        unsafe { gl.draw_arrays(glow::TRIANGLES, 0, 3) };
        PassReport { draw_calls: 1, drawn: 1 }
    }

    /// The cursor: one quad, filled or hollow.
    fn cursor(
        &self,
        gl: &glow::Context,
        cursor: &crate::renderer::generic::cursor::Cursor,
        uniforms: &Uniforms,
    ) -> PassReport {
        self.cursor.bind();
        self.cursor.apply(uniforms);
        self.cursor.set_vec4("uRect", cursor.rect);
        self.cursor.set_vec4("uColor", cursor.colour);
        self.cursor.set_float("uHollow", if cursor.hollow { 1.0 } else { 0.0 });
        self.cursor.set_vec2("uEdge", cursor.edge);
        self.empty_array.bind();
        unsafe { gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4) };
        PassReport { draw_calls: 1, drawn: 1 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::size::{CellMetrics, SizeInfo};

    /// The uniforms a frame is drawn with come from the same size the grid was
    /// laid out with, so a cell of one size and a projection of another cannot
    /// reach the GPU.
    #[test]
    fn the_uniforms_follow_the_options() {
        let options = Options {
            width: 1000,
            height: 2000,
            scale: 2.0,
            cell: CellMetrics { width: 10.0, height: 20.0 },
            scroll_offset_px: 0.0,
        };
        let size = SizeInfo::new(options.width, options.height, options.cell);

        let from_options = shaders::uniforms_for(&Attributes { size, ..Attributes::default() });

        assert_eq!(from_options.cell_size, [10.0, 20.0]);
        assert_eq!(from_options.projection, size.projection());
    }
}
