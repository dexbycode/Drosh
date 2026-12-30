//! The renderer's JNI surface: eight calls, and no terminal logic.
//!
//! The Kotlin side is `NativeRenderer` in
//! `dev/drosh/terminal/engine/ffi/RendererBindings.kt`. Its `external fun` names
//! decide the symbols below, so moving either side is a link error on a device
//! and nothing in the build — `tools/check-jni-symbols.py` is the check that
//! catches it.
//!
//! ## What crosses the boundary
//!
//! Values only: a `Surface`, a pixel size, a scale, three colours and a cursor.
//! Nothing the app can hold is a renderer, so there is no second owner of the
//! context and no way for Kotlin to draw with it. A draw is answered with the
//! frame producer's own counters and nothing else.
//!
//! ## Why the work happens on the render thread
//!
//! These functions are called on the UI thread and return at once. They post a
//! message and the render thread does the work: a GL call can wait for the panel,
//! and a keyboard that waits for the panel drops keys. The one exception is
//! [`Java_dev_drosh_terminal_engine_ffi_RendererBindings_nativeCreate`], which
//! takes the `ANativeWindow` from the `Surface` while the caller still owns it.
//! The context itself is made on the render thread, because EGL makes a context
//! current on the thread that created it.

use std::collections::HashMap;
use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use jni::sys::{jclass, jfloat, jint, jlong, jobject, JNIEnv as RawEnv};
use jni::JNIEnv;

use crate::renderer::backend::{Backend as _, Options};
use crate::renderer::generic::cursor::{Cursor, CursorShape};
use crate::renderer::generic::{DrawResult, State};
use crate::renderer::gl::{GlBackend, GlConfig, GlError};
use crate::renderer::message::Message;
use crate::renderer::producer::Producer;
use crate::renderer::size::CellMetrics;
use crate::renderer::thread::{RenderThread, Target};

extern "C" {
    /// The NDK's bridge from a Kotlin `Surface` to the window behind it.
    ///
    /// The returned window is a reference the caller owns; it is released with
    /// `ANativeWindow_release` when this handle is destroyed.
    fn ANativeWindow_fromSurface(env: *mut RawEnv, surface: jobject) -> *mut c_void;

    /// Drop the reference `ANativeWindow_fromSurface` took.
    fn ANativeWindow_release(window: *mut c_void);
}

/// What Kotlin holds, as a `jlong`: a pointer to this.
struct RendererHandle {
    /// The render thread, which owns the context and the buffers.
    thread: RenderThread,
    /// The latest surface/cell/scroll options, kept so a resize or attach does
    /// not reset the fields it did not mean to change.
    options: Mutex<Options>,
    /// What the app last asked for, as one value.
    ///
    /// Kept here and not on the render thread because it is the app's, not the
    /// drawing's: the cursor and the surface colour arrive in separate calls, and
    /// each message carries the whole state so a cursor call cannot blank the
    /// background it was set with.
    state: Mutex<State>,
}

/// The render thread's half: one GL context, one window and one session.
struct SurfaceTarget {
    /// The window, as an address.
    ///
    /// An address and not a pointer, because the value crosses to the render
    /// thread and a raw pointer is not `Send`. The type system is right that two
    /// threads sharing a window is a bug; there is one thread, and this is how
    /// that thread holds it.
    window: usize,
    /// The session whose frames are drawn, as Kotlin holds it.
    session: jlong,
    /// The renderer and the frame producer, made with the first draw.
    producer: Option<Producer>,
    state: State,
    size: Options,
    /// The pixel size glyphs are rasterised at, as the app last asked.
    font_px: f32,
    /// Whether ligatures are on, as the app last said. Kept here because the
    /// global in `font` only learns it when there is a producer to tell.
    ligatures: bool,
    /// True while there is no window to draw into.
    lost: bool,
}

impl Drop for SurfaceTarget {
    fn drop(&mut self) {
        // The window reference is this target's: the thread releases it when it
        // stops, and a window released by the UI thread could be released while
        // the drawing thread is still using it.
        if self.window != 0 {
            unsafe { ANativeWindow_release(self.window as *mut c_void) };
            self.window = 0;
        }
    }
}

impl SurfaceTarget {
    fn new(window: usize, session: jlong, size: Options) -> Self {
        Self {
            window,
            session,
            producer: None,
            state: State::default(),
            size,
            font_px: 0.0,
            ligatures: false,
            lost: false,
        }
    }

