//! Subscriptions have stable local IDs. A nickname is never used as a
//! path, CLI argument or part of a credential. The default CLI is left alone.
use super::{exec, write_json, Engine, Inner, Settings};
use roomleft_core::{FailureKind, ProviderId};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const MAX_EXTRA: usize = 4;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Accounts {
    // 0.6.0 used one primary nickname for Codex. Migrate it on load.
    #[serde(skip_serializing)]
    primary: String,
    labels: HashMap<ProviderId, String>,
    extra: Vec<Account>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Account {
    id: ProviderId,
    label: String,
}

impl Accounts {
    pub fn ids(&self) -> Vec<ProviderId> {
        let mut ids = Vec::new();
        for id in ProviderId::ALL {
            ids.push(id);
            ids.extend(self.extra.iter().map(|a| a.id).filter(|a| a.provider == id.provider));
        }
        ids
    }

    pub fn label(&self, id: ProviderId) -> Option<&str> {
        if id.key().is_none() {
            return self.labels.get(&id).map(String::as_str);
        }
        self.extra.iter().find(|a| a.id == id).map(|a| a.label.as_str())
    }

    pub fn name(&self, id: ProviderId) -> String {
        match self.label(id) {
            Some(label) => format!("{} · {label}", id.name()),
            None if self.extra.iter().any(|a| a.id.provider == id.provider) => {
                format!("{} · Default", id.name())
            }
            _ => id.name().to_string(),
        }
    }

    fn validate(&self, id: ProviderId, label: &str) -> Result<(), String> {
        if id.key().is_none() && label.is_empty() {
            return Ok(());
        }
        if label.is_empty()
            || label.len() > 24
            || !label.chars().any(|c| c.is_ascii_alphanumeric())
            || !label.chars().all(|c| c.is_ascii_alphanumeric() || " ._-".contains(c))
        {
            return Err("Use a nickname up to 24 characters with letters, numbers, spaces, dots, hyphens or underscores.".into());
        }
        let primary = ProviderId::primary(id.provider);
        if (id != primary
            && (label.eq_ignore_ascii_case("Default")
                || self.label(primary).is_some_and(|name| name.eq_ignore_ascii_case(label))))
            || self.extra.iter().any(|a| {
                a.id.provider == id.provider && a.id != id && a.label.eq_ignore_ascii_case(label)
            })
        {
            return Err("Choose a different nickname for each subscription.".into());
        }
        Ok(())
    }

    pub(super) fn normalise(&mut self) {
        let accounts = std::mem::take(&mut self.extra);
        let mut labels = std::mem::take(&mut self.labels);
        labels.entry(ProviderId::Codex).or_insert_with(|| std::mem::take(&mut self.primary));
        for (id, label) in labels {
            if id.key().is_none() && !label.is_empty() && self.validate(id, &label).is_ok() {
                self.labels.insert(id, label);
            }
        }
        for a in accounts {
            if self.extra.len() == MAX_EXTRA {
                break;
            }
            if a.id.key().is_some()
                && self.label(a.id).is_none()
                && self.validate(a.id, &a.label).is_ok()
            {
                self.extra.push(a);
            }
        }
    }
}

pub(super) fn private_dir(path: &Path) -> bool {
    let Ok(metadata) = fs::symlink_metadata(path) else { return false };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return false; // Never follow a directory junction into a personal CLI home.
        }
    }
    metadata.is_dir() && !metadata.is_symlink()
}

impl Engine {
    pub(super) fn account_home(&self, id: ProviderId) -> Option<PathBuf> {
        // Keep the original CodexAccounts/<key> layout, independent of nicknames.
        let root = self.account_dir.join(format!("{}Accounts", id.name()));
        Some(root.join(id.key()?.to_string()))
    }

    pub fn signed_in(&self, id: ProviderId) -> Option<bool> {
        let home = self.account_home(id)?;
        let present = self.has_login(id, &home);
        let inner = self.inner.lock().unwrap();
        Some(
            present
                && inner.snapshot.providers.iter().any(|s| {
                    s.provider == id
                        && !s.failure.as_ref().is_some_and(|f| f.kind == FailureKind::SignedOut)
                }),
        )
    }

    fn private_profile(&self, id: ProviderId, home: &Path) -> bool {
        self.account_home(id).as_deref() == Some(home)
            && private_dir(&self.account_dir)
            && home.parent().is_some_and(private_dir)
            && private_dir(home)
    }

