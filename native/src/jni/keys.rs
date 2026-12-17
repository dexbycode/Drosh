//! The modifier key row's boundary: six thin entry points over `crate::keys`;
//! the catalog is snapshotted before the session is locked, never the reverse.

use jni::objects::{JByteArray, JClass, JString};
use jni::JNIEnv;

use super::{copy_byte_array, jint, jlong, jstring, new_string, read_string, session_lock};
use crate::keys::dispatch::{
    apply_layout_json, catalog_json, press_into, write_text_into, PressOutcome, KEY_SEQUENCE_MAX,
};
use crate::keys::Gesture;

#[no_mangle]
pub extern "system" fn Java_dev_drosh_terminal_engine_native_NativeKeyRow_nativeCatalog(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    new_string(&mut env, &catalog_json())
}

#[no_mangle]
pub extern "system" fn Java_dev_drosh_terminal_engine_native_NativeKeyRow_nativeApplyLayout(
    mut env: JNIEnv,
    _class: JClass,
    json: JString,
) -> jstring {
    let text = read_string(&mut env, &json.into_raw());
    match apply_layout_json(&text) {
        Some(catalog) => new_string(&mut env, &catalog),
        None => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub extern "system" fn Java_dev_drosh_terminal_engine_native_NativeKeyRow_nativePress(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
    key_id: jint,
    gesture: jint,
    out: JByteArray,
) -> jint {
    let mut scratch = [0u8; KEY_SEQUENCE_MAX];
    let written = {
        // The catalog snapshot is taken before the session lock, never after.
        let Some(mut session) = session_lock(handle) else {
            return -1;
        };
        let gesture = if gesture == 1 { Gesture::LongPress } else { Gesture::Tap };
        match press_into(&mut session, key_id.max(0) as u32, gesture, &mut scratch) {
            PressOutcome::Unknown => return -1,
            PressOutcome::Modifier => 0,
            PressOutcome::Encoded(count) => count,
        }
        // The guard drops here; the copy out does not need the session.
    };
    if written == 0 {
        return 0;
    }
    if copy_byte_array(&mut env, &out, &scratch[..written]).is_err() {
        return -2;
    }
    written as jint
}

#[no_mangle]
pub extern "system" fn Java_dev_drosh_terminal_engine_native_NativeKeyRow_nativeText(
    mut env: JNIEnv,
    _class: JClass,
    handle: jlong,
    text: JString,
    out: JByteArray,
) -> jint {
    let text = read_string(&mut env, &text.into_raw());
    let capacity = match env.get_array_length(&out) {
        Ok(length) => length.max(0) as usize,
        Err(_) => return -2,
    };
    let mut buffer = vec![0u8; capacity];
    let outcome = {
        let Some(mut session) = session_lock(handle) else {
            return -1;
        };
        write_text_into(&mut session, &text, &mut buffer)
    };
    let Some(written) = outcome else { return -3 };
    if written == 0 {
        return 0;
    }
    if copy_byte_array(&mut env, &out, &buffer[..written]).is_err() {
        return -2;
    }
    written as jint
}

#[no_mangle]
pub extern "system" fn Java_dev_drosh_terminal_engine_native_NativeKeyRow_nativeModifiers(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) -> jint {
    match session_lock(handle) {
        Some(session) => session.sticky().mask() as jint,
        None => 0,
    }
}

#[no_mangle]
pub extern "system" fn Java_dev_drosh_terminal_engine_native_NativeKeyRow_nativeResetModifiers(
    _env: JNIEnv,
    _class: JClass,
    handle: jlong,
) {
    if let Some(mut session) = session_lock(handle) {
        session.sticky_mut().clear();
    }
}

