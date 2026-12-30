//! The three sticky modifiers and their one state machine.
//!
//! Ctrl, Alt and Shift behave identically: a key arms its modifier, a second
//! key uses it and clears the armed bit, and a long-press locks it so it
//! survives every key until it is tapped away. Modelling the three as one
//! bitmask over one state table is what stops a fourth copy of the ctrl rules
//! creeping in for alt and shift.
//!
//! Nothing here knows about key codes, escape sequences or the engine. It is
//! policy, and the tests below are the contract.

use serde::{Deserialize, Serialize};

/// One of the three sticky modifiers.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Modifier {
    Ctrl,
    Alt,
    Shift,
}

impl Modifier {
    /// Every modifier, in bit order. The index of a modifier in this list is
    /// its field in [`Modifiers`] and in [`StickySet`].
    pub const ALL: [Modifier; 3] = [Modifier::Ctrl, Modifier::Alt, Modifier::Shift];

    /// The bit this modifier owns in a [`Modifiers`] mask.
    pub const fn bit(self) -> u8 {
        match self {
            Modifier::Ctrl => 0b001,
            Modifier::Alt => 0b010,
            Modifier::Shift => 0b100,
        }
    }

    /// The modifier's position in [`Modifier::ALL`].
    pub const fn index(self) -> usize {
        match self {
            Modifier::Ctrl => 0,
            Modifier::Alt => 1,
            Modifier::Shift => 2,
        }
    }

    /// The modifier a catalog slug names, if it names one.
    pub fn from_slug(slug: &str) -> Option<Modifier> {
        match slug {
            "ctrl" => Some(Modifier::Ctrl),
            "alt" => Some(Modifier::Alt),
            "shift" => Some(Modifier::Shift),
            _ => None,
        }
    }
}

/// A set of modifiers, as a bitmask.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Hash)]
pub struct Modifiers(u8);

impl Modifiers {
    /// No modifier held.
    pub const EMPTY: Modifiers = Modifiers(0);

    /// A set holding one modifier.
    pub const fn of(modifier: Modifier) -> Modifiers {
        Modifiers(modifier.bit())
    }

    /// Whether the set contains a modifier.
    pub const fn contains(self, modifier: Modifier) -> bool {
        self.0 & modifier.bit() != 0
    }

    /// Add a modifier.
    pub fn insert(&mut self, modifier: Modifier) {
        self.0 |= modifier.bit();
    }

    /// Remove a modifier.
    pub fn remove(&mut self, modifier: Modifier) {
        self.0 &= !modifier.bit();
    }

    /// The union of two sets.
    pub const fn union(self, other: Modifiers) -> Modifiers {
        Modifiers(self.0 | other.0)
    }

    /// Whether no modifier is held.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The raw bits, for a boundary that carries an integer.
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// A set built from raw bits. Unknown bits are dropped.
    pub const fn from_bits(bits: u8) -> Modifiers {
        Modifiers(bits & 0b111)
    }
}

/// The sticky state of one modifier.
///
/// The transition table is the contract; [`Sticky::tap`], [`Sticky::lock`] and
/// [`Sticky::consume`] are its only producers.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sticky {
    /// Not held.
    #[default]
    Off,
    /// Held for exactly one key.
    Armed,
    /// Held until it is tapped off, surviving any number of keys.
    Locked,
}

impl Sticky {
    /// A tap: Off arms, Armed and Locked both clear.
    pub const fn tap(self) -> Sticky {
        match self {
            Sticky::Off => Sticky::Armed,
            Sticky::Armed | Sticky::Locked => Sticky::Off,
        }
    }

    /// A long-press: always locks.
    pub const fn lock(self) -> Sticky {
        Sticky::Locked
    }

    /// A key consumes the modifier. Returns whether it was held, and the state
    /// that remains: an Armed modifier is spent, a Locked one is not.
    pub const fn consume(self) -> (bool, Sticky) {
        match self {
            Sticky::Off => (false, Sticky::Off),
            Sticky::Armed => (true, Sticky::Off),
            Sticky::Locked => (true, Sticky::Locked),
        }
    }

    /// Whether the modifier is held in either form.
    pub const fn is_active(self) -> bool {
        !matches!(self, Sticky::Off)
    }
}

/// One [`Sticky`] per modifier.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct StickySet {
    states: [Sticky; 3],
}

impl StickySet {
    /// A set with every modifier off.
    pub const fn new() -> StickySet {
        StickySet {
            states: [Sticky::Off; 3],
        }
    }

    /// The state of one modifier.
    pub fn get(self, modifier: Modifier) -> Sticky {
        self.states[modifier.index()]
    }

    /// Force one modifier into a state.
    pub fn set(&mut self, modifier: Modifier, state: Sticky) {
        self.states[modifier.index()] = state;
    }

