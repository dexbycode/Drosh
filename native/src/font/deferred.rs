//! A face that may not be loaded yet, and the list of them.
//!
//! Inspired by: github.com/ghostty-org/ghostty — `src/font/DeferredFace.zig`
//! and `src/font/Collection.zig`. Adapted for Drosh — dev.drosh.
//!
//! Changes: Ghostty's deferred faces are fontconfig patterns resolved on
//! demand. Here a face is bytes and an index into them, because the files are
//! found by name on Android rather than by a query (see `discovery.rs`).
//!
//! ## Why defer
//!
//! The CJK face Android ships is sixteen megabytes of collection, and a shell
//! session that never prints a Chinese character should not pay for it. A face
//! is parsed when a codepoint first asks for it, and never before.

use super::{FontBook, FontError};

/// The index of a face in a [`Collection`].
///
/// Zero is the primary face: the one the app ships, whose metrics the cell is
/// measured with. Every other id is a fallback, in the order the search walks
/// them.
pub type FaceId = u16;

/// The primary face's id. Its metrics define the cell.
pub const PRIMARY: FaceId = 0;

/// A face, as the bytes that hold it and the index of the face inside them.
///
/// The bytes are owned: a fallback may be read from a file that changes under
/// us, and a face that half-exists is a crash inside a font parser.
#[derive(Clone)]
pub struct DeferredFace {
    bytes: Vec<u8>,
    index: u32,
}

impl DeferredFace {
    /// A face from bytes that are already in memory.
    pub fn new(bytes: impl Into<Vec<u8>>, index: u32) -> Self {
        Self {
            bytes: bytes.into(),
            index,
        }
    }

    /// A face from a borrowed slice, for a file just read.
    pub fn from_slice(bytes: &[u8], index: u32) -> Self {
        Self::new(bytes.to_vec(), index)
    }

    /// The index of this face inside its collection.
    pub fn index(&self) -> u32 {
        self.index
    }

    /// The bytes this face came from.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Parse the face. The bytes are leaked: [`FontBook`] holds two views of
    /// them and uses both for the process's lifetime.
    pub fn load(&self) -> Result<FontBook, FontError> {
        FontBook::load_index(&self.bytes, self.index)
    }
}

impl std::fmt::Debug for DeferredFace {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.debug_struct("DeferredFace")
            .field("bytes", &self.bytes.len())
            .field("index", &self.index)
            .finish()
    }
}

/// One slot of the collection: the face as data, the face once parsed, and
/// whether the parse has been tried.
///
/// `tried` and `loaded` are different facts: a face that failed to parse is
/// tried once and then answered "no", because re-parsing a broken file on every
/// frame is a frame that grows a millisecond at a time.
struct Slot {
    deferred: DeferredFace,
    loaded: Option<FontBook>,
    tried: bool,
}

/// The faces the terminal can draw from, in search order.
///
/// The primary face is the one the app ships and the one the cell is measured
/// with; the fallbacks answer for the codepoints it does not have. Nothing is
/// parsed until it is asked for, so registering a list of faces costs nothing.
pub struct Collection {
    slots: Vec<Slot>,
}

impl Collection {
    /// An empty collection: no face, nothing to draw.
    pub fn new() -> Self {
        Self { slots: Vec::new() }
    }

    /// Replace the primary face, keeping the fallbacks.
    ///
    /// A user who picks another terminal font has not changed their mind about
    /// wanting Chinese on screen, so the list survives the choice.
    pub fn set_primary(&mut self, bytes: &[u8], index: u32) -> Result<(), FontError> {
        let deferred = DeferredFace::from_slice(bytes, index);
        let loaded = deferred.load()?;
        let slot = Slot {
            deferred,
            loaded: Some(loaded),
            tried: true,
        };
        match self.slots.first_mut() {
            Some(first) => *first = slot,
            None => self.slots.push(slot),
        }
        Ok(())
    }

    /// Drop every face.
    pub fn clear(&mut self) {
        self.slots.clear();
    }

