//! `log` output, sent to logcat.
//!
//! Every message in this crate already goes through `log::error!` and friends,
//! but `log` alone writes nothing: it needs a logger installed. Without one the
//! renderer's own report of a failure — a shader that did not compile, a surface
//! that could not be made current — was written to nobody, and a black screen on
//! a phone had no explanation anywhere.
//!
//! ## Why not a crate
//!
//! `android_logger` would do this, and it does more: filters, per-tag levels, a
//! builder. This crate needs one tag and five levels, and `liblog` is linked
//! into every Android build already, so the whole logger is one `extern` call.

use std::ffi::CString;

use log::{Level, Log, Metadata, Record};

/// The tag every line carries, so `adb logcat -s drosh-native` is the whole
/// story of the native half.
const TAG: &str = "drosh-native";

// The one function used from `liblog`.
extern "C" {
    // Write one line at `priority` under `tag`; the return is bytes written, or
    // a negative value when the log refused, which nothing here can act on.
    fn __android_log_write(
        priority: i32,
        tag: *const libc::c_char,
        text: *const libc::c_char,
    ) -> i32;
}

/// The logger that writes to logcat.
struct Logcat;

impl Log for Logcat {
    fn enabled(&self, _metadata: &Metadata) -> bool {
        // Filtering is `log`'s job through `set_max_level`; a second filter here
        // would be a second answer to the same question.
        true
    }

    fn log(&self, record: &Record) {
        // A message with an interior NUL cannot cross to C. Dropping it is worse
        // than mangling it, so it is replaced by a note that says so.
        let message = match CString::new(record.args().to_string()) {
            Ok(text) => text,
            Err(_) => match CString::new("<message not representable in C>") {
                Ok(text) => text,
                Err(_) => return,
            },
        };
        let tag = match CString::new(TAG) {
            Ok(tag) => tag,
            Err(_) => return,
        };
        // SAFETY: both strings live until the call returns, and `liblog` copies
        // what it needs before it does.
        unsafe {
            __android_log_write(priority(record.level()), tag.as_ptr(), message.as_ptr());
        }
    }

    fn flush(&self) {}
}

/// The `__android_log_write` priority for a `log` level.
fn priority(level: Level) -> i32 {
    // The values are `android/log.h`'s; the names would need the NDK's headers,
    // which this crate does not include.
    match level {
        Level::Error => 6, // ANDROID_LOG_ERROR
        Level::Warn => 5,  // ANDROID_LOG_WARN
        Level::Info => 4,  // ANDROID_LOG_INFO
        Level::Debug => 3, // ANDROID_LOG_DEBUG
        Level::Trace => 2, // ANDROID_LOG_VERBOSE
    }
}

/// A logger for the crate's own messages.
static LOGCAT: Logcat = Logcat;

/// Send `log` output to logcat from now on.
///
/// Called once, when the library is loaded. A second call is harmless: the
/// first logger stays installed.
pub fn init() {
    if log::set_logger(&LOGCAT).is_ok() {
        log::set_max_level(log::LevelFilter::Debug);
    }
}
