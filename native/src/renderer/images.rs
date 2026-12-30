//! The pictures a program drew, as the renderer draws them.
//!
//! The session hands the pictures over in one flat buffer — the app's own wire
//! format, the same one Kotlin reads — and this turns it into the draw list and
//! the textures the backend needs. The pixels arrive only once per image
//! generation; a frame that moves a picture carries where it is and nothing
//! else.
//!
//! Nothing here touches the engine: the whole file is tested on a host.

use std::collections::HashMap;
use std::sync::Arc;

use super::backend::ImageLayer;
use super::size::CellMetrics;

/// One picture's pixels, RGBA, one tightly packed row after another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageTexture {
    /// The picture's width in pixels.
    pub width: u32,
    /// The picture's height in pixels.
    pub height: u32,
    /// `width * height * 4` bytes of RGBA.
    pub pixels: Vec<u8>,
}

/// One picture placed on the surface.
#[derive(Debug, Clone)]
pub struct ImageDraw {
    /// The engine's id, for the backend's texture cache.
    pub id: u32,
    /// The generation of the pixels: a new one means upload again.
    pub generation: u64,
    /// Under the backgrounds, under the text, or over the text.
    pub layer: ImageLayer,
    /// The order inside a layer: higher is later, and so on top.
    pub z: i32,
    /// The destination rectangle on the surface, in pixels.
    pub rect: [f32; 4],
    /// The part of the picture to show, `u`, `v`, `width`, `height`, each a
    /// fraction `0.0`..`1.0`.
    pub source: [f32; 4],
    /// The pixels.
    pub texture: Arc<ImageTexture>,
}

/// The pictures of the last frame: what to draw and what it is drawn from.
#[derive(Debug, Clone, Default)]
pub struct ImageStore {
    textures: HashMap<(u32, u64), Arc<ImageTexture>>,
    draws: Vec<ImageDraw>,
    /// What was drawn last frame, to tell a frame that moved a picture from
    /// one that only repainted the same picture.
    keys: Vec<ImageKey>,
}

/// The part of a picture that decides what the frame looks like.
type ImageKey = (u32, u64, u8, i32, [f32; 4], [f32; 4]);

impl ImageStore {
    /// Read one wire buffer, as the session wrote it.
    ///
    /// The format: a count, then per picture its id, generation, layer, z, cell
    /// and offset, its size in pixels, the source rectangle in picture pixels,
    /// the pixel format, the byte length, and — only when the pixels are new —
    /// the pixels themselves.
    ///
    /// A buffer that is empty or cut short leaves the last frame's pictures in
    /// place: a torn read is not a reason to make a picture vanish.
    /// Answers true when the pictures on screen changed, so the frame has to
    /// be drawn again.
    pub fn update(&mut self, bytes: &[u8], cell: CellMetrics) -> bool {
        self.update_clipped(bytes, cell, None, 0.0)
    }

