//! Hold my place. When a limit stops you, one line about what you were doing
//! is kept and handed back the moment a fresh reading shows the app usable
//! again, so the wait does not have to be watched.

use std::collections::HashMap;

use chrono::{DateTime, TimeDelta, Utc};
use roomleft_core::view::{Availability, View};
use roomleft_core::ProviderId;
use serde::{Deserialize, Serialize};

pub const MAX_CHARS: usize = 140;
/// A note that was handed back stays on the card this long, then goes.
const KEEP_AFTER_RETURN: TimeDelta = TimeDelta::hours(24);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub text: String,
    pub saved_at: DateTime<Utc>,
    /// When a fresh reading showed the app usable again. None while it is held.
    #[serde(default)]
    pub returned_at: Option<DateTime<Utc>>,
}

pub type Notes = HashMap<ProviderId, Note>;

/// One plain line. Empty means there is nothing to keep.
pub fn clean(text: &str) -> Option<String> {
    let spaced: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let line = spaced.split_whitespace().collect::<Vec<_>>().join(" ");
    (!line.is_empty()).then(|| line.chars().take(MAX_CHARS).collect())
}

/// Moves each note on with what the view now confirms, and lists the notes
/// handed back by this step. Only a live reading can hand a note back: a timer
/// reaching zero is never evidence that an app is usable.
pub fn settle(notes: &mut Notes, view: &View) -> Vec<(ProviderId, String)> {
    let mut returned = Vec::new();
    notes.retain(|id, note| {
        let Some(app) = view.providers.iter().find(|p| p.provider == *id) else {
            // An app that is switched off keeps its note for when it is back on.
            return true;
        };
        let usable = matches!(app.availability, Availability::Ready | Availability::Partial);
        match note.returned_at {
            None if usable => {
                note.returned_at = Some(view.now);
                returned.push((*id, note.text.clone()));
            }
            // Stopped again before the note was dismissed: it is still the
            // place to come back to, so it is held and returned once more.
            Some(_) if app.availability == Availability::Blocked => note.returned_at = None,
            Some(at) if view.now - at >= KEEP_AFTER_RETURN => return false,
            _ => {}
        }
        true
    });
    returned.sort_by_key(|(id, _)| String::from(*id));
    returned
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, Offset, TimeZone};
    use roomleft_core::view::present;
    use roomleft_core::{LimitWindow, ProviderState, Reading, Scope, Snapshot, WindowKind};

    const ID: ProviderId = ProviderId::Codex;

    fn start() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 2, 2, 8, 0, 0).unwrap()
    }

    /// Codex read `minute` minutes in, with this much of its 5-hour limit left.
    fn view(minute: i64, left: f64, looked_at: i64) -> View {
        let mut provider = ProviderState::new(ID);
        provider.reading = Some(Reading::new(
            start() + Duration::minutes(minute),
            vec![LimitWindow {
                id: "session".into(),
                kind: WindowKind::Session,
                scope: Scope::Account,
                used: 100.0 - left,
                resets_at: Some(start() + Duration::minutes(minute + 48)),
                length_secs: Some(18_000),
            }],
        ));
        let snapshot = Snapshot { revision: 1, providers: vec![provider] };
        present(&snapshot, start() + Duration::minutes(looked_at), Utc.fix())
    }

    fn held(text: &str) -> Notes {
        Notes::from([(ID, Note { text: text.into(), saved_at: start(), returned_at: None })])
    }

    #[test]
    fn a_note_is_one_clean_line() {
        assert_eq!(clean("  step 3 of the\r\n\tmigration  ").as_deref(), Some("step 3 of the migration"));
        assert_eq!(clean(" \n\t "), None);
        assert_eq!(clean(&"é".repeat(MAX_CHARS + 20)).unwrap().chars().count(), MAX_CHARS);
    }

    #[test]
    fn a_note_comes_back_once_and_only_on_a_fresh_reading() {
        let mut notes = held("step 3 of the migration");
        // Still out: held.
        assert!(settle(&mut notes, &view(0, 0.0, 1)).is_empty());
        // The reset time passed but nothing was read: the old zero proves nothing.
        assert!(settle(&mut notes, &view(0, 0.0, 49)).is_empty());
        assert_eq!(notes[&ID].returned_at, None);
        // A reading too old to trust cannot hand it back either.
        assert!(settle(&mut notes, &view(50, 100.0, 50 + 16)).is_empty());
        let back = view(50, 100.0, 51);
        assert_eq!(settle(&mut notes, &back), [(ID, "step 3 of the migration".to_string())]);
        assert_eq!(notes[&ID].returned_at, Some(back.now));
        // Said once.
        assert!(settle(&mut notes, &view(52, 96.0, 52)).is_empty());
        assert_eq!(notes[&ID].returned_at, Some(back.now));
    }

    #[test]
    fn a_returned_note_waits_a_day_and_is_held_again_if_the_app_stops_first() {
        let mut notes = held("the flaky test");
        let back = view(50, 100.0, 50);
        assert_eq!(settle(&mut notes, &back).len(), 1);
        // Stopped again before it was dismissed: it is still where to pick up.
        assert!(settle(&mut notes, &view(200, 0.0, 200)).is_empty());
        assert_eq!(notes[&ID].returned_at, None);
        let again = view(250, 80.0, 250);
        assert_eq!(settle(&mut notes, &again).len(), 1);
        // Left alone for a day, it goes.
        let day = 250 + 24 * 60;
        assert!(settle(&mut notes, &view(day - 1, 70.0, day - 1)).is_empty());
        assert_eq!(notes.len(), 1);
        assert!(settle(&mut notes, &view(day, 70.0, day)).is_empty());
        assert!(notes.is_empty());
    }

    #[test]
    fn an_app_that_is_switched_off_keeps_its_note() {
        let mut notes = held("the flaky test");
        let mut off = view(50, 100.0, 50);
        off.providers.clear();
        assert!(settle(&mut notes, &off).is_empty());
        assert_eq!(notes[&ID].returned_at, None);
    }
}
