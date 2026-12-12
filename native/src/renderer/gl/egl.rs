//! The EGL display, config and context.
//!
//! Ghostty keeps the same three things in `src/renderer/OpenGL.zig`: it binds
//! the API, creates a context with the EGL version it needs, and asks EGL for
//! `eglGetProcAddress` to fill the GL function table. This is that layer.
//!
//! ## Why the library is loaded, not linked
//!
//! `libEGL.so` is on every Android device, but naming it at link time asks
//! pkg-config to find it at build time, and a cross-compiled NDK build has no
//! pkg-config file. Loading it at runtime says the truth — the symbol is looked
//! up when the surface first exists — and it fails with a log line instead of a
//! process that cannot start.
//!
//! ## What is created once and what is created per surface
//!
//! The display, the config and the context are made once and outlive every
//! surface. Only the window surface is created and destroyed as the view comes
//! and goes: a keyboard opening replaces the surface, and if that also replaced
//! the context, the first frame after it would be black while the atlas is
//! rebuilt.

use std::ffi::c_void;

use khronos_egl as egl;

use super::config::GlConfig;
use super::device::GlError;
use super::target::GlTarget;

/// The context, and everything it needs to exist.
pub(super) struct Egl {
    instance: egl::DynamicInstance<egl::EGL1_4>,
    display: egl::Display,
    config: egl::Config,
    context: egl::Context,
}

impl Egl {
    /// Load EGL, choose a config and create the context.
    pub(super) fn new(config: GlConfig) -> Result<Self, GlError> {
        // `EGL1_4` is the floor: Android 8 ships it, and nothing here needs
        // 1.5. Asking for 1.5 makes an older driver refuse a context it could
        // have given.
        let instance = unsafe {
            egl::DynamicInstance::<egl::EGL1_4>::load_required_from_filename("libEGL.so")
        }
        .map_err(|_| GlError::Load)?;

        let display = unsafe { instance.get_display(egl::DEFAULT_DISPLAY) }.ok_or(GlError::Display)?;
        instance
            .initialize(display)
            .map_err(|error| GlError::Egl(error, "eglInitialize"))?;

        let attributes = attributes(config);
        let chosen = instance
            .choose_first_config(display, &attributes)
            .map_err(|error| GlError::Egl(error, "eglChooseConfig"))?
            .ok_or(GlError::Config)?;

        let version = if config.uses_es3() { 3 } else { 2 };
        let context_attributes = [egl::CONTEXT_CLIENT_VERSION, version, egl::NONE];
        let context = instance
            .create_context(display, chosen, None, &context_attributes)
            .map_err(|error| GlError::Egl(error, "eglCreateContext"))?;

        Ok(Self { instance, display, config: chosen, context })
    }

    /// The GL entry point of `name`, or null when the driver has none.
    ///
    /// This is the only loader Android guarantees; `EGL_GLES3_EXTENSION_NAME`
    /// is the same function under another name.
    pub(super) fn proc_address(&self, name: &str) -> *const c_void {
        match self.instance.get_proc_address(name) {
            Some(address) => address as *const c_void,
            None => std::ptr::null(),
        }
    }

    /// Create the window surface and make it current.
    ///
    /// # Safety
    ///
    /// `window` must be an `ANativeWindow` the caller still owns, and it must
    /// stay alive until [`Egl::destroy_target`] is called. Kotlin owns the
    /// `Surface`; this function only borrows the window behind it.
    pub(super) unsafe fn create_target(&self, window: *mut c_void) -> Result<GlTarget, GlError> {
        if window.is_null() {
            return Err(GlError::Surface("the window was null"));
        }
        let surface = unsafe {
            self.instance
                .create_window_surface(self.display, self.config, window, None)
        }
        .map_err(|error| GlError::Egl(error, "eglCreateWindowSurface"))?;

        self.instance
            .make_current(self.display, Some(surface), Some(surface), Some(self.context))
            .map_err(|error| GlError::Egl(error, "eglMakeCurrent"))?;

        // One frame per display refresh. The render loop decides *when* to draw;
        // this decides how often the picture may reach the screen, so a loop that
        // draws faster than the panel does not spin the GPU hot.
        self.instance
            .swap_interval(self.display, 1)
            .map_err(|error| GlError::Egl(error, "eglSwapInterval"))?;

        let width = self
            .instance
            .query_surface(self.display, surface, egl::WIDTH)
            .map_err(|error| GlError::Egl(error, "eglQuerySurface(WIDTH)"))?;
        let height = self
            .instance
            .query_surface(self.display, surface, egl::HEIGHT)
            .map_err(|error| GlError::Egl(error, "eglQuerySurface(HEIGHT)"))?;

        Ok(GlTarget::new(surface, width.max(0) as u32, height.max(0) as u32))
    }

