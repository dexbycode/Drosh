//! The shaper: which cells are shaped together, and the answer once shaped.
//!
//! Split the way Ghostty splits it (`src/font/shaper/`): `run` decides the
//! spans, `cache` remembers the answers, and `policy` decides whether a span is
//! worth shaping at all.

pub mod cache;
pub mod policy;
pub mod run;

pub use cache::{RunCache, RunKey, ShapedRun};
pub use policy::{can_shape, is_trigger, run_length, MAX_CELLS};
pub use run::{split, Run};
