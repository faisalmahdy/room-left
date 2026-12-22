//! Reads Grok's billing-period usage.
//!
//! Two routes, the same answer. Newer Grok CLIs answer `x.ai/billing` over their
//! agent protocol (`grok agent stdio`). Others do not have that method, and then
//! the figure comes from the billing endpoint the CLI itself calls, with the
//! sign-in the CLI saved. Either way the sign-in is the CLI's: Room Left never creates
//! one, and the token never leaves the request it was read for.

use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::model::*;

pub const AGENT_ARGS: [&str; 2] = ["agent", "stdio"];
pub const METHOD: &str = "x.ai/billing";
pub const BILLING_URL: &str = "https://cli-chat-proxy.grok.com/v1/billing?format=credits";
/// JSON-RPC's "method not found": this CLI cannot answer `x.ai/billing`.
pub const METHOD_NOT_FOUND: i64 = -32601;

pub fn initialize(id: u64) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": "initialize",
        "params": {
            "protocolVersion": 1,
            "clientCapabilities": {
                "fs": { "readTextFile": false, "writeTextFile": false },
                "terminal": false
            },
            "_meta": {
                "startupHints": { "nonInteractive": true, "skipGitStatus": true, "skipProjectLayout": true },
                "clientType": "roomleft",
                "clientVersion": env!("CARGO_PKG_VERSION")
            }
        }
    })
}

pub fn current_request(id: u64) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": "_x.ai/billing", "params": {} })
}

pub fn request(id: u64) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": METHOD, "params": {} })
}

/// The CLI's saved sign-in, as much of it as the billing request needs.
pub struct Credential {
    pub token: String,
    pub user_id: String,
}

// Never printed: a credential has no business in a log or an error message.
impl std::fmt::Debug for Credential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Credential(…)")
    }
}

