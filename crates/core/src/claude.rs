//! Reads the report the official Claude Code CLI prints for
//! `claude -p "/usage" --no-session-persistence --output-format json`.
//!
//! That command is a local status read: it answers from the CLI without a model
//! turn. The JSON envelope says so (`num_turns: 0`, zero tokens), and `read`
//! refuses any answer that does not prove it, so a CLI change can never turn a
//! usage check into something that spends the allowance it is measuring.
//!
//! The line shapes ("N% used", "resets …", the window labels) follow Headroom's
//! `ClaudeUsageParser` (GPL-3.0, © Kyle Zantos): key on stable wording, never on
//! line positions, and treat anything unrecognised as absent rather than guessed.

use chrono::{DateTime, Datelike, Duration, FixedOffset, NaiveDate, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;
use serde::Deserialize;

use crate::model::*;

/// Arguments for the free usage read. `--no-session-persistence` keeps the check
/// out of the CLI's session history.
pub const USAGE_ARGS: [&str; 5] =
    ["-p", "/usage", "--no-session-persistence", "--output-format", "json"];

pub const SESSION_SECS: i64 = 5 * 60 * 60;
pub const WEEK_SECS: i64 = 7 * 24 * 60 * 60;

#[derive(Deserialize)]
struct Envelope {
    #[serde(default)]
    is_error: bool,
    num_turns: Option<u64>,
    result: Option<String>,
    usage: Option<Tokens>,
}

#[derive(Deserialize, Default)]
struct Tokens {
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
    #[serde(default)]
    cache_creation_input_tokens: u64,
    #[serde(default)]
    cache_read_input_tokens: u64,
}

/// Turns the CLI's output into a reading. `local` is the offset to assume for a
/// reset time printed without a zone.
pub fn read(
    stdout: &str,
    stderr: &str,
    now: DateTime<Utc>,
    local: FixedOffset,
) -> Result<Reading, ReadError> {
    let Some(envelope) = envelope(stdout) else {
        return Err(if mentions_sign_in(stdout) || mentions_sign_in(stderr) {
            ReadError::SignedOut
        } else {
            ReadError::Unreadable(
                "Claude Code did not answer with a usage report. Updating Claude Code may fix this."
                    .into(),
            )
        });
    };

    // First, before any figure is trusted: was this read free?
    let tokens = envelope.usage.unwrap_or_default();
    let spent = tokens.input_tokens
        + tokens.output_tokens
        + tokens.cache_creation_input_tokens
        + tokens.cache_read_input_tokens;
    if spent > 0 || envelope.num_turns.unwrap_or(0) > 0 {
        return Err(ReadError::SpentTokens);
    }

    let text = envelope.result.unwrap_or_default();
    let reading = parse_report(&text, now, local);
    if envelope.is_error || reading.windows.is_empty() {
        return Err(if mentions_sign_in(&text) || mentions_sign_in(stderr) {
            ReadError::SignedOut
        } else if envelope.is_error {
            ReadError::Unreadable(first_line(&text))
        } else {
            ReadError::Unreadable(
                "Claude Code's report lists no subscription limits. It may be signed in with an API key instead of a subscription."
                    .into(),
            )
        });
    }
    Ok(reading)
}

/// The JSON object the CLI prints. Tolerates stray lines around it.
fn envelope(stdout: &str) -> Option<Envelope> {
    stdout
        .lines()
        .rev()
        .map(str::trim)
        .filter(|line| line.starts_with('{'))
        .find_map(|line| serde_json::from_str::<Envelope>(line).ok())
        .or_else(|| serde_json::from_str::<Envelope>(stdout.trim()).ok())
}

fn mentions_sign_in(text: &str) -> bool {
    let lower = text.to_lowercase();
    ["/login", "not logged in", "auth login", "log in", "invalid api key", "oauth token"]
        .iter()
        .any(|phrase| lower.contains(phrase))
}

fn first_line(text: &str) -> String {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let mut line: String = line.chars().take(160).collect();
    if line.is_empty() {
        line = "Claude Code reported an error.".into();
    }
    line
}

/// Parses the plain-text report. Never fails: what it cannot read is left out.
pub fn parse_report(text: &str, now: DateTime<Utc>, local: FixedOffset) -> Reading {
    let mut windows: Vec<LimitWindow> = Vec::new();
    let mut activity: Vec<ActivityPeriod> = Vec::new();
    let mut activity_note = None;
    let mut note_next = false;
    let mut runs_on = None;

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        // "You are currently using your subscription to power your Claude Code usage".
        if let Some(source) = line
            .strip_prefix("You are currently using ")
            .and_then(|rest| rest.split_once(" to power "))
            .map(|(source, _)| source.trim())
            .filter(|source| !source.is_empty() && source.chars().count() <= 60)
        {
            runs_on = Some(source.to_string());
            continue;
        }
        if let Some(window) = parse_window(line, now, local) {
            // A later line for the same window wins: the report settles top to bottom.
            windows.retain(|w| w.id != window.id);
            windows.push(window);
            continue;
        }
        if line.to_lowercase().starts_with("what's contributing") {
            note_next = true;
            continue;
        }
        if let Some(period) = parse_period(line) {
            note_next = false;
            activity.push(period);
            continue;
        }
        if note_next {
            activity_note = Some(line.to_string());
            note_next = false;
            continue;
        }
        if let Some(period) = activity.last_mut() {
            if let Some(top) = parse_top(line) {
                period.tops.push(top);
            } else if let Some(item) = parse_share(line) {
                period.items.push(item);
            }
        }
    }

    windows.sort_by_key(|w| match (&w.kind, &w.scope) {
        (WindowKind::Session, _) => 0,
        (_, Scope::Account) => 1,
        _ => 2,
    });

    Reading { plan: plan(text), activity, activity_note, runs_on, ..Reading::new(now, windows) }
}

