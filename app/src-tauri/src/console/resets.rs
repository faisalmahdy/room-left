//! Claude's saved limit resets belong to the web subscription. A scheduled
//! Claude Code window and Console dollars are never evidence of a saved reset.
use std::sync::{Arc, LazyLock};

use chrono::{DateTime, Datelike, FixedOffset, NaiveDate, NaiveTime, TimeZone, Utc};
use regex::Regex;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::engine::Engine;
use roomleft_core::ProviderId;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResetSnapshot {
    pub count: u32,
    grants: Vec<Grant>,
    synced_at: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Grant {
    kind: String,
    count: u32,
    // The offer often gives just a calendar date. Do not invent a time zone
    // or a midnight deadline to turn it into a countdown.
    expires: Option<String>,
    expires_at: Option<DateTime<Utc>>,
}

const UNCLEAR: &str =
    "Keep the whole Limit resets section visible on Claude’s Usage page, then sync again.";

#[tauri::command]
pub async fn sync_claude_resets(
    app: tauri::AppHandle,
    engine: State<'_, Arc<Engine>>,
) -> Result<ResetSnapshot, String> {
    #[cfg(windows)]
    {
        let enabled = || !engine.settings().off.contains(&ProviderId::Claude);
        if !enabled() {
            return Err("Enable Claude in Settings first.".into());
        }
        let pid = super::comet::usage_pid(&app)?;
        let snapshot = super::capture(move || super::reader::read_resets(pid)).await?;
        if super::comet::usage_pid(&app)? != pid {
            return Err("The Usage window changed. Sync again.".into());
        }
        if !enabled() {
            return Err("Claude tracking is off.".into());
        }
        engine.set_claude_resets(Some(snapshot.clone()))?;
        Ok(snapshot)
    }
    #[cfg(not(windows))]
    Err("Sync is available on Windows.".into())
}

#[tauri::command]
pub fn clear_claude_resets(engine: State<'_, Arc<Engine>>) -> Result<(), String> {
    engine.set_claude_resets(None)
}

// Each expression is anchored. Never store a raw line, a tooltip, the user's
// name, or a number from an adjacent usage meter.
static ROW: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"^(?:([0-9]{1,2}) )?(?:(fable(?: 5\.[0-9])?|5-hour|five-hour|weekly|full|session|usage) )?",
        r"(?:limit )?resets?(?: credits?)?(?: \(([0-9]{1,2})\))?",
        r"(?: (?:available|remaining|left))?$"
    )).unwrap()
});
static AMOUNT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([0-9]{1,2})(?: resets?)? (?:available|remaining|left)$").unwrap()
});
static EXPIRY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"^expires? (?:on )?((?:[a-z]{3,9} [0-9]{1,2}|[0-9]{1,2} [a-z]{3,9})(?:,? [0-9]{4})?)",
        r"(?:,? (?:at )?([0-9]{1,2}:[0-5][0-9](?: ?[ap]m)?)",
        r"(?: ((?:utc|gmt)(?:[+-][0-9]{1,2}(?::[0-5][0-9])?)?|[pecm][ds]?t))?)?$"
    ))
    .unwrap()
});

