//! One frame, drawn.
//!
//! The sequence is [`Renderer::draw`]'s whole job: build the buffers the changed
//! rows need, then ask the backend for the passes in the one order a terminal
//! can be painted in. Everything that is a *decision* — which rows, which
//! colours, which shape — lives in the files around this one; what is here is the
//! order, and the order is the picture.

use crate::renderer::backend::{Backend, ImageLayer, Pass};
use crate::renderer::cells::{GridSource, SpriteWriter};

use super::{DrawResult, Renderer};

impl<B: Backend> Renderer<B> {
    /// Draw the frame `source` describes, writing its glyphs through `writer`.
    ///
    /// Returns what the frame was made of. The damage is cleared whatever the
    /// result: a row that failed to draw is not a row to draw again forever, and a
    /// backend that failed has already told the caller.
    pub fn draw(
        &mut self,
        source: &impl GridSource,
        writer: &mut impl SpriteWriter,
    ) -> Result<DrawResult, B::Error> {
        let Self { state, cells, damage, rebuild_all, content_dirty, text_dirty, images, backend } = self;

        // The grid and the damage array follow each other: a row that exists in
        // one and not the other is a row drawn from whatever was left in it.
        cells.resize(source);
        damage.resize(cells.rows());

        let rebuild = std::mem::take(rebuild_all);
        let content = std::mem::take(content_dirty) || rebuild;
        // A frame that only moves the picture still draws the text: the glyphs
        // are the same, and they are drawn at the new offset by the projection.
        let text = std::mem::take(text_dirty) || content;

        if damage.is_empty() && !text {
            return Ok(DrawResult::default());
        }

        if !damage.is_empty() {
            cells.build_backgrounds(source, damage);
        }
        // The glyphs are built only when a cell changed: a cursor blinking marks
        // its row for the background pass, and rebuilding the whole row's sprites
        // for a picture that cannot have changed is the walk that made a blink
        // cost a frame.
        if content {
            // A writer that runs out of atlas room makes a new one mid-pass, and
            // the sprites it wrote before that point name rectangles the new
            // atlas does not hold. The pass is then run again from the top: the
            // second one starts from an empty atlas that has room for the glyphs
            // this frame needs, and a second reset can only repeat what the
            // first did.
            for attempt in 0..2 {
                let before = writer.generation();
                cells.build_sprites(damage, writer, rebuild || attempt > 0);
                if writer.generation() == before {
                    break;
                }
            }
        }

        let mut result = DrawResult { rows: damage.count() as u32, ..DrawResult::default() };

        result.add(backend.draw(Pass::Surface { colour: state.surface })?);

        // Ghostty's picture layers, around the passes they belong between.
        result.add(backend.draw(Pass::Images { layer: ImageLayer::BelowBackground, images: images.draws() })?);
        result.add(backend.draw(Pass::Backgrounds { cells, damage })?);
        result.add(backend.draw(Pass::Images { layer: ImageLayer::BelowText, images: images.draws() })?);

        if text {
            let upload = cells.sprite_upload();
            // The atlas the writer filled this frame, taken after the sprites
            // were built: a glyph that was rasterised for this frame is in it.
            let atlas = writer.atlas();
            let colour = writer.colour_atlas();
            let report = backend.draw(Pass::Text {
                cells,
                upload: upload.clone(),
                atlas,
                colour,
            })?;
            result.glyphs = report.drawn;
            result.uploaded_bytes = upload.len();
            result.add(report);
        }

        result.add(backend.draw(Pass::Images { layer: ImageLayer::AboveText, images: images.draws() })?);

        if let Some(cursor) = &state.cursor {
            result.add(backend.draw(Pass::Cursor { cursor })?);
        }
        if state.bell_alpha > 0.0 {
            result.add(backend.draw(Pass::Bell {
                alpha: state.bell_alpha,
                colour: state.bell_colour,
            })?);
        }

        damage.clear();
        Ok(result)
    }
}
