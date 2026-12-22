use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Provider identity is independent of the local subscription key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Provider {
    Claude,
    Codex,
    Grok,
    Antigravity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ProviderId {
    pub provider: Provider,
    key: Option<std::num::NonZeroU64>,
}

// Keep all historical keys for existing snapshots, settings, pins and history.
impl From<ProviderId> for String {
    fn from(id: ProviderId) -> Self {
        let base = id.name().to_ascii_lowercase();
        match id.key {
            Some(key) => format!("{base}-{key}"),
            None => base,
        }
    }
}

impl TryFrom<String> for ProviderId {
    type Error = &'static str;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        let (provider, key) = match value.split_once('-') {
            Some((base, number)) => {
                let key: std::num::NonZeroU64 = number.parse().map_err(|_| "Invalid account")?;
                if key.to_string() != number {
                    return Err("Invalid account");
                }
                (base, Some(key))
            }
            None => (value.as_str(), None),
        };
        let provider = match provider {
            "claude" => Provider::Claude,
            "codex" => Provider::Codex,
            "grok" => Provider::Grok,
            "antigravity" => Provider::Antigravity,
            _ => return Err("Unknown provider"),
        };
        Ok(Self { provider, key })
    }
}

#[allow(non_upper_case_globals)] // Preserve the names of the four default IDs.
impl ProviderId {
    pub const Claude: Self = Self::primary(Provider::Claude);
    pub const Codex: Self = Self::primary(Provider::Codex);
    pub const Grok: Self = Self::primary(Provider::Grok);
    pub const Antigravity: Self = Self::primary(Provider::Antigravity);
    pub const ALL: [Self; 4] = [Self::Claude, Self::Codex, Self::Grok, Self::Antigravity];

    pub const fn primary(provider: Provider) -> Self {
        Self { provider, key: None }
    }

    pub fn account(self, key: std::num::NonZeroU64) -> Self {
        Self { provider: self.provider, key: Some(key) }
    }

    pub fn key(self) -> Option<std::num::NonZeroU64> {
        self.key
    }

    pub fn name(self) -> &'static str {
        match self.provider {
            Provider::Claude => "Claude",
            Provider::Codex => "Codex",
            Provider::Grok => "Grok",
            Provider::Antigravity => "Antigravity",
        }
    }

    /// The official command-line app Room Left reads this provider through.
    pub fn cli(self) -> &'static str {
        match self.provider {
            Provider::Claude => "Claude Code",
            Provider::Codex => "Codex CLI",
            Provider::Grok => "Grok CLI",
            Provider::Antigravity => "Antigravity CLI",
        }
    }

    /// What to type to sign in.
    pub fn sign_in(self) -> &'static str {
        match self.provider {
            Provider::Claude => "claude auth login",
            Provider::Codex => "codex login",
            Provider::Grok => "grok login",
            Provider::Antigravity => "agy",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowKind {
    /// The rolling 5-hour window.
    Session,
    Weekly,
    Monthly,
    /// Some other length, given by `length_secs`.
    Other,
}

/// What a limit applies to. An exhausted account-wide limit blocks everything;
/// an exhausted model limit blocks only that model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "name", rename_all = "snake_case")]
pub enum Scope {
    Account,
    Model(String),
    /// A group of models that share an allowance, e.g. Antigravity's "Gemini models".
    Pool(String),
}

/// One limit exactly as the provider reported it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LimitWindow {
    /// Stable key across readings: `session`, `weekly`, `weekly:fable`.
    pub id: String,
    pub kind: WindowKind,
    pub scope: Scope,
    /// Percent used, 0 to 100, unrounded.
    pub used: f64,
    pub resets_at: Option<DateTime<Utc>>,
    /// Length of the window in seconds, when the kind implies one.
    pub length_secs: Option<i64>,
}

