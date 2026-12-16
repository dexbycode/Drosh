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
use crate::keys::catalog::KeyKind;
use crate::keys::modifiers::{Modifier, Modifiers};
use crate::keys::press::{KeyEncoder, Resolved};
use crate::session::Session;

/// The engine's name for an Android key code, or `None` when the engine has
/// no name for it — a character key, which travels as text instead.
pub fn key_for(android: i32) -> Option<ghostty::GhosttyKey> {
    let key = match android {
        19 => ghostty::GHOSTTY_KEY_ARROW_UP,
        20 => ghostty::GHOSTTY_KEY_ARROW_DOWN,
        21 => ghostty::GHOSTTY_KEY_ARROW_LEFT,
        22 => ghostty::GHOSTTY_KEY_ARROW_RIGHT,
        23 | 66 => ghostty::GHOSTTY_KEY_ENTER,
        67 => ghostty::GHOSTTY_KEY_BACKSPACE,
        4 | 111 => ghostty::GHOSTTY_KEY_ESCAPE,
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
