//! The shaping run cache: a run's glyphs, remembered across frames.
//!
//! Ported from `android/terminal/.../font/TextAtlas.kt`'s run cache and from
//! `font/mod.rs::shape_cached`, with Ghostty's `src/font/shaper/Cache.zig` as
//! the shape of the thing.
//!
//! ## Why a cache with a cap
//!
//! A terminal draws the same lines every frame — a prompt, a path, a command —
//! and shaping is the most expensive thing the renderer does per glyph. But the
//! set of runs is unbounded: `ls` in a large directory is thousands of distinct
//! rows, and a cache keyed on text would grow with how long the app runs. So the
//! cache keeps the runs that were used most recently and drops the rest, which
//! is the same trade Ghostty makes.

use std::collections::HashMap;

use crate::font::ShapedGlyph;

/// What a run's glyphs depend on.
///
/// The text and the size are the whole input to the shaper, and two runs with
/// the same text at the same size shape identically — including the ligatures,
/// which are the font's decision and not the caller's. The size is kept as its
/// bit pattern so the key can be hashed: two sizes that differ by one float step
/// are two runs, and that is correct.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RunKey {
    /// The run's text.
    pub text: String,
    /// The size the run is shaped at, as `f32::to_bits`.
    pub size_bits: u32,
}

impl RunKey {
    /// A key for `text` at `size_px`.
    pub fn new(text: impl Into<String>, size_px: f32) -> Self {
        Self { text: text.into(), size_bits: size_px.to_bits() }
    }
}

/// A shaped run: its glyphs and how wide they are together.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapedRun {
    /// The glyphs, in order.
    pub glyphs: Vec<ShapedGlyph>,
    /// The run's width, in pixels: where the last glyph's pen ends.
    pub width: f32,
}

impl ShapedRun {
    /// A run from the shaper's glyphs.
    ///
    /// The width is the last glyph's offset plus its advance, not the sum of the
    /// advances: a glyph may carry a negative offset, and the pen's final
    /// position is what the run occupies.
    pub fn from_glyphs(glyphs: Vec<ShapedGlyph>) -> Self {
        let width = glyphs
            .last()
            .map(|glyph| glyph.offset + glyph.advance)
            .unwrap_or(0.0);
        Self { glyphs, width }
    }

    /// One glyph per cell, the run's width split evenly.
    ///
    /// The fallback when no font is installed: a frame still draws its text at
    /// the right advance rather than collapsing to nothing.
    pub fn empty(cells: u32, advance: f32) -> Self {
        Self {
            glyphs: Vec::new(),
            width: cells as f32 * advance,
        }
    }
}

/// A bounded cache of shaped runs, least recently used first out.
#[derive(Debug)]
pub struct RunCache {
    cap: usize,
    /// The time-step of the last use, for the recency order.
    tick: u64,
    entries: HashMap<RunKey, (ShapedRun, u64)>,
}

impl RunCache {
    /// A cache that holds at most `cap` runs.
    pub fn new(cap: usize) -> Self {
        Self { cap: cap.max(1), tick: 0, entries: HashMap::new() }
    }

