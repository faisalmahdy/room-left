//! Reads Codex / ChatGPT limits from the official Codex CLI's app server.
//!
//! `codex app-server` speaks JSON-RPC on stdin and stdout. After `initialize`,
//! the `account/rateLimits/read` method returns the same limits `/status` shows.
//! The CLI makes the request itself, so Room Left never touches Codex's sign-in file.

use chrono::{DateTime, TimeZone, Utc};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::model::*;

pub const SERVER_ARGS: [&str; 1] = ["app-server"];
pub const METHOD: &str = "account/rateLimits/read";

/// The handshake the app server expects before any other request.
pub fn initialize(id: u64) -> Value {
    json!({
        "id": id,
        "method": "initialize",
        "params": { "clientInfo": { "name": "roomleft", "title": "Room Left", "version": env!("CARGO_PKG_VERSION") } }
    })
}

pub fn initialized() -> Value {
    json!({ "method": "initialized" })
}

pub fn request(id: u64) -> Value {
    json!({ "id": id, "method": METHOD })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    ordinary_usage_allowed: Option<bool>,
    rate_limits: Option<Limits>,
    #[serde(default)]
    rate_limits_by_limit_id: std::collections::BTreeMap<String, Limits>,
    rate_limit_reset_credits: Option<ResetCredits>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Limits {
    limit_id: Option<String>,
    limit_name: Option<String>,
    primary: Option<Window>,
    secondary: Option<Window>,
    credits: Option<Credits>,
    plan_type: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Window {
    used_percent: Option<f64>,
    window_duration_mins: Option<i64>,
    /// Seconds since the epoch.
    resets_at: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Credits {
    #[serde(default)]
    has_credits: bool,
    #[serde(default)]
    unlimited: bool,
    balance: Option<Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResetCredits {
    #[serde(default)]
    credits: Vec<ResetCredit>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResetCredit {
    status: Option<String>,
    expires_at: Option<i64>,
}

/// Turns the app server's response to `account/rateLimits/read` into a reading.
/// `response` is the whole JSON-RPC message: `{"id":…,"result":{…}}` or an error.
pub fn read(response: &Value, now: DateTime<Utc>) -> Result<Reading, ReadError> {
    if let Some(error) = response.get("error") {
        let message = error.get("message").and_then(Value::as_str).unwrap_or("").to_string();
        let lower = message.to_lowercase();
        return Err(
            if ["login", "log in", "auth", "not signed", "unauthorized", "401"]
                .iter()
                .any(|hint| lower.contains(hint))
            {
                ReadError::SignedOut
            } else {
                ReadError::Unreadable(format!("Codex answered: {message}"))
            },
        );
    }
    let result = response.get("result").cloned().unwrap_or(Value::Null);
    let answer: Answer = serde_json::from_value(result)
        .map_err(|_| ReadError::Unreadable("Couldn't read the Codex limits answer.".into()))?;
    let Some(main) = answer.rate_limits else {
        return Err(ReadError::Unreadable("Codex reported no limits for this account.".into()));
    };

    let mut windows = Vec::new();
    push_windows(&mut windows, &main, Scope::Account, "");
    // Further limit ids are model-specific allowances beside the main one.
    let main_id = main.limit_id.clone().unwrap_or_else(|| "codex".into());
    for (id, limits) in &answer.rate_limits_by_limit_id {
        if *id == main_id {
            continue;
        }
        let name = limits.limit_name.clone().unwrap_or_else(|| id.clone());
        push_windows(&mut windows, limits, Scope::Model(name), &format!(":{id}"));
    }
    if windows.is_empty() {
        return Err(ReadError::Unreadable("Codex reported no limits for this account.".into()));
    }

    let credits = main.credits.as_ref().filter(|c| c.has_credits && !c.unlimited).and_then(|c| {
        match c.balance.as_ref()? {
            Value::String(text) => text.parse::<f64>().ok(),
            other => other.as_f64(),
        }
    });
    let spare_resets = answer.rate_limit_reset_credits.and_then(|resets| {
        let live: Vec<&ResetCredit> = resets
            .credits
            .iter()
            .filter(|c| c.status.as_deref() == Some("available"))
            .filter(|c| c.expires_at.is_none_or(|at| at > now.timestamp()))
            .collect();
        (!live.is_empty()).then(|| SpareResets {
            count: live.len() as u32,
            next_expiry: live
                .iter()
                .filter_map(|c| c.expires_at)
                .min()
                .and_then(|secs| Utc.timestamp_opt(secs, 0).single()),
        })
    });

    Ok(Reading {
        plan: main.plan_type.as_deref().map(plan_name),
        credits,
        spare_resets,
        usage_allowed: answer.ordinary_usage_allowed,
        ..Reading::new(now, windows)
    })
}

/// The window's own length says what it is. Its slot (primary or secondary) does
/// not: some plans report their weekly window first.
fn push_windows(out: &mut Vec<LimitWindow>, limits: &Limits, scope: Scope, suffix: &str) {
    for window in [&limits.primary, &limits.secondary].into_iter().flatten() {
        let Some(used) = window.used_percent else { continue };
        let length_secs = window.window_duration_mins.map(|mins| mins * 60);
        let (kind, id) = match length_secs {
            Some(18_000) => (WindowKind::Session, "session".to_string()),
            Some(604_800) => (WindowKind::Weekly, "weekly".to_string()),
            Some(secs) => (WindowKind::Other, format!("window-{secs}")),
            None => (WindowKind::Other, "window".to_string()),
        };
        out.push(LimitWindow {
            id: format!("{id}{suffix}"),
            kind,
            scope: scope.clone(),
            used: used.clamp(0.0, 100.0),
            resets_at: window.resets_at.and_then(|secs| Utc.timestamp_opt(secs, 0).single()),
            length_secs,
        });
    }
}

/// "plus" -> "Plus", "prolite" -> "Prolite". Unknown tiers pass through capitalised.
fn plan_name(raw: &str) -> String {
    let mut chars = raw.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../tests/fixtures/codex-rate-limits-0.177.json");

    fn now() -> DateTime<Utc> {
        "2026-12-12T13:40:00Z".parse().unwrap()
    }

    fn fixture() -> Value {
        serde_json::from_str(FIXTURE).unwrap()
    }

    #[test]
    fn reads_the_captured_answer() {
        let reading = read(&fixture(), now()).unwrap();
        assert_eq!(reading.plan.as_deref(), Some("Plus"));
        assert_eq!(reading.usage_allowed, Some(false));
        assert_eq!(reading.windows.len(), 2);

        let session = &reading.windows[0];
        assert_eq!((session.id.as_str(), session.kind), ("session", WindowKind::Session));
        assert_eq!(session.used, 100.0);
        assert_eq!(session.length_secs, Some(18_000));
        assert_eq!(session.resets_at, Some("2026-12-12T14:37:31Z".parse().unwrap()));

        let weekly = &reading.windows[1];
        assert_eq!((weekly.id.as_str(), weekly.kind), ("weekly", WindowKind::Weekly));
        assert_eq!(weekly.used, 31.0);

        assert_eq!(reading.credits, Some(60846.167524));
        let spare = reading.spare_resets.unwrap();
        assert_eq!(spare.count, 2);
        assert_eq!(spare.next_expiry, Some("2026-12-12T22:11:59Z".parse().unwrap()));
    }

    #[test]
    fn an_expired_spare_reset_is_not_counted() {
        let later: DateTime<Utc> = "2026-12-13T00:00:00Z".parse().unwrap();
        let spare = read(&fixture(), later).unwrap().spare_resets.unwrap();
        assert_eq!(spare.count, 1);
    }

    #[test]
    fn a_weekly_window_in_the_first_slot_is_still_weekly() {
        let response = json!({"result": {"rateLimits": {
            "limitId": "codex", "planType": "prolite",
            "primary": {"usedPercent": 12, "windowDurationMins": 10080, "resetsAt": 1797655045},
            "secondary": null
        }}});
        let reading = read(&response, now()).unwrap();
        assert_eq!(reading.windows.len(), 1);
        assert_eq!(reading.windows[0].kind, WindowKind::Weekly);
        assert_eq!(reading.plan.as_deref(), Some("Prolite"));
        assert_eq!(reading.credits, None);
    }

    #[test]
    fn model_limits_come_through_with_their_names() {
        let response = json!({"result": {
            "rateLimits": {"limitId": "codex",
                "primary": {"usedPercent": 5, "windowDurationMins": 300, "resetsAt": 1797086251}},
            "rateLimitsByLimitId": {
                "codex": {"limitId": "codex",
                    "primary": {"usedPercent": 5, "windowDurationMins": 300, "resetsAt": 1797086251}},
                "spark": {"limitId": "spark", "limitName": "Spark",
                    "primary": {"usedPercent": 40, "windowDurationMins": 300, "resetsAt": 1797086251}}
            }
        }});
        let reading = read(&response, now()).unwrap();
        assert_eq!(reading.windows.len(), 2);
        assert_eq!(reading.windows[1].id, "session:spark");
        assert_eq!(reading.windows[1].scope, Scope::Model("Spark".into()));
    }

    #[test]
    fn errors_become_failures() {
        let signed_out = json!({"id": 2, "error": {"code": -32000, "message": "Not logged in. Run codex login."}});
        assert_eq!(read(&signed_out, now()), Err(ReadError::SignedOut));
        let other = json!({"id": 2, "error": {"code": -32601, "message": "Method not found"}});
        assert!(matches!(read(&other, now()), Err(ReadError::Unreadable(_))));
        assert!(matches!(read(&json!({"result": {}}), now()), Err(ReadError::Unreadable(_))));
    }
}
