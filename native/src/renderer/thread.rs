//! The thread that owns the GPU.
//!
//! Ported from `RenderThread.kt` and `RenderClock.kt`, which follow Ghostty's
//! `src/renderer/Thread.zig`.
//!
//! ## Why a thread at all
//!
//! A GL call can wait: a driver's `eglSwapBuffers` blocks until the panel is
//! ready, and a texture upload can block for longer than a frame. Doing any of
//! that on the thread that reads the keyboard means the keyboard waits for the
//! GPU, which the user feels as a key that arrives late.
//!
//! So the UI thread posts a value and returns, and this thread owns the context,
//! the buffers and the pictures. Nothing here is shared with the UI thread except
//! the mailbox and the counters in [`super::health`], and neither one is held while
//! a driver call runs.
//!
//! ## One wake, one frame
//!
//! The loop draws exactly one frame per wake and then waits again. A frame drawn
//! for every message would draw three pictures for a palette reload; a frame
//! drawn for every millisecond would spin the GPU hot. The mailbox's own rules
//! ([`super::message`]) fold the messages that would repeat, and the loop draws
//! what is left.
//!
//! ## What a failure does
//!
//! Nothing to the loop. A draw that failed is counted, logged, and the thread
//! waits for the next message: a terminal that stops drawing because one frame
//! was refused is a terminal that is gone, and the screen still shows the last
//! good picture.

use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use super::backend::Options;
use super::generic::{DrawResult, State};
use super::health::Health;
use super::message::{Mailbox, Message};

/// What the render thread draws into.
///
/// Not the [`super::Backend`] directly: drawing a frame needs the grid the frame
/// describes, and the thread is the only place those two can be put together. A
/// target owns both — the backend and whatever produces frames for it — and
/// answers the thread in passes the thread does not have to know about.
///
/// Everything the thread calls is on the thread itself, so a target may hold a
/// context that is not `Sync`.
pub trait Target: Send + 'static {
    /// What went wrong. A frame that fails is a frame in the log, not a dead
    /// thread.
    type Error: std::fmt::Display;

    /// The surface has a new size.
    fn resize(&mut self, options: Options) -> Result<(), Self::Error>;

    /// The font changed to `size_px`: every sprite has to be built again.
    fn rebuild(&mut self, size_px: f32) -> Result<(), Self::Error>;

    /// Ligatures are on or off: every row is shaped again.
    fn ligatures(&mut self, enabled: bool) -> Result<(), Self::Error>;

    /// The values a frame is drawn with changed.
    fn set_state(&mut self, state: State) -> Result<(), Self::Error>;

    /// The surface is gone. Everything that does not belong to it stays.
    fn surface_lost(&mut self) -> Result<(), Self::Error>;

    /// Draw one frame.
    fn draw(&mut self) -> Result<DrawResult, Self::Error>;

    /// Show what the last draw produced.
    fn present(&mut self) -> Result<(), Self::Error>;
}

/// The mailbox, behind the lock the two threads share.
struct Shared {
    mailbox: Mutex<Mailbox>,
    /// Wakes the render thread when a message arrives.
    ///
    /// A condition variable rather than a channel, because the queue's own rules
    /// — folding, dropping — need to look at the messages already waiting, and a
    /// channel's queue is not readable.
    wake: Condvar,
}

/// The handle the UI thread keeps.
///
/// Dropping it stops the thread: a render thread that outlived its handle would
/// hold the context alive for the life of the process, and a phone does not have
/// the video memory for that.
pub struct RenderThread {
    shared: Arc<Shared>,
    health: Health,
    handle: Option<JoinHandle<()>>,
}

impl RenderThread {
    /// Start the thread, giving it `target` to draw into.
    ///
    /// The target is moved: everything it owns — the context, the buffers, the
    /// atlas — is now the render thread's, and no other thread may touch it.
    pub fn spawn<T: Target>(target: T) -> std::io::Result<Self> {
        let shared = Arc::new(Shared {
            mailbox: Mutex::new(Mailbox::new()),
            wake: Condvar::new(),
        });
        let health = Health::new();

        let handle = {
            let shared = Arc::clone(&shared);
            let health = health.clone();
            thread::Builder::new()
                .name("drosh-render".to_owned())
                .spawn(move || run(target, shared, health))?
        };

        Ok(Self { shared, health, handle: Some(handle) })
    }

