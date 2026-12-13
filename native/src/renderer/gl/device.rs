//! The GL backend: the context, the window surface, and the driver's answers.
//!
//! Ghostty splits this the same way — `OpenGL.zig` owns the context and
//! `opengl/Device.zig` the shared device — and the reason is the same: one place
//! knows the GPU, and the drawing code asks it for state instead of calling a
//! driver function directly.
//!
//! ## The lifecycle
//!
//! ```text
//! GlBackend::new(config)        // once: display, config, context
//!   attach(window)              // per surface: window surface, make current
//!     present()                 // per frame: swap
//!   detach()                    // surface gone: context stays
//! ```
//!
//! A surface can come and go many times during a session — the keyboard opening
//! is one — and the context outliving them is what keeps the atlas and the
//! pipelines from being rebuilt on every one.

use std::ffi::c_void;
use std::fmt;
use std::sync::Arc;

use glow::HasContext as _;
use khronos_egl as egl;

use super::config::GlConfig;
use super::egl::Egl;
use super::passes::Passes;
use super::target::GlTarget;
use crate::renderer::backend::{Backend, Options, Pass, PassReport};

/// What went wrong while bringing up GL.
///
/// Each EGL failure carries the name of the call that refused, because a black
/// screen is otherwise a guessing game: "eglCreateWindowSurface failed with
/// BAD_NATIVE_WINDOW" names the problem, "EGL failed" does not.
#[derive(Debug)]
pub enum GlError {
    /// `libEGL.so` could not be loaded, or is older than EGL 1.4.
    Load,
    /// The device has no default display.
    Display,
    /// No config matched the request: no ES3 window surface on this GPU.
    Config,
    /// An EGL call refused, and this is which one.
    Egl(egl::Error, &'static str),
    /// The surface could not be made, and this is why.
    Surface(&'static str),
    /// A GL call refused, and this is what it said. Always a message the
    /// driver wrote: a shader's compile log, a link log, or a name it does not
    /// have.
    Gl(String),
}

impl fmt::Display for GlError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Load => write!(formatter, "libEGL.so could not be loaded, or is older than 1.4"),
            Self::Display => write!(formatter, "the device has no EGL display"),
            Self::Config => write!(formatter, "no EGL config for an OpenGL ES 3 window surface"),
            Self::Egl(error, call) => write!(formatter, "{call} failed: {error:?}"),
            Self::Surface(reason) => write!(formatter, "the window surface could not be made: {reason}"),
            Self::Gl(message) => write!(formatter, "{message}"),
        }
    }
}

impl std::error::Error for GlError {}

/// What the driver says about itself.
///
/// Logged once at startup. When a device draws nothing, these three strings are
/// the first thing to ask for: they name the GPU, the driver version and the GL
/// version the driver actually gave, which is often not the one that was asked
/// for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriverInfo {
    /// `GL_VERSION`.
    pub version: String,
    /// `GL_RENDERER`.
    pub renderer: String,
    /// `GL_VENDOR`.
    pub vendor: String,
}

impl DriverInfo {
    /// Ask the driver for its three strings.
    fn read(gl: &glow::Context) -> Self {
        // `glGetString` is unsafe because the pointer it returns is the
        // driver's; `get_parameter_string` copies it into a `String` before
        // this function returns.
        unsafe {
            Self {
                version: gl.get_parameter_string(glow::VERSION),
                renderer: gl.get_parameter_string(glow::RENDERER),
                vendor: gl.get_parameter_string(glow::VENDOR),
            }
        }
    }
}

/// The OpenGL ES backend the renderer draws through.
pub struct GlBackend {
    egl: Egl,
    // Shared with every pipeline, buffer and texture: each of them has to delete
    // its own name in `Drop`, which needs the function table to outlive this
    // struct. One table, many owners.
    //
    // Made on the first `attach`, not in `new`: glow asks the driver for
    // `GL_VERSION` while it builds the table, and that answer is null until a
    // context is current — glow asserts on it, and the assert ends the process.
    gl: Option<Arc<glow::Context>>,
    // Asked for once, on the first attach: `glGetString` answers only while a
    // context is current, and a context made without a surface is not.
    driver: Option<DriverInfo>,
    target: Option<GlTarget>,
    options: Options,
    /// The programs and buffers, made on the first draw with a current context.
    passes: Option<Passes>,
}

// SAFETY: a backend is moved once, from the thread that made it to the render
// thread, and only before any GL call: the context is created not-current and is
// made current on the thread that draws. After the move exactly one thread touches
// it. `khronos-egl`'s `Display` is a raw pointer and so is not `Send` on its own,
// which is the only reason this impl exists.
unsafe impl Send for GlBackend {}