    /// How many runs are held.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the cache holds nothing.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Drop every run. Called when the font or the cell size changes.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.tick = 0;
    }

    /// The run for `key`, if it is held. Counts as a use.
    pub fn get(&mut self, key: &RunKey) -> Option<&ShapedRun> {
        self.tick += 1;
        let tick = self.tick;
        let (run, used) = self.entries.get_mut(key)?;
        *used = tick;
        Some(run)
    }

    /// The run for `key`, shaping it with `shape` when it is not held.
    ///
    /// `shape` is called only on a miss, so a caller can count calls to prove
    /// the cache works without a font.
    pub fn get_or_shape(
        &mut self,
        key: RunKey,
        shape: impl FnOnce(&RunKey) -> Vec<ShapedGlyph>,
    ) -> &ShapedRun {
        self.tick += 1;
        let tick = self.tick;
        if !self.entries.contains_key(&key) {
            let run = ShapedRun::from_glyphs(shape(&key));
            if self.entries.len() >= self.cap {
                self.evict();
            }
            self.entries.insert(key.clone(), (run, tick));
        } else if let Some((_, used)) = self.entries.get_mut(&key) {
            *used = tick;
        }
        &self.entries[&key].0
    }

    /// Drop the least recently used run.
    ///
    /// A linear scan, on purpose: the cap is a few hundred, an eviction happens
    /// once per miss past the cap, and an intrusive list in a `HashMap` costs
    /// more code than it saves here.
    fn evict(&mut self) {
        let oldest = self
            .entries
            .iter()
            .min_by_key(|(_, (_, used))| *used)
            .map(|(key, _)| key.clone());
        if let Some(key) = oldest {
            self.entries.remove(&key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glyph(offset: f32, advance: f32) -> ShapedGlyph {
        ShapedGlyph { glyph_id: 1, cluster: 0, offset, advance }
    }

    #[test]
    fn the_same_key_is_shaped_once() {
        let mut cache = RunCache::new(8);
        let mut shapes = 0;
        let key = RunKey::new("->", 30.0);

        let first = cache.get_or_shape(key.clone(), |_| {
            shapes += 1;
            vec![glyph(0.0, 10.0)]
        });
        assert_eq!(first.width, 10.0);

        let second = cache.get_or_shape(key, |_| {
            shapes += 1;
            vec![glyph(0.0, 10.0)]
        });
        assert_eq!(second.width, 10.0);
        assert_eq!(shapes, 1);
    }

    #[test]
    fn a_different_size_is_a_different_run() {
        let mut cache = RunCache::new(8);
        let mut shapes = 0;

        cache.get_or_shape(RunKey::new("=>", 30.0), |_| {
            shapes += 1;
            vec![glyph(0.0, 10.0)]
        });
        cache.get_or_shape(RunKey::new("=>", 32.0), |_| {
            shapes += 1;
            vec![glyph(0.0, 11.0)]
        });

        assert_eq!(shapes, 2);
        assert_eq!(cache.len(), 2);
    }

    #[test]
    fn a_run_is_as_wide_as_its_last_glyph_ends() {
        let mut cache = RunCache::new(8);
        let run = cache.get_or_shape(RunKey::new("ab", 30.0), |_| {
            vec![glyph(0.0, 10.0), glyph(-1.0, 10.0)]
        });

        // The second glyph's pen starts at 10 and pulls back one pixel.
        assert_eq!(run.width, 9.0);
    }

    #[test]
    fn the_cache_drops_the_least_recently_used_run() {
        let mut cache = RunCache::new(2);
        let shape = |_: &RunKey| vec![glyph(0.0, 10.0)];
        cache.get_or_shape(RunKey::new("aa", 30.0), shape);
        cache.get_or_shape(RunKey::new("bb", 30.0), shape);

        // Touch "aa" so "bb" becomes the oldest.
        assert!(cache.get(&RunKey::new("aa", 30.0)).is_some());
        cache.get_or_shape(RunKey::new("cc", 30.0), shape);

        assert_eq!(cache.len(), 2);
        assert!(cache.get(&RunKey::new("aa", 30.0)).is_some());
        assert!(cache.get(&RunKey::new("cc", 30.0)).is_some());
        assert!(cache.get(&RunKey::new("bb", 30.0)).is_none());
    }

    #[test]
    fn clearing_forgets_every_run() {
        let mut cache = RunCache::new(8);
        cache.get_or_shape(RunKey::new("aa", 30.0), |_| vec![glyph(0.0, 10.0)]);
        cache.clear();

        assert!(cache.is_empty());
    }

    #[test]
    fn a_run_with_no_glyphs_is_a_zero_width() {
        let run = ShapedRun::from_glyphs(Vec::new());

        assert_eq!(run.width, 0.0);
        assert!(run.glyphs.is_empty());
    }
}
