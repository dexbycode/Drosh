//! The rootfs boundary: download, verify, extract and distro manifests.
//!
//! The installer itself lives in `native/src/rootfs/` and `native/src/distro.rs`
//! and is deliberately free of JNI. This file is the only place that crosses
//! the boundary: it reads the arguments, calls the installer, and turns a
//! failure into a string the Kotlin side maps onto an exception. No download,
//! digest or extraction rule lives here.
//!
//! ## Answers
//!
//! `nativeInstall` returns `null` on success or a message:
//!
//! ```text
//! cancelled                  the progress sink asked to stop
//! not-installable: <note>    the manifest ships without a verified digest
//! <anything else>            the failure's own text
//! ```
//!
//! The Kotlin side (`NativeRootfs`) is the one that classifies those strings;
//! this file does not invent a second vocabulary.
//!
//! ## Panics
//!
//! A panic across the JNI boundary aborts the process, so every entry point is
//! wrapped in `catch_unwind`. A panic becomes an error string, never an abort.

use std::panic::{catch_unwind, AssertUnwindSafe};

use jni::objects::{JClass, JObject, JString};
use jni::JNIEnv;

use super::{jstring, new_string, read_string};
use crate::distro;
use crate::rootfs::{self, RootfsEvent};

/// Every distro id this build ships, or null when the array could not be made.
#[no_mangle]
pub extern "system" fn Java_dev_drosh_linux_native_NativeRootfsBindings_nativeDistroIds(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    let result = catch_unwind(AssertUnwindSafe(|| {
        let ids: Vec<String> = distro::manifests()
            .iter()
            .map(|manifest| manifest.id.clone())
            .collect();
        let array =
            match env.new_object_array(ids.len() as i32, "java/lang/String", JObject::null()) {
                Ok(array) => array,
                Err(error) => {
                    log::warn!("drosh-native: a distro id array could not be made: {error}");
                    return std::ptr::null_mut();
                }
            };
        for (index, id) in ids.iter().enumerate() {
            let text = match env.new_string(id) {
                Ok(text) => text,
                Err(error) => {
                    log::warn!("drosh-native: a distro id could not be made: {error}");
                    return std::ptr::null_mut();
                }
            };
            if let Err(error) = env.set_object_array_element(&array, index as i32, &text) {
                log::warn!("drosh-native: a distro id could not be stored: {error}");
                return std::ptr::null_mut();
            }
        }
        array.into_raw()
    }));
    match result {
        Ok(raw) => raw,
        Err(_) => {
            log::error!("drosh-native: nativeDistroIds panicked");
            std::ptr::null_mut()
        }
    }
}

/// The package manager for `id`, in the manifest's spelling, or null.
#[no_mangle]
pub extern "system" fn Java_dev_drosh_linux_native_NativeRootfsBindings_nativePackageManager(
    mut env: JNIEnv,
    _class: JClass,
    id: JString,
) -> jstring {
    let wanted = read_string(&mut env, &id);
    let result = catch_unwind(AssertUnwindSafe(|| {
        let manager = distro::find(&wanted).map(|manifest| manifest.package_manager.as_str());
        match manager {
            Some(name) => new_string(&mut env, name),
            None => std::ptr::null_mut(),
        }
    }));
    match result {
        Ok(raw) => raw,
        Err(_) => {
            log::error!("drosh-native: nativePackageManager panicked for `{wanted}`");
            std::ptr::null_mut()
        }
    }
}

/// Download, verify and extract `id` into `destination`.
///
/// Returns null on success or a message (see the module comment). The progress
/// sink is optional: without one the install still runs, it just cannot be
/// cancelled and reports nothing.
#[no_mangle]
pub extern "system" fn Java_dev_drosh_linux_native_NativeRootfsBindings_nativeInstall(
    mut env: JNIEnv,
    _class: JClass,
    id: JString,
    destination: JString,
    progress: JObject,
) -> jstring {
    let wanted = read_string(&mut env, &id);
    let target = read_string(&mut env, &destination);

    // The sink is a Java object; calling it from the Rust thread is what the
    // AttachCurrentThread dance would be for. The Kotlin installer already
    // runs this on its own IO thread and passes a plain Kotlin lambda, so the
    // sink is invoked through the JNIEnv the call arrived on, on this thread.
    let result = catch_unwind(AssertUnwindSafe(|| {
        let Some(manifest) = distro::find(&wanted) else {
            return answer(&mut env, &format!("unknown distro `{wanted}`"));
        };
        let path = std::path::Path::new(&target);

        // One sink for the whole install, reused across events. `JObject` is a
        // thin wrapper over the JNI reference; cloning it is a pointer copy,
        // not a global reference.
        let mut sink_ref = progress;

        let mut report = |event: RootfsEvent| -> bool {
            match event {
                // Downloading is the only phase the UI draws a bar for; the
                // others are one-shot transitions it logs.
                RootfsEvent::Downloading {
                    downloaded,
                    total,
                    bytes_per_second,
                } => report_progress(
                    &mut env,
                    &mut sink_ref,
                    rootfs::PHASE_DOWNLOADING,
                    downloaded,
                    total,
                    bytes_per_second,
                ),
                RootfsEvent::Verifying => {
                    report_progress(&mut env, &mut sink_ref, rootfs::PHASE_VERIFYING, 0, 0, 0)
                }
                RootfsEvent::Extracting => {
                    report_progress(&mut env, &mut sink_ref, rootfs::PHASE_EXTRACTING, 0, 0, 0)
                }
            }
        };

        match rootfs::install_rootfs(manifest, path, &mut report) {
            Ok(()) => std::ptr::null_mut(),
            Err(rootfs::RootfsError::Cancelled) => answer(&mut env, "cancelled"),
            Err(rootfs::RootfsError::Manifest(error)) => {
                // A placeholder digest is a deliberate state, not a failure:
                // the manifest ships but is not installable yet.
                answer(&mut env, &format!("not-installable: {error}"))
            }
            Err(error) => answer(&mut env, &format!("{error}")),
        }
    }));

    match result {
        Ok(raw) => raw,
        Err(_) => {
            log::error!("drosh-native: nativeInstall panicked for `{wanted}`");
            answer(&mut env, &format!("installer panicked for `{wanted}`"))
        }
    }
}

/// Ask the Kotlin progress sink whether to keep going.
///
/// A null sink, or one that cannot be called, means "carry on": losing the
/// progress display must not fail an install.
fn report_progress(
    env: &mut JNIEnv,
    sink: &mut JObject,
    phase: i32,
    downloaded: u64,
    total: u64,
    bytes_per_second: u64,
) -> bool {
    if sink.is_null() {
        return true;
    }
    // The sink is a Kotlin `fun interface`; its single method is `onProgress`.
    let result = env.call_method(
        sink,
        "onProgress",
        "(IJJJ)Z",
        &[
            jni::objects::JValue::Int(phase),
            jni::objects::JValue::Long(downloaded as i64),
            jni::objects::JValue::Long(total as i64),
            jni::objects::JValue::Long(bytes_per_second as i64),
        ],
    );
    match result {
        Ok(value) => value.z().unwrap_or(true),
        Err(error) => {
            log::warn!("drosh-native: the progress sink could not be called: {error}");
            true
        }
    }
}

/// A Java string for an answer, or null when the string could not be made.
fn answer(env: &mut JNIEnv, text: &str) -> jstring {
    new_string(env, text)
}
