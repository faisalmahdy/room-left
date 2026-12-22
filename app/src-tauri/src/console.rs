//! Console billing belongs to the organization selected in the browser.
//! Keep this explicit snapshot separate from scheduled Claude Code readings.
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

mod amounts;
#[cfg(windows)]
pub mod comet;
#[cfg(target_os = "macos")]
pub mod paste;
#[cfg(windows)]
mod reader;
pub mod resets;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Balance {
    /// The Console's Credit balance. Never add promotional credits to it.
    #[serde(alias = "prepaid_micros")]
    pub credit_micros: Option<u64>,
    pub promotional_micros: Option<u64>,
    pub synced_at: DateTime<Utc>,
}

#[cfg(windows)]
async fn capture<T: Send + 'static>(
    read: impl FnOnce() -> Result<T, &'static str> + Send + 'static,
) -> Result<T, String> {
    // A timed-out UI Automation worker can never commit a late reading.
    tokio::time::timeout(std::time::Duration::from_secs(9), tokio::task::spawn_blocking(read))
        .await
        .map_err(|_| "The browser took too long. Refresh the page and try again.")?
        .map_err(|_| "Couldn’t read the browser window. Try again.")?
        .map_err(String::from)
}

#[cfg(windows)]
async fn read_visible() -> Result<Balance, String> {
    capture(reader::read).await
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConsolePage {
    Usage,
    Billing,
    PlanUsage,
}

impl ConsolePage {
    fn url(&self) -> &'static str {
        match self {
            Self::Usage => "https://platform.claude.com/spending/api-usage",
            Self::Billing => "https://platform.claude.com/spending/billing",
            Self::PlanUsage => "https://claude.ai/settings/usage",
        }
    }
}

#[tauri::command]
pub async fn open_claude_console(_app: tauri::AppHandle, page: ConsolePage) -> Result<(), String> {
    #[cfg(windows)]
    if matches!(page, ConsolePage::PlanUsage) && comet::open_usage_if_connected(&_app)? {
        return Ok(());
    }
    let url = page.url();
    #[cfg(windows)]
    {
        use std::ptr::{null, null_mut};
        use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};

        let wide: Vec<u16> = url.encode_utf16().chain([0]).collect();
        // SAFETY: the allowlisted URL is NUL-terminated and lives through the call.
        // The Windows shell handles the user's default HTTPS association.
        let result = unsafe {
            ShellExecuteW(null_mut(), null(), wide.as_ptr(), null(), null(), SW_SHOWNORMAL)
        };
        if result as isize > 32 {
            return Ok(());
        }
    }
    #[cfg(target_os = "macos")]
    if tokio::process::Command::new("/usr/bin/open")
        .arg(url)
        .status()
        .await
        .is_ok_and(|status| status.success())
    {
        return Ok(());
    }
    Err(format!("Couldn’t open your browser. Visit {url}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn existing_credit_readings_keep_the_reported_balance() {
        let reading: Balance = serde_json::from_str(
            r#"{"prepaid_micros":45200000,"promotional_micros":13000000,"synced_at":"2026-01-02T03:04:05Z"}"#,
        ).unwrap();
        assert_eq!(reading.credit_micros, Some(45_200_000));
        assert_eq!(reading.promotional_micros, Some(13_000_000));
        let current = serde_json::to_value(reading).unwrap();
        assert_eq!(current["credit_micros"], 45_200_000);
        assert!(current.get("prepaid_micros").is_none());
    }

    #[test]
    fn only_known_console_pages_can_be_opened() {
        let page = |s| serde_json::from_str::<ConsolePage>(s);
        assert_eq!(
            page(r#""usage""#).unwrap().url(),
            "https://platform.claude.com/spending/api-usage"
        );
        assert_eq!(
            page(r#""billing""#).unwrap().url(),
            "https://platform.claude.com/spending/billing"
        );
        assert_eq!(page(r#""plan_usage""#).unwrap().url(), "https://claude.ai/settings/usage");
        for other in [r#""https://example.org""#, r#""billing?org=other""#, r#""file://test""#] {
            assert!(page(other).is_err());
        }
    }
}