/// Picks the sign-in out of the Grok CLI's `auth.json`. `None` if there is none
/// the billing endpoint accepts.
pub fn credential(auth_json: &str) -> Option<Credential> {
    let root: Value = serde_json::from_str(auth_json).ok()?;
    let mut scopes: Vec<(&String, &Value)> =
        root.as_object()?.iter().filter(|(key, _)| key.starts_with("https://auth.x.ai::")).collect();
    scopes.sort_by_key(|(key, _)| key.as_str());
    let entry = scopes.first()?.1;
    if entry.get("auth_mode").and_then(Value::as_str).is_some_and(|m| m.eq_ignore_ascii_case("web_login")) {
        return None;
    }
    let token = entry.get("key")?.as_str().filter(|s| !s.is_empty())?;
    let user_id = entry.get("user_id")?.as_str().filter(|s| !s.is_empty())?;
    Some(Credential { token: token.to_string(), user_id: user_id.to_string() })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Billing {
    config: Option<Config>,
    #[serde(alias = "subscription_tier")]
    subscription_tier: Option<String>,
    // Grok's own client reads this one in snake case.
    #[serde(alias = "on_demand_enabled")]
    on_demand_enabled: Option<Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Config {
    credit_usage_percent: Option<f64>,
    prepaid_balance: Option<Value>,
    // Read leniently: a malformed spending report must not discard the usage figure.
    additional_usage_limit: Option<Value>,
    top_up_method: Option<Value>,
    on_demand_cap: Option<Value>,
    on_demand_used: Option<Value>,
    current_period: Option<Period>,
    #[serde(default)]
    product_usage: Vec<Product>,
    billing_period_start: Option<String>,
    billing_period_end: Option<String>,
}

// Grok's Cent message uses US cents. Proto3 may omit a zero-valued val.
// Spending caps and product percentages are unrelated to purchased funds.
fn cents(raw: &Value) -> Option<u64> {
    match raw.as_object()? {
        obj if obj.is_empty() => Some(0),
        obj => match obj.get("val")? {
            Value::String(s) => s.parse::<u64>().ok(),
            n => n.as_u64(),
        },
    }
}

fn prepaid_balance(raw: &Value) -> Option<CreditBalance> {
    cents(raw).map(CreditBalance::PrepaidUsdCents)
}

/// What was spent beyond the plan, what caps it, and when the count starts
/// over. Grok has reported this in two shapes: `additionalUsageLimit`, and the
/// `onDemandCap` and `onDemandUsed` pair its own client documents. The state is
/// passed on in Grok's word, because that vocabulary is not published.
fn extra_usage(config: &Config, enabled: Option<bool>) -> Option<ExtraUsage> {
    let report = config.additional_usage_limit.as_ref().and_then(Value::as_object);
    let spent_usd_cents = report
        .and_then(|report| report.get("spent"))
        .and_then(cents)
        .or_else(|| config.on_demand_used.as_ref().and_then(cents));
    // Grok's client sends a zero cap alongside real spending, so zero is not a cap.
    let cap_usd_cents = config.on_demand_cap.as_ref().and_then(cents).filter(|cap| *cap > 0);
    let state = report
        .and_then(|report| report.get("state"))
        .and_then(Value::as_str)
        .map(|raw| raw.trim_start_matches("STATE_").replace('_', " ").to_lowercase())
        .filter(|word| !matches!(word.as_str(), "" | "none" | "unspecified"));
    if spent_usd_cents.is_none() && cap_usd_cents.is_none() && state.is_none() && enabled.is_none() {
        return None;
    }
    let resets_at = report
        .and_then(|report| report.get("resetsAt"))
        .and_then(Value::as_str)
        .and_then(|text| DateTime::parse_from_rfc3339(text).ok())
        .map(|at| at.with_timezone(&Utc));
    let saved_payment = config.top_up_method.as_ref().and_then(Value::as_str)
        == Some("TOP_UP_METHOD_SAVED_PAYMENT_METHOD");
    Some(ExtraUsage { spent_usd_cents, cap_usd_cents, enabled, resets_at, state, saved_payment })
}

#[derive(Deserialize)]
struct Period {
    #[serde(rename = "type")]
    kind: Option<String>,
    start: Option<String>,
    end: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Product {
    product: Option<String>,
    usage_percent: Option<f64>,
}

/// Turns a billing answer into a reading. Accepts the bare object the endpoint
/// returns and the `{"result": …}` wrapper the agent protocol adds.
pub fn read(body: &Value, now: DateTime<Utc>) -> Result<Reading, ReadError> {
    let unreadable = || ReadError::Unreadable("Couldn't read Grok's usage answer.".into());
    let inner = body.get("result").filter(|v| v.is_object()).unwrap_or(body);
    let billing: Billing = serde_json::from_value(inner.clone()).map_err(|_| unreadable())?;
    let config = billing.config.ok_or_else(unreadable)?;
    // Read before the period fields below are taken out of the config.
    let extra = extra_usage(&config, billing.on_demand_enabled.as_ref().and_then(Value::as_bool));

    let parse = |text: &Option<String>| {
        text.as_deref().and_then(|t| DateTime::parse_from_rfc3339(t).ok()).map(|d| d.with_timezone(&Utc))
    };
    let period = config.current_period.as_ref();
    let start = parse(&period.and_then(|p| p.start.clone()).or(config.billing_period_start));
    // No real end date, no row: a reset time is never made up.
    let end = parse(&period.and_then(|p| p.end.clone()).or(config.billing_period_end))
        .ok_or_else(unreadable)?;
    let length_secs = start.map(|s| (end - s).num_seconds()).filter(|secs| *secs > 0);

    // The endpoint leaves the percentage out when it is zero.
    let used = match (config.credit_usage_percent, period) {
        (Some(percent), _) => percent,
        (None, Some(_)) => 0.0,
        (None, None) => return Err(unreadable()),
    };

    let declared = period.and_then(|p| p.kind.as_deref()).unwrap_or("").to_uppercase();
    let kind = if declared.contains("WEEKLY") || length_secs == Some(604_800) {
        WindowKind::Weekly
    } else if declared.contains("MONTHLY") || length_secs.is_some_and(|s| (27 * 86_400..=32 * 86_400).contains(&s)) {
        WindowKind::Monthly
    } else {
        WindowKind::Other
    };
    let id = match kind {
        WindowKind::Weekly => "weekly",
        WindowKind::Monthly => "monthly",
        _ => "period",
    };

    let split = config
        .product_usage
        .into_iter()
        .filter_map(|p| Some(ActivityItem { text: product_name(&p.product?), share: p.usage_percent? }))
        .collect();

    Ok(Reading {
        plan: billing.subscription_tier,
        credits: config.prepaid_balance.as_ref().and_then(prepaid_balance),
        extra,
        split,
        ..Reading::new(
            now,
            vec![LimitWindow {
                id: id.into(),
                kind,
                scope: Scope::Account,
                used: used.clamp(0.0, 100.0),
                resets_at: Some(end),
                length_secs,
            }],
        )
    })
}

/// "GrokBot" -> "Grok Build" style names are the provider's to choose; Room Left only
/// spaces out the run-together ones it is given.
fn product_name(raw: &str) -> String {
    let mut out = String::new();
    for (i, c) in raw.chars().enumerate() {
        if i > 0 && c.is_uppercase() {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../tests/fixtures/grok-billing-1.0.106.json");

    fn now() -> DateTime<Utc> {
        "2026-12-12T13:40:00Z".parse().unwrap()
    }

    #[test]
    fn reads_the_captured_answer() {
        let body: Value = serde_json::from_str(FIXTURE).unwrap();
        let reading = read(&body, now()).unwrap();
        assert_eq!(reading.credits, Some(CreditBalance::PrepaidUsdCents(0)));
        assert_eq!(reading.windows.len(), 1);
        let week = &reading.windows[0];
        assert_eq!((week.id.as_str(), week.kind), ("weekly", WindowKind::Weekly));
        assert_eq!(week.used, 100.0);
        assert_eq!(week.resets_at, Some("2026-12-15T13:45:32.216Z".parse().unwrap()));
        assert_eq!(week.length_secs, Some(604_800));
        assert_eq!(reading.split.len(), 2);
        assert_eq!(reading.split[0].text, "Grok Bot");
        assert_eq!(reading.split[0].share, 99.0);
        assert_eq!(reading.plan, None);
        // Nothing spent beyond the plan, a count that restarts with the month, a card on file.
        let extra = reading.extra.unwrap();
        assert_eq!(extra.spent_usd_cents, Some(0));
        assert_eq!(extra.resets_at, Some("2027-01-01T00:00:00Z".parse().unwrap()));
        assert_eq!(extra.state, None);
        assert!(extra.saved_payment);
        assert_eq!((extra.cap_usd_cents, extra.enabled), (None, None));
    }

    #[test]
    fn reads_the_pay_as_you_go_shape_grok_documents() {
        // The fields and casing of `BillingConfigResponse` in Grok's own client.
        let body = json!({"config": {"creditUsagePercent": 40.0,
            "currentPeriod": {"type": "USAGE_PERIOD_TYPE_MONTHLY",
                "start": "2026-12-01T00:00:00+00:00", "end": "2027-01-01T00:00:00+00:00"},
            "onDemandCap": {"val": 5000}, "onDemandUsed": {"val": 300}},
            "on_demand_enabled": true, "subscription_tier": "SuperGrok"});
        let extra = read(&body, now()).unwrap().extra.unwrap();
        assert_eq!((extra.spent_usd_cents, extra.cap_usd_cents, extra.enabled), (Some(300), Some(5000), Some(true)));
        assert_eq!((extra.resets_at, extra.state, extra.saved_payment), (None, None, false));
        // Switched off, with nothing else said, is still worth knowing.
        let mut off = body.clone();
        off["on_demand_enabled"] = json!(false);
        off["config"]["onDemandCap"] = json!({});
        off["config"]["onDemandUsed"] = Value::Null;
        let extra = read(&off, now()).unwrap().extra.unwrap();
        assert_eq!((extra.spent_usd_cents, extra.cap_usd_cents, extra.enabled), (None, None, Some(false)));
    }

    #[test]
    fn spending_beyond_the_plan_is_read_leniently_and_never_invented() {
        let with = |extra: Value, top_up: Value| {
            let mut body: Value = serde_json::from_str(FIXTURE).unwrap();
            body["config"]["additionalUsageLimit"] = extra;
            body["config"]["topUpMethod"] = top_up;
            let reading = read(&body, now()).unwrap();
            assert_eq!(reading.windows[0].used, 100.0, "the usage figure survives");
            reading.extra
        };
        let spent = with(
            json!({"state": "STATE_LIMIT_REACHED", "spent": {"val": "320"}, "resetsAt": "not a date"}),
            json!("TOP_UP_METHOD_OTHER"),
        )
        .unwrap();
        assert_eq!(spent.spent_usd_cents, Some(320));
        assert_eq!(spent.state.as_deref(), Some("limit reached"));
        assert_eq!(spent.resets_at, None);
        assert!(!spent.saved_payment);
        // An amount that cannot be read is not a zero.
        let unread = with(json!({"state": "STATE_ACTIVE", "spent": {"val": -5}}), Value::Null).unwrap();
        assert_eq!((unread.spent_usd_cents, unread.state.as_deref()), (None, Some("active")));
        for nothing in [json!(null), json!("x"), json!({}), json!({"state": "STATE_NONE"}), json!({"spent": 3})] {
            assert_eq!(with(nothing, json!(7)), None);
        }
    }

    #[test]
    fn prepaid_funds_are_independent_of_usage_and_spending_caps() {
        for (raw, cents) in [
            (json!({"val": 1234}), Some(1234)),
            (json!({"val": "5"}), Some(5)),
            (json!({}), Some(0)),
            (json!({"val": -1}), None),
            (json!({"val": 7.5}), None),
            (json!({"val": null}), None),
            (json!({"unrelated": 0}), None),
            (json!(null), None),
        ] {
            let mut body: Value = serde_json::from_str(FIXTURE).unwrap();
            body["config"]["prepaidBalance"] = raw;
            let reading = read(&json!({"result": body}), now()).unwrap();
            assert_eq!(reading.credits, cents.map(CreditBalance::PrepaidUsdCents));
            assert_eq!(reading.windows[0].used, 100.0);
        }
    }

    #[test]
    fn reads_the_agent_protocol_wrapper() {
        let body: Value = serde_json::from_str(FIXTURE).unwrap();
        let wrapped = json!({ "result": body });
        assert_eq!(read(&wrapped, now()).unwrap().windows[0].used, 100.0);
    }

    #[test]
    fn a_missing_percentage_in_a_typed_period_means_zero() {
        let body = json!({"config": {"currentPeriod": {
            "type": "USAGE_PERIOD_TYPE_MONTHLY",
            "start": "2026-12-01T00:00:00+00:00", "end": "2027-01-01T00:00:00+00:00"}},
            "subscriptionTier": "SuperGrok"});
        let reading = read(&body, now()).unwrap();
        assert_eq!(reading.windows[0].used, 0.0);
        assert_eq!(reading.windows[0].kind, WindowKind::Monthly);
        assert_eq!(reading.plan.as_deref(), Some("SuperGrok"));
        assert_eq!(reading.credits, None);
    }

    #[test]
    fn no_end_date_means_no_reading() {
        let body = json!({"config": {"creditUsagePercent": 40.0}});
        assert!(matches!(read(&body, now()), Err(ReadError::Unreadable(_))));
        assert!(matches!(read(&json!({}), now()), Err(ReadError::Unreadable(_))));
    }

    #[test]
    fn picks_the_cli_sign_in_and_never_prints_it() {
        let auth = r#"{"https://auth.x.ai::client":{"key":"secret-token","auth_mode":"oidc","user_id":"user-1","email":"someone@example.com"}}"#;
        let credential = credential(auth).unwrap();
        assert_eq!(credential.token, "secret-token");
        assert_eq!(credential.user_id, "user-1");
        assert_eq!(format!("{credential:?}"), "Credential(…)");
    }

    #[test]
    fn refuses_sign_ins_the_endpoint_does_not_accept() {
        assert!(credential("{}").is_none());
        assert!(credential("not json").is_none());
        let web = r#"{"https://auth.x.ai::client":{"key":"k","auth_mode":"web_login","user_id":"u"}}"#;
        assert!(credential(web).is_none());
        let no_user = r#"{"https://auth.x.ai::client":{"key":"k","auth_mode":"oidc"}}"#;
        assert!(credential(no_user).is_none());
    }
}
