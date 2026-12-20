//! The on-screen modifier key row.
//!
//! The whole row lives here: which keys exist and how they are grouped
//! ([`catalog`]), the sticky modifier state machine ([`modifiers`]), and the
//! resolution of a touch into a key press with its modifiers ([`press`]). The
//! bytes are the engine's job and live in [`dispatch`], which is compiled only
//! with the engine — everything else is pure Rust and runs in the host's test
//! build.
//!
//! Kotlin draws the row and writes the bytes to the focused pane; it decides
//! nothing about which key is which, and it never persists a layout this
//! module did not return.

pub mod catalog;
#[cfg(feature = "engine")]
pub mod dispatch;
pub mod modifiers;
pub mod press;

pub use catalog::{
    apply_layout, KeyKind, KeyRowCatalog, KeySpec, KeyStyle, LayoutError, LayoutRequest, RepeatSpec,
    MAX_GROUPS, MAX_KEYS, SCHEMA,
};
pub use modifiers::{Modifier, Modifiers, Sticky, StickySet};
pub use press::{resolve, Gesture, KeyEncoder, Resolved};
