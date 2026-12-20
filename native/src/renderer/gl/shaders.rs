//! The GLSL, and the uniforms one frame sets on it.
//!
//! Ported from `android/terminal/.../render/Shaders.kt`. The bodies are moved
//! verbatim: the picture they draw is the one that ships today, and a rewrite of
//! a shader is a change of what the screen looks like, which is not what this
//! task is for.
//!
//! ## Why the text lives in `.glsl` files
//!
//! A shader is a program with its own language and its own rules, and the editor
//! that knows those rules does not know Rust strings. One file per stage also
//! makes the pairing obvious: `cell_text.v.glsl` is the vertex half of the glyph
//! pass and `cell_text.f.glsl` is its fragment half, and neither can drift into
//! the other's pass without moving files.
//!
//! ## Why `#version` is not in the files
//!
//! `#version` must be the first line of the program, and the shared helpers in
//! `common.glsl` have to come after it and before the stage's own code. GLSL ES
//! 3.0 has no `#include`, so the assembly happens here: [`assemble`] puts the
//! version line and the helpers in front of the stage. A file that carried its
//! own `#version` would make that order impossible.
//!
//! ## Why the uniforms have names
//!
//! [`ProgramSource::uniforms`] lists the uniforms a pass cannot draw without.
//! `Pipeline::new` asks the linked program for each one and refuses to start when
//! one is missing, so a renamed uniform is a log line at startup rather than a
//! picture drawn with a zero in it.

use crate::renderer::size::SizeInfo;

/// The line every assembled program starts with.
const VERSION: &str = "#version 300 es\n";

/// Helpers both vertex stages use; see the file for why they are shared.
pub const COMMON: &str = include_str!("../shaders/glsl/common.glsl");

/// The full-screen triangle, for the clear and the surface colour.
pub const FULL_SCREEN_VERTEX: &str = include_str!("../shaders/glsl/full_screen.v.glsl");
/// A flat colour over the whole surface.
pub const BG_COLOR_FRAGMENT: &str = include_str!("../shaders/glsl/bg_color.f.glsl");

/// One cell's background and its decoration rules.
pub const CELL_BG_VERTEX: &str = include_str!("../shaders/glsl/cell_bg.v.glsl");
/// The same cell's rules, drawn in its own quad.
pub const CELL_BG_FRAGMENT: &str = include_str!("../shaders/glsl/cell_bg.f.glsl");

/// One glyph, fitted to the cell or cells it owns.
pub const CELL_TEXT_VERTEX: &str = include_str!("../shaders/glsl/cell_text.v.glsl");
/// Coverage from the atlas, tinted by the cell's colour.
pub const CELL_TEXT_FRAGMENT: &str = include_str!("../shaders/glsl/cell_text.f.glsl");

/// A picture a program drew, in surface pixels.
pub const IMAGE_VERTEX: &str = include_str!("../shaders/glsl/image.v.glsl");
/// The picture's own texture, sampled.
pub const IMAGE_FRAGMENT: &str = include_str!("../shaders/glsl/image.f.glsl");

/// The cursor, as one quad in cell units.
pub const CURSOR_VERTEX: &str = include_str!("../shaders/glsl/cursor.v.glsl");
/// The cursor, filled or hollow.
pub const CURSOR_FRAGMENT: &str = include_str!("../shaders/glsl/cursor.f.glsl");

/// One pass's two stages and the uniforms it cannot draw without.
#[derive(Debug, Clone, Copy)]
pub struct ProgramSource {
    /// The pass's name, for a compile or link failure's log line.
    pub name: &'static str,
    /// The vertex stage's body, without `#version`.
    pub vertex: &'static str,
    /// The fragment stage's body, without `#version`.
    pub fragment: &'static str,
    /// The uniforms the pass reads. A missing one is a startup error.
    pub uniforms: &'static [&'static str],
}

/// The surface's colour, over the whole surface.
pub const FULL_SCREEN: ProgramSource = ProgramSource {
    name: "full screen",
    vertex: FULL_SCREEN_VERTEX,
    fragment: BG_COLOR_FRAGMENT,
    uniforms: &["uColor"],
};

