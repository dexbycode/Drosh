//! A linked program and the uniforms it was asked for.
//!
//! Ghostty's `src/renderer/opengl/...` builds its pipelines the same way: compile
//! both stages, link, ask the program for the uniforms it must have, and keep
//! the locations so a frame sets numbers rather than looking up names.
//!
//! ## Why a failure is loud
//!
//! A shader that does not compile and a uniform that was renamed both end as a
//! black screen, and the difference between them is a log line. Every failure
//! here names the pass, the stage and the driver's own text — that text is the
//! only thing that says *which* line of GLSL was wrong.

use std::fmt;
use std::sync::Arc;

use glow::HasContext as _;

use super::device::GlError;
use super::shaders::{self, ProgramSource, Uniforms};

/// One linked program.
///
/// The context is held, not borrowed, because a program has to be deleted on the
/// thread that made it, and that thread is not the one that decides when the
/// renderer is done with it. The handle is an [`Arc`] so the program can be
/// dropped after the backend that made it.
pub struct Pipeline {
    gl: Arc<glow::Context>,
    program: glow::Program,
    /// The uniforms the pass required, with their locations.
    uniforms: Vec<(&'static str, glow::UniformLocation)>,
}

impl Pipeline {
    /// Compile both stages, link them, and look up the pass's uniforms.
    ///
    /// The stages are assembled here — version line, shared helpers, stage — so a
    /// pass's file stays a body and the order GLSL requires is made in one place.
    pub fn new(gl: &Arc<glow::Context>, source: &ProgramSource) -> Result<Self, GlError> {
        let vertex = compile(gl, glow::VERTEX_SHADER, source, source.vertex, "vertex")?;
        let fragment = match compile(gl, glow::FRAGMENT_SHADER, source, source.fragment, "fragment") {
            Ok(shader) => shader,
            Err(error) => {
                // The vertex stage compiled; it still has to be released, or a
                // driver on a long session collects one leaked shader per
                // failed frame.
                unsafe { gl.delete_shader(vertex) };
                return Err(error);
            }
        };

        let program = link(gl, vertex, fragment, source)?;

        let mut uniforms = Vec::with_capacity(source.uniforms.len());
        for name in source.uniforms {
            match unsafe { gl.get_uniform_location(program, name) } {
                Some(location) => uniforms.push((*name, location)),
                None => {
                    unsafe { gl.delete_program(program) };
                    return Err(GlError::Gl(format!(
                        "{}: the program has no uniform {name}",
                        source.name
                    )));
                }
            }
        }

        Ok(Self { gl: Arc::clone(gl), program, uniforms })
    }

    /// Make this program the one the next draw uses.
    pub fn bind(&self) {
        unsafe { self.gl.use_program(Some(self.program)) };
    }

    /// The program's GL name, for the code that draws with it directly.
    pub fn program(&self) -> glow::Program {
        self.program
    }

    /// The location of a uniform the pass required, or `None` for one it does
    /// not have.
    pub fn uniform(&self, name: &str) -> Option<&glow::UniformLocation> {
        self.uniforms.iter().find(|(existing, _)| *existing == name).map(|(_, location)| location)
    }

    /// Set the values one frame shares across the passes that read them.
    ///
    /// Only what the program actually declares is set: the background pass has
    /// no atlas, and asking a driver for a location it did not give is a GL
    /// error in the middle of a frame, which is exactly the kind of noise this
    /// design keeps out of the drawing code.
    pub fn apply(&self, uniforms: &Uniforms) {
        unsafe {
            if let Some(at) = self.uniform("uProjection") {
                self.gl.uniform_4_f32_slice(Some(at), &uniforms.projection);
            }
            if let Some(at) = self.uniform("uCellSize") {
                self.gl.uniform_2_f32_slice(Some(at), &uniforms.cell_size);
            }
            if let Some(at) = self.uniform("uAtlasSize") {
                self.gl.uniform_2_f32_slice(Some(at), &uniforms.atlas_size);
            }
            if let Some(at) = self.uniform("uColourAtlasSize") {
                self.gl.uniform_2_f32_slice(Some(at), &uniforms.colour_atlas_size);
            }
            if let Some(at) = self.uniform("uAtlasScale") {
                self.gl.uniform_1_f32(Some(at), uniforms.atlas_scale);
            }
            if let Some(at) = self.uniform("uBlinkAlpha") {
                self.gl.uniform_1_f32(Some(at), uniforms.blink_alpha);
            }
            // One sampler unit for every texture in the renderer: the atlas and a
            // picture are never sampled in the same draw. The colour atlas is the
            // exception — the text pass samples both — so it takes unit one.
            for name in ["uAtlas", "uTexture"] {
                if let Some(at) = self.uniform(name) {
                    self.gl.uniform_1_i32(Some(at), 0);
                }
            }
            if let Some(at) = self.uniform("uColorAtlas") {
                self.gl.uniform_1_i32(Some(at), 1);
            }
        }
    }

