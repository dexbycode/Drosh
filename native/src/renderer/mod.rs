//! The renderer's decisions, with no engine and no Android in them.
//!
//! Ported from Ghostty's own renderer (`src/renderer/`), file for file and
//! rule for rule. The reason is not tidiness: every one of these rules is a
//! decision that is invisible on plain text and obvious on a program that
//! draws a coloured bar, and reading the rule is the only way to be sure the
//! rule is right.
//!
//! Nothing here calls into the engine. The engine's answers come in as
//! plain values, the rules turn them into what is drawn, and the result goes
//! back out as plain values — which is also what makes the rules testable
//! without a device and without the engine's library.

// The same split Ghostty's renderer uses: the wire format, the frame, the
// rows, the images and the cell rules each live in their own file, so a rule
// can be read without the production around it.
pub mod backend;
pub mod cell;
pub mod cells;
pub mod damage;
pub mod generic;
pub mod gl;
// The glyphs of a frame and the frame read as a grid: both are plain data, so
// the rules that place a letter are tested on a build machine.
pub mod glyphs;
pub mod health;
pub mod message;
// The one piece that joins the engine's frame to the GL backend. It needs both,
// so it lives on the phone and nowhere else.
#[cfg(all(feature = "engine", target_os = "android"))]
pub mod producer;
pub mod size;
pub mod thread;
pub mod wire_grid;
// The rest reads the engine's render state, so it only exists with the engine.
// The cell rules and the preview rasterizer are the parts the tests build, and
// they stay engine-free.
#[cfg(feature = "engine")]
pub mod frame;
#[cfg(feature = "engine")]
pub mod image;
pub mod images;
#[cfg(feature = "engine")]
pub mod row;
// The snapshot takes the frame's flat buffer and gives back pixels, so it needs
// neither the engine nor Android: that is what lets its rules be tested.
pub mod snapshot;
pub mod wire;

#[cfg(feature = "engine")]
pub use frame::FrameSource;

pub use backend::{Backend, Options, Pass, PassReport};
pub use generic::{DrawResult, Renderer, State};
pub use gl::GlConfig;
pub use health::Health;
pub use message::{Mailbox, Message, MAILBOX};
pub use thread::{RenderThread, Target};

/// What went wrong while producing a frame.
#[derive(Debug)]
pub enum FrameError {
    /// The render state refused the update.
    UpdateFailed(i32),
    /// The grid has no size yet.
    EmptyGrid,
    /// The iterator could not be bound to the render state.
    IteratorFailed(i32),
}