/// One line of the CLI's own breakdown of what the usage went on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActivityItem {
    /// Share of usage, in percent. Shares overlap, so they do not sum to 100.
    pub share: f64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActivityTop {
    /// "Top subagents", "Top MCP servers".
    pub label: String,
    pub entries: Vec<ActivityItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActivityPeriod {
    /// "Last 24h", "Last 7d".
    pub label: String,
    pub requests: Option<u64>,
    pub sessions: Option<u64>,
    pub items: Vec<ActivityItem>,
    pub tops: Vec<ActivityTop>,
}

/// Spare limit resets a provider has granted, to be spent when the person chooses.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(from = "SavedResets")]
pub struct SpareResets {
    /// Includes resets with no reported expiry. Zero is a confirmed empty balance.
    pub count: u32,
    /// One date per known expiry, earliest first. Multiple resets can expire together.
    pub expiries: Vec<DateTime<Utc>>,
}

impl SpareResets {
    pub(crate) fn new(count: u32, mut expiries: Vec<DateTime<Utc>>) -> Self {
        expiries.sort_unstable();
        expiries.truncate(count as usize);
        Self { count, expiries }
    }

    pub fn next_expiry(&self) -> Option<DateTime<Utc>> {
        self.expiries.first().copied()
    }
}

#[derive(Deserialize)]
struct SavedResets {
    count: u32,
    #[serde(default)]
    expiries: Vec<DateTime<Utc>>,
    // Older snapshots only stored the first expiry.
    next_expiry: Option<DateTime<Utc>>,
}

impl From<SavedResets> for SpareResets {
    fn from(mut saved: SavedResets) -> Self {
        if saved.expiries.is_empty() {
            saved.expiries.extend(saved.next_expiry);
        }
        Self::new(saved.count, saved.expiries)
    }
}

/// One provider's reported balance. Never combine credit units with currency.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CreditBalance {
    Unlimited,
    PrepaidUsdCents(u64),
    // Keep numeric credit readings compatible with existing snapshots.
    #[serde(untagged)]
    Usage(f64),
}

/// Spending beyond the plan, as the provider reports it. Money stays apart
/// from percentages and from credit units.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExtraUsage {
    /// Spent beyond the plan in the provider's current period, in US cents.
    pub spent_usd_cents: Option<u64>,
    /// The most that may be spent this way, in US cents, when one is set.
    #[serde(default)]
    pub cap_usd_cents: Option<u64>,
    /// Whether spending beyond the plan is switched on at all.
    #[serde(default)]
    pub enabled: Option<bool>,
    /// When that count starts over.
    pub resets_at: Option<DateTime<Utc>>,
    /// The provider's own word for the state of this allowance, unless it is "none".
    pub state: Option<String>,
    /// Top-ups draw on a saved payment method.
    #[serde(default)]
    pub saved_payment: bool,
}

/// A spend limit a workspace sets for one person.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpendLimit {
    pub reached: bool,
    /// Percent of the limit left, when the provider reports it.
    pub left: Option<f64>,
}

/// Why usage is refused, when it is not an ordinary limit running out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    OwnerCredits,
    MemberCredits,
    OwnerUsageLimit,
    MemberUsageLimit,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    pub observed_at: DateTime<Utc>,
    pub plan: Option<String>,
    pub windows: Vec<LimitWindow>,
    #[serde(default)]
    pub activity: Vec<ActivityPeriod>,
    /// The CLI's own caveat about the breakdown, e.g. "Approximate · sessions on
    /// this machine only · shares overlap".
    #[serde(default)]
    pub activity_note: Option<String>,
    /// Independent of rate limits and of one-time reset grants.
    #[serde(default)]
    pub credits: Option<CreditBalance>,
    /// None when the provider did not report a usable reset balance.
    #[serde(default)]
    pub spare_resets: Option<SpareResets>,
    /// The provider's own word on whether plan usage is allowed right now.
    #[serde(default)]
    pub usage_allowed: Option<bool>,
    /// How the usage divides between the provider's products, in percent.
    #[serde(default)]
    pub split: Vec<ActivityItem>,
    #[serde(default)]
    pub extra: Option<ExtraUsage>,
    #[serde(default)]
    pub spend_limit: Option<SpendLimit>,
    #[serde(default)]
    pub refusal: Option<Refusal>,
    /// What the provider says the usage runs on, in its words: "your subscription".
    #[serde(default)]
    pub runs_on: Option<String>,
}