impl GlBackend {
    /// Bring up EGL and a GLES context, with no surface yet.
    ///
    /// Creating the context before a surface exists is deliberate: the window
    /// can be torn down and rebuilt (a rotation, a keyboard) without touching
    /// the context, the shaders or the atlas.
    pub fn new(config: GlConfig) -> Result<Self, GlError> {
        if !config.is_drawable() {
            return Err(GlError::Config);
        }
        let egl = Egl::new(config)?;
        // Neither the table nor the driver strings are asked here: the context
        // exists but is not current until a window is attached, and `glGetString`
        // answers null without one — which asserts inside glow and ends the
        // process. `attach` makes the table and reads the three strings once
        // there is a surface to be current with.
        Ok(Self { egl, gl: None, driver: None, target: None, options: Options::default(), passes: None })
    }

    /// Create the window surface and make it current.
    ///
    /// # Safety
    ///
    /// `window` must be an `ANativeWindow` from the caller's `Surface`, and it
    /// must stay alive until [`GlBackend::detach`] or a later `attach`.
    pub unsafe fn attach(&mut self, window: *mut c_void) -> Result<(), GlError> {
        self.detach();
        let target = unsafe { self.egl.create_target(window) }?;
        let (width, height) = target.size();
        self.options = Options { width, height, ..self.options };
        self.target = Some(target);
        // `create_target` made the context current, so this is the first
        // moment the GL table can be built and the driver can name itself.
        // Both are done once per context, not once per surface: a keyboard
        // opening is not a new GPU.
        if self.gl.is_none() {
            let gl = unsafe { glow::Context::from_loader_function(|name| self.egl.proc_address(name)) };
            self.gl = Some(Arc::new(gl));
        }
        if self.driver.is_none() {
            if let Some(gl) = self.gl.as_ref() {
                let driver = DriverInfo::read(gl);
                log::info!(
                    "drosh-native: GL up: {} / {} / {}",
                    driver.version,
                    driver.renderer,
                    driver.vendor
                );
                self.driver = Some(driver);
            }
        }
        Ok(())
    }

    /// Let go of the window surface. The context and everything drawn from it
    /// stay alive.
    pub fn detach(&mut self) {
        if let Some(target) = self.target.take() {
            self.egl.destroy_target(target);
        }
    }

    /// The GL function table, for the pipelines. `None` until a window is
    /// attached, because the table needs a current context to be built.
    pub fn gl(&self) -> Option<&glow::Context> {
        self.gl.as_deref()
    }

    /// The GL function table as the GPU objects hold it.
    ///
    /// A pipeline, a buffer or a texture deletes itself when it is dropped, and
    /// that has to work after the backend is gone: the renderer's own handles go
    /// before the context in a shutdown, but not always.
    pub fn gl_handle(&self) -> Option<Arc<glow::Context>> {
        self.gl.clone()
    }

    /// What the driver said about itself, once a window has been attached.
    pub fn driver(&self) -> Option<&DriverInfo> {
        self.driver.as_ref()
    }

    /// The size of the surface currently attached, or the last one asked for.
    pub fn options(&self) -> Options {
        self.options
    }
}

impl Backend for GlBackend {
    type Error = GlError;

    /// Record the new size.
    ///
    /// The window surface follows its `ANativeWindow`; there is nothing to
    /// recreate here. What the renderer needs the size for is the projection and
    /// the grid, and that is what is kept.
    fn resize(&mut self, options: Options) -> Result<(), Self::Error> {
        self.options = options;
        Ok(())
    }

    /// Show what was drawn.
    ///
    /// With no surface attached this does nothing: a frame drawn into a surface
    /// that has gone away is not a frame, and swapping one is the "wiped to the
    /// clear colour" bug this whole design exists to avoid.
    fn present(&mut self) -> Result<(), Self::Error> {
        match self.target.as_ref() {
            Some(target) => self.egl.swap(target),
            None => Ok(()),
        }
    }

    /// Draw one pass with the programs and buffers the context made.
    ///
    /// With no surface attached this draws nothing: a pass drawn into a window
    /// that has gone is not a frame, and the swap that would follow it is the
    /// "wiped to the clear colour" bug this design exists to avoid.
    fn draw(&mut self, pass: Pass<'_>) -> Result<PassReport, Self::Error> {
        if self.target.is_none() {
            return Ok(PassReport::default());
        }
        // The programs need a current context, so they are made on the first
        // frame that has a surface rather than with the backend.
        let gl = match self.gl.as_ref() {
            Some(gl) => gl,
            None => return Err(GlError::Gl("no GL context: nothing has been attached".into())),
        };
        if self.passes.is_none() {
            self.passes = Some(Passes::new(gl)?);
        }

        let (width, height) = (self.options.width, self.options.height);
        unsafe { gl.viewport(0, 0, width as i32, height as i32) };

        let options = self.options;
        match self.passes.as_mut() {
            Some(passes) => passes.draw(gl, options, pass),
            // Just made it; the branch above guarantees it.
            None => Ok(PassReport::default()),
        }
    }
}

impl Drop for GlBackend {
    fn drop(&mut self) {
        self.detach();
    }
}