/// "Current week (Fable): 76% used · resets Dec 14, 11am (Asia/Bangkok)".
fn parse_window(line: &str, now: DateTime<Utc>, local: FixedOffset) -> Option<LimitWindow> {
    let (label, rest) = line.split_once(':')?;
    let label = label.trim();
    let lower = label.to_lowercase();
    let (id, kind, scope, length) = if lower.starts_with("current session") {
        ("session".to_string(), WindowKind::Session, Scope::Account, SESSION_SECS)
    } else if lower.starts_with("current week") {
        match parenthesised(label) {
            Some(inner) if !inner.to_lowercase().contains("all") => (
                format!("weekly:{}", slug(inner)),
                WindowKind::Weekly,
                Scope::Model(inner.to_string()),
                WEEK_SECS,
            ),
            _ => ("weekly".to_string(), WindowKind::Weekly, Scope::Account, WEEK_SECS),
        }
    } else {
        return None;
    };
    let used = percent_used(rest)?;
    let resets_at = rest
        .split('·')
        .map(str::trim)
        .find_map(|part| strip_prefix_ignore_case(part, "resets "))
        .and_then(|when| parse_reset(when, now, local));
    Some(LimitWindow { id, kind, scope, used, resets_at, length_secs: Some(length) })
}

fn parenthesised(label: &str) -> Option<&str> {
    let open = label.find('(')?;
    let close = label.rfind(')')?;
    (open < close).then(|| label[open + 1..close].trim()).filter(|s| !s.is_empty())
}

fn slug(name: &str) -> String {
    name.to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

fn strip_prefix_ignore_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix).then(|| &text[prefix.len()..])
}

/// "76% used" -> 76. The number must sit directly before the percent sign.
fn percent_used(text: &str) -> Option<f64> {
    let lower = text.to_lowercase();
    let at = lower.find("% used")?;
    let digits: String = lower[..at]
        .chars()
        .rev()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let value: f64 = digits.parse().ok()?;
    (0.0..=100.0).contains(&value).then_some(value)
}

enum Zone {
    Named(Tz),
    Fixed(FixedOffset),
}

impl Zone {
    fn at(&self, date: NaiveDate, time: NaiveTime) -> Option<DateTime<Utc>> {
        let naive = date.and_time(time);
        match self {
            Zone::Named(tz) => {
                tz.from_local_datetime(&naive).earliest().map(|d| d.with_timezone(&Utc))
            }
            Zone::Fixed(offset) => {
                offset.from_local_datetime(&naive).earliest().map(|d| d.with_timezone(&Utc))
            }
        }
    }

    fn today(&self, now: DateTime<Utc>) -> NaiveDate {
        match self {
            Zone::Named(tz) => now.with_timezone(tz).date_naive(),
            Zone::Fixed(offset) => now.with_timezone(offset).date_naive(),
        }
    }
}