fn expiry(text: &str, now: DateTime<Utc>) -> Option<(String, Option<DateTime<Utc>>)> {
    let parts = EXPIRY.captures(text)?;
    let date = parts[1].replace(',', "");
    let year = date.split(' ').count() == 3;
    // A leap year lets a yearless 29 Feb through. Never display that year.
    let input = if year { date } else { format!("{date} 2000") };
    let day = ["%b %d %Y", "%B %d %Y", "%d %b %Y", "%d %B %Y"]
        .iter()
        .find_map(|fmt| NaiveDate::parse_from_str(&input, fmt).ok())?;
    let fmt = if year { "%b %-d, %Y" } else { "%b %-d" };
    let mut label = day.format(fmt).to_string();
    let Some(clock) = parts.get(2) else { return Some((label, None)) };
    let time = clock.as_str().replace(' ', "");
    let time = NaiveTime::parse_from_str(&time, "%I:%M%p")
        .or_else(|_| NaiveTime::parse_from_str(&time, "%H:%M"))
        .ok()?;
    label.push_str(&time.format(", %H:%M").to_string());
    let Some(zone) = parts.get(3) else { return Some((label, None)) };
    let zone = zone.as_str();
    label.push(' ');
    label.push_str(&zone.to_ascii_uppercase());
    let Some(offset) = zone.strip_prefix("gmt").or_else(|| zone.strip_prefix("utc")) else {
        return Some((label, None));
    };
    let sign = if offset.starts_with('-') { -1 } else { 1 };
    let value = offset.trim_start_matches(['+', '-']);
    let (h, m) = value.split_once(':').unwrap_or((value, "0"));
    let hours = if h.is_empty() { 0 } else { h.parse::<i32>().ok()? };
    let zone = FixedOffset::east_opt(sign * (hours * 3600 + m.parse::<i32>().ok()? * 60))?;
    // Claude omits the year on current-year offers. Use the year at the
    // displayed offset and never roll an expired credit into the next year.
    let day = if year { day } else { day.with_year(now.with_timezone(&zone).year())? };
    let at = zone.from_local_datetime(&day.and_time(time)).single()?;
    Some((label, Some(at.with_timezone(&Utc))))
}

#[derive(Default)]
struct Row {
    kind: &'static str,
    count: Option<u32>,
    expiry: Option<(String, Option<DateTime<Utc>>)>,
    action: bool,
}

impl Row {
    fn set_count(&mut self, n: u32) -> Result<(), &'static str> {
        if self.count.replace(n).is_some_and(|old| old != n) {
            return Err(UNCLEAR);
        }
        Ok(())
    }

    fn finish(self, grants: &mut Vec<Grant>) -> Result<(), &'static str> {
        let count = match self.count {
            Some(0) if self.action || self.expiry.is_some() => return Err(UNCLEAR),
            Some(0) => return Ok(()),
            Some(n) => n,
            None if self.action => 1,
            None => return Err(UNCLEAR),
        };
        let (expires, expires_at) = self.expiry.unzip();
        grants.push(Grant {
            kind: self.kind.into(),
            count,
            expires,
            expires_at: expires_at.flatten(),
        });
        Ok(())
    }
}

