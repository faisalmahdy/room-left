//! macOS imports only the rows the user pastes into the designated field.
//! Share the Windows readers' strict parsers. Save no raw text or browser state.
use std::sync::Arc;

use roomleft_core::ProviderId;
use tauri::State;

use super::{amounts, resets, Balance};
use crate::engine::Engine;

fn rows(text: &str) -> Result<Vec<String>, &'static str> {
    // Never silently truncate a long selection: a conflicting total could
    // be below the cutoff. The reset parser accepts up to 48 detail lines.
    const LIMIT: &str = "Copy just the totals or the Limit resets section and paste again.";
    if text.len() > 8192 {
        return Err(LIMIT);
    }
    let lines = text
        .split(['\r', '\n', '\t'])
        .map(|s| {
            s.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_ascii_lowercase()
        })
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>();
    if lines.is_empty() || lines.len() > 49 {
        return Err(LIMIT);
    }
    Ok(lines)
}

fn credits(text: &str) -> Result<Balance, &'static str> {
    amounts::parse(&rows(text)?).map_err(|_| {
        "Copy the Credit balance or Promotional credits label and its USD amount from Billing."
    })
}

fn limits(text: &str) -> Result<resets::ResetSnapshot, &'static str> {
    resets::parse(&rows(text)?)
        .map_err(|_| "Copy the whole Limit resets section, including the heading and each reset.")
}

fn require_claude(engine: &Engine) -> Result<(), String> {
    if engine.settings().off.contains(&ProviderId::Claude) {
        return Err("Enable Claude in Settings first.".into());
    }
    Ok(())
}

#[tauri::command]
pub fn import_claude_credits(
    engine: State<'_, Arc<Engine>>,
    text: String,
) -> Result<Balance, String> {
    require_claude(&engine)?;
    let balance = credits(&text)?;
    engine.set_console_balance(Some(balance.clone()))?;
    Ok(balance)
}

#[tauri::command]
pub fn import_claude_resets(
    engine: State<'_, Arc<Engine>>,
    text: String,
) -> Result<resets::ResetSnapshot, String> {
    require_claude(&engine)?;
    let saved = limits(&text)?;
    engine.set_claude_resets(Some(saved.clone()))?;
    Ok(saved)
}

#[tauri::command]
pub fn clear_claude_credits(engine: State<'_, Arc<Engine>>) -> Result<(), String> {
    engine.set_console_auto(false, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copied_rows_keep_only_normalized_totals_and_grants() {
        let value =
            credits("Example Org\r\n Credit balance\tUS$12.500007\nPromotional credits: $8.00")
                .unwrap();
        assert_eq!(value.credit_micros, Some(12_500_007));
        assert_eq!(value.promotional_micros, Some(8_000_000));
        assert!(!serde_json::to_string(&value)
            .unwrap()
            .contains("Example Org"));
        let value = limits("Limit resets\n\n2 weekly resets · Expires 23 Oct").unwrap();
        assert_eq!(value.count, 2);
        assert_eq!(limits("Limit resets\nNone available").unwrap().count, 0);
    }

    #[test]
    fn conflicting_partial_or_oversized_input_cannot_replace_a_reading() {
        assert!(credits("Credit balance: $2\nCredit balance: $3").is_err());
        assert!(credits("Credit balance\n$20 spent").is_err());
        assert!(limits("Limit resets\n2 available\n1 weekly reset").is_err());
        assert!(limits("2 weekly resets").is_err());
        assert!(limits(&format!(
            "Limit resets\n2 weekly resets\n{}",
            "a\n".repeat(48)
        ))
        .is_err());
        assert!(credits(&format!("Credit balance: $1\n{}", "a".repeat(8193))).is_err());
        assert!(!credits("Example Org").unwrap_err().contains("Example Org"));
    }
}