    /// Send a message to the thread.
    ///
    /// Never blocks and never fails the caller: `false` means the message was
    /// folded into one already waiting, or dropped because the mailbox was full.
    /// The count of what was lost is in [`RenderThread::health`].
    pub fn post(&self, message: Message) -> bool {
        let mut mailbox = lock(&self.shared.mailbox);
        let before = mailbox.dropped();
        let queued = mailbox.push(message);
        let dropped = mailbox.dropped() - before;
        drop(mailbox);

        if dropped > 0 {
            self.health.record_dropped(dropped);
        }
        if queued {
            self.shared.wake.notify_one();
        }
        queued
    }

    /// The counters the thread keeps as it draws.
    pub fn health(&self) -> Health {
        self.health.clone()
    }

    /// Stop the thread and wait for it to finish.
    ///
    /// The last frame it draws is the last message it was sent; a shutdown is
    /// served in its turn, so anything posted before it is drawn first.
    pub fn join(mut self) {
        self.stop();
    }

    /// Post the shutdown and wait, leaving the handle empty so `Drop` does not
    /// wait a second time.
    fn stop(&mut self) {
        if self.handle.is_none() {
            return;
        }
        self.post(Message::Shutdown);
        if let Some(handle) = self.handle.take() {
            // A panic inside the thread is the thread's own report; the caller
            // asking for a join has nothing to do with it.
            let _ = handle.join();
        }
    }
}

impl Drop for RenderThread {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The thread body: wait for a message, do it, wait again.
fn run<T: Target>(mut target: T, shared: Arc<Shared>, health: Health) {
    loop {
        let message = {
            let mut mailbox = lock(&shared.mailbox);
            while mailbox.is_empty() {
                mailbox = shared
                    .wake
                    .wait(mailbox)
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
            }
            // The loop above only exits when something is waiting.
            mailbox.pop().unwrap_or(Message::Shutdown)
        };

        match message {
            Message::Shutdown => {
                log::debug!("drosh-native: the render thread is stopping");
                break;
            }
            Message::Draw => {
                health.record_draw();
                let start = Instant::now();
                match target.draw() {
                    Ok(result) => match target.present() {
                        Ok(()) => health
                            .record_frame(start.elapsed().as_nanos() as u64, result.uploaded_bytes),
                        Err(error) => report(&health, Err(error), "present"),
                    },
                    Err(error) => report(&health, Err(error), "draw"),
                }
            }
            Message::Resize(options) => report(&health, target.resize(options), "resize"),
            Message::Rebuild(size_px) => {
                report(&health, target.rebuild(size_px), "rebuild")
            }
            Message::Ligatures(enabled) => {
                report(&health, target.ligatures(enabled), "ligatures")
            }
            Message::State(state) => report(&health, target.set_state(state), "set state"),
            Message::SurfaceLost => report(&health, target.surface_lost(), "surface lost"),
        }
    }
}

/// Count and report a call that failed.
fn report<E: std::fmt::Display>(health: &Health, result: Result<(), E>, what: &'static str) {
    if let Err(error) = result {
        health.record_error();
        log::error!("drosh-native: {what} failed: {error}");
    }
}

/// Take a lock, ignoring poisoning.
///
/// A panic in one frame must not turn every later frame into a panic: the
/// renderer's state is consistent at a message boundary, which is the only place
/// the lock is taken from the UI thread.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex as StdMutex;

    /// A target that writes down what it was asked to do.
    struct Counter {
        calls: Arc<StdMutex<Vec<&'static str>>>,
        fail: bool,
        uploaded: usize,
    }

    impl Counter {
        fn new(calls: &Arc<StdMutex<Vec<&'static str>>>) -> Self {
            Self { calls: Arc::clone(calls), fail: false, uploaded: 0 }
        }

        fn record(&self, call: &'static str) {
            self.calls.lock().unwrap().push(call);
        }
    }

    impl Target for Counter {
        type Error = &'static str;