    /// The renderer, brought up the first time it is asked for.
    ///
    /// Bringing it up here rather than in `create` is what puts the context on the
    /// thread that draws. A failure leaves the renderer empty and reports again on
    /// the next call rather than retrying inside one frame.
    fn gl(&mut self) -> Result<&mut Producer, GlError> {
        if self.producer.is_none() {
            let mut backend = GlBackend::new(GlConfig::terminal())?;
            unsafe { backend.attach(self.window as *mut c_void) }?;
            backend.resize(self.size)?;
            let mut producer = Producer::new(self.session, backend, self.font_px);
            producer.ligatures(self.ligatures);
            producer.resize(self.size)?;
            *producer.state() = self.state;
            self.producer = Some(producer);
        }
        self.producer.as_mut().ok_or(GlError::Surface("the renderer could not be made"))
    }
}

impl Target for SurfaceTarget {
    type Error = GlError;

    fn resize(&mut self, options: Options) -> Result<(), Self::Error> {
        self.size = options;
        if self.lost {
            return Ok(());
        }
        self.gl()?.resize(options)
    }

    fn cell(&mut self, cell: CellMetrics) -> Result<(), Self::Error> {
        self.size.cell = cell;
        if self.lost {
            return Ok(());
        }
        self.gl()?.cell(cell)
    }

    fn rebuild(&mut self, size_px: f32) -> Result<(), Self::Error> {
        // The size is remembered even while there is no renderer: a font that
        // arrived before the surface is the first size the atlases are made at.
        if size_px > 0.0 {
            self.font_px = size_px;
        }
        if self.lost || self.font_px <= 0.0 {
            return Ok(());
        }
        let size_px = self.font_px;
        self.gl()?.font(size_px);
        Ok(())
    }

    fn ligatures(&mut self, enabled: bool) -> Result<(), Self::Error> {
        // Remembered with no surface too: the first frame after one arrives
        // must be shaped with the setting the user chose, not the default.
        self.ligatures = enabled;
        if let Some(producer) = self.producer.as_mut() {
            producer.ligatures(enabled);
        }
        Ok(())
    }

    fn set_state(&mut self, state: State) -> Result<(), Self::Error> {
        self.state = state;
        if let Some(producer) = self.producer.as_mut() {
            *producer.state() = state;
        }
        Ok(())
    }

    fn bell(&mut self) -> Result<(), Self::Error> {
        if self.lost {
            return Ok(());
        }
        if let Some(producer) = self.producer.as_mut() {
            producer.bell();
        }
        Ok(())
    }

    fn scroll(&mut self, offset_px: f32) -> Result<(), Self::Error> {
        self.size.scroll_offset_px = offset_px;
        if self.lost {
            return Ok(());
        }
        self.gl()?.scroll(offset_px)
    }

    fn repaint(&mut self) -> Result<(), Self::Error> {
        if self.lost {
            return Ok(());
        }
        if let Some(producer) = self.producer.as_mut() {
            producer.repaint();
        }
        Ok(())
    }

    fn attach(&mut self, window: usize, options: Options) -> Result<(), Self::Error> {
        if window == 0 {
            return Ok(());
        }
        self.size = options;
        self.lost = false;
        let previous = self.window;
        let had_producer = self.producer.is_some();
        self.window = window;
        let size = self.size;
        let producer = self.gl()?;
        if had_producer {
            // A fresh producer was already attached by `gl`; only an existing
            // context needs to move to the new window.
            unsafe { producer.attach(window as *mut c_void)? };
            producer.resize(size)?;
        }
        if previous != 0 && previous != window {
            unsafe { ANativeWindow_release(previous as *mut c_void) };
        }
        Ok(())
    }

    fn surface_lost(&mut self) -> Result<(), Self::Error> {
        self.lost = true;
        if let Some(producer) = self.producer.as_mut() {
            // The window goes; the context, the programs and the atlas stay. A
            // keyboard opening or a rotation is this, many times a session.
            producer.detach();
        }
        if self.window != 0 {
            unsafe { ANativeWindow_release(self.window as *mut c_void) };
            self.window = 0;
        }
        Ok(())
    }

    fn frame_interval(&self) -> Option<Duration> {
        if self.lost {
            return None;
        }
        self.producer.as_ref()?.frame_interval()
    }

    fn animate(&mut self) -> Result<Option<DrawResult>, Self::Error> {
        if self.lost {
            return Ok(None);
        }
        match self.producer.as_mut() {
            Some(producer) => producer.animate(),
            None => Ok(None),
        }
    }

