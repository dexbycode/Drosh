//! The graphics API seam.
//!
//! Ghostty writes its renderer once and binds it to a graphics API with
//! `GenericRenderer(OpenGL)` — one code base, two backends, no `#ifdef` in the
//! drawing code. Rust has no comptime type parameter, so the same seam is a
//! trait: `Renderer<B: Backend>` holds the state, the atlas and the shaper and
//! asks the backend for a surface, a pipeline and a present.
//!
//! ## Why the seam exists at all
//!
//! Android has one graphics API worth targeting, so a trait for a single
//! implementation looks like an abstraction with no customer. It has two. The
//! PNG preview is a second backend — the same cells, the same atlas, drawn to a
//! buffer instead of a surface — and today that path (`renderer/snapshot.rs`)
//! carries its own copy of the cell rules. Two copies are two answers, and the
//! wrong one is invisible until a preview disagrees with the screen. The trait
//! is what makes the second copy unnecessary.

/// The size and scale a backend draws into.
///
/// The pixel size and the display scale travel together because every
/// measurement in the renderer is in device pixels, and a surface that reports
/// one without the other gives cell widths that are right on one phone and half
/// on the next.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Options {
    /// The surface width, in device pixels.
    pub width: u32,
    /// The surface height, in device pixels.
    pub height: u32,
    /// Device pixels per logical pixel. Used for hairlines, not for layout.
    pub scale: f32,
}

impl Default for Options {
    fn default() -> Self {
        Self { width: 0, height: 0, scale: 1.0 }
    }
}

/// A graphics API the renderer can draw through.
///
/// The associated `Error` is the backend's own, because a GL error and a PNG
/// encode error have nothing in common and flattening them into one enum makes
/// the message worse for both. The drawing code only ever asks whether a call
/// succeeded.
pub trait Backend {
    /// What went wrong in this backend.
    type Error;

    /// Take a new surface size. Called on the render thread, never mid-frame.
    fn resize(&mut self, options: Options) -> Result<(), Self::Error>;

    /// Show what was drawn since the last present.
    fn present(&mut self) -> Result<(), Self::Error>;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A backend that draws nothing, so the seam's own rules can be checked
    /// without a GPU. Every other test in the renderer uses this.
    #[derive(Default)]
    struct NullBackend {
        options: Options,
        presents: u32,
    }

    impl NullBackend {
        fn options(&self) -> Options {
            self.options
        }
    }

    impl Backend for NullBackend {
        type Error = std::convert::Infallible;

        fn resize(&mut self, options: Options) -> Result<(), Self::Error> {
            self.options = options;
            Ok(())
        }

        fn present(&mut self) -> Result<(), Self::Error> {
            self.presents += 1;
            Ok(())
        }
    }

    #[test]
    fn a_backend_reports_the_size_it_was_asked_for() {
        let mut backend = NullBackend::default();
        let options = Options { width: 1080, height: 2400, scale: 2.75 };
        backend.resize(options).unwrap();

        assert_eq!(backend.options().width, 1080);
        assert_eq!(backend.options().scale, 2.75);
    }

    #[test]
    fn a_new_size_replaces_the_old_one_rather_than_adding_to_it() {
        let mut backend = NullBackend::default();
        backend.resize(Options { width: 100, height: 100, scale: 1.0 }).unwrap();
        backend.resize(Options { width: 200, height: 50, scale: 3.0 }).unwrap();

        assert_eq!(backend.options(), Options { width: 200, height: 50, scale: 3.0 });
    }
}
