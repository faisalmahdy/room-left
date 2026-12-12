//! Reads Antigravity's quota from the official `agy` CLI.
//!
//! `agy -p "/usage" --output-format json` answers a read-only slash command
//! without a model turn, and says so in its result (`num_turns: 0`, zero tokens).
//! As with Claude, an answer that does not prove it was free is refused.
//!
//! Antigravity groups models into pools ("Gemini models", "Claude and GPT
//! models"). Each pool has its own 5-hour and weekly allowance, so an empty pool
//! blocks only the models in it.

use chrono::{DateTime, Utc};
use serde::Deserialize;

use crate::model::*;

pub const USAGE_ARGS: [&str; 4] = ["-p", "/usage", "--output-format", "json"];

#[derive(Deserialize)]
struct Answer {
    status: Option<String>,
    error: Option<String>,
    num_turns: Option<u64>,
    usage: Option<Tokens>,
    command: Option<Command>,
}

#[derive(Deserialize, Default)]
struct Tokens {
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
    thinking_tokens: Option<u64>,
    cache_read_tokens: Option<u64>,
    total_tokens: Option<u64>,
}

#[derive(Deserialize)]
struct Command {
    name: Option<String>,
    data: Option<Data>,
}

#[derive(Deserialize)]
struct Data {
    #[serde(default)]
    groups: Vec<Group>,
}

#[derive(Deserialize)]
struct Group {
    name: Option<String>,
    #[serde(default)]
    buckets: Vec<Bucket>,
}

#[derive(Deserialize)]
struct Bucket {
    id: Option<String>,
    window: Option<String>,
    remaining_fraction: Option<f64>,
    reset_time: Option<String>,
}

pub fn read(stdout: &str, stderr: &str, now: DateTime<Utc>) -> Result<Reading, ReadError> {
    let start = stdout.find('{');
    let answer: Option<Answer> = start.and_then(|at| serde_json::from_str(stdout[at..].trim()).ok());
    let Some(answer) = answer else {
        return Err(if mentions_sign_in(stdout) || mentions_sign_in(stderr) {
            ReadError::SignedOut
        } else {
            ReadError::Unreadable(
                "Antigravity did not answer with a usage report. Updating agy may fix this.".into(),
            )
        });
    };

    // A missing count is not proof of zero, except where the CLI reports no usage at all.
    let tokens = answer.usage.unwrap_or_default();
    let spent = [
        tokens.input_tokens,
        tokens.output_tokens,
        tokens.thinking_tokens,
        tokens.cache_read_tokens,
        tokens.total_tokens,
    ]
    .iter()
    .any(|count| count.unwrap_or(0) > 0);
    if spent || answer.num_turns.unwrap_or(0) > 0 {
        return Err(ReadError::SpentTokens);
    }

    let error = answer.error.unwrap_or_default();
    let command = answer.command.filter(|c| c.name.as_deref() == Some("usage"));
    let Some(data) = command.and_then(|c| c.data) else {
        return Err(if mentions_sign_in(&error) || mentions_sign_in(stderr) {
            ReadError::SignedOut
        } else if answer.status.as_deref() == Some("SUCCESS") || error.is_empty() {
            ReadError::Unreadable("Antigravity's answer had no usage in it.".into())
        } else {
            ReadError::Unreadable(error.chars().take(160).collect())
        });
    };

    let mut windows = Vec::new();
    for group in data.groups {
        let pool = pool_name(group.name.as_deref().unwrap_or("Models"));
        for bucket in group.buckets {
            let Some(left) = bucket.remaining_fraction else { continue };
            let (kind, length_secs, suffix) = match bucket.window.as_deref() {
                Some("5h") => (WindowKind::Session, Some(18_000), "session"),
                Some("weekly") => (WindowKind::Weekly, Some(604_800), "weekly"),
                _ => (WindowKind::Other, None, "window"),
            };
            windows.push(LimitWindow {
                id: bucket.id.unwrap_or_else(|| format!("{}:{suffix}", pool.to_lowercase())),
                kind,
                scope: Scope::Pool(pool.clone()),
                used: ((1.0 - left) * 100.0).clamp(0.0, 100.0),
                // An untouched allowance has no reset yet: nothing is counting down.
                resets_at: bucket
                    .reset_time
                    .as_deref()
                    .and_then(|t| DateTime::parse_from_rfc3339(t).ok())
                    .map(|d| d.with_timezone(&Utc)),
                length_secs,
            });
        }
    }
    if windows.is_empty() {
        return Err(ReadError::Unreadable("Antigravity reported no quota for this account.".into()));
    }
    // Within a pool: the 5-hour window first, then the week.
    windows.sort_by_key(|w| w.kind != WindowKind::Session);
    windows.sort_by_key(|w| match &w.scope {
        Scope::Pool(name) => !name.to_lowercase().contains("gemini"),
        _ => false,
    });
    Ok(Reading::new(now, windows))
}