/// Resolves the CLI's reset wording to an instant. Seen in the wild:
/// "Dec 14, 11am (Asia/Bangkok)", "Aug 6 at 10am (America/Los_Angeles)",
/// "Jul 31 at 5:20pm (…)", "10:10am (…)". The report names the next reset and
/// omits the year, so the date resolves to its next occurrence.
/// Returns `None` for wording or a zone it does not recognise.
pub fn parse_reset(label: &str, now: DateTime<Utc>, local: FixedOffset) -> Option<DateTime<Utc>> {
    let mut body = label.trim();
    let mut zone = Zone::Fixed(local);
    if body.ends_with(')') {
        let open = body.rfind('(')?;
        let name = body[open + 1..body.len() - 1].trim();
        zone = Zone::Named(name.parse::<Tz>().ok()?);
        body = body[..open].trim();
    }
    let cleaned = body.replace(',', " ");
    let tokens: Vec<&str> =
        cleaned.split_whitespace().filter(|t| !t.eq_ignore_ascii_case("at")).collect();
    let today = zone.today(now);
    match tokens.as_slice() {
        [time] => {
            let time = parse_time(time)?;
            let first = zone.at(today, time)?;
            if first > now - Duration::minutes(1) {
                Some(first)
            } else {
                zone.at(today.succ_opt()?, time)
            }
        }
        [month, day, time] => {
            let month = parse_month(month)?;
            let day: u32 = day.parse().ok()?;
            let time = parse_time(time)?;
            let in_year = |year: i32| {
                NaiveDate::from_ymd_opt(year, month, day).and_then(|date| zone.at(date, time))
            };
            match in_year(today.year()) {
                Some(at) if at > now - Duration::days(1) => Some(at),
                _ => in_year(today.year() + 1),
            }
        }
        _ => None,
    }
}

fn parse_month(token: &str) -> Option<u32> {
    const MONTHS: [&str; 12] =
        ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let lower = token.to_lowercase();
    let head = lower.get(..3)?;
    MONTHS.iter().position(|m| *m == head).map(|i| i as u32 + 1)
}

/// "11am", "5:20pm", "12am", "14:00".
fn parse_time(token: &str) -> Option<NaiveTime> {
    let lower = token.to_lowercase();
    let (clock, meridiem) = if let Some(c) = lower.strip_suffix("am") {
        (c, Some(false))
    } else if let Some(c) = lower.strip_suffix("pm") {
        (c, Some(true))
    } else {
        (lower.as_str(), None)
    };
    let (hour, minute) = match clock.split_once(':') {
        Some((h, m)) => (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?),
        None => (clock.parse::<u32>().ok()?, 0),
    };
    let hour = match meridiem {
        Some(pm) => {
            if !(1..=12).contains(&hour) {
                return None;
            }
            (hour % 12) + if pm { 12 } else { 0 }
        }
        // A bare number with no am/pm and no minutes is too ambiguous to trust.
        None if !clock.contains(':') => return None,
        None => hour,
    };
    NaiveTime::from_hms_opt(hour, minute, 0)
}

/// "Last 24h · 187 requests · 3 sessions".
fn parse_period(line: &str) -> Option<ActivityPeriod> {
    if !line.to_lowercase().starts_with("last ") || !line.contains('·') {
        return None;
    }
    let mut parts = line.split('·').map(str::trim);
    let label = parts.next()?.to_string();
    let mut period =
        ActivityPeriod { label, requests: None, sessions: None, items: vec![], tops: vec![] };
    for part in parts {
        let Some((count, unit)) = part.split_once(' ') else { continue };
        let Ok(count) = count.replace(',', "").parse::<u64>() else { continue };
        if unit.starts_with("request") {
            period.requests = Some(count);
        } else if unit.starts_with("session") {
            period.sessions = Some(count);
        }
    }
    (period.requests.is_some() || period.sessions.is_some()).then_some(period)
}

/// "66%  Start fresh when you switch tasks · run /clear".
fn parse_share(line: &str) -> Option<ActivityItem> {
    let (number, text) = line.split_once('%')?;
    let share: f64 = number.trim().parse().ok()?;
    let text = text.trim();
    (!text.is_empty() && (0.0..=100.0).contains(&share))
        .then(|| ActivityItem { share, text: text.to_string() })
}