    /// Add a fallback face and return its id.
    ///
    /// The bytes are not parsed here: a fallback that no frame needs must not
    /// cost a parse. A face that fails to parse later is simply skipped.
    pub fn add_fallback(&mut self, bytes: impl Into<Vec<u8>>, index: u32) -> FaceId {
        self.slots.push(Slot {
            deferred: DeferredFace::new(bytes, index),
            loaded: None,
            tried: false,
        });
        (self.slots.len() - 1) as FaceId
    }

    /// How many faces are registered, loaded or not.
    pub fn len(&self) -> usize {
        self.slots.len()
    }

    /// Whether no face is registered at all.
    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }

    /// The primary face, when one is set.
    pub fn primary(&self) -> Option<&FontBook> {
        self.slots.first()?.loaded.as_ref()
    }

    /// Whether a face has been asked for yet: parsed, or parsed and found
    /// broken.
    pub fn is_loaded(&self, id: FaceId) -> bool {
        self.slots
            .get(usize::from(id))
            .map(|slot| slot.tried)
            .unwrap_or(false)
    }

    /// One face, parsed on first use.
    ///
    /// A face that does not parse is remembered as loaded-and-absent, so a
    /// broken fallback is not re-parsed on every frame. `None` means "this id
    /// has no usable face", now or ever.
    pub fn face(&mut self, id: FaceId) -> Option<&FontBook> {
        let slot = self.slots.get_mut(usize::from(id))?;
        if !slot.tried {
            slot.tried = true;
            match slot.deferred.load() {
                Ok(book) => slot.loaded = Some(book),
                Err(error) => {
                    log::warn!("drosh-native: fallback face {id} could not load: {error:?}");
                }
            }
        }
        slot.loaded.as_ref()
    }

    /// The data a face was registered with, for a caller that has to re-read it.
    pub fn deferred(&self, id: FaceId) -> Option<&DeferredFace> {
        self.slots.get(usize::from(id)).map(|slot| &slot.deferred)
    }
}

impl Default for Collection {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FONT_BYTES: &[u8] =
        include_bytes!("../../../android/terminal/src/main/res/font/jetbrains_mono_nerd.ttf");

    #[test]
    fn a_collection_keeps_the_primary_face_first() {
        let mut collection = Collection::new();
        collection
            .set_primary(FONT_BYTES, 0)
            .expect("the bundled font must load");
        let fallback = collection.add_fallback(FONT_BYTES.to_vec(), 0);

        assert_eq!(fallback, 1, "a fallback is never the primary's id");
        assert_eq!(collection.len(), 2);
        assert!(collection.primary().is_some());
    }

    #[test]
    fn a_deferred_face_loads_only_when_it_is_asked_for() {
        let mut collection = Collection::new();
        collection.set_primary(FONT_BYTES, 0).unwrap();
        let fallback = collection.add_fallback(FONT_BYTES.to_vec(), 0);

        assert!(!collection.is_loaded(fallback), "adding a face parses nothing");

        assert!(collection.face(fallback).is_some());
        assert!(collection.is_loaded(fallback));
    }

    #[test]
    fn a_face_that_will_not_parse_is_tried_once() {
        let mut collection = Collection::new();
        collection.set_primary(FONT_BYTES, 0).unwrap();
        let broken = collection.add_fallback(b"not a font".to_vec(), 0);

        assert!(collection.face(broken).is_none());
        assert!(
            collection.is_loaded(broken),
            "a failed parse is an answer, not a retry per frame"
        );
    }

    #[test]
    fn a_new_primary_face_keeps_the_fallbacks() {
        let mut collection = Collection::new();
        collection.set_primary(FONT_BYTES, 0).unwrap();
        collection.add_fallback(FONT_BYTES.to_vec(), 0);

        collection.set_primary(FONT_BYTES, 0).unwrap();

        assert_eq!(
            collection.len(),
            2,
            "picking another terminal font does not drop the CJK face"
        );
    }

    #[test]
    fn bytes_that_are_not_a_font_are_refused_as_primary() {
        let mut collection = Collection::new();
        assert!(collection.set_primary(b"not a font", 0).is_err());
        assert!(collection.primary().is_none());
    }
}