    fn draw(&mut self) -> Result<DrawResult, Self::Error> {
        if self.lost {
            // Nothing to draw into is not a failure: the view went away before
            // this frame was asked for.
            return Ok(DrawResult::default());
        }
        self.gl()?.draw()
    }

    fn present(&mut self) -> Result<(), Self::Error> {
        if self.lost {
            return Ok(());
        }
        self.gl()?.present()
    }
}

/// One live renderer, behind a lock.
///
/// The lock is what makes a call safe against a destroy that runs at the same
/// time: a call holds it while it posts, and `nativeDestroy` takes the renderer
/// out under the same lock before dropping it. A raw pointer would free the
/// allocation under a call that had already read it.
type Slot = Arc<Mutex<Option<RendererHandle>>>;

/// The renderers this library has made, by the id Kotlin holds.
fn registry() -> &'static Mutex<HashMap<jlong, Slot>> {
    static REGISTRY: OnceLock<Mutex<HashMap<jlong, Slot>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The id for the next renderer. Ids are never reused, so a stale `jlong` from
/// a destroyed renderer names nothing rather than another pane's picture.
fn next_id() -> jlong {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed) as jlong
}

/// The slot behind a `jlong`, or `None` when it names no live renderer.
fn lookup(handle: jlong) -> Option<Slot> {
    if handle <= 0 {
        return None;
    }
    let registry = registry().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    registry.get(&handle).cloned()
}

/// Run `call` on the renderer `handle` names, if it is still alive.
///
/// The lock is held for the whole call, so a `nativeDestroy` on another thread
/// waits for it and the renderer cannot be dropped mid-call.
fn with<R>(handle: jlong, call: impl FnOnce(&RendererHandle) -> R) -> Option<R> {
    let slot = lookup(handle)?;
    let guard = slot.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.as_ref().map(call)
}

/// A packed ARGB colour as the shaders take it: `0.0`..`1.0` per channel.
fn colour(argb: jint) -> [f32; 4] {
    let packed = argb as u32;
    let channel = |shift: u32| ((packed >> shift) & 0xFF) as f32 / 255.0;
    [channel(16), channel(8), channel(0), channel(24)]
}

/// The engine's cursor shape as the renderer draws it.
///
/// The engine reports Ghostty's own numbers: 0 bar, 1 block, 2 underline,
/// 3 hollow block. Anything else is a shape this build does not know — an
/// engine newer than the renderer — and a block is the shape every terminal
/// starts with, so that is the answer.
fn shape(shape: jint) -> CursorShape {
    match shape {
        0 => CursorShape::Bar,
        2 => CursorShape::Underline,
        3 => CursorShape::HollowBlock,
        _ => CursorShape::Block,
    }
}

/// Change one field of the state and send the whole of it.
fn post_state(renderer: &RendererHandle, change: impl FnOnce(&mut State)) {
    let mut state = renderer.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    change(&mut state);
    let snapshot = *state;
    drop(state);
    renderer.thread.post(Message::State(snapshot));
}

#[no_mangle]
pub extern "system" fn Java_dev_drosh_terminal_engine_ffi_RendererBindings_nativeCreate(
    env: JNIEnv,
    _class: jclass,
    session: jlong,
    surface: jobject,
    width: jint,
    height: jint,
    scale: jfloat,
) -> jlong {
    let created = catch_unwind(AssertUnwindSafe(|| {
        if surface.is_null() || width <= 0 || height <= 0 || scale <= 0.0 {
            return 0;
        }
        // The Kotlin `Surface` stays the caller's; the window is a reference of our
        // own, released when the handle is destroyed.
        let window = unsafe { ANativeWindow_fromSurface(env.get_raw(), surface) };
        if window.is_null() {
            log::error!("drosh-native: the surface has no native window");
            return 0;
        }

        // The cell is set by the font, which is not wired into this path yet: the
        // surface is measured and the grid comes later.
        let size = Options {
            width: width as u32,
            height: height as u32,
            scale,
            cell: CellMetrics::default(),
            scroll_offset_px: 0.0,
        };
        match RenderThread::spawn(SurfaceTarget::new(window as usize, session, size)) {
            Ok(thread) => {
                log::info!(
                    "drosh-native: renderer up for a {width}x{height} surface at {scale}"
                );
                let handle = RendererHandle {
                    thread,
                    options: Mutex::new(size),
                    state: Mutex::new(State::default()),
                };
                let id = next_id();
                let mut registry = registry().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
                registry.insert(id, Arc::new(Mutex::new(Some(handle))));
                drop(registry);
                id
            }
            Err(error) => {
                log::error!("drosh-native: the render thread could not start: {error}");
                unsafe { ANativeWindow_release(window) };
                0
            }
        }
    }));
    created.unwrap_or(0)
}

