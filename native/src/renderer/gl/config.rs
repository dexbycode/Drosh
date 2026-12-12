//! What the GL context asks for.
//!
//! The numbers live here, away from EGL, so the choice can be checked on a
//! build machine that has no GPU. `egl.rs` turns this into an attribute list;
//! this file only decides.
//!
//! ## Why these values
//!
//! - **OpenGL ES 3.0.** The shaders are `#version 300 es` and the renderer
//!   draws with instanced arrays. A GLES 2 context compiles neither, so every
//!   frame would fail and the surface would stay black. Android 8 (API 26, this
//!   app's floor) guarantees ES 3.0.
//! - **Alpha 8.** The terminal can sit over a picture. Without an alpha channel
//!   in the surface there is nothing for the picture to show through.
//! - **No depth, no stencil.** The terminal draws its own background in painter's
//!   order; a depth buffer would only cost memory and bandwidth.

/// The surface and context the renderer asks EGL for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GlConfig {
    /// Bits of red in the colour buffer.
    pub red: u8,
    /// Bits of green in the colour buffer.
    pub green: u8,
    /// Bits of blue in the colour buffer.
    pub blue: u8,
    /// Bits of alpha. Zero means an opaque surface.
    pub alpha: u8,
    /// Bits of depth. Zero means no depth buffer.
    pub depth: u8,
    /// Bits of stencil. Zero means no stencil buffer.
    pub stencil: u8,
    /// The major version of OpenGL ES.
    pub es_major: u8,
    /// The minor version of OpenGL ES.
    pub es_minor: u8,
    /// Whether the surface is drawn over something else.
    ///
    /// Kept beside `alpha` because the two can disagree, and a surface that
    /// says it is transparent but has no alpha channel shows as black where it
    /// should show the picture behind it — a bug that looks like a rendering
    /// failure and is really a config mistake.
    pub transparent: bool,
}

impl GlConfig {
    /// The config the terminal draws with: ES 3.0, RGBA8, no depth or stencil.
    pub fn terminal() -> Self {
        Self {
            red: 8,
            green: 8,
            blue: 8,
            alpha: 8,
            depth: 0,
            stencil: 0,
            es_major: 3,
            es_minor: 0,
            transparent: true,
        }
    }

    /// The same config with the alpha channel turned on or off.
    ///
    /// Turning transparency off drops the alpha channel with it: an alpha
    /// channel nothing writes is memory spent on a surface that still composites
    /// as if it were transparent.
    pub fn with_transparent(mut self, transparent: bool) -> Self {
        self.transparent = transparent;
        self.alpha = if transparent { 8 } else { 0 };
        self
    }

    /// Whether this asks for OpenGL ES 3 or newer.
    pub fn uses_es3(&self) -> bool {
        (self.es_major, self.es_minor) >= (3, 0)
    }

    /// Whether the surface has an alpha channel to draw transparency into.
    pub fn has_alpha(&self) -> bool {
        self.alpha > 0
    }

    /// Whether the config is self-consistent: transparency needs an alpha
    /// channel, and ES 1.x is not a version this renderer can draw with.
    pub fn is_drawable(&self) -> bool {
        self.uses_es3() && (!self.transparent || self.has_alpha()) && self.red > 0 && self.green > 0 && self.blue > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_terminal_asks_for_es3_with_an_alpha_channel() {
        let config = GlConfig::terminal();

        assert!(config.uses_es3());
        assert_eq!(config.es_major, 3);
        assert_eq!(config.alpha, 8);
        assert_eq!(config.depth, 0, "a terminal has no depth buffer");
        assert_eq!(config.stencil, 0);
        assert!(config.transparent);
        assert!(config.is_drawable());
    }

    #[test]
    fn turning_transparency_off_drops_the_alpha_channel() {
        let opaque = GlConfig::terminal().with_transparent(false);

        assert!(!opaque.transparent);
        assert_eq!(opaque.alpha, 0);
        assert!(!opaque.has_alpha());
        assert!(opaque.is_drawable());
    }

    #[test]
    fn a_transparent_surface_without_alpha_is_not_drawable() {
        // The one combination that looks like a renderer bug and is a config
        // mistake: transparent, but nowhere to put the transparency.
        let broken = GlConfig { alpha: 0, transparent: true, ..GlConfig::terminal() };

        assert!(!broken.is_drawable());
    }

    #[test]
    fn an_es2_config_is_not_drawable() {
        // The shaders are `#version 300 es`; an ES 2 context compiles none of
        // them, so asking for one is asking for a black screen.
        let es2 = GlConfig { es_major: 2, ..GlConfig::terminal() };

        assert!(!es2.uses_es3());
        assert!(!es2.is_drawable());
    }
}
