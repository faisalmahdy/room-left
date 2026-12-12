//! Where a limit stands against an even burn: if the allowance were used at a
//! steady rate across the window, how much would be left right now?
//!
//! This is a statement about the present, computed from one reading. It is not a
//! forecast: AI usage is bursty, and predicting when a limit runs out needs
//! recorded history, which Room Left collects but does not yet project from.

use chrono::{DateTime, Utc};
use serde::Serialize;

/// Points of difference from an even burn that still count as "even".
pub const EVEN_BAND: f64 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Standing {
    /// More left than an even burn would leave.
    Slower,
    Even,
    /// Less left than an even burn would leave.
    Faster,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Pace {
    /// Share of the window already gone, 0 to 1.
    pub elapsed: f64,
    /// Percent an even burn would leave right now. The meter's tick sits here.
    pub even_left: f64,
    /// Percent left minus `even_left`, in percentage points.
    pub gap: f64,
    pub standing: Standing,
    /// So early in the window that the comparison says little.
    pub early: bool,
}

/// `None` when the window has no trustworthy shape: its reset has passed, or the
/// reset is further away than the window is long.
pub fn pace(
    used: f64,
    resets_at: DateTime<Utc>,
    length_secs: i64,
    now: DateTime<Utc>,
) -> Option<Pace> {
    if length_secs <= 0 {
        return None;
    }
    let remaining_secs = (resets_at - now).num_seconds();
    // Five minutes of slack for clock skew between the provider and this machine.
    if remaining_secs <= 0 || remaining_secs > length_secs + 300 {
        return None;
    }
    let length = length_secs as f64;
    let elapsed = (1.0 - remaining_secs as f64 / length).clamp(0.0, 1.0);
    let left = (100.0 - used).clamp(0.0, 100.0);
    let even_left = (1.0 - elapsed) * 100.0;
    let gap = left - even_left;
    let standing = if gap > EVEN_BAND {
        Standing::Slower
    } else if gap < -EVEN_BAND {
        Standing::Faster
    } else {
        Standing::Even
    };
    // The first half hour of a session, the first twelve hours of a week.
    let settle_secs = (length / 10.0).clamp(30.0 * 60.0, 12.0 * 3600.0);
    Some(Pace { elapsed, even_left, gap, standing, early: elapsed * length < settle_secs })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    const WEEK: i64 = 7 * 24 * 3600;
    const SESSION: i64 = 5 * 3600;

    fn now() -> DateTime<Utc> {
        "2026-12-12T12:00:00Z".parse().unwrap()
    }

    #[test]
    fn more_left_than_an_even_burn() {
        // 80% of the week gone, 62% used.
        let reset = now() + Duration::seconds(WEEK / 5);
        let p = pace(62.0, reset, WEEK, now()).unwrap();
        assert!((p.elapsed - 0.8).abs() < 1e-9);
        assert!((p.even_left - 20.0).abs() < 1e-9);
        assert!((p.gap - 18.0).abs() < 1e-9);
        assert_eq!(p.standing, Standing::Slower);
        assert!(!p.early);
    }

    #[test]
    fn less_left_than_an_even_burn() {
        // Halfway through a session with 80% used.
        let reset = now() + Duration::seconds(SESSION / 2);
        let p = pace(80.0, reset, SESSION, now()).unwrap();
        assert_eq!(p.standing, Standing::Faster);
        assert!((p.gap + 30.0).abs() < 1e-9);
    }

    #[test]
    fn within_the_band_is_even() {
        let reset = now() + Duration::seconds(WEEK / 2);
        assert_eq!(pace(54.0, reset, WEEK, now()).unwrap().standing, Standing::Even);
        assert_eq!(pace(46.0, reset, WEEK, now()).unwrap().standing, Standing::Even);
    }

    #[test]
    fn the_start_of_a_window_is_early() {
        let eight_hours_in = now() + Duration::seconds(WEEK - 8 * 3600);
        assert!(pace(31.0, eight_hours_in, WEEK, now()).unwrap().early);
        let thirteen_hours_in = now() + Duration::seconds(WEEK - 13 * 3600);
        assert!(!pace(31.0, thirteen_hours_in, WEEK, now()).unwrap().early);
        let twenty_minutes_in = now() + Duration::seconds(SESSION - 20 * 60);
        assert!(pace(5.0, twenty_minutes_in, SESSION, now()).unwrap().early);
    }

    #[test]
    fn no_pace_without_a_trustworthy_window() {
        assert_eq!(pace(10.0, now() - Duration::seconds(1), WEEK, now()), None);
        assert_eq!(pace(10.0, now() + Duration::seconds(WEEK * 2), WEEK, now()), None);
        assert_eq!(pace(10.0, now() + Duration::seconds(60), 0, now()), None);
    }
}
