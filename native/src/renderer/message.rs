//! The letters the UI thread sends to the render thread.
//!
//! Ported from `RenderThread.kt` and `AndroidFrameRenderer`'s message handling,
//! which follow Ghostty's own `src/renderer/Thread.zig`.
//!
//! ## Why messages and not shared state
//!
//! The renderer's buffers belong to the thread that draws them. Two threads
//! writing one buffer is a race that shows as a torn frame — half of one picture
//! and half of the next — and it is not reproducible. So the UI thread sends a
//! value and the render thread owns everything else: a message is read once, on
//! one thread, and there is no lock around the cells at all.
//!
//! ## Why a full mailbox drops a `Draw`
//!
//! The UI thread is the one the user's finger is on. Blocking it because the GPU
//! is a frame behind makes the keyboard feel heavy, and the dropped frame is not
//! lost information: the next `Draw` paints the same state. A `Resize` or a new
//! font is *not* dropped — those are facts about the window that the next draw
//! cannot recover — so the mailbox drops the oldest `Draw` it can find and only
//! then refuses the new message.
//!
//! ## Why two `Draw`s become one
//!
//! Two frames queued back to back would draw the same picture twice, and the
//! second one is a whole frame of work for nothing. So a `Draw` that arrives while
//! the last queued message is already a `Draw` is folded into it — one wake, one
//! frame.

use std::collections::VecDeque;

use super::backend::Options;
use super::generic::State;

/// How many messages may wait before the mailbox starts dropping.
///
/// Large enough that a burst of state changes — a palette reload sends several —
/// never reaches it, and small enough that a stalled render thread cannot grow
/// the queue without bound.
pub const MAILBOX: usize = 64;

/// One thing the UI thread wants the render thread to do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Message {
    /// The surface has a new size, in pixels.
    Resize(Options),
    /// The measured cell changed; the renderer must not re-derive it from the
    /// surface and grid, which are a different question.
    Cell(super::size::CellMetrics),
    /// The font changed: every sprite has to be built again, at the new size
    /// in pixels.
    ///
    /// The size travels with the message because it is a fact about the
    /// window, like its width: a rebuild that had to be told the size
    /// separately could read the new font with the old size, which is a screen
    /// of glyphs at one scale and cells at another.
    Rebuild(f32),
    /// Whether adjacent cells may shape into the font's ligatures.
    ///
    /// The setting is a fact about the font, not about a cell: every row is
    /// shaped again with the new answer. It carries no size, because the size
    /// did not change and a ligature toggled at the wrong size is a screen of
    /// glyphs at one scale and cells at another.
    Ligatures(bool),
    /// The values a frame is drawn with: the surface colour, the cursor, the
    /// bell. Sent as one message because they are read as one picture, and a
    /// cursor drawn in the old colour on the new background is a torn frame like
    /// any other.
    State(State),
    /// A program rang the bell: the flash starts now.
    Bell,
    /// The picture's sub-row shift, in pixels: a finger dragged between two
    /// rows. The grid did not move, so no row is dirty; every row is painted
    /// again at the new offset by the projection.
    ScrollOffset(f32),
    /// Paint the whole picture again with the cells the engine has now. A
    /// selection changes no row the engine marks dirty, so the app asks for the
    /// whole screen rather than for the rows it does not know about.
    Repaint,
    /// A window came back: `window` is the new `ANativeWindow`, and `options`
    /// is the surface it draws into. The context, the atlas and the glyphs are
    /// the render thread's and are kept: a keyboard opening is not a new GPU.
    Attach {
        /// The window, as an address. See `jni::renderer` for why it is not a
        /// pointer.
        window: usize,
        /// The surface's size and scale.
        options: Options,
    },
    /// The surface is gone — the view was destroyed or the activity stopped.
    ///
    /// The context and everything drawn from it stay alive: a surface that comes
    /// back is a keyboard opening or a rotation, and rebuilding the atlas for one
    /// is a black frame the user sees.
    SurfaceLost,
    /// Draw one frame and show it.
    Draw,
    /// Stop the thread. The last message it reads.
    Shutdown,
}

impl Message {
    /// The message's name, for a log line.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Resize(_) => "resize",
            Self::Cell(_) => "cell",
            Self::Rebuild(_) => "rebuild",
            Self::Ligatures(_) => "ligatures",
            Self::State(_) => "state",
            Self::Bell => "bell",
            Self::ScrollOffset(_) => "scroll offset",
            Self::Repaint => "repaint",
            Self::Attach { .. } => "attach",
            Self::SurfaceLost => "surface lost",
            Self::Draw => "draw",
            Self::Shutdown => "shutdown",
        }
    }
}

/// The queue the render thread reads and the UI thread writes.
///
/// Plain data, with no lock in it: the lock belongs to the thread that owns the
/// mailbox, so the rules can be checked without spawning anything.
#[derive(Debug)]
pub struct Mailbox {
    queue: VecDeque<Message>,
    capacity: usize,
    dropped: u64,
}

