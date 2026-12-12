use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderId {
    Claude,
}

impl ProviderId {
    pub fn name(self) -> &'static str {
        match self {
            ProviderId::Claude => "Claude",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowKind {
    /// The rolling 5-hour window.
    Session,
    Weekly,
}

/// What a limit applies to. An exhausted account-wide limit blocks everything;
/// an exhausted model limit blocks only that model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "name", rename_all = "snake_case")]
pub enum Scope {
    Account,
    Model(String),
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reading {
    pub observed_at: DateTime<Utc>,
    pub plan: Option<String>,
    pub windows: Vec<LimitWindow>,
    pub activity: Vec<ActivityPeriod>,
    /// The CLI's own caveat about the breakdown, e.g. "Approximate · sessions on
    /// this machine only · shares overlap".
    pub activity_note: Option<String>,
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
        Self { revision: 0, providers: vec![ProviderState::new(ProviderId::Claude)] }
    }
}
