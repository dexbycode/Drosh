//! Vertex and instance buffers, and the arrays that describe them.
//!
//! Ghostty keeps the same pair in `src/renderer/opengl/Buffer.zig`: a buffer is
//! bytes on the GPU, and a vertex array is the description of how those bytes
//! reach the shader. Both are here because the second is meaningless without the
//! first.
//!
//! ## Why the arrays are in this file
//!
//! An attribute description is four calls in the right order with the right
//! buffer bound — six, counting the enable and the instance divisor — and a wrong
//! order is a black screen with no error. [`VertexArray`] owns the whole
//! sequence: the array is bound, the buffer is bound, the pointer is set and the
//! attribute is enabled, in one call. There is no way to describe half an
//! attribute.
//!
//! ## Why `Drop`
//!
//! A GPU buffer is not memory the allocator hands back. A renderer that made a
//! buffer for every resize and never deleted one runs a phone out of video memory
//! in an afternoon, and the failure looks like the driver crashing rather than a
//! leak. Every object here is deleted when it is dropped, which is what makes the
//! renderer's own lifetime enough.

use std::sync::Arc;

use glow::HasContext as _;

use super::device::GlError;

/// The usage hint every buffer here is made with.
///
/// The cell buffers are rebuilt most frames but never read back, which is
/// `DYNAMIC_DRAW`: the driver may keep them somewhere a CPU write is cheap.
const USAGE: u32 = glow::DYNAMIC_DRAW;

/// A buffer of bytes on the GPU.
pub struct Buffer {
    gl: Arc<glow::Context>,
    id: glow::Buffer,
    target: u32,
    bytes: usize,
}

impl Buffer {
    /// Make an empty buffer for `target` (`ARRAY_BUFFER`, usually).
    pub fn new(gl: &Arc<glow::Context>, target: u32) -> Result<Self, GlError> {
        let id = unsafe { gl.create_buffer() }
            .map_err(|error| GlError::Gl(format!("create buffer: {error}")))?;
        unsafe { gl.bind_buffer(target, Some(id)) };
        Ok(Self { gl: Arc::clone(gl), id, target, bytes: 0 })
    }

    /// Make this buffer the one the next draw reads.
    pub fn bind(&self) {
        unsafe { self.gl.bind_buffer(self.target, Some(self.id)) };
    }

    /// Replace the buffer's contents, growing it as needed.
    ///
    /// A whole-buffer write, because the cell buffers are contiguous by
    /// construction: a row's records sit at a fixed place, and the renderer
    /// uploads the range that changed, not a set of rows.
    pub fn upload(&mut self, data: &[u8]) {
        self.bind();
        unsafe { self.gl.buffer_data_u8_slice(self.target, data, USAGE) };
        self.bytes = data.len();
    }

    /// Replace the bytes from `offset`, leaving the rest alone.
    ///
    /// The caller is the one that knows what changed, and this is how a single
    /// row reaches the GPU without the rows around it travelling again.
    pub fn upload_at(&mut self, offset: usize, data: &[u8]) -> Result<(), GlError> {
        if offset + data.len() > self.bytes {
            return Err(GlError::Gl(format!(
                "buffer upload at {offset} of {} bytes into {}",
                data.len(),
                self.bytes
            )));
        }
        self.bind();
        unsafe { self.gl.buffer_sub_data_u8_slice(self.target, offset as i32, data) };
        Ok(())
    }

    /// How many bytes the buffer holds.
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// The buffer's GL name, for a call this wrapper does not cover.
    pub fn id(&self) -> glow::Buffer {
        self.id
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe { self.gl.delete_buffer(self.id) };
    }
}

/// The description of how a buffer's bytes reach the shader.
///
/// One array per pipeline, because the attribute list *is* the pipeline's: the
/// glyph pass reads seven fields of a 24-byte record and the background pass five
/// of a 20-byte one, and a single array cannot describe both.
pub struct VertexArray {
    gl: Arc<glow::Context>,
    id: glow::VertexArray,
}

impl VertexArray {
    /// Make an empty array. Its attributes are set by the calls below.
    pub fn new(gl: &Arc<glow::Context>) -> Result<Self, GlError> {
        let id = unsafe { gl.create_vertex_array() }
            .map_err(|error| GlError::Gl(format!("create vertex array: {error}")))?;
        Ok(Self { gl: Arc::clone(gl), id })
    }

    /// Make this the array the next draw reads.
    pub fn bind(&self) {
        unsafe { self.gl.bind_vertex_array(Some(self.id)) };
    }

    /// Declare an integer attribute: `uvec2`, `ivec2`, `uint`.
    ///
    /// Integer attributes need `glVertexAttribIPointer`. The float form converts
    /// a `UNSIGNED_SHORT` to a float on the way in, so a shader that declares
    /// `in uvec2` reads a number that was never what the record held — a grid
    /// position that turns into its own mantissa.
    ///
    /// The vertex array is bound here and the caller's buffer must already be
    /// bound to `ARRAY_BUFFER`; [`Buffer::bind`] is what does that.
    pub fn integer(&self, index: u32, components: i32, kind: u32, stride: i32, offset: i32) {
        self.bind();
        unsafe {
            self.gl.enable_vertex_attrib_array(index);
            self.gl.vertex_attrib_pointer_i32(index, components, kind, stride, offset);
            self.gl.vertex_attrib_divisor(index, 1);
        }
    }

    /// Declare a float attribute, converted from the record's own type.
    ///
    /// A colour is stored as four bytes and read as four normalized floats: the
    /// record keeps the colour compact and the shader sees `0.0`..`1.0`.
    pub fn float(
        &self,
        index: u32,
        components: i32,
        kind: u32,
        normalized: bool,
        stride: i32,
        offset: i32,
    ) {
        self.bind();
        unsafe {
            self.gl.enable_vertex_attrib_array(index);
            self.gl.vertex_attrib_pointer_f32(index, components, kind, normalized, stride, offset);
            self.gl.vertex_attrib_divisor(index, 1);
        }
    }

    /// Declare a `vec4` attribute of raw floats, for the picture pass's rects.
    pub fn vec4(&self, index: u32, stride: i32, offset: i32) {
        self.float(index, 4, glow::FLOAT, false, stride, offset);
    }

    /// The array's GL name, for a call this wrapper does not cover.
    pub fn id(&self) -> glow::VertexArray {
        self.id
    }
}

impl Drop for VertexArray {
    fn drop(&mut self) {
        unsafe { self.gl.delete_vertex_array(self.id) };
    }
}