impl Default for Mailbox {
    fn default() -> Self {
        Self::with_capacity(MAILBOX)
    }
}

impl Mailbox {
    /// An empty mailbox that holds up to [`MAILBOX`] messages.
    pub fn new() -> Self {
        Self::default()
    }

    /// An empty mailbox of `capacity` messages.
    pub fn with_capacity(capacity: usize) -> Self {
        Self { queue: VecDeque::with_capacity(capacity.max(1)), capacity: capacity.max(1), dropped: 0 }
    }

    /// Put a message in the queue.
    ///
    /// Returns `true` when the message was queued. `false` means it was folded
    /// into a `Draw` already waiting, or dropped because the queue was full; in
    /// both cases the caller has nothing to do differently, and the count of
    /// what was lost is [`Mailbox::dropped`].
    pub fn push(&mut self, message: Message) -> bool {
        // One wake, one frame: a Draw behind a Draw would paint the same picture
        // twice.
        if message == Message::Draw && self.queue.back() == Some(&Message::Draw) {
            return false;
        }

        // One answer per question: only the newest toggle is still true, so the
        // older one goes before the queue fills with them.
        if let Message::Ligatures(_) = message {
            self.queue.retain(|waiting| !matches!(waiting, Message::Ligatures(_)));
        }

        if self.queue.len() >= self.capacity && !self.make_room() {
            self.dropped += 1;
            return false;
        }

        self.queue.push_back(message);
        true
    }

    /// Take the next message, if there is one.
    pub fn pop(&mut self) -> Option<Message> {
        self.queue.pop_front()
    }

    /// Whether there is nothing to do.
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// How many messages are waiting.
    pub fn len(&self) -> usize {
        self.queue.len()
    }

    /// How many messages were refused since this mailbox was made.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    /// Make space for one message.
    ///
    /// The oldest `Draw` goes first: it is the one whose picture the next `Draw`
    /// will paint again. A shutdown is never the one dropped — the thread would
    /// never stop — so with no `Draw` in the queue the oldest message goes and the
    /// count says something was lost.
    fn make_room(&mut self) -> bool {
        if let Some(at) = self.queue.iter().position(|message| *message == Message::Draw) {
            self.queue.remove(at);
            self.dropped += 1;
            return true;
        }
        // Nothing to fold: a full queue of facts about the window has to lose the
        // oldest one, because the newest is the one that is still true.
        self.queue.pop_front();
        self.dropped += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(n: u8) -> Message {
        Message::State(State { bell_alpha: f32::from(n) / 255.0, ..State::default() })
    }

    #[test]
    fn two_draws_in_a_row_wake_the_thread_once() {
        let mut mailbox = Mailbox::new();
        assert!(mailbox.push(Message::Draw));
        assert!(!mailbox.push(Message::Draw), "the second draw paints the same picture");

        assert_eq!(mailbox.len(), 1);
        assert_eq!(mailbox.dropped(), 0, "a folded draw is not a lost message");
    }

    #[test]
    fn only_the_newest_ligature_answer_is_kept() {
        let mut mailbox = Mailbox::new();
        mailbox.push(Message::Ligatures(true));
        mailbox.push(Message::Ligatures(false));

        assert_eq!(mailbox.len(), 1, "the first answer is not true any more");
        assert_eq!(mailbox.pop(), Some(Message::Ligatures(false)));
    }

    #[test]
    fn a_state_change_between_two_draws_keeps_both() {
        let mut mailbox = Mailbox::new();
        mailbox.push(Message::Draw);
        mailbox.push(state(1));
        mailbox.push(Message::Draw);

        assert_eq!(mailbox.len(), 3, "the draw after the state has something new to draw");
    }

    #[test]
    fn a_full_mailbox_drops_the_oldest_draw_and_not_the_new_one() {
        let mut mailbox = Mailbox::with_capacity(3);
        mailbox.push(Message::Draw);
        mailbox.push(state(1));
        mailbox.push(state(2));
        assert!(mailbox.push(state(3)), "the queue was full but a draw could go");

        // The oldest draw went, so what is left is state, state, state...
        assert_eq!(mailbox.len(), 3);
        assert_eq!(mailbox.dropped(), 1);
        assert_eq!(mailbox.pop(), Some(state(1)));
    }

    #[test]
    fn a_shutdown_is_never_dropped() {
        let mut mailbox = Mailbox::with_capacity(2);
        mailbox.push(Message::Rebuild(30.0));
        mailbox.push(Message::Resize(Options::default()));
        mailbox.push(Message::Shutdown);

        let mut last = None;
        while let Some(message) = mailbox.pop() {
            last = Some(message);
        }
        assert_eq!(last, Some(Message::Shutdown), "the thread has to be able to stop");
    }

    #[test]
    fn an_empty_mailbox_has_nothing_to_do() {
        let mut mailbox = Mailbox::new();

        assert!(mailbox.is_empty());
        assert_eq!(mailbox.pop(), None);
        assert_eq!(mailbox.len(), 0);
    }
}