    /// Post the surface's back buffer to the window.
    pub(super) fn swap(&self, target: &GlTarget) -> Result<(), GlError> {
        self.instance
            .swap_buffers(self.display, target.surface())
            .map_err(|error| GlError::Egl(error, "eglSwapBuffers"))
    }

    /// Let go of the window surface, keeping the context.
    ///
    /// The context is released from the thread first: a surface destroyed while
    /// it is current is a driver-dependent mess, and the order costs one call.
    pub(super) fn destroy_target(&self, target: GlTarget) {
        let _ = self.instance.make_current(self.display, None, None, None);
        let _ = self.instance.destroy_surface(self.display, target.surface());
    }
}

impl Drop for Egl {
    fn drop(&mut self) {
        let _ = self.instance.make_current(self.display, None, None, None);
        let _ = self.instance.destroy_context(self.display, self.context);
        let _ = self.instance.terminate(self.display);
    }
}

/// The attribute list `eglChooseConfig` is asked with.
///
/// The values come from [`GlConfig`]; the constants are EGL's. Kept as one
/// function so the list and the config cannot drift: a size the config describes
/// and the list does not request is a surface that silently lacks it — which for
/// alpha means a transparent terminal drawn opaque, the one failure this config
/// exists to prevent.
fn attributes(config: GlConfig) -> [i32; 17] {
    [
        egl::SURFACE_TYPE,
        egl::WINDOW_BIT,
        egl::RENDERABLE_TYPE,
        // ES3, not ES2: the shaders are `#version 300 es`.
        egl::OPENGL_ES3_BIT,
        egl::RED_SIZE,
        i32::from(config.red),
        egl::GREEN_SIZE,
        i32::from(config.green),
        egl::BLUE_SIZE,
        i32::from(config.blue),
        egl::ALPHA_SIZE,
        i32::from(config.alpha),
        egl::DEPTH_SIZE,
        i32::from(config.depth),
        egl::STENCIL_SIZE,
        i32::from(config.stencil),
        egl::NONE,
    ]
}

/// These run only in an Android test build: `egl.rs` is not compiled on the
/// host, where the EGL constants do not exist. [`super::config`]'s tests cover
/// the same decision without them.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_attribute_list_asks_for_es3_and_ends_with_none() {
        let attributes = attributes(GlConfig::terminal());

        assert_eq!(attributes[3], egl::OPENGL_ES3_BIT);
        assert_eq!(attributes[1], egl::WINDOW_BIT);
        assert_eq!(attributes[16], egl::NONE, "an attribute list must terminate");
    }

    #[test]
    fn every_size_the_config_describes_is_requested() {
        let attributes = attributes(GlConfig { red: 5, green: 6, blue: 5, alpha: 8, ..GlConfig::terminal() });

        assert_eq!(attributes[5], 5);
        assert_eq!(attributes[7], 6);
        assert_eq!(attributes[9], 5);
        // The alpha channel is the one a missing entry breaks without a visible
        // error: the surface still exists, it just cannot be transparent.
        assert_eq!(attributes[11], 8);
        assert_eq!(attributes[13], 0, "no depth buffer");
        assert_eq!(attributes[15], 0, "no stencil buffer");
    }
}
