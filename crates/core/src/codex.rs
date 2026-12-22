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
    // A malformed optional reset report must not discard the primary quotas.
    rate_limit_reset_credits: Option<Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Limits {
    limit_id: Option<String>,
    limit_name: Option<String>,
    primary: Option<Window>,
    secondary: Option<Window>,
    credits: Option<Value>,
    plan_type: Option<String>,
    // Read leniently: none of these may cost the percentage limits.
    individual_limit: Option<Value>,
    spend_control_reached: Option<Value>,
    rate_limit_reached_type: Option<Value>,
}

/// A workspace can cap what one person spends. Reported with the limits.
fn spend_limit(limits: &Limits) -> Option<SpendLimit> {
    let reached = limits.spend_control_reached.as_ref().and_then(Value::as_bool) == Some(true);
    let cap = limits.individual_limit.as_ref().filter(|cap| cap.is_object());
    let left = cap
        .and_then(|cap| cap.get("remainingPercent"))
        .and_then(Value::as_f64)
        .filter(|left| (0.0..=100.0).contains(left));
    (reached || cap.is_some()).then_some(SpendLimit { reached, left })
}

/// The app server names why usage stopped. An ordinary limit needs no word here.
fn refusal(limits: &Limits) -> Option<Refusal> {
    match limits.rate_limit_reached_type.as_ref()?.as_str()? {
        "workspace_owner_credits_depleted" => Some(Refusal::OwnerCredits),
        "workspace_member_credits_depleted" => Some(Refusal::MemberCredits),
        "workspace_owner_usage_limit_reached" => Some(Refusal::OwnerUsageLimit),
        "workspace_member_usage_limit_reached" => Some(Refusal::MemberUsageLimit),
        _ => None,
    }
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
    has_credits: Option<bool>,
    #[serde(default)]
    unlimited: bool,
    balance: Option<Value>,
}

// A malformed balance must not hide valid percentage limits. A missing amount
// can't be inferred from the plan name, a flag, or a model-specific quota.
fn usage_balance(report: &Value) -> Option<CreditBalance> {
    let credits = Credits::deserialize(report).ok()?;
    if credits.unlimited {
        return Some(CreditBalance::Unlimited);
    }
    let amount = match credits.balance? {
        Value::String(s) => s.trim().parse::<f64>().ok()?,
        value => value.as_f64()?,
    };
    if !amount.is_finite() || amount < 0.0 || (amount > 0.0 && credits.has_credits == Some(false)) {
        return None;
    }
    Some(CreditBalance::Usage(amount))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResetCredit<'a> {
    id: Option<&'a str>,
    reset_type: Option<&'a str>,
    status: &'a str,
    expires_at: Option<i64>,
}