/// "Gemini Models" -> "Gemini", "Claude and GPT models" -> "Claude and GPT".
fn pool_name(raw: &str) -> String {
    let trimmed = raw.trim();
    let lower = trimmed.to_lowercase();
    match lower.strip_suffix(" models") {
        Some(_) => trimmed[..trimmed.len() - " models".len()].to_string(),
        None => trimmed.to_string(),
    }
}

fn mentions_sign_in(text: &str) -> bool {
    let lower = text.to_lowercase();
    ["sign in", "signed in", "log in", "login", "not authenticated", "unauthenticated"]
        .iter()
        .any(|phrase| lower.contains(phrase))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../tests/fixtures/agy-usage-1.5.28.json");

    fn now() -> DateTime<Utc> {
        "2026-12-12T13:43:00Z".parse().unwrap()
    }

    #[test]
    fn reads_the_captured_answer() {
        let reading = read(FIXTURE, "", now()).unwrap();
        assert_eq!(reading.windows.len(), 4);

        let gemini_session = &reading.windows[0];
        assert_eq!(gemini_session.id, "gemini-5h");
        assert_eq!(gemini_session.kind, WindowKind::Session);
        assert_eq!(gemini_session.scope, Scope::Pool("Gemini".into()));
        assert!((gemini_session.used - 10.4856).abs() < 0.001);
        assert_eq!(gemini_session.resets_at, Some("2026-12-12T13:59:35Z".parse().unwrap()));

        let gemini_week = &reading.windows[1];
        assert_eq!(gemini_week.kind, WindowKind::Weekly);
        assert!((gemini_week.used - 22.5586).abs() < 0.001);

        let other_session = &reading.windows[2];
        assert_eq!(other_session.scope, Scope::Pool("Claude and GPT".into()));
        assert_eq!(other_session.used, 0.0);
        assert_eq!(other_session.resets_at, None);
        assert_eq!(reading.windows[3].kind, WindowKind::Weekly);
    }

    #[test]
    fn refuses_a_read_that_used_a_model_turn() {
        let spent = r#"{"status":"SUCCESS","num_turns":1,"usage":{"input_tokens":900,"output_tokens":40,"total_tokens":940},"command":{"name":"usage","data":{"groups":[]}}}"#;
        assert_eq!(read(spent, "", now()), Err(ReadError::SpentTokens));
    }

    #[test]
    fn recognises_a_signed_out_cli() {
        assert_eq!(read("", "Please sign in to continue.", now()), Err(ReadError::SignedOut));
        let json = r#"{"status":"ERROR","error":"You are not signed in. Run agy to log in.","num_turns":0,"usage":{}}"#;
        assert_eq!(read(json, "", now()), Err(ReadError::SignedOut));
    }

    #[test]
    fn reports_an_answer_it_cannot_read() {
        assert!(matches!(read("hello", "", now()), Err(ReadError::Unreadable(_))));
        let other = r#"{"status":"SUCCESS","num_turns":0,"usage":{},"command":{"name":"help","data":{}}}"#;
        assert!(matches!(read(other, "", now()), Err(ReadError::Unreadable(_))));
        let empty = r#"{"status":"SUCCESS","num_turns":0,"usage":{},"command":{"name":"usage","data":{"groups":[]}}}"#;
        assert!(matches!(read(empty, "", now()), Err(ReadError::Unreadable(_))));
    }
}