    /// Set one `vec4` uniform the pass draws with, by name.
    ///
    /// The colour of the cursor and its rectangle are per-draw values, not
    /// per-frame ones, so they are set from the drawing code rather than here.
    pub fn set_vec4(&self, name: &str, value: [f32; 4]) {
        if let Some(at) = self.uniform(name) {
            unsafe { self.gl.uniform_4_f32_slice(Some(at), &value) };
        }
    }

    /// Set one `vec2` uniform the pass draws with, by name.
    pub fn set_vec2(&self, name: &str, value: [f32; 2]) {
        if let Some(at) = self.uniform(name) {
            unsafe { self.gl.uniform_2_f32_slice(Some(at), &value) };
        }
    }

    /// Set one `float` uniform the pass draws with, by name.
    pub fn set_float(&self, name: &str, value: f32) {
        if let Some(at) = self.uniform(name) {
            unsafe { self.gl.uniform_1_f32(Some(at), value) };
        }
    }
}

impl fmt::Debug for Pipeline {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Pipeline")
            .field("program", &self.program)
            .field("uniforms", &self.uniforms.iter().map(|(name, _)| *name).collect::<Vec<_>>())
            .finish()
    }
}

impl Drop for Pipeline {
    fn drop(&mut self) {
        unsafe { self.gl.delete_program(self.program) };
    }
}

/// Compile one stage's assembled source, keeping the driver's log on failure.
fn compile(
    gl: &Arc<glow::Context>,
    stage: u32,
    pass: &ProgramSource,
    body: &str,
    label: &'static str,
) -> Result<glow::Shader, GlError> {
    let source = shaders::assemble(body);
    unsafe {
        let shader = gl
            .create_shader(stage)
            .map_err(|error| GlError::Gl(format!("{}: {label} shader: {error}", pass.name)))?;
        gl.shader_source(shader, &source);
        gl.compile_shader(shader);
        if !gl.get_shader_compile_status(shader) {
            let log = gl.get_shader_info_log(shader);
            gl.delete_shader(shader);
            return Err(GlError::Gl(format!("{}: {label} shader: {log}", pass.name)));
        }
        Ok(shader)
    }
}

/// Attach both stages, link, and release the stages whatever the result.
fn link(
    gl: &Arc<glow::Context>,
    vertex: glow::Shader,
    fragment: glow::Shader,
    pass: &ProgramSource,
) -> Result<glow::Program, GlError> {
    unsafe {
        let program = gl
            .create_program()
            .map_err(|error| GlError::Gl(format!("{}: create program: {error}", pass.name)))?;
        gl.attach_shader(program, vertex);
        gl.attach_shader(program, fragment);
        gl.link_program(program);

        let linked = gl.get_program_link_status(program);
        let log = if linked { String::new() } else { gl.get_program_info_log(program) };

        // The stages have done their job either way: a linked program keeps its
        // own copy, and a failed one wants to be thrown away cleanly.
        gl.detach_shader(program, vertex);
        gl.detach_shader(program, fragment);
        gl.delete_shader(vertex);
        gl.delete_shader(fragment);

        if linked {
            Ok(program)
        } else {
            gl.delete_program(program);
            Err(GlError::Gl(format!("{}: link: {log}", pass.name)))
        }
    }
}
