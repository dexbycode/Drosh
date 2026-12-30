//! The engine-facing half of the key row: the key vocabulary and the encoder.
//!
//! Two tables live here and nowhere else. The first names the engine key for
//! an Android key code, so the physical keyboard and the row agree on what a
//! key is; the second names the engine key for a catalog slug, so the row's
//! nav and function keys are the engine's own keys rather than a second
//! opinion about them.
//!
//! The bytes are the engine's: [`encode_resolved`] hands a key and its
//! modifiers to the session's encoder, which applies `DECCKM`, the kitty
//! protocol and the rest. Nothing here decides a wire format.

use crate::ghostty;
use crate::keys::catalog::{apply_layout, KeyKind, KeyRowCatalog, LayoutRequest};
use crate::keys::modifiers::{Modifier, Modifiers};
use crate::keys::press::{KeyEncoder, Resolved};
use crate::session::Session;
use std::sync::{Arc, OnceLock, RwLock};

/// The largest escape sequence one key event can produce.
///
/// The engine answers `OUT_OF_SPACE` rather than writing a partial sequence,
/// so an undersized buffer loses the key whole; every encode here sizes its
/// stack buffer against this ceiling, which no key's sequence comes near.
pub const KEY_SEQUENCE_MAX: usize = 256;

/// The active catalog, shared process-wide.
///
/// The row's arrangement is one layout for the app, not one per session, so
/// the catalog is a single cell. It is behind a lock so that a settings change
/// can swap the `Arc` while the encode paths read it; the read clones the
/// `Arc` and releases the lock before any session lock is taken.
fn catalog_cell() -> &'static RwLock<Arc<KeyRowCatalog>> {
    static CELL: OnceLock<RwLock<Arc<KeyRowCatalog>>> = OnceLock::new();
    CELL.get_or_init(|| RwLock::new(Arc::new(KeyRowCatalog::default())))
}

/// The active catalog, as a snapshot that outlives the read lock.
pub fn catalog_snapshot() -> Arc<KeyRowCatalog> {
    catalog_cell()
        .read()
        .map(|guard| guard.clone())
        .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
}

/// The active catalog as JSON, for the boundary.
pub fn catalog_json() -> String {
    serde_json::to_string(&*catalog_snapshot()).unwrap_or_else(|error| {
        log::warn!("drosh-native: key row: catalog could not be serialized: {error}");
        "{}".to_owned()
    })
}

/// Validate a stored layout and, when it is one this build accepts, make it
/// the active catalog. Returns the canonical JSON, or `None` when refused.
pub fn apply_layout_json(json: &str) -> Option<String> {
    let request: LayoutRequest = match serde_json::from_str(json) {
        Ok(request) => request,
        Err(error) => {
            log::warn!("drosh-native: key row: layout is not valid JSON: {error}");
            return None;
        }
    };
    let catalog = match apply_layout(request) {
        Ok(catalog) => catalog,
        Err(error) => {
            log::warn!("drosh-native: key row: layout refused: {error:?}");
            return None;
        }
    };
    let arc = Arc::new(catalog);
    match catalog_cell().write() {
        Ok(mut cell) => *cell = arc.clone(),
        Err(poisoned) => *poisoned.into_inner() = arc.clone(),
    }
    serde_json::to_string(&*arc).ok()
}

/// What a row press produced, for the boundary to act on.
pub enum PressOutcome {
    /// A modifier: the sticky set changed and no bytes follow.
    Modifier,
    /// `usize` bytes were written into the caller's buffer.
    Encoded(usize),
    /// The id is not in the catalog.
    Unknown,
}

/// Resolve and encode one row press into `out`.
///
/// The catalog is snapshotted before the caller's session lock is used; see
/// [`catalog_snapshot`]. Keeping this out of the JNI file is what keeps the
/// boundary a boundary.
pub fn press_into(
    session: &mut Session,
    key_id: u32,
    gesture: crate::keys::Gesture,
    out: &mut [u8],
) -> PressOutcome {
    let catalog = catalog_snapshot();
    match crate::keys::resolve(&catalog, session.sticky_mut(), key_id, gesture) {
        None => PressOutcome::Unknown,
        Some(Resolved::Modifier { .. }) => PressOutcome::Modifier,
        Some(resolved) => PressOutcome::Encoded(encode_resolved(session, &resolved, out)),
    }
}

