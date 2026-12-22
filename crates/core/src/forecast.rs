//! Where a limit is heading, as a range between two paces the person has
//! actually kept: the average of this window so far, and the recent stretch.
//! It is a range on purpose. One confident number about the future would be a
//! number that is not true.

use chrono::{DateTime, FixedOffset, Utc};
use serde::Serialize;

use crate::format::{clock, percent};

/// One recorded reading of a limit: when, and percent left.
pub type Sample = (DateTime<Utc>, f64);

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Outlook {
    /// Percent left at the reset at the faster and at the slower pace. Never below zero.
    pub low: f64,
    pub high: f64,
    /// When it would run out at the faster pace, if that is before the reset.
    pub out_first: Option<DateTime<Utc>>,
    /// The same at the slower pace.
    pub out_last: Option<DateTime<Utc>>,
    /// "At your pace it runs out between Thu 14:00 and Fri 09:00, before the reset."
    pub text: String,
}

/// `samples` are the readings recorded in the window from `start` to `end`,
/// oldest first. The newest one is taken as the current figure. `None` when
/// there is too little to go on, or nothing left to forecast.
pub fn outlook(
    samples: &[Sample],
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    now: DateTime<Utc>,
    offset: FixedOffset,
) -> Option<Outlook> {
    let secs = |from: DateTime<Utc>, to: DateTime<Utc>| (to - from).num_seconds() as f64;
    let (length, elapsed, remaining) = (secs(start, end), secs(start, now), secs(now, end));
    let &(_, left) = samples.last()?;
    // Too early in the window, a rate is mostly noise.
    if left <= 0.0 || remaining <= 0.0 || elapsed < (length * 0.05).max(600.0) {
        return None;
    }

    // The recent stretch is a fifth of the window: an hour of a 5-hour session,
    // a day of a week. A history shorter than a quarter of that proves nothing.
    let stretch = (length * 0.2).clamp(1_800.0, 86_400.0);
    let &(then, left_then) = samples
        .iter()
        .rev()
        .find(|(at, _)| secs(*at, now) >= stretch)
        .or_else(|| samples.first().filter(|(at, _)| secs(*at, now) >= stretch / 4.0))?;
    let recent = (left_then - left).max(0.0) / secs(then, now);
    let average = (100.0 - left).max(0.0) / elapsed;

    let (fast, slow) = (recent.max(average), recent.min(average));
    // Rounded so that arithmetic noise can never tip 20% into "19%".
    let at_reset = |rate: f64| ((left - rate * remaining).max(0.0) * 1e6).round() / 1e6;
    let runs_out = |rate: f64| {
        (rate > 0.0 && left / rate < remaining)
            .then(|| now + chrono::Duration::seconds((left / rate).round() as i64))
    };
    let (out_first, out_last) = (runs_out(fast), runs_out(slow));

    let span = match length as i64 {
        18_000 => "session",
        604_800 => "week",
        l if (27 * 86_400..=32 * 86_400).contains(&l) => "month",
        _ => "period",
    };
    let when = |at: DateTime<Utc>| clock(at, now, offset);
    let text = match (out_first, out_last) {
        (Some(first), Some(last)) if when(first) == when(last) => {
            format!("At your pace it runs out around {}, before the reset.", when(first))
        }
        (Some(first), Some(last)) => format!(
            "At your pace it runs out between {} and {}, before the reset.",
            when(first),
            when(last)
        ),
        (Some(first), None) if recent >= average => format!(
            "At your recent pace it runs out around {}. At this {span}'s average it lasts.",
            when(first)
        ),
        (Some(first), None) => format!(
            "At this {span}'s average pace it would run out around {}. Your recent pace lasts.",
            when(first)
        ),
        _ => {
            let (low, high) = (percent(at_reset(fast)), percent(at_reset(slow)));
            if low == high {
                format!("On course to reset with about {low}% unused.")
            } else {
                format!("On course to reset with {low}% to {high}% unused.")
            }
        }
    };
    Some(Outlook { low: at_reset(fast), high: at_reset(slow), out_first, out_last, text })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    const WEEK: i64 = 604_800;

    fn start() -> DateTime<Utc> {
        // Monday 00:00 UTC, 07:00 in Bangkok.
        "2026-12-07T00:00:00Z".parse().unwrap()
    }

    fn bangkok() -> FixedOffset {
        FixedOffset::east_opt(7 * 3600).unwrap()
    }

    /// A week looked at `hours` in, from samples given as (hours in, percent left).
    fn week(hours: i64, samples: &[(i64, f64)]) -> Option<Outlook> {
        let samples: Vec<Sample> =
            samples.iter().map(|(h, left)| (start() + Duration::hours(*h), *left)).collect();
        let now = start() + Duration::hours(hours);
        outlook(&samples, start(), start() + Duration::seconds(WEEK), now, bangkok())
    }

    #[test]
    fn both_paces_running_out_give_a_window_of_time_not_a_moment() {
        // Three days in with 40% left: 20 points a day on average, 30 in the last day.
        let o = week(72, &[(0, 100.0), (48, 70.0), (72, 40.0)]).unwrap();
        assert_eq!((o.low, o.high), (0.0, 0.0));
        // 40% at 30 a day is 32 hours; at 20 a day, 48 hours.
        assert_eq!(o.out_first, Some(start() + Duration::hours(104)));
        assert_eq!(o.out_last, Some(start() + Duration::hours(120)));
        assert_eq!(o.text, "At your pace it runs out between Fri 15:00 and Sat 07:00, before the reset.");
    }

    #[test]
    fn a_recent_sprint_is_told_apart_from_the_week_as_a_whole() {
        // Light use for four days, then 20 points in a day.
        let o = week(120, &[(0, 100.0), (96, 80.0), (120, 60.0)]).unwrap();
        assert_eq!(o.out_last, None);
        assert_eq!(o.high, 44.0);
        assert_eq!(o.low, 20.0);
        assert_eq!(o.text, "On course to reset with 20% to 44% unused.");
        // The same week ending in a heavier day runs out on the recent pace only.
        let o = week(120, &[(0, 100.0), (96, 92.0), (120, 32.0)]).unwrap();
        assert_eq!(o.out_first, Some(start() + Duration::hours(120) + Duration::seconds(46_080)));
        assert_eq!(o.high, 4.8);
        assert_eq!(
            o.text,
            "At your recent pace it runs out around 19:48. At this week's average it lasts."
        );
    }

    #[test]
    fn slowing_down_is_said_as_good_news_with_the_risk_still_named() {
        // 70 points in two days, then almost nothing for a day.
        let o = week(72, &[(0, 100.0), (48, 30.0), (72, 29.0)]).unwrap();
        assert_eq!(o.high, 25.0);
        assert_eq!(
            o.text,
            "At this week's average pace it would run out around Fri 12:24. Your recent pace lasts."
        );
    }

    #[test]
    fn an_idle_stretch_and_an_even_pace_both_read_plainly() {
        let idle = week(96, &[(0, 100.0), (24, 50.0), (96, 50.0)]).unwrap();
        assert_eq!(idle.text, "On course to reset with 12% to 50% unused.");
        // The same pace all week is one figure, not a range of one.
        let even = week(96, &[(0, 100.0), (72, 70.0), (96, 60.0)]).unwrap();
        assert_eq!((even.low, even.high), (30.0, 30.0));
        assert_eq!(even.text, "On course to reset with about 30% unused.");
        let short = week(96, &[(0, 100.0), (72, 55.0), (96, 40.0)]).unwrap();
        assert_eq!(short.out_first, short.out_last);
        assert_eq!(short.text, "At your pace it runs out around Sun 23:00, before the reset.");
    }

    #[test]
    fn too_little_to_go_on_says_nothing() {
        // Too early in the window.
        assert_eq!(week(6, &[(0, 100.0), (6, 90.0)]), None);
        // A history shorter than a quarter of the recent stretch.
        assert_eq!(week(72, &[(68, 50.0), (72, 40.0)]), None);
        // Nothing left, nothing recorded, or the reset already passed.
        assert_eq!(week(72, &[(0, 100.0), (72, 0.0)]), None);
        assert_eq!(week(72, &[]), None);
        assert_eq!(week(170, &[(0, 100.0), (100, 40.0)]), None);
        // Six hours of history is enough for a week.
        assert!(week(72, &[(66, 50.0), (72, 40.0)]).is_some());
    }

    #[test]
    fn a_session_is_judged_on_its_last_hour() {
        let begin: DateTime<Utc> = "2026-12-12T08:00:00Z".parse().unwrap();
        let at = |minutes: i64| begin + Duration::minutes(minutes);
        let samples = [(at(0), 100.0), (at(60), 90.0), (at(120), 50.0)];
        let o = outlook(&samples, begin, at(300), at(120), bangkok()).unwrap();
        // 40 points in the last hour: 50% is gone in 75 minutes. On average, in two hours.
        assert_eq!(o.out_first, Some(at(195)));
        assert_eq!(o.out_last, Some(at(240)));
        assert_eq!(o.text, "At your pace it runs out between 18:15 and 19:00, before the reset.");
    }
}
