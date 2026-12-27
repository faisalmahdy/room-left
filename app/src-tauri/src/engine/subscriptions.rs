//! Local calendar reminders keyed by subscription slot. A quota reset, token
//! expiry or change in credit balance says nothing about the billing date.
use super::{Engine, Settings};
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tauri::State;

pub type Schedules = HashMap<String, Schedule>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Schedule {
    kind: Kind,
    // Preserve the original anchor, including the 29th, 30th or 31st. The UI
    // calculates the next occurrence without rewriting it in short months.
    #[serde(deserialize_with = "calendar_date")]
    date: NaiveDate,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Monthly,
    Ends,
}

fn calendar_date<'de, D: Deserializer<'de>>(source: D) -> Result<NaiveDate, D::Error> {
    let text = String::deserialize(source)?;
    text.parse::<NaiveDate>()
        .ok()
        .filter(|day| (2000..=2199).contains(&day.year()) && day.to_string() == text)
        .ok_or_else(|| serde::de::Error::custom("Use a valid YYYY-MM-DD date from 2000 to 2199."))
}

/// One invalid entry must not erase the other accounts' reminders or settings.
pub(super) fn read<'de, D: Deserializer<'de>>(source: D) -> Result<Schedules, D::Error> {
    let Value::Object(map) = Value::deserialize(source)? else {
        return Ok(Schedules::new());
    };
    Ok(map
        .into_iter()
        .filter_map(|(id, value)| serde_json::from_value(value).ok().map(|entry| (id, entry)))
        .collect())
}

impl Settings {
    fn subscription_ids(&self) -> HashSet<String> {
        let mut ids: HashSet<_> = self.accounts.ids().into_iter().map(String::from).collect();
        if self.higgsfield.is_some() {
            ids.insert("higgsfield".to_owned());
        }
        ids
    }

    pub(super) fn prune_subscriptions(&mut self) {
        let ids = self.subscription_ids();
        self.subscriptions.retain(|id, _| ids.contains(id));
    }
}

impl Engine {
    fn set_subscription_date(
        &self,
        id: String,
        schedule: Option<Schedule>,
    ) -> Result<Schedules, String> {
        let mut inner = self.inner.lock().unwrap();
        if !inner.settings.subscription_ids().contains(&id) {
            return Err("Unknown subscription.".into());
        }
        self.change_locked(&mut inner, |settings| {
            if let Some(schedule) = schedule {
                settings.subscriptions.insert(id, schedule);
            } else {
                settings.subscriptions.remove(&id);
            }
        })?;
        Ok(inner.settings.subscriptions.clone())
    }
}

#[tauri::command]
pub fn set_subscription_date(
    engine: State<'_, Arc<Engine>>,
    id: String,
    schedule: Option<Schedule>,
) -> Result<Schedules, String> {
    engine.set_subscription_date(id, schedule)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{higgsfield::Action, tests::Scratch, write_json};
    use roomleft_core::ProviderId;
    use serde_json::json;
    use std::fs;

    fn monthly() -> Schedule {
        serde_json::from_value(json!({"kind":"monthly","date":"2028-01-31"})).unwrap()
    }

    #[test]
    fn accepts_only_calendar_dates_and_known_schedule_kinds() {
        for date in ["2000-02-29", "2199-12-31"] {
            let value = json!({"date":date,"kind":"ends"});
            let schedule: Schedule = serde_json::from_value(value.clone()).unwrap();
            assert_eq!(serde_json::to_value(schedule).unwrap(), value);
        }
        for date in [
            "1999-12-31",
            "2200-01-01",
            "2027-02-29",
            "2028-04-31",
            "2028-1-01",
            "2028-01-01T00:00:00Z",
            "",
        ] {
            assert!(
                serde_json::from_value::<Schedule>(json!({"kind":"monthly","date":date})).is_err()
            );
        }
        for value in [
            json!({"kind":"weekly","date":"2028-01-01"}),
            json!({"kind":"ends","date":"2028-01-01","extra":"ignored?"}),
            json!({"kind":"ends"}),
        ] {
            assert!(serde_json::from_value::<Schedule>(value).is_err());
        }
    }

    #[test]
    fn corrupt_or_removed_slots_do_not_discard_other_dates() {
        let dir = Scratch::new();
        write_json(
            &dir.0.join("settings.json"),
            &json!({
                "interval_secs":600,
                "subscriptions":{
                    "claude":monthly(),
                    "codex":{"kind":"monthly","date":"2027-02-30"},
                    "grok":null, "higgsfield":monthly(), "codex-2":monthly(), "unknown":monthly()
                }
            }),
        )
        .unwrap();
        let settings = Engine::load(dir.0.clone()).settings();
        assert_eq!(settings.interval_secs, 600);
        assert_eq!(
            settings.subscriptions,
            Schedules::from([("claude".to_owned(), monthly())])
        );
        let damaged: Settings =
            serde_json::from_value(json!({"off":["codex"],"subscriptions":42})).unwrap();
        assert!(damaged.subscriptions.is_empty());
        assert_eq!(damaged.off, vec![ProviderId::Codex]);
    }

    #[test]
    fn dates_follow_slots_and_survive_restarts_until_removed() {
        let dir = Scratch::new();
        let engine = Engine::load(dir.0.clone());
        for id in ["unknown", "codex-7", "higgsfield"] {
            assert!(engine
                .set_subscription_date(id.into(), Some(monthly()))
                .is_err());
        }
        let work = engine.add_account(ProviderId::Codex, "Work").unwrap();
        let end: Schedule =
            serde_json::from_value(json!({"kind":"ends","date":"2028-03-08"})).unwrap();
        engine
            .set_subscription_date("codex".into(), Some(monthly()))
            .unwrap();
        engine
            .set_subscription_date(work.into(), Some(end.clone()))
            .unwrap();
        engine.rename_account(work, "Studio").unwrap();
        engine.higgsfield_action(Action::Connect).unwrap();
        let saved = engine
            .set_subscription_date("higgsfield".into(), Some(monthly()))
            .unwrap();
        assert_eq!(saved.len(), 3);
        assert_eq!(saved[&String::from(work)], end);
        assert_eq!(saved["codex"], monthly());
        let engine = Engine::load(dir.0.clone());
        assert_eq!(engine.settings().subscriptions, saved);
        assert!(engine.settings().manual_only());
        engine.remove_account(work).unwrap();
        engine.higgsfield_action(Action::Disconnect).unwrap();
        let engine = Engine::load(dir.0.clone());
        assert_eq!(engine.settings().subscriptions.len(), 1);
        assert!(engine
            .set_subscription_date("codex".into(), None)
            .unwrap()
            .is_empty());
        assert!(Engine::load(dir.0.clone())
            .settings()
            .subscriptions
            .is_empty());
    }

    #[test]
    fn failed_save_leaves_previous_schedule_in_place() {
        let dir = Scratch::new();
        let engine = Engine::load(dir.0.clone());
        let prior = engine
            .set_subscription_date("grok".into(), Some(monthly()))
            .unwrap();
        let blocked = dir.0.join("settings.tmp");
        fs::create_dir(&blocked).unwrap();
        assert!(engine.set_subscription_date("grok".into(), None).is_err());
        assert_eq!(engine.settings().subscriptions, prior);
        fs::remove_dir(blocked).unwrap();
        assert_eq!(Engine::load(dir.0.clone()).settings().subscriptions, prior);
    }
}