/// "Top subagents: fork 50%, general-purpose 15%".
fn parse_top(line: &str) -> Option<ActivityTop> {
    if !line.to_lowercase().starts_with("top ") {
        return None;
    }
    let (label, rest) = line.split_once(':')?;
    let entries: Vec<ActivityItem> = rest
        .split(',')
        .filter_map(|entry| {
            let (name, share) = entry.trim().rsplit_once(' ')?;
            let share: f64 = share.strip_suffix('%')?.parse().ok()?;
            Some(ActivityItem { share, text: name.trim().to_string() })
        })
        .collect();
    (!entries.is_empty()).then(|| ActivityTop { label: label.trim().to_string(), entries })
}

/// The subscription tier, when the report names one ("Claude Max 20x" -> "Max 20x").
fn plan(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    for tier in ["Max", "Pro", "Team", "Enterprise"] {
        let needle = format!("claude {}", tier.to_lowercase());
        let Some(at) = lower.find(&needle) else { continue };
        let after = lower[at + needle.len()..].trim_start();
        let multiple: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !multiple.is_empty() && after[multiple.len()..].starts_with('x') {
            return Some(format!("{tier} {multiple}x"));
        }
        return Some(tier.to_string());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../tests/fixtures/claude-usage-2.1.346.json");

    fn utc(text: &str) -> DateTime<Utc> {
        text.parse().unwrap()
    }

    fn bangkok() -> FixedOffset {
        FixedOffset::east_opt(7 * 3600).unwrap()
    }

    #[test]
    fn reads_the_captured_report() {
        let now = utc("2026-12-12T13:40:00Z");
        let reading = read(FIXTURE, "", now, bangkok()).unwrap();
        assert_eq!(reading.observed_at, now);
        assert_eq!(reading.windows.len(), 2);
        assert_eq!(reading.runs_on.as_deref(), Some("your subscription"));

        let weekly = &reading.windows[0];
        assert_eq!(weekly.id, "weekly");
        assert_eq!(weekly.scope, Scope::Account);
        assert_eq!(weekly.used, 62.0);
        assert_eq!(weekly.resets_at, Some(utc("2026-12-14T04:00:00Z")));
        assert_eq!(weekly.length_secs, Some(WEEK_SECS));

        let fable = &reading.windows[1];
        assert_eq!(fable.id, "weekly:fable");
        assert_eq!(fable.scope, Scope::Model("Fable".into()));
        assert_eq!(fable.used, 77.0);

        assert_eq!(
            reading.activity_note.as_deref(),
            Some("Approximate · sessions on this machine only · shares overlap")
        );
        assert_eq!(reading.activity.len(), 2);
        let day = &reading.activity[0];
        assert_eq!(day.label, "Last 24h");
        assert_eq!((day.requests, day.sessions), (Some(187), Some(3)));
        assert_eq!(day.items.len(), 3);
        assert_eq!(day.items[0].share, 66.0);
        assert_eq!(day.items[0].text, "Start fresh when you switch tasks · run /clear");
        assert_eq!(day.tops.len(), 2);
        assert_eq!(day.tops[0].label, "Top subagents");
        assert_eq!(day.tops[0].entries[1].text, "general-purpose");
        assert_eq!(day.tops[0].entries[1].share, 15.0);
        assert_eq!(reading.activity[1].requests, Some(1204));
    }

    #[test]
    fn refuses_a_read_that_used_a_model_turn() {
        let spent = r#"{"is_error":false,"num_turns":1,"result":"Current week (all models): 10% used","usage":{"input_tokens":1200,"output_tokens":80}}"#;
        assert_eq!(
            read(spent, "", utc("2026-12-12T00:00:00Z"), bangkok()),
            Err(ReadError::SpentTokens)
        );
        let tokens_only = r#"{"num_turns":0,"result":"Current week (all models): 10% used","usage":{"cache_read_input_tokens":5}}"#;
        assert_eq!(
            read(tokens_only, "", utc("2026-12-12T00:00:00Z"), bangkok()),
            Err(ReadError::SpentTokens)
        );
    }

    #[test]
    fn recognises_a_signed_out_cli() {
        let now = utc("2026-12-12T00:00:00Z");
        let json = r#"{"is_error":true,"num_turns":0,"result":"Not logged in · Please run /login","usage":{}}"#;
        assert_eq!(read(json, "", now, bangkok()), Err(ReadError::SignedOut));
        assert_eq!(
            read("", "Invalid API key · Please run /login", now, bangkok()),
            Err(ReadError::SignedOut)
        );
    }

    #[test]
    fn reports_an_answer_it_cannot_read() {
        let now = utc("2026-12-12T00:00:00Z");
        assert!(matches!(read("hello", "", now, bangkok()), Err(ReadError::Unreadable(_))));
        let no_limits = r#"{"is_error":false,"num_turns":0,"result":"You are using an API key.","usage":{}}"#;
        assert!(matches!(read(no_limits, "", now, bangkok()), Err(ReadError::Unreadable(_))));
    }

    #[test]
    fn reads_a_session_line_and_a_plan() {
        let now = utc("2026-07-31T20:00:00Z");
        let text = "Opus 5 · Claude Max 20x\nCurrent session: 6% used · resets Jul 31 at 5:20pm (America/Los_Angeles)\nCurrent week (all models): 4% used · resets Aug 6 at 10am (America/Los_Angeles)\n";
        let reading = parse_report(text, now, bangkok());
        assert_eq!(reading.plan.as_deref(), Some("Max 20x"));
        assert_eq!(reading.windows[0].id, "session");
        assert_eq!(reading.windows[0].used, 6.0);
        assert_eq!(reading.windows[0].resets_at, Some(utc("2026-08-01T00:20:00Z")));
        assert_eq!(reading.windows[0].length_secs, Some(SESSION_SECS));
        assert_eq!(reading.windows[1].resets_at, Some(utc("2026-08-06T17:00:00Z")));
    }

    #[test]
    fn resolves_a_time_only_reset_to_its_next_occurrence() {
        let zone = "(America/Los_Angeles)";
        // 09:00 in Los Angeles (UTC-7 in July): 10:10am is still ahead today.
        let morning = utc("2026-07-10T16:00:00Z");
        assert_eq!(
            parse_reset(&format!("10:10am {zone}"), morning, bangkok()),
            Some(utc("2026-07-10T17:10:00Z"))
        );
        // 11:00 in Los Angeles: 10:10am has passed, so it means tomorrow.
        let later = utc("2026-07-10T18:00:00Z");
        assert_eq!(
            parse_reset(&format!("10:10am {zone}"), later, bangkok()),
            Some(utc("2026-07-11T17:10:00Z"))
        );
    }

    #[test]
    fn rolls_a_january_reset_into_next_year() {
        let now = utc("2026-12-30T10:00:00Z");
        assert_eq!(
            parse_reset("Jan 2, 9am (Asia/Bangkok)", now, bangkok()),
            Some(utc("2027-01-02T02:00:00Z"))
        );
    }

    #[test]
    fn uses_the_local_offset_when_no_zone_is_printed() {
        let now = utc("2026-12-12T00:00:00Z");
        assert_eq!(
            parse_reset("Dec 14 at 11am", now, bangkok()),
            Some(utc("2026-12-14T04:00:00Z"))
        );
    }

    #[test]
    fn leaves_unrecognised_reset_wording_unresolved() {
        let now = utc("2026-12-12T00:00:00Z");
        assert_eq!(parse_reset("Dec 14, 11am (Mars/Olympus)", now, bangkok()), None);
        assert_eq!(parse_reset("soon", now, bangkok()), None);
        assert_eq!(parse_reset("Dec 14, 11", now, bangkok()), None);
        assert_eq!(parse_reset("Dec 14, 13pm (Asia/Bangkok)", now, bangkok()), None);
    }

    #[test]
    fn midnight_and_noon() {
        assert_eq!(parse_time("12am"), NaiveTime::from_hms_opt(0, 0, 0));
        assert_eq!(parse_time("12pm"), NaiveTime::from_hms_opt(12, 0, 0));
        assert_eq!(parse_time("12:30am"), NaiveTime::from_hms_opt(0, 30, 0));
        assert_eq!(parse_time("14:05"), NaiveTime::from_hms_opt(14, 5, 0));
    }

    #[test]
    fn ignores_prose_that_mentions_a_week() {
        let now = utc("2026-12-12T00:00:00Z");
        let text = "Current week (all models): about to change\nYour weekly usage limit: see docs\n";
        assert!(parse_report(text, now, bangkok()).windows.is_empty());
    }
}