    /// Like [`ImageStore::update`], but clips each picture to the surface.
    pub fn update_clipped(
        &mut self,
        bytes: &[u8],
        cell: CellMetrics,
        surface: Option<(u32, u32)>,
        scroll_offset_px: f32,
    ) -> bool {
        let mut at = 0usize;
        let Some(count) = read_u32(bytes, &mut at) else {
            return false;
        };
        let mut draws: Vec<ImageDraw> = Vec::new();
        let mut parsed: Vec<Parsed> = Vec::new();
        for _ in 0..count {
            let Some(p) = Parsed::read(bytes, &mut at) else {
                return false;
            };
            parsed.push(p);
        }

        let live: std::collections::HashSet<(u32, u64)> = parsed
            .iter()
            .map(|p| (p.id, p.generation))
            .collect();
        for p in parsed {
            // The pixels: uploaded the first time a generation is seen.
            let texture = match self.textures.get(&(p.id, p.generation)).cloned() {
                Some(texture) => texture,
                None => {
                    let Some(pixels) = p.pixels else {
                        continue;
                    };
                    if p.image_width == 0 || p.image_height == 0 || p.width == 0 || p.height == 0 {
                        continue;
                    }
                    let texture = Arc::new(ImageTexture {
                        width: p.image_width,
                        height: p.image_height,
                        pixels,
                    });
                    self.textures.insert((p.id, p.generation), Arc::clone(&texture));
                    texture
                }
            };

            let image_w = texture.width.max(1) as f32;
            let image_h = texture.height.max(1) as f32;
            let x = p.col as f32 * cell.width + p.offset_x as f32;
            let y = p.row as f32 * cell.height + p.offset_y as f32;
            let w = p.width as f32;
            let h = p.height as f32;
            let mut rect = [x, y, w, h];
            let mut source = [
                p.src_x as f32 / image_w,
                p.src_y as f32 / image_h,
                p.src_width as f32 / image_w,
                p.src_height as f32 / image_h,
            ];
            if let Some((sw, sh)) = surface {
                if sw == 0 || sh == 0 || w <= 0.0 || h <= 0.0 {
                    continue;
                }
                // Source pixels are clamped to their own image rectangle too.
                let rect_w = p.src_width as f32;
                let rect_h = p.src_height as f32;
                // The shader shifts the picture down by scroll_offset_px, so
                // clip the shifted interval while keeping rect in content
                // coordinates; storing shifted coordinates would double-shift.
                let left = x.max(0.0).min(sw as f32);
                let top = (y + scroll_offset_px).max(0.0).min(sh as f32) - scroll_offset_px;
                let right = (x + w).min(sw as f32).max(0.0);
                let bottom = (y + h + scroll_offset_px).min(sh as f32).max(0.0) - scroll_offset_px;
                if right <= left || bottom <= top {
                    continue;
                }
                let fw = (right - left) / w;
                let fh = (bottom - top) / h;
                rect = [left, top, right - left, bottom - top];
                if rect_w > 0.0 && rect_h > 0.0 {
                    let frac_u = (left - x) / w;
                    let frac_v = (top - y) / h;
                    source = [
                        (p.src_x as f32 + frac_u * rect_w) / image_w,
                        (p.src_y as f32 + frac_v * rect_h) / image_h,
                        rect_w * fw / image_w,
                        rect_h * fh / image_h,
                    ];
                }
            }
            draws.push(ImageDraw {
                id: p.id,
                generation: p.generation,
                layer: match p.layer {
                    0 => ImageLayer::BelowBackground,
                    1 => ImageLayer::BelowText,
                    _ => ImageLayer::AboveText,
                },
                z: p.z,
                rect,
                source,
                texture,
            });
        }
        // Keep textures only for images still referenced by the frame. Old
        // generations otherwise lived forever, one allocation per kitty redraw.
        self.textures.retain(|key, _| live.contains(key));
        draws.sort_by_key(|image| (image.layer.rank(), image.z));
        let keys: Vec<ImageKey> = draws
            .iter()
            .map(|image| {
                (
                    image.id,
                    image.generation,
                    image.layer.rank(),
                    image.z,
                    image.rect,
                    image.source,
                )
            })
            .collect();
        let changed = keys != self.keys;
        self.keys = keys;
        self.draws = draws;
        changed
    }

    /// The pictures in paint order: layer first, then z.
    pub fn draws(&self) -> &[ImageDraw] {
        &self.draws
    }

    /// True when there is nothing to draw.
    pub fn is_empty(&self) -> bool {
        self.draws.is_empty()
    }
}

impl ImageLayer {
    /// Where the layer sits, low to high.
    pub fn rank(self) -> u8 {
        match self {
            Self::BelowBackground => 0,
            Self::BelowText => 1,
            Self::AboveText => 2,
        }
    }
}

