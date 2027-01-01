//! C entry points for the iPhone and iPad app. The readers live in
//! `roomleft_core::phone`, which the Android app shares.
//!
//! Every string returned here was allocated by Rust and must come back through
//! [`roomleft_release`] exactly once.

use roomleft_core::phone;
use std::ffi::{c_char, CStr, CString};

/// Borrow a C string for the length of one call. Null or invalid UTF-8 is `None`.
unsafe fn borrow<'a>(pointer: *const c_char) -> Option<&'a str> {
    if pointer.is_null() {
        return None;
    }
    CStr::from_ptr(pointer).to_str().ok()
}

// The readers write JSON, which escapes a NUL, so the conversion cannot fail
// for their output. A null pointer is still a defined answer for the caller.
fn hand_over(json: String) -> *mut c_char {
    CString::new(json)
        .map(CString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

/// One account's report as the compact row the app stores, or `{"error": code}`.
///
/// # Safety
/// `id` and `report` must each be null or point to a NUL-terminated string
/// that stays valid for the call.
#[no_mangle]
pub unsafe extern "C" fn roomleft_read(
    id: *const c_char,
    report: *const c_char,
    now_ms: i64,
    offset_secs: i32,
) -> *mut c_char {
    hand_over(match (borrow(id), borrow(report)) {
        (Some(id), Some(report)) => phone::read(id, report, now_ms, offset_secs),
        _ => format!(r#"{{"error":"{}"}}"#, phone::INVALID),
    })
}

/// Where a limit is heading from its recorded readings, or `{}`.
///
/// # Safety
/// `samples` must be null or point to a NUL-terminated string that stays valid
/// for the call.
#[no_mangle]
pub unsafe extern "C" fn roomleft_forecast(
    samples: *const c_char,
    start_ms: i64,
    end_ms: i64,
    now_ms: i64,
    offset_secs: i32,
) -> *mut c_char {
    hand_over(match borrow(samples) {
        Some(samples) => phone::outlook(samples, start_ms, end_ms, now_ms, offset_secs),
        None => "{}".into(),
    })
}

/// Free a string returned by this library. Null is ignored.
///
/// # Safety
/// `text` must be null or a pointer returned by this library that has not
/// been released before.
#[no_mangle]
pub unsafe extern "C" fn roomleft_release(text: *mut c_char) {
    if !text.is_null() {
        drop(CString::from_raw(text));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe fn take(pointer: *mut c_char) -> String {
        assert!(!pointer.is_null());
        let text = CStr::from_ptr(pointer).to_str().unwrap().to_owned();
        roomleft_release(pointer);
        text
    }

    #[test]
    fn a_report_crosses_the_boundary_and_back() {
        let id = CString::new("grok").unwrap();
        let report = CString::new(
            r#"{"result":{"subscriptionTier":"Example","config":{
                "currentPeriod":{"type":"WEEKLY","end":"2023-11-14T23:13:20Z"},
                "creditUsagePercent":40}}}"#,
        )
        .unwrap();
        let now = 1_700_000_000_000;
        let row = unsafe { take(roomleft_read(id.as_ptr(), report.as_ptr(), now, 0)) };
        assert!(row.contains(r#""id":"grok""#), "{row}");
        assert!(row.contains(r#""left":60"#), "{row}");
        assert!(row.contains(&format!(r#""checkedAt":{now}"#)), "{row}");
    }

    #[test]
    fn missing_or_broken_input_has_a_fixed_answer() {
        let id = CString::new("claude").unwrap();
        let junk = CString::new("not json").unwrap();
        let unreadable = r#"{"error":"unreadable"}"#;
        unsafe {
            assert_eq!(
                take(roomleft_read(std::ptr::null(), junk.as_ptr(), 1, 0)),
                unreadable
            );
            assert_eq!(
                take(roomleft_read(id.as_ptr(), std::ptr::null(), 1, 0)),
                unreadable
            );
            assert_eq!(
                take(roomleft_read(id.as_ptr(), junk.as_ptr(), 1, 0)),
                unreadable
            );
            assert_eq!(take(roomleft_forecast(std::ptr::null(), 0, 10, 5, 0)), "{}");
            assert_eq!(take(roomleft_forecast(junk.as_ptr(), 0, 10, 5, 0)), "{}");
            roomleft_release(std::ptr::null_mut());
        }
    }

    #[test]
    fn a_forecast_crosses_the_boundary() {
        let hour = 3_600_000_i64;
        let start = 1_700_000_000_000_i64;
        let now = start + 48 * hour;
        let samples = CString::new(format!(
            "[[{},100],[{},80],[{},60]]",
            start + hour,
            start + 24 * hour,
            now
        ))
        .unwrap();
        let text = unsafe {
            take(roomleft_forecast(
                samples.as_ptr(),
                start,
                start + 168 * hour,
                now,
                0,
            ))
        };
        assert!(text.starts_with('{') && text.ends_with('}'), "{text}");
    }
}
