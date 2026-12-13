//! Which face covers which codepoint.
//!
//! Inspired by: github.com/ghostty-org/ghostty — `src/font/CodepointMap.zig`.
//! Adapted for Drosh — dev.drosh.
//!
//! Changes: Ghostty keys the map by presentation as well, so `❤` and `❤️` can
//! resolve to different faces. That arrives with the emoji work; this map
//! answers per codepoint.
//!
//! ## Why cache the miss
//!
//! The answer for a codepoint does not change until the faces do. Walking the
//! fallback list for a character no face has — a control picture, a private
//! use codepoint, a script nobody installed — is a walk per cell per frame.
//! A screen full of boxes would be a screen that re-searches for every box.

use std::collections::HashMap;

use super::FaceId;

/// How many answers are remembered before the map starts over.
///
/// A terminal session touches a few hundred codepoints; four thousand leaves
/// room for a chatty program and still bounds the memory a frame can grow.
const MAX_ENTRIES: usize = 4096;

/// The remembered answer per codepoint: the face that covers it, or `None`
/// when no face does.
#[derive(Debug, Default)]
pub struct CodepointMap {
    answers: HashMap<u32, Option<FaceId>>,
}

impl CodepointMap {
    /// An empty map: every question is a search.
    pub fn new() -> Self {
        Self::default()
    }

    /// What was remembered for [codepoint], or `None` when it was never asked.
    ///
    /// The outer `Option` is "not asked yet"; the inner one is "asked, and no
    /// face has it".
    pub fn get(&self, codepoint: u32) -> Option<Option<FaceId>> {
        self.answers.get(&codepoint).copied()
    }

    /// Remember an answer.
    pub fn insert(&mut self, codepoint: u32, face: Option<FaceId>) {
        if self.answers.len() >= MAX_ENTRIES {
            self.answers.clear();
        }
        self.answers.insert(codepoint, face);
    }

    /// How many codepoints have been answered.
    pub fn len(&self) -> usize {
        self.answers.len()
    }

    /// Whether nothing has been asked yet.
    pub fn is_empty(&self) -> bool {
        self.answers.is_empty()
    }

    /// Forget every answer. Called when the faces change: a new face means a
    /// new set of glyph ids, and the old answers are about the old faces.
    pub fn clear(&mut self) {
        self.answers.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_remembered_with_its_codepoint() {
        let mut map = CodepointMap::new();
        assert_eq!(map.get(u32::from('A')), None, "nothing is known yet");

        map.insert(u32::from('A'), Some(2));

        assert_eq!(map.get(u32::from('A')), Some(Some(2)));
        assert_eq!(map.get(u32::from('B')), None);
    }

    #[test]
    fn a_miss_is_an_answer_too() {
        let mut map = CodepointMap::new();
        map.insert(0x10_FF00, None);

        assert_eq!(
            map.get(0x10_FF00),
            Some(None),
            "no face has it, and that is worth knowing"
        );
    }

    #[test]
    fn the_map_does_not_grow_without_a_limit() {
        let mut map = CodepointMap::new();
        for codepoint in 0..(MAX_ENTRIES as u32 + 10) {
            map.insert(codepoint, Some(1));
        }
        assert!(map.len() <= MAX_ENTRIES);
    }
}