    pub(super) fn has_login(&self, id: ProviderId, home: &Path) -> bool {
        self.private_profile(id, home) && exec::has_login(id.provider, home)
    }

    fn save_accounts(&self, inner: &mut Inner, settings: Settings) -> Result<(), String> {
        write_json(&self.data_dir.join("settings.json"), &settings)
            .map_err(|_| "Couldn’t save accounts. Check the app data folder.")?;
        inner.snapshot.normalise_for(&settings.accounts.ids());
        inner.snapshot.revision += 1;
        inner.settings = settings;
        self.wake.send_replace(());
        Ok(())
    }

    pub fn add_account(&self, provider: ProviderId, label: &str) -> Result<ProviderId, String> {
        let mut inner = self.inner.lock().unwrap();
        let mut settings = inner.settings.clone();
        if provider.key().is_some() {
            return Err("Select a provider first.".into());
        }
        if settings.accounts.extra.len() >= MAX_EXTRA {
            return Err("Room Left supports four additional accounts across all providers.".into());
        }
        let label = label.trim();
        let key = chrono::Utc::now().timestamp_micros() as u64;
        let id = provider.account(std::num::NonZeroU64::new(key).ok_or("Invalid account key.")?);
        settings.accounts.validate(id, label)?;
        fs::create_dir_all(&self.account_dir)
            .map_err(|_| "Couldn’t create the profiles folder.")?;
        let home = self.account_home(id).unwrap();
        let root = home.parent().unwrap();
        if !private_dir(&self.account_dir)
            || settings.accounts.label(id).is_some()
            || fs::create_dir_all(root).is_err()
            || !private_dir(root)
        {
            return Err("Couldn’t create a separate profile.".into());
        }
        // Some providers store credentials in files. The profile must already
        // be private before the first login writes anything into it.
        let mut profile = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            profile.mode(0o700);
        }
        profile.create(&home).map_err(|_| "Couldn’t create a fresh profile.")?;
        settings.accounts.extra.push(Account { id, label: label.to_owned() });
        if let Err(err) = self.save_accounts(&mut inner, settings) {
            let _ = fs::remove_dir(&home);
            return Err(err);
        }
        Ok(id)
    }

    pub fn rename_account(&self, id: ProviderId, label: &str) -> Result<(), String> {
        let mut inner = self.inner.lock().unwrap();
        let mut settings = inner.settings.clone();
        let label = label.trim();
        settings.accounts.validate(id, label)?;
        if id.key().is_none() {
            if label.is_empty() {
                settings.accounts.labels.remove(&id);
            } else {
                settings.accounts.labels.insert(id, label.to_string());
            }
        } else {
            let a = settings
                .accounts
                .extra
                .iter_mut()
                .find(|a| a.id == id)
                .ok_or("Unknown account.")?;
            a.label = label.to_string();
        }
        self.save_accounts(&mut inner, settings)
    }

    pub fn remove_account(&self, id: ProviderId) -> Result<(), String> {
        let home = self.account_home(id).ok_or("Keep the default CLI account.")?;
        let mut history = self.history.lock().unwrap();
        let mut inner = self.inner.lock().unwrap();
        if inner.settings.accounts.label(id).is_none() {
            return Err("Unknown account.".into());
        }
        if inner.signing_in == Some(id)
            || inner.snapshot.providers.iter().any(|s| s.provider == id && s.checking)
        {
            return Err("Wait for sign-in or the current check to finish.".into());
        }
        if home.try_exists().unwrap_or(true) && !self.private_profile(id, &home) {
            return Err("This profile folder has moved. Check the local folder first.".into());
        }
        let mut settings = inner.settings.clone();
        settings.accounts.extra.retain(|a| a.id != id);
        settings.off.retain(|other| *other != id);
        settings.notes.remove(&id);
        settings.subscriptions.remove(&String::from(id));
        let display = &mut settings.display;
        display.order.retain(|other| *other != id);
        display.hidden.retain(|quota| quota.provider != id);
        display.overrides.remove(&id);
        if display.tray.as_ref().is_some_and(|q| q.provider == id) {
            display.tray = None;
        }
        if display.widget_balance == Some(id) {
            display.widget_balance = None;
        }
        // Only a numeric profile created by Room Left can reach this point.
        // Retiring a profile also retires the CLI credentials inside it.
        if let Err(err) = fs::remove_dir_all(&home) {
            if err.kind() != std::io::ErrorKind::NotFound {
                return Err("Couldn’t remove this Room Left sign-in.".into());
            }
        }
        self.save_accounts(&mut inner, settings)?;
        inner.requested.remove(&id);
        inner.failures_in_a_row.remove(&id);
        history.forget(id);
        let _ = write_json(&self.data_dir.join("state.json"), &inner.snapshot);
        Ok(())
    }

    pub async fn login_account(&self, id: ProviderId) -> Result<(), String> {
        let home = self.account_home(id).ok_or("Sign in to the default account in its CLI.")?;
        {
            let mut inner = self.inner.lock().unwrap();
            if inner.settings.accounts.label(id).is_none() || !self.private_profile(id, &home) {
                return Err("This profile is unavailable. Remove it and add it again.".into());
            }
            if inner.signing_in.is_some()
                || inner.snapshot.providers.iter().any(|s| s.provider == id && s.checking)
            {
                return Err("Finish the current sign-in or check first.".into());
            }
            inner.signing_in = Some(id);
        }
        let result = exec::login(id, &home, &self.data_dir.join("workspace")).await;
        let mut inner = self.inner.lock().unwrap();
        inner.signing_in = None;
        if result.is_ok() {
            inner.snapshot.provider_mut(id).failure = None;
            inner.snapshot.revision += 1;
            inner.request(id, super::Request::TrackingEnabled);
        }
        self.wake.send_replace(());
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{Quota, Style};
    use crate::engine::tests::{reading, Scratch};
    use chrono::{TimeDelta, Utc};
    const CODEX: ProviderId = ProviderId::Codex;
    use std::time::Duration;

    #[test]
    fn legacy_profiles_and_mixed_subscriptions_keep_their_own_data() {
        let dir = Scratch::new();
        let old = serde_json::json!({"interval_secs":0, "accounts":{
            "primary":"Personal", "extra":[{"id":"codex-142","label":"Work"}]
        }});
        fs::write(dir.0.join("settings.json"), old.to_string()).unwrap();
        let engine = Engine::load(dir.0.clone());
        let work = ProviderId::try_from("codex-142".to_owned()).unwrap();
        let home = dir.0.join("test-codex/CodexAccounts/142");
        fs::create_dir_all(&home).unwrap();
        fs::write(home.join("auth.json"), "fixture").unwrap();
        assert_eq!(engine.signed_in(work), Some(true));
        assert_eq!(engine.settings().accounts.name(CODEX), "Codex · Personal");
        let mut added = Vec::new();
        for base in [ProviderId::Claude, ProviderId::Grok, ProviderId::Antigravity] {
            engine.rename_account(base, "Personal").unwrap();
            let slot = engine.add_account(base, "Work").unwrap();
            assert_eq!(slot.provider, base.provider);
            assert!(engine.add_account(base, "woRK").is_err());
            assert!(engine.rename_account(slot, "Personal").is_err());
            assert!(engine.add_account(slot, "Nested").is_err());
            assert_eq!(engine.signed_in(slot), Some(false));
            assert!(engine.account_home(slot).unwrap().is_dir());
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let metadata = fs::metadata(engine.account_home(slot).unwrap()).unwrap();
                assert_eq!(metadata.permissions().mode() & 0o077, 0);
            }
            added.push(slot);
        }
        assert!(engine.add_account(CODEX, "Fifth").is_err());
        let engine = Engine::load(dir.0.clone());
        let settings = engine.settings();
        assert!(settings.manual_only());
        assert_eq!(settings.accounts.ids().len(), 8);
        for slot in added {
            let base = ProviderId::primary(slot.provider);
            assert_eq!(settings.accounts.label(base), Some("Personal"));
            assert_eq!(settings.accounts.label(slot), Some("Work"));
            assert!(engine.remove_account(base).is_err());
            engine.remove_account(slot).unwrap();
            assert!(engine.account_home(slot).is_some_and(|p| !p.exists()));
        }
        assert_eq!(engine.signed_in(work), Some(true));
        assert_eq!(engine.settings().accounts.name(CODEX), "Codex · Personal");
        assert_eq!(fs::read_to_string(home.join("auth.json")).unwrap(), "fixture");
    }

    #[test]
    fn named_accounts_survive_a_restart_without_mixing_pins_resets_or_history() {
        let dir = Scratch::new();
        let engine = Engine::load(dir.0.clone());
        engine.set_interval(0).unwrap();
        engine.rename_account(CODEX, "Personal").unwrap();
        let work = engine.add_account(CODEX, "Work").unwrap();
        assert_ne!(work, CODEX);
        let home = engine.account_home(work).unwrap();
        assert_eq!(engine.account_home(CODEX), None);
        assert_eq!(engine.signed_in(work), Some(false));
        assert!(engine.add_account(CODEX, "work").is_err());
        assert!(engine.add_account(CODEX, "name@example.com").is_err());
        assert!(engine.add_account(CODEX, "../bad").is_err());
        assert!(engine.remove_account(CODEX).is_err());
        let now = Utc::now();
        let end = now + TimeDelta::days(2);
        engine.finish(CODEX, Ok(reading(now, end, 30.0)));
        engine.finish(work, Ok(reading(now, end, 80.0)));
        let mut display = engine.settings().display;
        let pin = Quota { provider: work, limit: "weekly".into() };
        display.tray = Some(pin.clone());
        display.widget_balance = Some(work);
        display.hidden.push(pin);
        display.order = engine.settings().accounts.ids();
        display.overrides.insert(work, Style::Blocks);
        engine.set_display(display).unwrap();
        engine.rename_account(work, "Studio").unwrap();

        let engine = Engine::load(dir.0.clone());
        let view = engine.view();
        assert_eq!(view.resets.len(), 2);
        assert!(view.resets.iter().any(|r| r.what.contains("Studio") && r.provider == work));
        assert!(view.resets.iter().any(|r| r.what.contains("Personal") && r.provider == CODEX));
        assert_eq!(engine.history(CODEX)[0].points[0].left, 70.0);
        assert_eq!(engine.history(work)[0].points[0].left, 20.0);
        let display = engine.settings().display;
        let (_, number, tooltip) = crate::display::tray_content(&view, display.tray.as_ref());
        assert!(tooltip.contains("Studio"));
        assert_eq!(number, Some(20.0));
        engine.set_tracked(work, false).unwrap();
        assert!(engine.view().providers.iter().any(|p| p.provider == CODEX));
        assert!(!engine.view().providers.iter().any(|p| p.provider == work));
        fs::write(home.join("auth.json"), b"test marker").unwrap();
        engine.remove_account(work).unwrap();
        assert!(!home.join("auth.json").exists());
        let engine = Engine::load(dir.0.clone());
        assert!(engine.settings().manual_only());
        assert_eq!(engine.settings().accounts.ids(), ProviderId::ALL);
        let display = engine.settings().display;
        assert!(display.hidden.is_empty() && display.tray.is_none());
        assert!(display.overrides.is_empty() && display.widget_balance.is_none());
        assert_eq!(display.order, ProviderId::ALL);
        assert!(engine.history(work).is_empty());
        assert_eq!(engine.history(CODEX)[0].points[0].left, 70.0);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_new_account_in_manual_mode_parks_until_its_own_refresh() {
        let dir = Scratch::new();
        let engine = Engine::load(dir.0.clone());
        engine.set_interval(0).unwrap();
        // An unsigned extra home cannot launch a real provider or use the default account.
        let task = tokio::spawn(engine.clone().run(|| {}));
        tokio::task::yield_now().await;
        let work = engine.add_account(CODEX, "Second").unwrap();
        tokio::task::yield_now().await;
        // A clean PC has no Codex CLI. The dashboard moves that case into
        // "Not set up", so observe the worker's result before view filtering.
        let states = || engine.inner.lock().unwrap().snapshot.providers.clone();
        assert!(states().iter().all(|p| p.failure.is_none() && !p.checking));
        engine.check_now(Some(work));
        tokio::time::timeout(Duration::from_secs(4), async {
            loop {
                let rows = states();
                let row = rows.iter().find(|p| p.provider == work).unwrap();
                if let Some(failure) = &row.failure {
                    assert!(matches!(failure.kind, FailureKind::CliMissing | FailureKind::SignedOut));
                    assert!(!row.checking && row.reading.is_none());
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        assert!(states()
            .iter()
            .filter(|p| p.provider != work)
            .all(|p| !p.checking && p.failure.is_none() && p.reading.is_none()));
        engine.remove_account(work).unwrap();
        engine.check_now(Some(work));
        tokio::task::yield_now().await;
        assert!(!states().iter().any(|p| p.provider == work));
        task.abort();
    }
}