/// One picture's wire record, before the pixels are resolved.
struct Parsed {
    id: u32,
    generation: u64,
    layer: u32,
    z: i32,
    col: i32,
    row: i32,
    offset_x: u32,
    offset_y: u32,
    width: u32,
    height: u32,
    src_x: u32,
    src_y: u32,
    src_width: u32,
    src_height: u32,
    image_width: u32,
    image_height: u32,
    pixels: Option<Vec<u8>>,
}

impl Parsed {
    fn read(bytes: &[u8], at: &mut usize) -> Option<Self> {
        let id = read_u32(bytes, at)?;
        let generation = read_u64(bytes, at)?;
        let layer = read_u32(bytes, at)?;
        let z = read_u32(bytes, at)? as i32;
        let col = read_u32(bytes, at)? as i32;
        let row = read_u32(bytes, at)? as i32;
        let offset_x = read_u32(bytes, at)?;
        let offset_y = read_u32(bytes, at)?;
        let width = read_u32(bytes, at)?;
        let height = read_u32(bytes, at)?;
        let src_x = read_u32(bytes, at)?;
        let src_y = read_u32(bytes, at)?;
        let src_width = read_u32(bytes, at)?;
        let src_height = read_u32(bytes, at)?;
        let format = read_u32(bytes, at)?;
        let data_len = read_u32(bytes, at)? as usize;
        let image_width = read_u32(bytes, at)?;
        let image_height = read_u32(bytes, at)?;
        let has_pixels = read_u8(bytes, at)? != 0;
        let pixels = if has_pixels {
            if *at + data_len > bytes.len() {
                return None;
            }
            let raw = &bytes[*at..*at + data_len];
            *at += data_len;
            // The GPU wants RGBA; an RGB picture gets its alpha filled in here.
            // The length must match the picture's own pixel count: a short or
            // overlong payload would otherwise be unpacked into a texture of
            // the wrong shape, or read past its logical end.
            let pixels = image_width as usize * image_height as usize;
            if pixels == 0 {
                return None;
            }
            let rgba = match format {
                0 if raw.len() == pixels * 3 => {
                    let mut out = Vec::with_capacity(pixels * 4);
                    for px in raw.chunks_exact(3) {
                        out.extend_from_slice(&[px[0], px[1], px[2], 0xff]);
                    }
                    out
                }
                1 if raw.len() == pixels * 4 => raw.to_vec(),
                _ => return None,
            };
            Some(rgba)
        } else {
            None
        };
        Some(Self {
            id,
            generation,
            layer,
            z,
            col,
            row,
            offset_x,
            offset_y,
            width,
            height,
            src_x,
            src_y,
            src_width,
            src_height,
            image_width,
            image_height,
            pixels,
        })
    }
}