/// The cell backgrounds and their decoration rules.
pub const CELL_BG: ProgramSource = ProgramSource {
    name: "cell background",
    vertex: CELL_BG_VERTEX,
    fragment: CELL_BG_FRAGMENT,
    uniforms: &["uProjection", "uCellSize"],
};

/// The glyphs, from the grayscale atlas.
pub const CELL_TEXT: ProgramSource = ProgramSource {
    name: "cell text",
    vertex: CELL_TEXT_VERTEX,
    fragment: CELL_TEXT_FRAGMENT,
    uniforms: &[
        "uProjection",
        "uCellSize",
        "uAtlasSize",
        "uColourAtlasSize",
        "uAtlasScale",
        "uAtlas",
        "uColorAtlas",
        "uBlinkAlpha",
    ],
};

/// The pictures a program drew.
pub const IMAGE: ProgramSource = ProgramSource {
    name: "image",
    vertex: IMAGE_VERTEX,
    fragment: IMAGE_FRAGMENT,
    uniforms: &["uProjection", "uTexture"],
};

/// The cursor.
pub const CURSOR: ProgramSource = ProgramSource {
    name: "cursor",
    vertex: CURSOR_VERTEX,
    fragment: CURSOR_FRAGMENT,
    uniforms: &["uProjection", "uCellSize", "uRect", "uColor", "uHollow", "uEdge"],
};

/// A stage's source, ready to compile: the version line, the shared helpers, and
/// then the stage.
pub fn assemble(stage: &str) -> String {
    format!("{VERSION}{COMMON}\n{stage}")
}

/// What one frame tells the shaders about itself.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Attributes {
    /// The surface and the cell in it.
    pub size: SizeInfo,
    /// The grayscale atlas's side, in texels.
    pub atlas_px: u32,
    /// The colour atlas's side, in texels. Zero when nothing is drawn from it.
    pub colour_atlas_px: u32,
    /// How much larger the masks were rasterised than the font is.
    pub atlas_scale: f32,
    /// How much of its colour a blinking glyph keeps this frame.
    pub blink_alpha: f32,
}

impl Default for Attributes {
    fn default() -> Self {
        Self {
            size: SizeInfo::default(),
            atlas_px: 0,
            colour_atlas_px: 0,
            atlas_scale: 1.0,
            blink_alpha: 1.0,
        }
    }
}

/// The `uniform` values one frame sets, in the form the GL calls take.
///
/// This is a value, not a call: the numbers a frame is drawn with can be checked
/// on a machine with no GPU, which is the only way this half of the renderer is
/// tested at all.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Uniforms {
    /// `clip = xy + zw * pixel`.
    pub projection: [f32; 4],
    /// The cell's size, in pixels.
    pub cell_size: [f32; 2],
    /// The atlas's size, in texels.
    pub atlas_size: [f32; 2],
    /// The colour atlas's size, in texels.
    pub colour_atlas_size: [f32; 2],
    /// How much larger the masks were rasterised than the font is.
    pub atlas_scale: f32,
    /// How much of its colour a blinking glyph keeps this frame.
    pub blink_alpha: f32,
}

impl Default for Uniforms {
    fn default() -> Self {
        uniforms_for(&Attributes::default())
    }
}