/// Write IME text through the session and return the bytes written.
///
/// Raw (UTF-8, newline as carriage return) while no modifier is armed; encoded
/// with the armed modifiers, consuming them, otherwise. `None` when the text
/// does not fit: a partial write is refused, not truncated.
pub fn write_text_into(session: &mut Session, text: &str, out: &mut [u8]) -> Option<usize> {
    let mut armed = if session.sticky().mask() == 0 {
        None
    } else {
        Some(session.sticky_mut().consume_active())
    };
    let mut used = 0usize;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        // CRLF is one carriage return, and a bare LF is a carriage return too.
        let ch = if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            '\r'
        } else if ch == '\n' {
            '\r'
        } else {
            ch
        };
        let mut utf8 = [0u8; 4];
        let piece: &str = ch.encode_utf8(&mut utf8);
        let rest = out.get_mut(used..)?;
        if let Some(mods) = armed.take() {
            // A sticky modifier applies to the next key, not to the whole
            // committed string. Encode one character with it, then continue
            // with the unmodified text.
            if rest.len() < KEY_SEQUENCE_MAX {
                return None;
            }
            let count = session.encode_key_into(
                ghostty::GHOSTTY_KEY_UNIDENTIFIED,
                engine_mods(mods),
                ghostty::GHOSTTY_KEY_ACTION_PRESS,
                piece,
                unshifted_of(piece),
                rest,
            );
            if count == 0 {
                return None;
            }
            used += count;
        } else {
            let bytes = piece.as_bytes();
            if bytes.len() > rest.len() {
                return None;
            }
            rest[..bytes.len()].copy_from_slice(bytes);
            used += bytes.len();
        }
    }
    Some(used)
}

/// UTF-8 with a newline typed as carriage return, the raw write's rule.
/// `None` when it does not fit.
fn raw_text_into(text: &str, out: &mut [u8]) -> Option<usize> {
    let mut len = 0;
    for byte in text.bytes() {
        if len == out.len() {
            return None;
        }
        out[len] = if byte == b'\n' { b'\r' } else { byte };
        len += 1;
    }
    Some(len)
}

/// The engine's name for an Android key code, or `None` when the engine has
/// no name for it — a character key, which travels as text instead.
pub fn key_for(android: i32) -> Option<ghostty::GhosttyKey> {
    let key = match android {
        19 => ghostty::GHOSTTY_KEY_ARROW_UP,
        20 => ghostty::GHOSTTY_KEY_ARROW_DOWN,
        21 => ghostty::GHOSTTY_KEY_ARROW_LEFT,
        22 => ghostty::GHOSTTY_KEY_ARROW_RIGHT,
        23 | 66 | 160 => ghostty::GHOSTTY_KEY_ENTER,
        67 => ghostty::GHOSTTY_KEY_BACKSPACE,
        111 => ghostty::GHOSTTY_KEY_ESCAPE,
        62 => ghostty::GHOSTTY_KEY_SPACE,
        61 => ghostty::GHOSTTY_KEY_TAB,
        122 => ghostty::GHOSTTY_KEY_HOME,
        123 => ghostty::GHOSTTY_KEY_END,
        92 => ghostty::GHOSTTY_KEY_PAGE_UP,
        93 => ghostty::GHOSTTY_KEY_PAGE_DOWN,
        124 => ghostty::GHOSTTY_KEY_INSERT,
        112 => ghostty::GHOSTTY_KEY_DELETE,
        131 => ghostty::GHOSTTY_KEY_F1,
        132 => ghostty::GHOSTTY_KEY_F2,
        133 => ghostty::GHOSTTY_KEY_F3,
        134 => ghostty::GHOSTTY_KEY_F4,
        135 => ghostty::GHOSTTY_KEY_F5,
        136 => ghostty::GHOSTTY_KEY_F6,
        137 => ghostty::GHOSTTY_KEY_F7,
        138 => ghostty::GHOSTTY_KEY_F8,
        139 => ghostty::GHOSTTY_KEY_F9,
        140 => ghostty::GHOSTTY_KEY_F10,
        141 => ghostty::GHOSTTY_KEY_F11,
        142 => ghostty::GHOSTTY_KEY_F12,
        _ => return None,
    };
    Some(key)
}

