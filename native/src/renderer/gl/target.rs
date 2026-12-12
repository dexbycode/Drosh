//! The window surface, and the size EGL actually gave it.
//!
//! A `Surface` on the Kotlin side can report 0×0 before the view is laid out,
//! and a grid built from that is a grid of no cells — which resizes the session
//! and throws its contents away. EGL knows the real size, so the renderer asks
//! it and treats the caller's size as a fallback.

use khronos_egl as egl;

/// One window surface, and the size it was created at.
pub(super) struct GlTarget {
    surface: egl::Surface,
    width: u32,
    height: u32,
}

impl GlTarget {
    /// A target for `surface`, drawn at `width` by `height` pixels.
    pub(super) fn new(surface: egl::Surface, width: u32, height: u32) -> Self {
        Self { surface, width, height }
    }

    /// The surface handle, for the calls that need it.
    pub(super) fn surface(&self) -> egl::Surface {
        self.surface
    }

    /// The surface's width, in pixels.
    pub(super) fn width(&self) -> u32 {
        self.width
    }

    /// The surface's height, in pixels.
    pub(super) fn height(&self) -> u32 {
        self.height
    }

    /// The surface's size, in pixels.
    pub(super) fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }
}