#[no_mangle]
pub extern "system" fn Java_dev_drosh_terminal_engine_ffi_RendererBindings_nativeResize(
    _env: JNIEnv,
    _class: jclass,
    handle: jlong,
    width: jint,
    height: jint,
    scale: jfloat,
) {
    let _ = catch_unwind(|| {
        if width <= 0 || height <= 0 || scale <= 0.0 {
            return;
        }
        let _ = with(handle, |renderer| {
            let mut options = renderer.options.lock().unwrap_or_else(|p| p.into_inner());
            options.width = width as u32;
            options.height = height as u32;
            options.scale = scale;
            renderer.thread.post(Message::Resize(*options));
        });
    });
}

#[no_mangle]
pub extern "system" fn Java_dev_drosh_terminal_engine_ffi_RendererBindings_nativeSetCell(
    _env: JNIEnv,
    _class: jclass,
    handle: jlong,
    width: jfloat,
    height: jfloat,
) {
    let _ = catch_unwind(|| {
        if width <= 0.0 || height <= 0.0 {
            return;
        }
        let cell = CellMetrics { width, height };
        let _ = with(handle, |renderer| {
            let mut options = renderer.options.lock().unwrap_or_else(|p| p.into_inner());
            options.cell = cell;
            renderer.thread.post(Message::Cell(cell));
        });
    });
}

#[no_mangle]
pub extern "system" fn Java_dev_drosh_terminal_engine_ffi_RendererBindings_nativeDraw(
    _env: JNIEnv,
    _class: jclass,
    handle: jlong,
) {
    let _ = catch_unwind(|| {
        let _ = with(handle, |renderer| renderer.thread.post(Message::Draw));
    });
}

#[no_mangle]
pub extern "system" fn Java_dev_drosh_terminal_engine_ffi_RendererBindings_nativeSetFont(
    _env: JNIEnv,
    _class: jclass,
    handle: jlong,
    size_px: jfloat,
) {
    let _ = catch_unwind(|| {
        if size_px <= 0.0 {
            return;
        }
        let _ = with(handle, |renderer| renderer.thread.post(Message::Rebuild(size_px)));
    });
}

/// Whether adjacent cells may shape into the font's ligatures.
///
/// A fact about the font, so it reaches the renderer as a message rather than a
/// flag read per frame: the rows are shaped again on the render thread.
#[no_mangle]
pub extern "system" fn Java_dev_drosh_terminal_engine_ffi_RendererBindings_nativeSetLigatures(
    _env: JNIEnv,
    _class: jclass,
    handle: jlong,
    enabled: jni::sys::jboolean,
) {
    let enabled = enabled != 0;
    let _ = catch_unwind(|| {
        let _ = with(handle, |renderer| renderer.thread.post(Message::Ligatures(enabled)));
    });
}

#[no_mangle]
pub extern "system" fn Java_dev_drosh_terminal_engine_ffi_RendererBindings_nativeSetPalette(
    _env: JNIEnv,
    _class: jclass,
    handle: jlong,
    background: jint,
    foreground: jint,
) {
    let _ = catch_unwind(|| {
        // The background is the surface's own colour; the foreground is what a
        // cell with no colour of its own is painted with. Only the surface colour
        // is used today: the frame producer that reads the foreground is not wired
        // yet, and a window has a colour before it has text.
        let _ = foreground;
        let _ = with(handle, |renderer| post_state(renderer, |state| state.surface = colour(background)));
    });
}

#[no_mangle]
pub extern "system" fn Java_dev_drosh_terminal_engine_ffi_RendererBindings_nativeSetCursor(
    _env: JNIEnv,
    _class: jclass,
    handle: jlong,
    column: jint,
    row: jint,
    shape_kind: jint,
    colour_argb: jint,
) {
    let _ = catch_unwind(|| {
        if column < 0 {
            return;
        }
        let cursor = Cursor::new(column as u32, row, shape(shape_kind), colour(colour_argb));
        let _ = with(handle, |renderer| post_state(renderer, |state| state.cursor = Some(cursor)));
    });
}