    /// Tap one modifier through the transition table.
    pub fn tap(&mut self, modifier: Modifier) {
        let next = self.get(modifier).tap();
        self.set(modifier, next);
    }

    /// Long-press one modifier.
    pub fn lock(&mut self, modifier: Modifier) {
        let next = self.get(modifier).lock();
        self.set(modifier, next);
    }

    /// Consume one modifier: true when it was held.
    pub fn consume(&mut self, modifier: Modifier) -> bool {
        let (held, next) = self.get(modifier).consume();
        self.set(modifier, next);
        held
    }

    /// Clear every modifier, as a layout change or a session drop does.
    pub fn clear(&mut self) {
        self.states = [Sticky::Off; 3];
    }

    /// Every modifier currently held, without consuming it.
    pub fn active(&self) -> Modifiers {
        let mut mask = Modifiers::EMPTY;
        for modifier in Modifier::ALL {
            if self.get(modifier) != Sticky::Off {
                mask.insert(modifier);
            }
        }
        mask
    }

    /// Consume every held modifier, returning those that were held as a mask.
    ///
    /// This is what a non-modifier key does to the row: the armed modifiers
    /// join its own, the locked ones stay behind for the next key.
    pub fn consume_active(&mut self) -> Modifiers {
        let mut mask = Modifiers::EMPTY;
        for modifier in Modifier::ALL {
            if self.consume(modifier) {
                mask.insert(modifier);
            }
        }
        mask
    }

    /// The painting mask: two bits per modifier, `00` off, `01` armed, `10`
    /// locked, at offset `2 * index`. The UI needs the three states apart.
    pub fn mask(self) -> u32 {
        let mut value = 0u32;
        for modifier in Modifier::ALL {
            let bits = match self.get(modifier) {
                Sticky::Off => 0u32,
                Sticky::Armed => 1,
                Sticky::Locked => 2,
            };
            value |= bits << (2 * modifier.index());
        }
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The whole table, so no cell can drift from the spec.
    #[test]
    fn the_sticky_transition_table_is_exactly_the_contract() {
        for modifier in Modifier::ALL {
            for (start, tap, lock, consume, next) in [
                (Sticky::Off, Sticky::Armed, Sticky::Locked, false, Sticky::Off),
                (Sticky::Armed, Sticky::Off, Sticky::Locked, true, Sticky::Off),
                (Sticky::Locked, Sticky::Off, Sticky::Locked, true, Sticky::Locked),
            ] {
                let mut set = StickySet::new();
                set.set(modifier, start);
                set.tap(modifier);
                assert_eq!(set.get(modifier), tap, "tap from {start:?}");

                set.set(modifier, start);
                set.lock(modifier);
                assert_eq!(set.get(modifier), lock, "lock from {start:?}");

                set.set(modifier, start);
                assert_eq!(set.consume(modifier), consume, "consume from {start:?}");
                assert_eq!(set.get(modifier), next, "after consume from {start:?}");
            }
        }
    }

    #[test]
    fn a_locked_modifier_is_consumed_without_being_spent() {
        let mut set = StickySet::new();
        set.lock(Modifier::Ctrl);
        assert!(set.consume_active().contains(Modifier::Ctrl));
        assert_eq!(set.get(Modifier::Ctrl), Sticky::Locked);
    }

    #[test]
    fn consuming_two_armed_modifiers_returns_both_and_clears_them() {
        let mut set = StickySet::new();
        set.tap(Modifier::Ctrl);
        set.tap(Modifier::Alt);
        let mask = set.consume_active();
        assert!(mask.contains(Modifier::Ctrl));
        assert!(mask.contains(Modifier::Alt));
        assert!(set.consume_active().is_empty());
    }

    #[test]
    fn the_painting_mask_tells_armed_from_locked() {
        let mut set = StickySet::new();
        set.tap(Modifier::Ctrl);
        set.lock(Modifier::Shift);
        // Ctrl armed at offset 0, Shift locked at offset 4 (2 * 2).
        assert_eq!(set.mask(), 0b10_0000 | 0b01);
    }

    #[test]
    fn clear_leaves_every_modifier_off() {
        let mut set = StickySet::new();
        set.tap(Modifier::Ctrl);
        set.lock(Modifier::Alt);
        set.clear();
        assert!(!set.get(Modifier::Ctrl).is_active());
        assert!(!set.get(Modifier::Alt).is_active());
    }

    #[test]
    fn modifiers_union_insert_and_remove_are_one_bit_each() {
        let mut mask = Modifiers::EMPTY;
        mask.insert(Modifier::Alt);
        mask.insert(Modifier::Ctrl);
        assert_eq!(mask.union(Modifiers::of(Modifier::Shift)).bits(), 0b111);
        mask.remove(Modifier::Alt);
        assert!(!mask.contains(Modifier::Alt));
        assert_eq!(Modifiers::from_bits(0xFF).bits(), 0b111);
    }
}
