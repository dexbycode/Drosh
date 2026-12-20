//! Turning a row gesture into either a sticky-modifier change or a key press.
//!
//! This is policy, and it is pure: no engine, no session, no bytes. A
//! modifier key changes the sticky set and produces nothing; every other key
//! takes the armed modifiers with it and leaves the locked ones behind. The
//! engine turns the [`Resolved`] value into bytes elsewhere; keeping the two
//! apart is what lets the transition table be tested without the engine.

use crate::keys::catalog::{KeyKind, KeyRowCatalog, KeySpec};
use crate::keys::modifiers::{Modifier, Modifiers, Sticky, StickySet};

/// What a touch on a key means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    /// A tap: a modifier arms or clears; any other key is a press.
    Tap,
    /// A long-press: a modifier locks; any other key is a press.
    LongPress,
}

/// The outcome of resolving one press.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Resolved<'a> {
    /// The key was a modifier: the sticky set changed and no bytes follow.
    Modifier { modifier: Modifier, state: Sticky },
    /// The key is a press: encode it with these modifiers.
    Key { key: &'a KeySpec, mods: Modifiers },
}

/// Anything that can turn a resolved press into bytes.
///
/// The engine implements it; the crate's tests do not need to. The trait is
/// deliberately engine-free so that `resolve` and the transition table can be
/// exercised on a build machine.
pub trait KeyEncoder {
    /// Encode one resolved press into `out`; returns the byte count. A
    /// modifier resolution is worth no bytes and returns zero.
    fn encode(&mut self, resolved: &Resolved<'_>, out: &mut [u8]) -> usize;
}

/// Resolve a row press against the catalog's key and the session's sticky set.
///
/// `None` means the id is not in the catalog — a stale caller, not a key.
pub fn resolve<'a>(
    catalog: &'a KeyRowCatalog,
    sticky: &mut StickySet,
    key_id: u32,
    gesture: Gesture,
) -> Option<Resolved<'a>> {
    let key = catalog.key(key_id)?;
    if key.kind != KeyKind::Modifier {
        // A long-press on a non-modifier has no separate meaning; it is the
        // same press. Only a modifier distinguishes the two gestures.
        let mods = sticky.consume_active();
        return Some(Resolved::Key { key, mods });
    }

    let modifier = Modifier::from_slug(&key.slug)?;
    match gesture {
        Gesture::Tap => sticky.tap(modifier),
        Gesture::LongPress => sticky.lock(modifier),
    }
    Some(Resolved::Modifier {
        modifier,
        state: sticky.get(modifier),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::catalog::KeyRowCatalog;

    fn id(catalog: &KeyRowCatalog, slug: &str) -> u32 {
        catalog.key_by_slug(slug).expect("slug in catalog").id
    }

    #[test]
    fn a_modifier_press_arms_it_and_resolves_to_no_key() {
        let catalog = KeyRowCatalog::default();
        let mut sticky = StickySet::new();
        let resolved = resolve(&catalog, &mut sticky, id(&catalog, "ctrl"), Gesture::Tap);
        assert_eq!(
            resolved,
            Some(Resolved::Modifier {
                modifier: Modifier::Ctrl,
                state: Sticky::Armed
            })
        );
    }

    #[test]
    fn arming_a_modifier_then_pressing_a_key_consumes_it() {
        let catalog = KeyRowCatalog::default();
        let mut sticky = StickySet::new();
        resolve(&catalog, &mut sticky, id(&catalog, "ctrl"), Gesture::Tap);
        let resolved = resolve(&catalog, &mut sticky, id(&catalog, "esc"), Gesture::Tap);
        match resolved {
            Some(Resolved::Key { mods, .. }) => {
                assert!(mods.contains(Modifier::Ctrl));
                assert_eq!(sticky.get(Modifier::Ctrl), Sticky::Off);
            }
            other => panic!("expected a key, got {other:?}"),
        }
    }

    #[test]
    fn a_locked_modifier_survives_two_keys() {
        let catalog = KeyRowCatalog::default();
        let mut sticky = StickySet::new();
        resolve(&catalog, &mut sticky, id(&catalog, "ctrl"), Gesture::LongPress);
        for _ in 0..2 {
            match resolve(&catalog, &mut sticky, id(&catalog, "esc"), Gesture::Tap) {
                Some(Resolved::Key { mods, .. }) => assert!(mods.contains(Modifier::Ctrl)),
                other => panic!("expected a key, got {other:?}"),
            }
        }
        assert_eq!(sticky.get(Modifier::Ctrl), Sticky::Locked);
    }

    #[test]
    fn two_armed_modifiers_join_one_press() {
        let catalog = KeyRowCatalog::default();
        let mut sticky = StickySet::new();
        resolve(&catalog, &mut sticky, id(&catalog, "ctrl"), Gesture::Tap);
        resolve(&catalog, &mut sticky, id(&catalog, "alt"), Gesture::Tap);
        match resolve(&catalog, &mut sticky, id(&catalog, "space"), Gesture::Tap) {
            Some(Resolved::Key { mods, .. }) => {
                assert!(mods.contains(Modifier::Ctrl) && mods.contains(Modifier::Alt));
                assert!(!mods.contains(Modifier::Shift));
            }
            other => panic!("expected a key, got {other:?}"),
        }
    }

    #[test]
    fn a_tap_on_a_locked_modifier_clears_the_lock() {
        let catalog = KeyRowCatalog::default();
        let mut sticky = StickySet::new();
        resolve(&catalog, &mut sticky, id(&catalog, "shift"), Gesture::LongPress);
        resolve(&catalog, &mut sticky, id(&catalog, "shift"), Gesture::Tap);
        assert_eq!(sticky.get(Modifier::Shift), Sticky::Off);
    }

    #[test]
    fn a_key_that_is_not_in_the_catalog_resolves_to_nothing() {
        let catalog = KeyRowCatalog::default();
        let mut sticky = StickySet::new();
        assert_eq!(resolve(&catalog, &mut sticky, 9999, Gesture::Tap), None);
    }
}
