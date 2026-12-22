//! Convert provider reports into a compact, account-free snapshot for Android.

use chrono::{DateTime, FixedOffset, TimeDelta, Utc};
use jni::{
    objects::{JObject, JString},
    sys::{jint, jlong, jstring},
    JNIEnv,
};
use roomleft_core::{
    antigravity, claude, codex, forecast, grok, view, ProviderId, ProviderState, ReadError, Scope,
    Snapshot,
};
use serde_json::{json, Value};

const INVALID: &str = "unreadable";

fn failure(error: ReadError) -> &'static str {
    match error {
        ReadError::SignedOut => "signed_out",
        ReadError::SpentTokens => "spent",
        ReadError::Unreadable(_) => INVALID,
    }
}

// The desktop parser tolerates some older envelopes. For unattended Android
// checks we also require explicit evidence that the report was free.
fn check_usage(report: &Value) -> Result<(), &'static str> {
    let turns = report["num_turns"].as_u64();
    let usage = &report["usage"];
    for counter in [
        "input_tokens",
        "output_tokens",
        "cache_creation_input_tokens",
        "cache_read_input_tokens",
        "cache_read_tokens",
        "thinking_tokens",
        "total_tokens",
    ] {
        if usage[counter].as_u64().is_some_and(|n| n > 0) {
            return Err("spent");
        }
    }
    if turns.is_some_and(|n| n > 0) {
        return Err("spent");
    }
    if (turns != Some(0) || !usage.is_object())
        && report["is_error"] != true
        && report["status"] != "ERROR"
    {
        return Err(INVALID);
    }
    Ok(())
}

// Reject malformed counters rather than treating an out-of-range reading
// as 100% free. Guard the desktop reader's conversion from minutes to seconds.
fn check_codex(report: &Value) -> Result<(), &'static str> {
    let result = &report["result"];
    let extra = result["rateLimitsByLimitId"]
        .as_object()
        .into_iter()
        .flat_map(|m| m.values());
    for group in std::iter::once(&result["rateLimits"]).chain(extra) {
        for limit in [&group["primary"], &group["secondary"]] {
            if let Some(used) = limit["usedPercent"].as_f64() {
                if !(0.0..=100.0).contains(&used) {
                    return Err(INVALID);
                }
            }
            if let Some(minutes) = limit["windowDurationMins"].as_i64() {
                if !(1..=(i64::MAX - 300) / 60).contains(&minutes) {
                    return Err(INVALID);
                }
            }
            if let Some(seconds) = limit["resetsAt"].as_i64() {
                DateTime::from_timestamp(seconds, 0).ok_or(INVALID)?;
            }
        }
    }
    Ok(())
}

fn check_antigravity(message: &Value) -> Result<(), &'static str> {
    let groups = message["command"]["data"]["groups"].as_array();
    for group in groups.into_iter().flatten() {
        for bucket in group["buckets"].as_array().into_iter().flatten() {
            if let Some(left) = bucket["remaining_fraction"].as_f64() {
                if !(0.0..=1.0).contains(&left) {
                    return Err(INVALID);
                }
            }
            if let Some(date) = bucket["reset_time"].as_str() {
                DateTime::parse_from_rfc3339(date).map_err(|_| INVALID)?;
            }
        }
    }
    Ok(())
}