#[no_mangle]
pub extern "system" fn Java_dev_drosh_terminal_engine_ffi_RendererBindings_nativeSurfaceLost(
    _env: JNIEnv,
    _class: jclass,
    handle: jlong,
) {
    let _ = catch_unwind(|| {
        let _ = with(handle, |renderer| renderer.thread.post(Message::SurfaceLost));
    });
}

/// A program rang the bell: the flash starts on the render thread's clock.
#[no_mangle]
pub extern "system" fn Java_dev_drosh_terminal_engine_ffi_RendererBindings_nativeBell(
    _env: JNIEnv,
    _class: jclass,
    handle: jlong,
) {
    let _ = catch_unwind(|| {
        let _ = with(handle, |renderer| renderer.thread.post(Message::Bell));
    });
}

/// The colour the bell's wash is in, as packed ARGB.
#[no_mangle]
pub extern "system" fn Java_dev_drosh_terminal_engine_ffi_RendererBindings_nativeSetBellColour(
    _env: JNIEnv,
    _class: jclass,
    handle: jlong,
    argb: jint,
) {
    let _ = catch_unwind(|| {
        let _ = with(handle, |renderer| {
            post_state(renderer, |state| state.bell_colour = colour(argb))
        });
    });
}

/// The picture's sub-row shift, in pixels.
#[no_mangle]
pub extern "system" fn Java_dev_drosh_terminal_engine_ffi_RendererBindings_nativeSetScroll(
    _env: JNIEnv,
    _class: jclass,
    handle: jlong,
    offset_px: jfloat,
) {
    let _ = catch_unwind(|| {
        if !offset_px.is_finite() {
            return;
        }
        let _ = with(handle, |renderer| {
            if let Ok(mut options) = renderer.options.lock() {
                options.scroll_offset_px = offset_px;
            }
            renderer.thread.post(Message::ScrollOffset(offset_px))
        });
    });
}

/// Paint the whole picture again: a selection or a highlight changed the cells
/// without the engine marking their rows dirty.
#[no_mangle]
pub extern "system" fn Java_dev_drosh_terminal_engine_ffi_RendererBindings_nativeRepaint(
    _env: JNIEnv,
    _class: jclass,
    handle: jlong,
) {
    let _ = catch_unwind(|| {
        let _ = with(handle, |renderer| renderer.thread.post(Message::Repaint));
    });
}

/// A window came back — the keyboard closed, the view was re-attached — and the
/// renderer draws into it without rebuilding its context or its atlas.
///
/// The window is released here when the message could not be queued, so a
/// renderer that died between the two calls does not leak the reference.
#[no_mangle]
pub extern "system" fn Java_dev_drosh_terminal_engine_ffi_RendererBindings_nativeAttach(
    env: JNIEnv,
    _class: jclass,
    handle: jlong,
    surface: jobject,
    width: jint,
    height: jint,
    scale: jfloat,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if surface.is_null() || width <= 0 || height <= 0 || scale <= 0.0 {
            return;
        }
        let window = unsafe { ANativeWindow_fromSurface(env.get_raw(), surface) };
        if window.is_null() {
            log::error!("drosh-native: the surface has no native window");
            return;
        }
        let queued = with(handle, |renderer| {
            let mut options = renderer.options.lock().unwrap_or_else(|p| p.into_inner());
            options.width = width as u32;
            options.height = height as u32;
            options.scale = scale;
            renderer
                .thread
                .post(Message::Attach { window: window as usize, options: *options })
        });
        if queued != Some(true) {
            unsafe { ANativeWindow_release(window) };
        }
    }));
}

#[no_mangle]
pub extern "system" fn Java_dev_drosh_terminal_engine_ffi_RendererBindings_nativeDestroy(
    _env: JNIEnv,
    _class: jclass,
    handle: jlong,
) {
    let _ = catch_unwind(|| {
        if handle <= 0 {
            return;
        }
        // The id is taken out of the registry first, so no new call can reach
        // this renderer, then the renderer is taken out under its own lock: a
        // call already inside waits there and finishes before the drop. The drop
        // stops the render thread before the window goes — a window released
        // under a live context is a driver crash rather than an error.
        let slot = {
            let mut registry = registry().lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            registry.remove(&handle)
        };
        let Some(slot) = slot else { return };
        let taken = {
            let mut guard = slot.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.take()
        };
        // The render thread's target releases the window as it stops: a window
        // released here could be one the thread is still drawing into.
        drop(taken);
    });
}
