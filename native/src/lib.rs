//! libdrosh — the Drosh terminal's native half.
//!
//! Three things live here and nothing else:
//!
//! 1. **The VT terminal.** `libghostty-vt` owns the grid, the parser, the
//!    scrollback, the keyboard protocol and the graphics protocol. This crate
//!    does not reimplement any of it; it drives it.
//! 2. **The PTY.** A child process and the pseudoterminal it talks to, with
//!    Ghostty's own `forkpty`/`setsid`/`TIOCSCTTY` ordering, which is the part
//!    that is easy to get subtly wrong.
//! 3. **Shell integration.** `OSC 133` and `OSC 7` are parsed by the engine but
//!    not exposed by it, so a tap on the PTY's output keeps the few facts the UI
//!    needs.
//!
//! The Kotlin side never sees a grid. It sees a frame: a flat, fixed-layout
//! buffer of cells and a small header, which it turns into quads. That split is
//! deliberate — every screen bug of the previous engine came from two languages
//! disagreeing about the grid.

// Every call into the engine happens inside a function that is `unsafe` because
// that is what it does. Wrapping each of the forty calls in its own block adds
// nesting, not audit surface, so the crate opts into the edition-2021 default.
#![allow(unsafe_op_in_unsafe_fn)]
#![allow(non_snake_case)]
#![allow(dead_code)]

// The engine's own surface and everything that drives it. Without the
// `engine` feature the crate is only the renderer's rules — which is what
// the tests build, because the engine's library is an Android library and
// a test binary on a build machine cannot link it.
// `block` is engine-independent: the OSC 133 recorder and its wire format are
// pure Rust, so the host's test run exercises them too.
pub mod block;
#[cfg(feature = "engine")]
pub mod bell;
#[cfg(feature = "engine")]
pub mod clipboard;
// The rootfs installer is engine-independent: its manifests, download,
// checksum and archive rules are the parts `cargo test --no-default-features`
// can run on the build machine.
pub mod distro;
pub mod font;
#[cfg(feature = "engine")]
pub mod ghostty;
// The modifier key row: catalog, sticky modifiers and press resolution. Pure
// Rust, so the host's test build covers it, with the engine-facing encoder
// behind the `engine` feature inside the module.
pub mod keys;
// The logger that makes the lines above visible on a phone. Android only: on a
// build machine the test runner installs its own.
#[cfg(target_os = "android")]
pub mod logcat;
#[cfg(feature = "engine")]
pub mod png;
#[cfg(feature = "engine")]
pub mod pty;
pub mod renderer;
pub mod rootfs;
#[cfg(feature = "engine")]
pub mod session;
#[cfg(feature = "engine")]
pub mod shell;

#[cfg(feature = "engine")]
pub mod jni;

/// Install a panic hook that logs instead of unwinding.
///
/// A panic that reaches the JVM takes the process down with a message nobody
/// reads. This at least names what happened before it does.
pub fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        log::error!("drosh-native: panic: {info}");
    }));
}

/// Make the crate's `log` lines visible, and a panic a line instead of a crash
/// with no message.
///
/// Called from `JNI_OnLoad`, so it runs once per process, before any entry
/// point can fail. Without it every report the native half makes is written to
/// a logger that does not exist, which is how a blank screen came with no
/// explanation.
#[cfg(target_os = "android")]
pub fn install_logging() {
    logcat::init();
    install_panic_hook();
}

/// Nothing to install: a build-machine build has no logcat to write to.
#[cfg(not(target_os = "android"))]
pub fn install_logging() {}