impl Reading {
    pub fn new(observed_at: DateTime<Utc>, windows: Vec<LimitWindow>) -> Self {
        Self {
            observed_at,
            plan: None,
            windows,
            activity: vec![],
            activity_note: None,
            credits: None,
            spare_resets: None,
            usage_allowed: None,
            split: vec![],
            extra: None,
            spend_limit: None,
            refusal: None,
            runs_on: None,
        }
    }
}

/// Why a CLI's answer could not become a reading.
#[derive(Debug, Clone, PartialEq)]
pub enum ReadError {
    SignedOut,
    /// The answer shows a model turn or token use.
    SpentTokens,
    Unreadable(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureKind {
    /// The official CLI is not installed, or not where we can find it.
    CliMissing,
    SignedOut,
    TimedOut,
    /// The CLI answered, but not with a report we can read.
    Unreadable,
    /// The read used a model turn or tokens. Reading usage must be free, so
    /// automatic checks stop until the person asks again.
    SpentTokens,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Failure {
    pub kind: FailureKind,
    pub detail: String,
    pub at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderState {
    pub provider: ProviderId,
    /// The last reading that succeeded. Kept when a later check fails.
    pub reading: Option<Reading>,
    /// Set while the most recent check failed.
    pub failure: Option<Failure>,
    #[serde(default)]
    pub checking: bool,
    /// Automatic checks are stopped (see `FailureKind::SpentTokens`).
    #[serde(default)]
    pub paused: bool,
}

impl ProviderState {
    pub fn new(provider: ProviderId) -> Self {
        Self { provider, reading: None, failure: None, checking: false, paused: false }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub revision: u64,
    pub providers: Vec<ProviderState>,
}

impl Default for Snapshot {
    fn default() -> Self {
        Self { revision: 0, providers: ProviderId::ALL.map(ProviderState::new).to_vec() }
    }
}

impl Snapshot {
    /// One entry per known provider, in the standard order, keeping what was read.
    pub fn normalised(mut self) -> Self {
        self.normalise_for(&ProviderId::ALL);
        self
    }

    pub fn normalise_for(&mut self, ids: &[ProviderId]) {
        self.providers = ids
            .iter()
            .map(|id| {
                self.providers
                    .iter()
                    .find(|p| p.provider == *id)
                    .cloned()
                    .unwrap_or_else(|| ProviderState::new(*id))
            })
            .collect();
    }

    pub fn provider_mut(&mut self, id: ProviderId) -> &mut ProviderState {
        let index = self.providers.iter().position(|p| p.provider == id);
        match index {
            Some(i) => &mut self.providers[i],
            None => {
                self.providers.push(ProviderState::new(id));
                self.providers.last_mut().unwrap()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn subscription_keys_preserve_old_names_and_cannot_alias_other_accounts() {
        for key in ["codex", "codex-178", "claude", "claude-1", "antigravity", "antigravity-333", "grok", "grok-4"] {
            let id = ProviderId::try_from(key.to_owned()).unwrap();
            assert_eq!(json!(id), key);
        }
        for key in ["codex-01", "codex-0", "codex-../", "codex-+1", "claude-00", "grok-9-1", "unknown-8", "antigravity-0"] {
            assert!(ProviderId::try_from(key.to_owned()).is_err());
        }
    }

    #[test]
    fn old_reset_snapshots_preserve_the_first_known_expiry_only() {
        let at: DateTime<Utc> = "2026-12-12T20:00:00Z".parse().unwrap();
        let legacy = json!({"count": 2, "next_expiry": at});
        let spare: SpareResets = serde_json::from_value(legacy).unwrap();
        assert_eq!(spare.count, 2);
        assert_eq!(spare.expiries, [at]);
        assert_eq!(spare.next_expiry(), Some(at));

        let unknown = json!({"count": 1, "next_expiry": null});
        let spare: SpareResets = serde_json::from_value(unknown).unwrap();
        assert_eq!(spare.count, 1);
        assert_eq!(spare.next_expiry(), None);
    }
}