        fn resize(&mut self, _options: Options) -> Result<(), Self::Error> {
            self.record("resize");
            Ok(())
        }

        fn rebuild(&mut self, _size_px: f32) -> Result<(), Self::Error> {
            self.record("rebuild");
            Ok(())
        }

        fn ligatures(&mut self, _enabled: bool) -> Result<(), Self::Error> {
            self.record("ligatures");
            Ok(())
        }

        fn set_state(&mut self, _state: State) -> Result<(), Self::Error> {
            self.record("state");
            Ok(())
        }

        fn surface_lost(&mut self) -> Result<(), Self::Error> {
            self.record("surface lost");
            Ok(())
        }

        fn draw(&mut self) -> Result<DrawResult, Self::Error> {
            self.record("draw");
            if self.fail {
                return Err("the driver said no");
            }
            Ok(DrawResult { uploaded_bytes: self.uploaded, ..DrawResult::default() })
        }

        fn present(&mut self) -> Result<(), Self::Error> {
            self.record("present");
            Ok(())
        }
    }

    fn calls() -> Arc<StdMutex<Vec<&'static str>>> {
        Arc::new(StdMutex::new(Vec::new()))
    }

    #[test]
    fn a_posted_draw_runs_exactly_one_frame() {
        let log = calls();
        let thread = RenderThread::spawn(Counter::new(&log)).unwrap();
        let health = thread.health();

        assert!(thread.post(Message::Draw));
        thread.join();

        assert_eq!(*log.lock().unwrap(), vec!["draw", "present"]);
        assert_eq!(health.draws(), 1);
        assert_eq!(health.frames(), 1);
        assert_eq!(health.errors(), 0);
    }

    #[test]
    fn a_shutdown_ends_the_loop_and_joins() {
        let log = calls();
        let thread = RenderThread::spawn(Counter::new(&log)).unwrap();
        thread.post(Message::Draw);
        thread.post(Message::Shutdown);

        // `join` returning is the test: a thread that did not stop would hang
        // here, and a shutdown that was never read would too.
        thread.join();
    }

    #[test]
    fn the_messages_are_done_in_the_order_they_are_posted() {
        let log = calls();
        let thread = RenderThread::spawn(Counter::new(&log)).unwrap();

        thread.post(Message::Resize(Options::default()));
        thread.post(Message::State(State::default()));
        thread.post(Message::Rebuild(30.0));
        thread.post(Message::Draw);
        thread.join();

        // The draw is last, so it paints the palette and the font that were sent
        // before it rather than the ones from the frame before.
        assert_eq!(*log.lock().unwrap(), vec!["resize", "state", "rebuild", "draw", "present"]);
    }

    #[test]
    fn a_ligature_toggle_reaches_the_renderer_before_the_next_draw() {
        let log = calls();
        let thread = RenderThread::spawn(Counter::new(&log)).unwrap();

        thread.post(Message::Ligatures(false));
        thread.post(Message::Draw);
        thread.join();

        assert_eq!(*log.lock().unwrap(), vec!["ligatures", "draw", "present"]);
    }

    #[test]
    fn a_frame_that_fails_does_not_stop_the_thread() {
        let log = calls();
        let mut target = Counter::new(&log);
        target.fail = true;
        let thread = RenderThread::spawn(target).unwrap();
        let health = thread.health();

        thread.post(Message::Draw);
        thread.join();

        assert_eq!(health.errors(), 1);
        assert_eq!(health.draws(), 1);
        assert_eq!(health.frames(), 0, "a frame that failed is not a frame shown");
        assert!(!log.lock().unwrap().contains(&"present"), "nothing to show after a failed draw");
    }

    #[test]
    fn a_post_that_the_mailbox_folds_is_not_a_lost_message() {
        let log = calls();
        let thread = RenderThread::spawn(Counter::new(&log)).unwrap();
        let health = thread.health();

        // Whatever the thread has already taken, a folded draw is not a message
        // the mailbox had to refuse.
        thread.post(Message::Draw);
        thread.post(Message::Draw);
        thread.join();

        assert_eq!(health.dropped(), 0);
    }
}