fn read_u32(bytes: &[u8], at: &mut usize) -> Option<u32> {
    let end = at.checked_add(4)?;
    let slice = bytes.get(*at..end)?;
    *at = end;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_u64(bytes: &[u8], at: &mut usize) -> Option<u64> {
    let end = at.checked_add(8)?;
    let slice = bytes.get(*at..end)?;
    *at = end;
    let mut raw = [0u8; 8];
    raw.copy_from_slice(slice);
    Some(u64::from_le_bytes(raw))
}

fn read_u8(bytes: &[u8], at: &mut usize) -> Option<u8> {
    let value = *bytes.get(*at)?;
    *at += 1;
    Some(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::wire::{push_i32, push_u32, push_u64, push_u8};

    fn cell() -> CellMetrics {
        CellMetrics { width: 10.0, height: 20.0 }
    }

    /// One picture in the wire format: 2x2 RGBA, placed at cell (2, 3) with an
    /// offset of (1, 5).
    fn frame(pixels: bool) -> Vec<u8> {
        let mut body: Vec<u8> = Vec::new();
        push_u32(&mut body, 7); // id
        push_u64(&mut body, 42); // generation
        push_u32(&mut body, 2); // layer: above text
        push_i32(&mut body, 9); // z
        push_i32(&mut body, 2); // col
        push_i32(&mut body, 3); // row
        push_u32(&mut body, 1); // offset x
        push_u32(&mut body, 5); // offset y
        push_u32(&mut body, 20); // width px
        push_u32(&mut body, 40); // height px
        push_u32(&mut body, 0); // src x
        push_u32(&mut body, 0); // src y
        push_u32(&mut body, 2); // src w
        push_u32(&mut body, 2); // src h
        push_u32(&mut body, 1); // format RGBA
        push_u32(&mut body, if pixels { 16 } else { 0 });
        push_u32(&mut body, 2); // image width
        push_u32(&mut body, 2); // image height
        push_u8(&mut body, if pixels { 1 } else { 0 });
        if pixels {
            for value in 0..16u8 {
                body.push(value);
            }
        }
        let mut out: Vec<u8> = Vec::new();
        push_u32(&mut out, 1);
        out.extend_from_slice(&body);
        out
    }

    #[test]
    fn a_picture_lands_at_its_cell_and_offset() {
        let mut store = ImageStore::default();
        store.update(&frame(true), cell());

        let draws = store.draws();
        assert_eq!(draws.len(), 1);
        // x = 2 * 10 + 1, y = 3 * 20 + 5
        assert_eq!(draws[0].rect, [21.0, 65.0, 20.0, 40.0]);
        assert_eq!(draws[0].source, [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(draws[0].texture.pixels.len(), 16);
    }

    #[test]
    fn the_pixels_are_not_sent_twice_and_the_texture_survives() {
        let mut store = ImageStore::default();
        store.update(&frame(true), cell());
        let first = Arc::clone(&store.draws()[0].texture);

        // The next frame moves the same generation and carries no pixels.
        let mut moved = frame(false);
        // col becomes 4: the bytes sit after the count and the id/generation.
        moved[4 + 4 + 8 + 4 + 4..4 + 4 + 8 + 4 + 4 + 4]
            .copy_from_slice(&4u32.to_le_bytes());
        store.update(&moved, cell());

        let draws = store.draws();
        assert_eq!(draws.len(), 1);
        assert_eq!(draws[0].rect[0], 4.0 * 10.0 + 1.0);
        assert!(Arc::ptr_eq(&first, &draws[0].texture));
    }

    #[test]
    fn rgb_pixels_gain_an_opaque_alpha() {
        let mut body: Vec<u8> = Vec::new();
        push_u32(&mut body, 1);
        push_u64(&mut body, 1);
        push_u32(&mut body, 0); // layer: below backgrounds
        push_i32(&mut body, 0);
        push_u32(&mut body, 0); // col
        push_u32(&mut body, 0); // row
        push_u32(&mut body, 0); // offset x
        push_u32(&mut body, 0); // offset y
        push_u32(&mut body, 1); // width px
        push_u32(&mut body, 1); // height px
        for _ in 0..4 {
            push_u32(&mut body, 1); // source x, y, w, h
        }
        push_u32(&mut body, 0); // format RGB
        push_u32(&mut body, 3);
        push_u32(&mut body, 1);
        push_u32(&mut body, 1);
        push_u8(&mut body, 1);
        body.extend_from_slice(&[10, 20, 30]);
        let mut out: Vec<u8> = Vec::new();
        push_u32(&mut out, 1);
        out.extend_from_slice(&body);

        let mut store = ImageStore::default();
        store.update(&out, cell());
        assert_eq!(store.draws()[0].texture.pixels, vec![10, 20, 30, 255]);
    }

    #[test]
    fn an_empty_or_cut_buffer_leaves_the_last_pictures_alone() {
        let mut store = ImageStore::default();
        store.update(&frame(true), cell());
        assert!(!store.is_empty());

        store.update(&[], cell());
        store.update(&frame(true)[..12], cell());
        assert_eq!(store.draws().len(), 1);
    }
}