/// A count-only report has no dates. When details are present, never let a stale
/// total bring back an expired or spent credit. IDs are only used for deduplication.
fn reset_balance(report: &Value, now: DateTime<Utc>) -> Option<SpareResets> {
    let total =
        report.get("availableCount").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok());
    let rows = match report.get("credits") {
        Some(Value::Array(rows)) if !rows.is_empty() => rows,
        Some(Value::Array(_)) => return Some(SpareResets::new(total.unwrap_or(0), vec![])),
        None | Some(Value::Null) => return Some(SpareResets::new(total?, vec![])),
        _ => return None,
    };

    let mut seen = std::collections::HashSet::new();
    let mut count = 0;
    let mut expiries = Vec::new();
    let mut known = total == Some(0);
    for row in rows {
        let Ok(credit) = ResetCredit::deserialize(row) else { continue };
        if credit.reset_type.is_some_and(|kind| kind != "codexRateLimits") {
            continue;
        }
        match credit.status {
            "available" => {}
            "consumed" | "used" | "expired" | "revoked" => {
                known = true;
                continue;
            }
            _ => continue,
        }
        let expiry = match credit.expires_at {
            Some(secs) => {
                let Some(at) = DateTime::from_timestamp(secs, 0) else { continue };
                Some(at)
            }
            None => None,
        };
        known = true;
        if expiry.is_some_and(|at| at <= now) || credit.id.is_some_and(|id| !seen.insert(id)) {
            continue;
        }
        count += 1;
        expiries.extend(expiry);
    }
    if !known {
        return None;
    }
    if let Some(remaining) = total.filter(|&n| n < count) {
        // A lower total cannot identify which of the listed resets remain.
        return Some(SpareResets::new(remaining, vec![]));
    }
    Some(SpareResets::new(count, expiries))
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

    let credits = main
        .credits
        .as_ref()
        .or_else(|| answer.rate_limits_by_limit_id.get(&main_id)?.credits.as_ref())
        .and_then(usage_balance);
    let spare_resets = answer.rate_limit_reset_credits.as_ref().and_then(|r| reset_balance(r, now));

    Ok(Reading {
        plan: main.plan_type.as_deref().map(plan_name),
        credits,
        spare_resets,
        spend_limit: spend_limit(&main),
        refusal: refusal(&main),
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

        assert_eq!(reading.credits, Some(CreditBalance::Usage(60846.167524)));
        let spare = reading.spare_resets.unwrap();
        assert_eq!(spare.count, 2);
        assert_eq!(spare.next_expiry(), Some("2026-12-12T22:11:59Z".parse().unwrap()));
        assert_eq!(spare.expiries.len(), 2);
        // An ordinary limit on a personal plan: no spend limit, no workspace reason.
        assert_eq!((reading.spend_limit, reading.refusal), (None, None));
    }

    #[test]
    fn a_workspace_spend_limit_and_its_reason_are_read_without_risking_the_limits() {
        let with = |cap: Value, reached: Value, kind: Value| {
            let mut response = fixture();
            let limits = &mut response["result"]["rateLimits"];
            limits["individualLimit"] = cap;
            limits["spendControlReached"] = reached;
            limits["rateLimitReachedType"] = kind;
            let reading = read(&response, now()).unwrap();
            assert_eq!(reading.windows.len(), 2);
            (reading.spend_limit, reading.refusal)
        };
        let cap = json!({"unit": "credits", "limit": 500, "used": 300, "remainingPercent": 40});
        assert_eq!(
            with(cap.clone(), json!(false), json!("workspace_member_credits_depleted")),
            (Some(SpendLimit { reached: false, left: Some(40.0) }), Some(Refusal::MemberCredits))
        );
        assert_eq!(
            with(Value::Null, json!(true), json!("workspace_owner_usage_limit_reached")),
            (Some(SpendLimit { reached: true, left: None }), Some(Refusal::OwnerUsageLimit))
        );
        // A percentage outside 0 to 100 is not a percentage Room Left can show.
        let odd = json!({"remainingPercent": 0.4e9});
        assert_eq!(with(odd, json!("yes"), json!(7)).0, Some(SpendLimit { reached: false, left: None }));
        assert_eq!(with(json!("x"), Value::Null, json!("something_new")), (None, None));
    }

    #[test]
    fn a_balance_is_independent_of_resets_and_quota() {
        for (raw, expected) in [
            (json!({"hasCredits":false, "balance":"0.00"}), Some(CreditBalance::Usage(0.0))),
            (json!({"balance":0.007}), Some(CreditBalance::Usage(0.007))),
            (json!({"unlimited":true, "balance":1200}), Some(CreditBalance::Unlimited)),
            (json!({"hasCredits":false, "balance":3}), None),
            (json!({"hasCredits":false}), None),
            (json!({"hasCredits":"yes", "balance":10}), None),
            (json!({"balance":"NaN"}), None),
            (json!({"balance":"1e900"}), None),
            (json!({"balance":-1}), None),
            (json!({"balance":null}), None),
        ] {
            let mut response = fixture();
            response["result"]["rateLimits"]["credits"] = raw;
            let reading = read(&response, now()).unwrap();
            assert_eq!(reading.credits, expected);
            assert_eq!(reading.spare_resets.unwrap().count, 2);
            assert_eq!(reading.windows.len(), 2);
        }
    }

    #[test]
    fn only_the_same_account_limit_can_supply_a_missing_balance() {
        let mut response = fixture();
        response["result"]["rateLimits"]["credits"] = Value::Null;
        let limits = &mut response["result"]["rateLimitsByLimitId"];
        limits["other"] = json!({"credits":{"balance":"50"}});
        limits["codex"]["credits"] = json!({"balance":"12.345"});
        assert_eq!(read(&response, now()).unwrap().credits, Some(CreditBalance::Usage(12.345)));
        response["result"]["rateLimitsByLimitId"]["codex"]["credits"] = Value::Null;
        assert_eq!(read(&response, now()).unwrap().credits, None);
    }

    #[test]
    fn an_expired_spare_reset_is_not_counted() {
        let later: DateTime<Utc> = "2026-12-13T00:00:00Z".parse().unwrap();
        let spare = read(&fixture(), later).unwrap().spare_resets.unwrap();
        assert_eq!(spare.count, 1);
    }

    #[test]
    fn reset_dates_are_sorted_and_only_live_unique_credits_count() {
        let t = now().timestamp();
        let report = json!({"credits": [
            {"id": "a", "status": "available", "expiresAt": t + 300},
            {"id": "a", "status": "available", "expiresAt": t + 300},
            {"id": "b", "status": "available", "expiresAt": t + 60},
            {"id": "c", "status": "available", "expiresAt": t + 60},
            {"status": "available", "expiresAt": null},
            {"status": "available", "expiresAt": t},
            {"status": "consumed", "expiresAt": t + 10},
            {"status": "expired", "expiresAt": t + 10},
            {"status": "available", "resetType": "other"},
            {"status": "available", "expiresAt": "invalid"},
            {"status": "available", "expiresAt": i64::MAX},
            null
        ]});
        let spare = reset_balance(&report, now()).unwrap();
        let soon = now() + chrono::Duration::minutes(1);
        assert_eq!(spare.count, 4);
        assert_eq!(spare.expiries, [soon, soon, now() + chrono::Duration::minutes(5)]);
        let saved = serde_json::to_value(&spare).unwrap();
        assert_eq!(saved, json!({"count": 4, "expiries": spare.expiries}));
        assert_eq!(serde_json::from_value::<SpareResets>(saved).unwrap(), spare);
    }

    #[test]
    fn confirmed_zero_resets_and_count_only_reports_are_distinct_from_unknown() {
        for report in [
            json!({"availableCount": 0}),
            json!({"credits": []}),
            json!({"credits": [{"status": "consumed"}]}),
            json!({"availableCount": 0, "credits": [{"status": "available"}]}),
            json!({"availableCount": 1, "credits": [{"status": "available", "expiresAt": now().timestamp()}]}),
        ] {
            assert_eq!(reset_balance(&report, now()), Some(SpareResets::new(0, vec![])));
        }
        let total = json!({"availableCount": 3});
        assert_eq!(reset_balance(&total, now()), Some(SpareResets::new(3, vec![])));
    }

    #[test]
    fn malformed_reset_data_does_not_disable_quotas_or_imply_zero() {
        for report in [
            Value::Null,
            json!({}),
            json!({"availableCount": -1}),
            json!({"credits": "invalid"}),
            json!({"credits": [{"status": "available", "expiresAt": false}]}),
        ] {
            let mut response = fixture();
            response["result"]["rateLimitResetCredits"] = report;
            let reading = read(&response, now()).unwrap();
            assert_eq!(reading.windows.len(), 2);
            assert_eq!(reading.spare_resets, None);
        }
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
        assert_eq!(reading.spare_resets, None);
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
