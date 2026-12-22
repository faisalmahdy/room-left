use super::*;

const NOW: i64 = 1_700_000_000_000;

#[test]
fn grok_build_prepaid_funds_and_quota_are_independent() {
    let report = json!({"id": 2, "result": {
        "subscriptionTier": "Example",
        "onDemandEnabled": true,
        "config": {
            "currentPeriod": {"type":"WEEKLY", "end":"2023-11-14T23:13:20Z"},
            "creditUsagePercent": 100,
            "prepaidBalance": {"val": "1234"},
            "onDemandCap": {"val": 5000},
            "additionalUsageLimit": {"spent": {"val": "320"}, "state": "STATE_ACTIVE"},
            "topUpMethod": "TOP_UP_METHOD_SAVED_PAYMENT_METHOD",
            "paymentMethod": "omit-this-detail"
        }
    }});
    let got = snapshot("grok", &report.to_string(), NOW, 0).unwrap();
    assert_eq!(got["id"], "grok");
    assert_eq!(got["name"], "Grok Build");
    assert_eq!(got["plan"], "Example");
    assert_eq!(got["balance"], "$12.34 prepaid");
    assert_eq!(got["availability"], "blocked");
    assert_eq!(got["blockedUntil"], NOW + 3_600_000);
    assert_eq!(
        got["spend"][0],
        json!({
            "label": "Additional usage", "value":"$3.20 spent", "notable":true,
            "lines":["Status · Active", "Cap · $50.00", "Top-ups use a saved payment method"]
        })
    );
    assert!(!got.to_string().contains("omit-this-detail"));
    assert_eq!(got["limits"][0]["reached"], true);
    assert_eq!(got["limits"][0]["label"], "Weekly");
    assert_eq!(got["limits"][0]["resetAt"], NOW + 3_600_000);
    assert_eq!(got["limits"][0]["left"], 0);
    assert!(got["credits"].is_null());
    assert_eq!(
        snapshot("grok", r#"{"result":{"config":{}}}"#, NOW, 0),
        Err(INVALID)
    );
}

#[test]
fn antigravity_preserves_separate_pools_and_rejects_spending() {
    let mut report = json!({
        "status": "SUCCESS", "num_turns": 0, "usage": {"total_tokens": 0},
        "command": {"name":"usage", "data":{"groups": [
            {"name": "Gemini models", "buckets": [
                {"window": "5h", "remaining_fraction": 0.43},
                {"window": "weekly", "remaining_fraction": 1.0}
            ]},
            {"name": "Claude and GPT models", "buckets": [
                {"window": "weekly", "remaining_fraction": 0.0, "reset_time":"2023-11-14T23:13:20Z"}
            ]}
        ]}}
    });
    let got = snapshot("antigravity", &report.to_string(), NOW, 0).unwrap();
    assert_eq!(got["id"], "antigravity");
    assert_eq!(got["name"], "Antigravity");
    assert_eq!(got["availability"], "partial");
    assert_eq!(got["limits"][0]["label"], "Gemini · 5-hour");
    assert_eq!(got["limits"][0]["scope"], "pool");
    assert_eq!(got["limits"][0]["left"], 43);
    assert_eq!(got["limits"][1]["left"], 100);
    assert_eq!(got["limits"][2]["left"], 0);
    assert_eq!(got["limits"][2]["resetAt"], NOW + 3_600_000);
    report["usage"]["total_tokens"] = json!(1);
    assert_eq!(
        snapshot("antigravity", &report.to_string(), NOW, 0),
        Err("spent")
    );
}

#[test]
fn codex_keeps_usage_money_and_expiring_resets_distinct() {
    let report = json!({
        "id": 8, "result": {
            "accountId": "omit-this-account",
            "rateLimits": {
                "planType": "plus",
                "primary": {
                    "usedPercent": 25.1, "windowDurationMins": 300, "resetsAt": 1700003600
                },
                "credits": {"balance": "501.557", "hasCredits": true}
            },
            "rateLimitResetCredits": { "credits": [
                {"id": "a", "status":"available", "expiresAt": 1700000250},
                {"id": "b", "status":"available", "expiresAt": 1700000060},
                {"id": "c", "status":"available", "expiresAt": 1700000060},
                {"id": "d", "status":"consumed"},
                {"id": "e", "status":"available", "expiresAt": 1700000000}
            ] }
        }
    });
    let got = snapshot("codex", &report.to_string(), NOW, 0).unwrap();
    let tick = got["limits"][0]["tick"].as_f64().unwrap();
    assert!((tick - 20.0).abs() < 1e-9);
    assert_eq!(
        got,
        json!({
            "id": "codex", "name": "Codex", "plan": "Plus", "checkedAt": NOW,
            "availability": "ready", "status": "just now", "blockedUntil": null, "spend": [],
            "balance": "501.55 credits", "credits": 3, "expiry": NOW + 60_000,
            "expiries": [NOW + 60_000, NOW + 60_000, NOW + 250_000],
            "limits": [{
                "id": "session", "startAt": NOW - 14_400_000,
                "pace": "2h 44m to spare", "budget": null, "tick": tick, "reached": false,
                "label": "5-hour session", "left": 74, "resetAt": NOW + 3_600_000,
                "state": "live", "scope": "account", "kind": "session"
            }]
        })
    );
}

#[test]
fn workspace_block_is_not_a_quota_reset() {
    let report = json!({"result": {
        "ordinaryUsageAllowed": false,
        "rateLimits": {
            "primary": {"usedPercent": 2, "windowDurationMins": 300, "resetsAt": 1700003600},
            "individualLimit": {"remainingPercent": 55},
            "rateLimitReachedType": "workspace_member_credits_depleted"
        }
    }});
    let got = snapshot("codex", &report.to_string(), NOW, 0).unwrap();
    assert_eq!(got["availability"], "blocked");
    assert!(got["blockedUntil"].is_null());
    assert_eq!(got["spend"][0]["value"], "55% left");
    assert_eq!(got["spend"][1]["value"], "Credits used up");
    assert_eq!(got["spend"][1]["notable"], true);
}

#[test]
fn forecasts_use_only_the_current_window_and_convert_times_to_millis() {
    const HOUR: i64 = 3_600_000;
    let start = NOW - 120 * HOUR;
    let end = NOW + 48 * HOUR;
    let past = NOW - 24 * HOUR;
    let outlook = |rows: Value| forecast_json(&rows.to_string(), start, end, NOW, 0);
    let range = outlook(json!([[past, 80], [NOW, 60]])).unwrap();
    assert_eq!(range["low"], 20.0);
    assert_eq!(range["high"], 44.0);
    assert!(range["outFirst"].is_null() && range["outLast"].is_null());
    assert!(range["text"].as_str().unwrap().contains("20% to 44%"));
    let runs_out = outlook(json!([[past, 25], [NOW, 5]])).unwrap();
    assert_eq!(runs_out["outFirst"], NOW + 6 * HOUR);
    assert!(runs_out["outLast"].as_i64().unwrap() > NOW + 6 * HOUR);
    for invalid in [
        json!([]),
        json!([[NOW, 55]]),
        json!([[past, 80], [NOW - 1, 60]]),
        json!([[start - 1, 80], [NOW, 60]]),
        json!([[past, 101], [NOW, 60]]),
        json!([[past, 80], [past, 79], [NOW, 60]]),
        json!([[NOW - 1000, 80], [NOW, 60]]),
        json!([[past, 80], [NOW, 0]]),
        json!("malformed"),
    ] {
        assert_eq!(outlook(invalid), None);
    }
}

#[test]
fn expired_quota_has_neither_value_nor_availability() {
    let report = json!({"result": {
        "rateLimits": {"primary": {"usedPercent": 80, "resetsAt": 1700000000}},
        "rateLimitResetCredits": {"availableCount": 0}
    }});
    let got = snapshot("codex", &report.to_string(), NOW, 0).unwrap();
    assert_eq!(got["availability"], "unknown");
    assert_eq!(got["limits"][0]["state"], "expired");
    assert_eq!(got["limits"][0]["left"], Value::Null);
    assert_eq!(got["credits"], 0);
    assert_eq!(got["balance"], Value::Null);
    assert_eq!(got["expiries"], json!([]));
}

#[test]
fn claude_distinguishes_account_week_from_fable_and_session() {
    let report = json!({
        "num_turns": 0, "usage": {},
        "result": "Current week (Fable): 95% used\nCurrent week (all models): 24% used\nCurrent session: 88% used\nYou are currently using your subscription to power your Claude Code usage."
    });
    let got = snapshot("claude", &report.to_string(), NOW, 0).unwrap();
    assert_eq!(
        got["spend"][0],
        json!({
            "label": "Usage runs on", "value": "Your subscription", "notable": false, "lines": []
        })
    );
    let limits = got["limits"].as_array().unwrap();
    let weeks: Vec<_> = limits
        .iter()
        .filter(|limit| limit["kind"] == "weekly" && limit["scope"] == "account")
        .collect();
    assert_eq!(weeks.len(), 1);
    assert_eq!(weeks[0]["left"], 76);
}

#[test]
fn claude_resolves_local_reset_and_does_not_copy_activity() {
    let report = json!({
        "num_turns": 0, "usage": {"input_tokens": 0, "output_tokens": 0},
        "result": "Claude Max\nCurrent session: 12% used · resets 6am\nCurrent week (Fable): 100% used\nWhat's contributing\nprivate project"
    });
    let utc: DateTime<Utc> = "2026-01-02T22:00:00Z".parse().unwrap();
    let got = snapshot(
        "claude",
        &report.to_string(),
        utc.timestamp_millis(),
        7 * 3600,
    )
    .unwrap();
    assert_eq!(got["name"], "Claude");
    assert_eq!(got["availability"], "partial");
    assert_eq!(got["plan"], "Max");
    assert_eq!(got["limits"][0]["left"], 88);
    assert_eq!(
        got["limits"][0]["resetAt"],
        utc.timestamp_millis() + 3_600_000
    );
    assert_eq!(got["limits"][1]["scope"], "model");
    assert_eq!(got["limits"][1]["left"], 0);
    assert!(!got.to_string().contains("private project"));
    assert_eq!(got["credits"], Value::Null);
}

#[test]
fn token_use_takes_precedence_over_cli_text() {
    for report in [
        json!({"num_turns": 1}),
        json!({"usage": {"input_tokens": 1}, "result":"Current session: 6% used"}),
        json!({"usage": {"cache_read_input_tokens": 1}, "result":"not logged in"}),
    ] {
        assert_eq!(
            snapshot("claude", &report.to_string(), NOW, 0),
            Err("spent")
        );
    }
    assert_eq!(
        snapshot("claude", r#"{"result":"Current session: 6% used"}"#, NOW, 0),
        Err(INVALID)
    );
}

#[test]
fn bad_reports_have_fixed_error_codes() {
    for (id, report) in [
        (
            "codex",
            r#"{"error":{"message":"401 login private@example.test"}}"#,
        ),
        ("claude", r#"{"is_error":true,"result":"not logged in"}"#),
    ] {
        assert_eq!(snapshot(id, report, NOW, 0), Err("signed_out"));
    }
    for (id, report) in [
        (
            "codex",
            r#"{"result":{"rateLimits":{"primary":{"usedPercent":-1}}}}"#,
        ),
        ("codex", r#"{"result":{"rateLimits":{}}}"#),
        ("unknown", "{}"),
        ("claude", "{broken"),
    ] {
        assert_eq!(snapshot(id, report, NOW, 0), Err(INVALID));
    }
}
