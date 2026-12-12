use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderId {
    Claude,
    Codex,
    Grok,
    Antigravity,
}

impl ProviderId {
    pub const ALL: [ProviderId; 4] =
        [ProviderId::Claude, ProviderId::Codex, ProviderId::Grok, ProviderId::Antigravity];

    pub fn name(self) -> &'static str {
        match self {
            ProviderId::Claude => "Claude",
            ProviderId::Codex => "Codex",
            ProviderId::Grok => "Grok",
            ProviderId::Antigravity => "Antigravity",
        }
    }

    /// The official command-line app Room Left reads this provider through.
    pub fn cli(self) -> &'static str {
        match self {
            ProviderId::Claude => "Claude Code",
            ProviderId::Codex => "Codex CLI",
            ProviderId::Grok => "Grok CLI",
            ProviderId::Antigravity => "Antigravity CLI",
        }
    }

    /// What to type to sign in.
    pub fn sign_in(self) -> &'static str {
        match self {
            ProviderId::Claude => "claude auth login",
            ProviderId::Codex => "codex login",
            ProviderId::Grok => "grok login",
            ProviderId::Antigravity => "agy",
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
pub struct SpareResets {
    pub count: u32,
    /// When the first of them expires unused.
    pub next_expiry: Option<DateTime<Utc>>,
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
    /// Pay-as-you-go credits that keep working after a limit is reached.
    /// A balance with no ceiling, so never a percentage.
    #[serde(default)]
    pub credits: Option<f64>,
    #[serde(default)]
    pub spare_resets: Option<SpareResets>,
    /// The provider's own word on whether plan usage is allowed right now.
    #[serde(default)]
    pub usage_allowed: Option<bool>,
    /// How the usage divides between the provider's products, in percent.
    #[serde(default)]
    pub split: Vec<ActivityItem>,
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
        self.providers = ProviderId::ALL
            .iter()
            .map(|id| {
                self.providers
                    .iter()
                    .find(|p| p.provider == *id)
                    .cloned()
                    .unwrap_or_else(|| ProviderState::new(*id))
            })
            .collect();
        self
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
