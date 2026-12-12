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
//! | cursor | drawn: one quad, filled or hollow |
//! | text | refused: there is no glyph atlas to sample yet |
//! | colour glyphs | nothing: the colour atlas is not ported yet |
//! | pictures | nothing: the program's textures are not ported yet |
//! | bell | nothing: the flash colour is the app's, and the renderer's state has |
//! |  | only its strength |
//!
//! A pass that cannot draw says so where it can: the text pass refuses, because a
//! frame of glyphs drawn from an unbound texture is a picture that looks like a
//! bug in the font. The rest draw nothing, which is what a backend without the
//! program for them does.
//!
//! ## Why the buffers are one per pass
//!
//! A vertex array is the description of a record's layout, and two passes read two
//! different records: a background is 20 bytes and a sprite is 24. One array for
//! both would have to be rebuilt whenever the pass changed, which is once per
//! frame and once per row in the middle of one.

use glow::HasContext as _;

use super::buffer::{Buffer, VertexArray};
use super::device::GlError;
use super::pipeline::Pipeline;
use super::shaders::{self, Attributes, Uniforms};
use crate::renderer::backend::{Options, Pass, PassReport};
use crate::renderer::cells::{Cells, BACKGROUND_BYTES};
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
    /// The background records, as the GPU reads them.
    background_buffer: Buffer,
    /// The background record's layout.
    background_array: VertexArray,
    /// A vertex array with no attributes, for the passes that generate their
    /// vertices from `gl_VertexID`.
    empty_array: VertexArray,
    /// How many background bytes the buffer holds, so an unchanged grid is not
    /// uploaded again.
    background_bytes: usize,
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

        let empty_array = VertexArray::new(gl)?;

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
            background_buffer,
            background_array,
            empty_array,
            background_bytes: 0,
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
            Pass::Surface { colour } => Ok(self.surface(gl, colour, &uniforms)),
            Pass::Backgrounds { cells, damage } => self.backgrounds(gl, cells, damage, &uniforms),
            Pass::Cursor { cursor } => Ok(self.cursor(gl, cursor, &uniforms)),
            Pass::Text { cells, .. } => {
                // The sprite buffer has nowhere to go: a texture needs the atlas's
                // masks, and the rasteriser that makes them is the next piece of
                // work. Refusing names it rather than drawing last frame's glyphs.
                if cells.sprite_count() == 0 {
                    Ok(PassReport::default())
                } else {
                    Err(GlError::Gl(
                        "the glyph atlas is not wired into the GL passes yet".to_owned(),
                    ))
                }
            }
            // The programs for these exist; the data to draw them does not yet.
            Pass::ColorGlyphs | Pass::Images { .. } | Pass::Bell { .. } => Ok(PassReport::default()),
        }
    }

    /// The values one frame shares: the projection and the cell's size.
    fn uniforms(&self, options: Options) -> Uniforms {
        let size = SizeInfo::new(options.width, options.height, options.cell);
        shaders::uniforms_for(&Attributes { size, ..Attributes::default() })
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
        self.cursor.set_float("uEdge", cursor.edge);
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
        };
        let size = SizeInfo::new(options.width, options.height, options.cell);

        let from_options = shaders::uniforms_for(&Attributes { size, ..Attributes::default() });

        assert_eq!(from_options.cell_size, [10.0, 20.0]);
        assert_eq!(from_options.projection, size.projection());
    }
}