pub(super) fn parse(lines: &[String]) -> Result<ResetSnapshot, &'static str> {
    let now = Utc::now();
    let mut heads =
        lines.iter().enumerate().filter(|(_, s)| matches!(s.as_str(), "limit resets" | "resets"));
    let (start, _) = heads.next().ok_or(UNCLEAR)?;
    if heads.next().is_some() {
        return Err(UNCLEAR);
    }
    let mut grants = Vec::new();
    let mut row: Option<Row> = None;
    let mut total = None;
    for line in lines[start + 1..].iter().take(48) {
        if matches!(
            line.as_str(),
            "extra usage" | "usage credits" | "weekly limits" | "plan usage limits" | "billing"
        ) {
            break;
        }
        let line = line.replace(['‑', '‐'], "-");
        for part in line.split(['·', '–', '—']).map(|s| s.trim().trim_end_matches('.')) {
            if part.is_empty() {
                continue;
            }
            let amount = match part {
                "none right now"
                | "none available"
                | "no resets available"
                | "no limit resets available" => Some(0),
                _ => AMOUNT.captures(part).and_then(|c| c[1].parse().ok()),
            };
            if let Some(n) = amount {
                if let Some(current) = &mut row {
                    current.set_count(n)?;
                } else if total.replace(n).is_some() {
                    return Err(UNCLEAR);
                }
            } else if let Some(c) = ROW.captures(part) {
                if let Some(previous) = row.take() {
                    previous.finish(&mut grants)?;
                }
                let kind = match c.get(2).map(|v| v.as_str()) {
                    Some("5-hour" | "five-hour" | "session") => "5-hour",
                    Some("weekly") => "Weekly",
                    Some("full") => "Full",
                    Some(k) if k.starts_with("fable") => "Fable",
                    _ => "Limit",
                };
                let mut next = Row { kind, ..Row::default() };
                for n in [c.get(1), c.get(3)].into_iter().flatten() {
                    next.set_count(n.as_str().parse().map_err(|_| UNCLEAR)?)?;
                }
                row = Some(next);
            } else if let Some(current) = &mut row {
                if part == "reset for free" {
                    if current.action {
                        return Err(UNCLEAR);
                    }
                    current.action = true;
                } else if part.starts_with("expire") {
                    let date = expiry(part, now).ok_or(UNCLEAR)?;
                    if current.expiry.replace(date).is_some() {
                        return Err(UNCLEAR);
                    }
                }
            }
        }
    }
    if let Some(last) = row {
        last.finish(&mut grants)?;
    } else if total != Some(0) {
        return Err(UNCLEAR);
    }
    let count = grants.iter().map(|g| g.count).sum();
    // The number above the rows is a cross-check, never an extra grant.
    // If scrolling clipped a row, keep the previous complete snapshot.
    if total.is_some_and(|n| n != count) {
        return Err(UNCLEAR);
    }
    grants.sort_by_key(|g| (g.expires_at.is_none(), g.expires_at));
    Ok(ResetSnapshot { count, grants, synced_at: now })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(lines: &[&str]) -> Result<ResetSnapshot, &'static str> {
        parse(&lines.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn visible_total_checks_rows_and_exact_expiries_sort_by_time() {
        let saved = read(&[
            "weekly limits",
            "resets tue 9:00 am",
            "limit resets",
            "2 available",
            "fable reset",
            "expires jun 13, 2032, 2:59 pm gmt+7",
            "refills your fable allowance.",
            "reset for free",
            "weekly reset",
            "expires apr 17, 2032, 11:59 am gmt+7",
            "reset for free",
            "usage credits",
            "9 available",
        ])
        .unwrap();
        assert_eq!(saved.count, 2);
        assert_eq!(saved.grants[0].kind, "Weekly");
        assert_eq!(saved.grants[1].kind, "Fable");
        assert_eq!(saved.grants[0].expires_at, Some("2032-04-17T04:59:00Z".parse().unwrap()));
        assert_eq!(saved.grants[1].expires_at, Some("2032-06-13T07:59:00Z".parse().unwrap()));
        assert!(!serde_json::to_string(&saved).unwrap().contains("allowance"));
    }

    #[test]
    fn partial_dates_and_explicit_time_zones_are_distinct() {
        let now = "2031-12-31T22:00:00Z".parse().unwrap();
        assert_eq!(
            expiry("expires jan 2, 12:15 am gmt+5:30", now).unwrap().1,
            Some("2032-01-01T18:45:00Z".parse().unwrap())
        );
        assert_eq!(
            expiry("expires aug 6, 6:30 pm gmt-4", now).unwrap().1,
            Some("2031-08-06T22:30:00Z".parse().unwrap())
        );
        assert_eq!(expiry("expires 23 oct", now), Some(("Oct 23".into(), None)));
        assert_eq!(expiry("expires jan 2, 2032", now), Some(("Jan 2, 2032".into(), None)));
        assert!(expiry("expires feb 31", now).is_none());
    }

    #[test]
    fn explicit_zero_and_multiple_grants_are_supported() {
        for zero in ["none right now", "0 available", "no limit resets available"] {
            assert_eq!(read(&["limit resets", zero]).unwrap().count, 0);
        }
        let saved = read(&[
            "resets",
            "full reset — expires 23 oct",
            "reset for free",
            "5-hour reset",
            "none right now",
            "2 fable resets",
        ])
        .unwrap();
        assert_eq!(saved.count, 3);
        assert_eq!(saved.grants[0].expires.as_deref(), Some("Oct 23"));
        assert_eq!(saved.grants[1].expires, None);
    }

    #[test]
    fn unknown_incomplete_and_conflicting_sections_never_imply_zero_or_extra_resets() {
        for lines in [
            &["weekly limit", "resets in 3 hours", "reset for free"][..],
            &["limit resets", "weekly reset"],
            &["limit resets", "credit balance", "$25.00"],
            &["limit resets", "2 available", "weekly reset", "reset for free"],
            &["limit resets", "0 available", "fable reset", "reset for free"],
            &["limit resets", "weekly reset", "none right now", "reset for free"],
            &["limit resets", "weekly reset", "expires soon", "reset for free"],
            &["limit resets", "1 available", "limit resets", "0 available"],
        ] {
            assert_eq!(read(lines), Err(UNCLEAR));
        }
    }
}