fn snapshot(id: &str, report: &str, now_ms: i64, offset_secs: i32) -> Result<Value, &'static str> {
    let now = DateTime::<Utc>::from_timestamp_millis(now_ms).ok_or(INVALID)?;
    let offset = FixedOffset::east_opt(offset_secs).ok_or(INVALID)?;
    let message: Value = serde_json::from_str(report).map_err(|_| INVALID)?;
    let (provider, reading) = match id {
        "codex" => {
            check_codex(&message)?;
            (
                ProviderId::Codex,
                codex::read(&message, now).map_err(failure)?,
            )
        }
        "claude" => {
            check_usage(&message)?;
            (
                ProviderId::Claude,
                claude::read(report, "", now, offset).map_err(failure)?,
            )
        }
        "antigravity" => {
            check_usage(&message)?;
            check_antigravity(&message)?;
            let reading = antigravity::read(report, "", now).map_err(failure)?;
            if message["status"] == "ERROR" {
                return Err(INVALID);
            }
            (ProviderId::Antigravity, reading)
        }
        "grok" => {
            if let Some(error) = message.get("error") {
                return Err(if error["code"] == 401 {
                    "signed_out"
                } else {
                    INVALID
                });
            }
            let config = &message.get("result").unwrap_or(&message)["config"];
            if let Some(used) = config["creditUsagePercent"].as_f64() {
                if !(0.0..=100.0).contains(&used) {
                    return Err(INVALID);
                }
            }
            (
                ProviderId::Grok,
                grok::read(&message, now).map_err(failure)?,
            )
        }
        _ => return Err(INVALID),
    };
    if reading.windows.is_empty() {
        return Err(INVALID);
    }
    let mut state = ProviderState::new(provider);
    state.reading = Some(reading);
    let snapshot = Snapshot {
        revision: 0,
        providers: vec![state],
    };
    let page = view::present(&snapshot, now, offset);
    let app = page.providers.first().ok_or(INVALID)?;
    let windows = &snapshot.providers[0]
        .reading
        .as_ref()
        .ok_or(INVALID)?
        .windows;
    // Project only the fields that the app stores. The full desktop view can
    // contain activity details, names of projects and other private text.
    let limits: Vec<_> = app
        .limits
        .iter()
        .map(|limit| {
            let start = windows.iter().find(|w| w.id == limit.id).and_then(|w| {
                let span = TimeDelta::try_seconds(w.length_secs.filter(|s| *s > 0)?)?;
                w.resets_at?.checked_sub_signed(span)
            });
            let scope = match limit.scope {
                Scope::Account => "account",
                Scope::Model(_) => "model",
                Scope::Pool(_) => "pool",
            };
            json!({
                "id": limit.id,
                "label": limit.label,
                "kind": limit.kind,
                // The Antigravity fraction can lose a few ulps in 100 - (1 - f) * 100.
                "left": limit.left.map(|n| (n + 1e-12).floor() as u8),
                "resetAt": limit.resets_at.map(|date| date.timestamp_millis()),
                "startAt": start.map(|date| date.timestamp_millis()),
                "pace": limit.pace.as_deref().and_then(|p| p.split(" · ").next()),
                "tick": limit.tick,
                "budget": limit.budget,
                "reached": limit.reached,
                "state": limit.state,
                "scope": scope,
            })
        })
        .collect();
    let balance = app
        .balance
        .as_ref()
        .map(|b| format!("{} {}", b.value, b.unit));
    let resets = app.reset_credits.as_ref();
    let expiries: Vec<_> = resets
        .into_iter()
        .flat_map(|r| &r.expiries)
        .flat_map(|e| std::iter::repeat_n(e.at.timestamp_millis(), e.count as usize))
        .collect();
    let name = if provider == ProviderId::Grok {
        "Grok Build"
    } else {
        &app.name
    };
    Ok(json!({
        "id": app.provider, "name": name, "checkedAt": now_ms, "limits": limits,
        "balance": balance, "credits": resets.map(|r| r.count),
        "expiry": expiries.first(), "expiries": expiries,
        "availability": app.availability, "plan": app.plan,
        "status": app.status, "spend": app.spend,
        "blockedUntil": app.blocked_until.map(|date| date.timestamp_millis()),
    }))
}

// Only compare samples from the same reset window. The final sample is the
// current reading, so a cached or malformed history cannot predict a new one.
fn forecast_json(
    samples: &str,
    start_ms: i64,
    end_ms: i64,
    now_ms: i64,
    offset_secs: i32,
) -> Option<Value> {
    if samples.len() > 128 * 1024 || !(start_ms..end_ms).contains(&now_ms) {
        return None;
    }
    let start = DateTime::from_timestamp_millis(start_ms)?;
    let end = DateTime::from_timestamp_millis(end_ms)?;
    let now = DateTime::from_timestamp_millis(now_ms)?;
    let offset = FixedOffset::east_opt(offset_secs)?;
    let rows: Vec<(i64, f64)> = serde_json::from_str(samples).ok()?;
    if rows.len() < 2 || rows.last()?.0 != now_ms {
        return None;
    }
    let mut history = Vec::with_capacity(rows.len());
    for (ms, left) in rows {
        let at = DateTime::from_timestamp_millis(ms)?;
        if at < start
            || history.last().is_some_and(|&(prev, _)| prev >= at)
            || !(0.0..=100.0).contains(&left)
        {
            return None;
        }
        history.push((at, left));
    }
    let out = forecast::outlook(&history, start, end, now, offset)?;
    Some(json!({
        "low": out.low, "high": out.high, "text": out.text,
        "outFirst": out.out_first.map(|date| date.timestamp_millis()),
        "outLast": out.out_last.map(|date| date.timestamp_millis()),
    }))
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
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let samples: String = env.get_string(&samples).ok()?.into();
        forecast_json(&samples, start_ms, end_ms, now_ms, offset_secs)
    }))
    .ok()
    .flatten()
    .unwrap_or_else(|| json!({}));
    env.new_string(result.to_string())
        .map(JString::into_raw)
        .unwrap_or(std::ptr::null_mut())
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
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let id: String = env.get_string(&id).map_err(|_| INVALID)?.into();
        let report: String = env.get_string(&report).map_err(|_| INVALID)?.into();
        snapshot(&id, &report, now_ms, offset_secs)
    }))
    .unwrap_or(Err(INVALID))
    .unwrap_or_else(|code| json!({ "error": code }));
    env.new_string(result.to_string())
        .map(JString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

#[cfg(test)]
mod tests;
