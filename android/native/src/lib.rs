//! JNI entry points for the Android app. The readers themselves live in
//! `roomleft_core::phone`, which the iPhone app shares.

use jni::{
    objects::{JObject, JString},
    sys::{jint, jlong, jstring},
    JNIEnv,
};
use roomleft_core::phone;

fn text(env: &mut JNIEnv, value: &JString) -> Option<String> {
    env.get_string(value).ok().map(Into::into)
}

fn hand_over(env: &mut JNIEnv, json: String) -> jstring {
    env.new_string(json)
        .map(JString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_io_github_faisalmahdy_roomleft_Native_forecast(
    mut env: JNIEnv,
    _receiver: JObject,
    samples: JString,
    start_ms: jlong,
    end_ms: jlong,
    now_ms: jlong,
    offset_secs: jint,
) -> jstring {
    let result = match text(&mut env, &samples) {
        Some(samples) => phone::outlook(&samples, start_ms, end_ms, now_ms, offset_secs),
        None => "{}".into(),
    };
    hand_over(&mut env, result)
}

#[no_mangle]
pub extern "system" fn Java_io_github_faisalmahdy_roomleft_Native_read(
    mut env: JNIEnv,
    _receiver: JObject,
    id: JString,
    report: JString,
    now_ms: jlong,
    offset_secs: jint,
) -> jstring {
    let result = match (text(&mut env, &id), text(&mut env, &report)) {
        (Some(id), Some(report)) => phone::read(&id, &report, now_ms, offset_secs),
        _ => format!(r#"{{"error":"{}"}}"#, phone::INVALID),
    };
    hand_over(&mut env, result)
}