/// The engine's key for a catalog nav or function slug.
fn key_for_slug(slug: &str) -> Option<ghostty::GhosttyKey> {
    let key = match slug {
        "esc" => ghostty::GHOSTTY_KEY_ESCAPE,
        "tab" => ghostty::GHOSTTY_KEY_TAB,
        "backspace" => ghostty::GHOSTTY_KEY_BACKSPACE,
        "enter" => ghostty::GHOSTTY_KEY_ENTER,
        "up" => ghostty::GHOSTTY_KEY_ARROW_UP,
        "down" => ghostty::GHOSTTY_KEY_ARROW_DOWN,
        "left" => ghostty::GHOSTTY_KEY_ARROW_LEFT,
        "right" => ghostty::GHOSTTY_KEY_ARROW_RIGHT,
        "home" => ghostty::GHOSTTY_KEY_HOME,
        "end" => ghostty::GHOSTTY_KEY_END,
        "page_up" => ghostty::GHOSTTY_KEY_PAGE_UP,
        "page_down" => ghostty::GHOSTTY_KEY_PAGE_DOWN,
        "f1" => ghostty::GHOSTTY_KEY_F1,
        "f2" => ghostty::GHOSTTY_KEY_F2,
        "f3" => ghostty::GHOSTTY_KEY_F3,
        "f4" => ghostty::GHOSTTY_KEY_F4,
        "f5" => ghostty::GHOSTTY_KEY_F5,
        "f6" => ghostty::GHOSTTY_KEY_F6,
        "f7" => ghostty::GHOSTTY_KEY_F7,
        "f8" => ghostty::GHOSTTY_KEY_F8,
        "f9" => ghostty::GHOSTTY_KEY_F9,
        "f10" => ghostty::GHOSTTY_KEY_F10,
        "f11" => ghostty::GHOSTTY_KEY_F11,
        "f12" => ghostty::GHOSTTY_KEY_F12,
        _ => return None,
    };
    Some(key)
}

/// The row's modifier mask as the engine's modifier bits.
///
/// No side is set: the row's Ctrl is not the left or the right one, and a
/// program that only cares about the presence of Ctrl reads the same either
/// way.
pub fn engine_mods(mods: Modifiers) -> ghostty::GhosttyMods {
    let mut engine: ghostty::GhosttyMods = 0;
    if mods.contains(Modifier::Ctrl) {
        engine |= ghostty::GHOSTTY_MODS_CTRL as ghostty::GhosttyMods;
    }
    if mods.contains(Modifier::Alt) {
        engine |= ghostty::GHOSTTY_MODS_ALT as ghostty::GhosttyMods;
    }
    if mods.contains(Modifier::Shift) {
        engine |= ghostty::GHOSTTY_MODS_SHIFT as ghostty::GhosttyMods;
    }
    engine
}

/// The first codepoint of a text key's payload, as the encoder's unshifted
/// value. A row key's text is one character, so its first codepoint is all of
/// it.
pub fn unshifted_of(text: &str) -> u32 {
    text.chars().next().map(|c| c as u32).unwrap_or(0)
}

/// Encode one resolved press through the session's own encoder.
pub fn encode_resolved(session: &mut Session, resolved: &Resolved<'_>, out: &mut [u8]) -> usize {
    session.encode(resolved, out)
}

impl KeyEncoder for Session {
    fn encode(&mut self, resolved: &Resolved<'_>, out: &mut [u8]) -> usize {
        let Resolved::Key { key, mods } = resolved else {
            // A modifier produces no bytes: it only arms the next key.
            return 0;
        };
        let engine = engine_mods(*mods);
        let action = ghostty::GHOSTTY_KEY_ACTION_PRESS;
        match key.kind {
            KeyKind::Text => {
                let text = key.text.as_deref().unwrap_or("");
                self.encode_key_into(
                    ghostty::GHOSTTY_KEY_UNIDENTIFIED,
                    engine,
                    action,
                    text,
                    unshifted_of(text),
                    out,
                )
            }
            KeyKind::Nav | KeyKind::Function => match key_for_slug(&key.slug) {
                Some(engine_key) => {
                    self.encode_key_into(engine_key, engine, action, "", 0, out)
                }
                None => 0,
            },
            // A modifier never reaches a `Key` resolution; treat a stray one
            // as a key with no name rather than panicking across the boundary.
            KeyKind::Modifier => 0,
        }
    }
}
