//! Preferences only affect presentation. Changing the layout never polls a CLI.
use serde::{Deserialize, Serialize};
use roomleft_core::view::{LimitState, Tray, TrayState, View};
use roomleft_core::ProviderId;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    #[default]
    Bars,
    Blocks,
    Rings,
    Compact,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

/// The colors and type of the whole app. A palette is separate from light and
/// dark, so each appearance can keep its own.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(from = "String", into = "String")]
pub enum Palette {
    #[default]
    Tide,
    Cockpit,
    Ledger,
    Phosphor,
    Sumi,
    Aurora,
    Blueprint,
    T3Code,
    T3Chat,
    Grove,
    Ocean,
    Ember,
    Iris,
    Motel,
    Butter,
}

impl Palette {
    /// The names the interface uses in `data-palette`.
    pub const ALL: [(Self, &'static str); 15] = [
        (Self::Tide, "tide"),
        (Self::Cockpit, "cockpit"),
        (Self::Ledger, "ledger"),
        (Self::Phosphor, "phosphor"),
        (Self::Sumi, "sumi"),
        (Self::Aurora, "aurora"),
        (Self::Blueprint, "blueprint"),
        (Self::T3Code, "t3-code"),
        (Self::T3Chat, "t3-chat"),
        (Self::Grove, "grove"),
        (Self::Ocean, "ocean"),
        (Self::Ember, "ember"),
        (Self::Iris, "iris"),
        (Self::Motel, "motel"),
        (Self::Butter, "butter"),
    ];
}

// A palette saved by a newer version must not discard the rest of the layout.
impl From<String> for Palette {
    fn from(name: String) -> Self {
        Self::ALL.iter().find(|(_, known)| *known == name).map_or(Self::Tide, |(palette, _)| *palette)
    }
}

impl From<Palette> for String {
    fn from(palette: Palette) -> Self {
        Palette::ALL.iter().find(|(known, _)| *known == palette).map_or("tide", |(_, name)| name).into()
    }
}

/// Optional second reading beside the normal floating widget.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ClaudeWidget {
    #[default]
    Off,
    Balance,
    Promotional,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Quota {
    pub provider: ProviderId,
    pub limit: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum WidgetHome {
    Everything,
    Overview,
    Ai,
    Devices,
}

/// What the tray and the expanded widget open to.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Home {
    /// One sentence and one shelf for subscriptions and devices.
    #[default]
    Glance,
    /// A card per app with every limit.
    Limits,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Display {
    pub home: Home,
    pub style: Style,
    pub overrides: HashMap<ProviderId, Style>,
    pub theme: Theme,
    pub palette: Palette,
    /// A different palette while the appearance is light. None follows `palette`.
    pub palette_light: Option<Palette>,
    /// Use opaque surfaces instead of showing the desktop through the flyout.
    pub solid: bool,
    /// Keep the compact one-line layout in place of the floating quota card.
    pub widget_strip: bool,
    /// None preserves a previously selected slim strip on upgrade.
    pub widget_home: Option<WidgetHome>,
    /// Everything opens at its small size. Zoom keeps the larger one.
    pub widget_large: bool,
    pub order: Vec<ProviderId>,
    pub hidden: Vec<Quota>,
    /// Narrow only the overview without changing the monitored quotas.
    pub focus_quotas: bool,
    pub reset_clock: bool,
    pub tray: Option<Quota>,
    /// A balance replaces the widget reading without changing the tray percentage.
    pub widget_balance: Option<ProviderId>,
    pub claude_widget: ClaudeWidget,
    /// A warning on the way down, at this percentage left.
    pub alerts: Option<u8>,
    /// Silences every toast, including "limit reached" and "back", which are otherwise on.
    pub alerts_off: bool,
}

impl Display {
    pub fn validate(&self) -> Result<(), String> {
        if self.alerts.is_some_and(|t| !matches!(t, 10 | 20 | 30)) {
            return Err("Choose a listed alert threshold.".into());
        }
        if self.order.len() > ProviderId::ALL.len() + crate::engine::accounts::MAX_EXTRA
            || self.order.iter().enumerate().any(|(i, id)| self.order[..i].contains(id))
        {
            return Err("Each app can appear only once.".into());
        }
        Ok(())
    }
}

/// A pinned percentage is labelled in the tooltip and expires with its reading.
/// Never silently substitute another limit or the proportion of apps ready.
pub fn tray_content(view: &View, pin: Option<&Quota>) -> (Tray, Option<f64>, String) {
    let Some(pin) = pin else { return (view.tray, None, view.tooltip.clone()) };
    let provider = view.providers.iter().find(|p| p.provider == pin.provider);
    let limit = provider.and_then(|p| p.limits.iter().find(|l| l.id == pin.limit));
    let name = provider.map(|p| p.name.as_str()).unwrap_or_else(|| pin.provider.name());
    if let Some(l) = limit.filter(|l| l.state == LimitState::Live) {
        let text = format!("{name} · {} · {}\n{}\n{}", l.label, l.value, l.reset, view.tally);
        return (view.tray, l.left, text.chars().take(127).collect());
    }
    let waiting = Tray { state: TrayState::Attention, left: None, severity: None, unsure: true };
    (waiting, None, format!("Room Left · {name}\nPinned quota unavailable. Open Room Left to review."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, Offset, Utc};
    use roomleft_core::{view::present, LimitWindow, Reading, Scope, Snapshot, WindowKind};

    #[test]
    fn a_pin_never_falls_through_to_another_number() {
        let now = Utc::now();
        let mut snapshot = Snapshot::default();
        let pin = Quota { provider: ProviderId::Claude, limit: "weekly".into() };
        let state = snapshot.provider_mut(pin.provider);
        state.reading = Some(Reading::new(
            now,
            vec![LimitWindow {
                id: pin.limit.clone(),
                kind: WindowKind::Weekly,
                scope: Scope::Account,
                used: 77.0,
                resets_at: Some(now + Duration::minutes(5)),
                length_secs: Some(604800),
            }],
        ));
        let view = present(&snapshot, now, Utc.fix());
        assert_eq!(tray_content(&view, Some(&pin)).1, Some(23.0));
        assert!(tray_content(&view, Some(&pin)).2.contains("23% left"));
        assert_eq!(tray_content(&view, None).0, view.tray);
        let later = present(&snapshot, now + Duration::minutes(6), Utc.fix());
        assert_eq!(tray_content(&later, Some(&pin)).0.state, TrayState::Attention);
        assert_eq!(tray_content(&later, Some(&pin)).1, None);
        snapshot.providers.clear();
        assert_eq!(tray_content(&present(&snapshot, now, Utc.fix()), Some(&pin)).1, None);
    }

    #[test]
    fn preferences_round_trip_and_reject_invalid_thresholds() {
        let mut d: Display =
            serde_json::from_str(r#"{"style":"rings","overrides":{"grok":"blocks"}}"#).unwrap();
        assert!(d.validate().is_ok());
        assert_eq!(d.widget_balance, None);
        assert_eq!(d.claude_widget, ClaudeWidget::Off);
        assert_eq!(d.home, Home::Glance, "an upgrade opens to Glance");
        d.home = Home::Limits;
        assert!(!d.focus_quotas && !d.reset_clock);
        assert!(!d.solid && !d.widget_strip && !d.alerts_off);
        d.solid = true;
        d.widget_strip = true;
        d.focus_quotas = true;
        d.reset_clock = true;
        let loaded: Display = serde_json::from_value(serde_json::to_value(&d).unwrap()).unwrap();
        assert!(loaded.focus_quotas && loaded.reset_clock);
        assert_eq!(loaded.home, Home::Limits);
        assert!(!loaded.widget_large, "the widget starts small");
        assert!(loaded.solid && loaded.widget_strip);
        d.widget_balance = Some(ProviderId::Grok);
        d.claude_widget = ClaudeWidget::Balance;
        assert_eq!(serde_json::to_value(&d).unwrap()["widget_balance"], "grok");
        assert_eq!(serde_json::to_value(&d).unwrap()["claude_widget"], "balance");
        let promo: Display = serde_json::from_str(r#"{"claude_widget":"promotional"}"#).unwrap();
        assert_eq!(promo.claude_widget, ClaudeWidget::Promotional);
        assert_eq!(serde_json::to_value(&d).unwrap()["overrides"]["grok"], "blocks");
        d.alerts = Some(99);
        assert!(d.validate().is_err());
    }

    #[test]
    fn palettes_round_trip_and_an_unknown_one_keeps_the_layout() {
        let d: Display = serde_json::from_str(
            r#"{"style":"rings","palette":"from-a-newer-version","palette_light":"t3-code"}"#,
        )
        .unwrap();
        assert_eq!(d.palette, Palette::Tide);
        assert_eq!(d.palette_light, Some(Palette::T3Code));
        assert!(matches!(d.style, Style::Rings));
        let old: Display = serde_json::from_str(r#"{"theme":"dark"}"#).unwrap();
        assert_eq!((old.palette, old.palette_light), (Palette::Tide, None));
        for (palette, name) in Palette::ALL {
            let saved = serde_json::to_value(Display { palette, ..Display::default() }).unwrap();
            assert_eq!(saved["palette"], name);
            assert_eq!(saved["palette_light"], serde_json::Value::Null);
            let loaded: Display = serde_json::from_value(saved).unwrap();
            assert_eq!(loaded.palette, palette);
        }
    }
}
