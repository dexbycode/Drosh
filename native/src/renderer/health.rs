//! What the renderer has been doing, readable from another thread.
//!
//! Ported from `FrameReport.kt` and `RenderBench`, folded into one small set of
//! counters: the diagnostics screen reads them and the log line at shutdown
//! prints them, and neither one may wait for the render thread to be idle.
//!
//! ## Why counters and not a struct behind a lock
//!
//! The UI thread reads this on every frame it draws its own overlay, and a lock
//! held by a render thread that is inside a driver call is a dropped frame. These
//! are atomics: a read never waits, and the numbers are each exactly right even
//! when they are read one at a time.
//!
//! ## Why the last frame's time and not an average
//!
//! An average hides the frame that took forty milliseconds, which is the one the
//! user felt. The last frame's time is the number that answers \"is it smooth right
//! now\", and [`Health::frames`] says how long the sample has been running.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// The numbers themselves.
#[derive(Debug, Default)]
pub struct Counters {
    frames: AtomicU64,
    draws: AtomicU64,
    errors: AtomicU64,
    dropped: AtomicU64,
    last_frame_nanos: AtomicU64,
    uploads: AtomicU64,
}

/// A handle to the renderer's counters.
///
/// Cloned, not borrowed: the render thread holds one and any other thread may
/// hold another, and the counters are the only thing they share.
#[derive(Debug, Clone, Default)]
pub struct Health {
    counters: Arc<Counters>,
}

impl Health {
    /// A new set of counters, all at zero.
    pub fn new() -> Self {
        Self::default()
    }

    /// How many frames the thread has drawn.
    pub fn frames(&self) -> u64 {
        self.counters.frames.load(Ordering::Relaxed)
    }

    /// How many draws it attempted, including the ones that failed.
    pub fn draws(&self) -> u64 {
        self.counters.draws.load(Ordering::Relaxed)
    }

    /// How many draws failed. A frame that failed is a frame whose error is in
    /// the log; the thread keeps going, because a terminal that stops drawing
    /// because one frame was refused is a terminal that is gone.
    pub fn errors(&self) -> u64 {
        self.counters.errors.load(Ordering::Relaxed)
    }

    /// How many messages the mailbox refused.
    pub fn dropped(&self) -> u64 {
        self.counters.dropped.load(Ordering::Relaxed)
    }

    /// How many glyph bytes reached the GPU, all frames together.
    pub fn uploads(&self) -> u64 {
        self.counters.uploads.load(Ordering::Relaxed)
    }

    /// How long the last frame took, in nanoseconds: build, upload and draw.
    pub fn last_frame_nanos(&self) -> u64 {
        self.counters.last_frame_nanos.load(Ordering::Relaxed)
    }

    /// Record a frame that was drawn and shown.
    pub(crate) fn record_frame(&self, nanos: u64, uploaded_bytes: usize) {
        self.counters.frames.fetch_add(1, Ordering::Relaxed);
        self.counters.uploads.fetch_add(uploaded_bytes as u64, Ordering::Relaxed);
        self.counters.last_frame_nanos.store(nanos, Ordering::Relaxed);
    }

    /// Record a draw that was attempted, whatever became of it.
    pub(crate) fn record_draw(&self) {
        self.counters.draws.fetch_add(1, Ordering::Relaxed);
    }

    /// Record a draw that failed.
    pub(crate) fn record_error(&self) {
        self.counters.errors.fetch_add(1, Ordering::Relaxed);
    }

    /// Record messages the mailbox refused.
    pub(crate) fn record_dropped(&self, count: u64) {
        self.counters.dropped.fetch_add(count, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_counters_start_at_zero() {
        let health = Health::new();

        assert_eq!(health.frames(), 0);
        assert_eq!(health.draws(), 0);
        assert_eq!(health.errors(), 0);
        assert_eq!(health.dropped(), 0);
        assert_eq!(health.last_frame_nanos(), 0);
    }

    #[test]
    fn a_frame_records_its_time_and_its_upload() {
        let health = Health::new();
        health.record_draw();
        health.record_frame(4_000_000, 1_536);

        assert_eq!(health.draws(), 1);
        assert_eq!(health.frames(), 1);
        assert_eq!(health.last_frame_nanos(), 4_000_000);
        assert_eq!(health.uploads(), 1_536);
    }

    #[test]
    fn the_last_frame_s_time_replaces_the_one_before_it() {
        let health = Health::new();
        health.record_frame(40_000_000, 0);
        health.record_frame(9_000_000, 0);

        // The frame the user felt is the slow one; the number here is the one
        // that says how the renderer is doing right now.
        assert_eq!(health.last_frame_nanos(), 9_000_000);
        assert_eq!(health.frames(), 2);
    }

    #[test]
    fn a_clone_reads_the_same_counters() {
        let health = Health::new();
        let other = health.clone();
        health.record_error();

        assert_eq!(other.errors(), 1);
    }
}