/// Turn a frame's description into the uniform values it draws with.
///
/// Every value is derived: the cell's size comes from the one place that owns
/// it, and the projection from the same, so a frame cannot be drawn with a cell
/// of one size and a projection of another.
pub fn uniforms_for(attributes: &Attributes) -> Uniforms {
    let size = attributes.size;
    Uniforms {
        projection: size.projection(),
        cell_size: [size.step_x(), size.step_y()],
        atlas_size: [attributes.atlas_px as f32; 2],
        colour_atlas_size: [attributes.colour_atlas_px as f32; 2],
        atlas_scale: attributes.atlas_scale,
        blink_alpha: attributes.blink_alpha,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::size::CellMetrics;

    fn size() -> SizeInfo {
        SizeInfo::new(1080, 2400, CellMetrics { width: 12.0, height: 24.0 })
    }

    #[test]
    fn the_cell_size_comes_from_the_one_place_that_owns_it() {
        let uniforms = uniforms_for(&Attributes { size: size(), ..Attributes::default() });

        assert_eq!(uniforms.cell_size, [12.0, 24.0]);
    }

    #[test]
    fn the_projection_is_the_surface_s_own() {
        let with_scroll = SizeInfo { scroll_offset_px: 10.0, ..size() };
        let uniforms = uniforms_for(&Attributes { size: with_scroll, ..Attributes::default() });

        assert_eq!(uniforms.projection, with_scroll.projection());
        // Clip x runs -1..1 across the surface's width, and nothing scales it.
        assert_eq!(uniforms.projection[2], 2.0 / 1080.0);
        // The sub-row shift moves the grid down, not the whole picture up.
        assert!(uniforms.projection[1] < 1.0);
    }

    #[test]
    fn the_atlas_size_is_in_texels_and_the_scale_is_the_rasteriser_s() {
        let uniforms = uniforms_for(&Attributes {
            size: size(),
            atlas_px: 2048,
            colour_atlas_px: 1024,
            atlas_scale: 2.0,
            blink_alpha: 0.0,
        });

        assert_eq!(uniforms.atlas_size, [2048.0, 2048.0]);
        // The colour atlas is its own side, and the shader needs both: a texel
        // of a 1024 atlas is not a texel of a 2048 one.
        assert_eq!(uniforms.colour_atlas_size, [1024.0, 1024.0]);
        assert_eq!(uniforms.atlas_scale, 2.0);
        // The dark half of the blink dims a blinking glyph to nothing.
        assert_eq!(uniforms.blink_alpha, 0.0);
    }

    #[test]
    fn a_frame_with_no_surface_has_no_grid_to_draw() {
        let uniforms = uniforms_for(&Attributes::default());

        // A one-pixel square: clip space runs -1..1 over it, and the grid is
        // never drawn larger than the surface it was given.
        assert_eq!(uniforms.projection, [-1.0, 1.0, 2.0, -2.0]);
        assert_eq!(uniforms.cell_size, [1.0, 1.0]);
        assert_eq!(uniforms.atlas_scale, 1.0);
        assert_eq!(uniforms.blink_alpha, 1.0);
    }

    /// Every uniform a pass says it needs must be named in one of its stages.
    ///
    /// This is the check a device cannot do for us: a compiled program with a
    /// renamed uniform reports nothing — it draws with a zero — and the picture
    /// on the screen is the only warning. Reading the text is enough to catch it.
    #[test]
    fn every_uniform_a_pass_needs_is_declared_by_its_stages() {
        for program in [FULL_SCREEN, CELL_BG, CELL_TEXT, IMAGE, CURSOR] {
            let source = format!("{}\n{}", program.vertex, program.fragment);
            for uniform in program.uniforms {
                assert!(
                    source.contains(uniform),
                    "{}: {uniform} is required but neither stage declares it",
                    program.name
                );
            }
        }
    }

    /// An assembled program has exactly one `#version`, first, and no stage
    /// carries its own.
    #[test]
    fn the_version_line_comes_from_the_assembly_and_nowhere_else() {
        for source in [
            FULL_SCREEN_VERTEX,
            BG_COLOR_FRAGMENT,
            CELL_BG_VERTEX,
            CELL_BG_FRAGMENT,
            CELL_TEXT_VERTEX,
            CELL_TEXT_FRAGMENT,
            IMAGE_VERTEX,
            IMAGE_FRAGMENT,
            CURSOR_VERTEX,
            CURSOR_FRAGMENT,
        ] {
            assert!(!source.contains("#version"), "a stage must not carry its own #version");
        }

        let assembled = assemble(CELL_BG_VERTEX);
        assert!(assembled.starts_with("#version 300 es\n"));
        assert_eq!(assembled.matches("#version").count(), 1);
        // The helpers are before the stage that uses them.
        assert!(assembled.find("drosh_grid_row").unwrap() < assembled.find("void main").unwrap());
    }

    /// A fragment stage must say what precision its floats are, because a
    /// fragment shader has no default one and a shader without it does not
    /// compile.
    #[test]
    fn every_fragment_stage_declares_its_float_precision() {
        for source in [
            BG_COLOR_FRAGMENT,
            CELL_BG_FRAGMENT,
            CELL_TEXT_FRAGMENT,
            IMAGE_FRAGMENT,
            CURSOR_FRAGMENT,
        ] {
            assert!(source.contains("precision mediump float;"), "a fragment stage needs a precision");
        }
    }
}
