//! Interpret visible static text only. Never infer a balance from a grant,
//! usage, a reload threshold or the user's Claude plan.
use super::{Balance, Utc};

const UNCLEAR: &str =
    "Show the credit balance and promotional credits at the top of Billing, then sync again.";
const MULTIPLE: &str =
    "Found several balances. Show the totals at the top of Billing and sync again.";

/// Require a complete USD amount. Keep up to six decimals as integers.
fn usd(text: &str) -> Option<u64> {
    let text = text.strip_prefix("us$").or_else(|| text.strip_prefix('$'))?.trim_start();
    let text = text.strip_suffix(" usd").unwrap_or(text);
    let (whole, fraction) = match text.split_once('.') {
        Some((_, "")) => return None,
        Some(pair) => pair,
        None => (text, ""),
    };
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    let mut groups = whole.split(',');
    let first = groups.next()?;
    if first.is_empty()
        || !digits(first)
        || (whole.contains(',') && first.len() > 3)
        || groups.any(|group| group.len() != 3 || !digits(group))
        || !digits(fraction)
        || fraction.len() > 6
    {
        return None;
    }
    let units: u64 = whole.replace(',', "").parse().ok()?;
    if units > 999_999_999 {
        return None;
    }
    let micros = format!("{fraction:0<6}").parse::<u64>().ok()?;
    Some(units * 1_000_000 + micros)
}

fn insert(slot: &mut Option<u64>, value: u64) -> Result<(), &'static str> {
    if slot.replace(value).is_some_and(|previous| previous != value) {
        return Err(MULTIPLE);
    }
    Ok(())
}

const PROMO_SUFFIXES: &[&str] = &[
    "promotional credit available",
    "promotional credits available",
    "promotional credit remaining",
    "promotional credits remaining",
    "of promotional credit available",
    "of promotional credits available",
];

/// The amount and its label can be joined or split across static text
/// controls. Only read totals. Even a single visible grant can be part of a
/// longer table with other grants above or below the viewport.
pub(super) fn parse(lines: &[String]) -> Result<Balance, &'static str> {
    let mut credit = None;
    let mut promo = None;
    for (i, line) in lines.iter().enumerate() {
        let next = lines.get(i + 1).map_or("", String::as_str);
        let previous = i.checked_sub(1).map_or("", |n| lines[n].trim_end_matches(':'));
        let text = line.trim_end_matches('.');
        if let Some(value) = PROMO_SUFFIXES
            .iter()
            .find_map(|suffix| text.strip_suffix(suffix).and_then(|prefix| usd(prefix.trim_end())))
        {
            insert(&mut promo, value)?;
        } else if let Some(value) = text.strip_prefix("credit balance: ").and_then(usd) {
            insert(&mut credit, value)?;
        } else if let Some(value) = text.strip_prefix("promotional credits: ").and_then(usd) {
            insert(&mut promo, value)?;
        } else if let Some(value) = usd(line.strip_suffix(" remaining").unwrap_or(line)) {
            if PROMO_SUFFIXES.contains(&next.trim_end_matches('.')) {
                insert(&mut promo, value)?;
            } else if !matches!(
                next.split_whitespace().next(),
                Some("of" | "/" | "spent" | "used" | "granted")
            ) {
                match previous {
                    "credit balance" | "prepaid credit balance" | "available credit balance" => {
                        insert(&mut credit, value)?
                    }
                    "promotional credits" | "promotional credits remaining" => {
                        insert(&mut promo, value)?
                    }
                    _ => {}
                }
            }
        }
    }
    if credit.is_none() && promo.is_none() {
        return Err(UNCLEAR);
    }
    Ok(Balance { credit_micros: credit, promotional_micros: promo, synced_at: Utc::now() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn amounts(lines: &[&str]) -> Result<(Option<u64>, Option<u64>), &'static str> {
        parse(&lines.iter().map(|s| s.to_string()).collect::<Vec<_>>())
            .map(|b| (b.credit_micros, b.promotional_micros))
    }

    #[test]
    fn preserve_balance_without_adding_promotional_credits_or_grants() {
        assert_eq!(
            amounts(&[
                "credit balance",
                "us$40.00",
                "us$28.05 promotional credit available",
                "promotional credits (all dates are in utc)",
                "remaining",
                "applies to",
                "us$18.05 of us$100.00",
                "us$10.00 of us$50.00"
            ]),
            Ok((Some(40_000_000), Some(28_050_000)))
        );
        assert_eq!(
            amounts(&["credit balance", "$4.90", "$11", "promotional credits available"]),
            Ok((Some(4_900_000), Some(11_000_000)))
        );
        assert_eq!(
            amounts(&["credit balance", "$0.00", "promotional credit available"]),
            Ok((None, Some(0)))
        );
        assert_eq!(
            amounts(&["available credit balance", "$8", "promotional credits available"]),
            Ok((None, Some(8_000_000)))
        );
        assert_eq!(
            amounts(&["us$3.25 of promotional credit available"]),
            Ok((None, Some(3_250_000)))
        );
    }

    #[test]
    fn parses_whole_amounts_accurately() {
        assert_eq!(usd("us$ 1,234.500007"), Some(1_234_500_007));
        assert_eq!(usd("$0.2 usd"), Some(200_000));
        assert_eq!(amounts(&["promotional credits", "$0.004 remaining"]), Ok((None, Some(4_000))));
        for bad in [
            "$-5",
            "-$1",
            "5",
            "$1,25",
            "$5.",
            "$.42",
            "$1e2",
            "$0.0000001",
            "$2 spent",
            "$1.23.4",
            "$1,000,000,000",
            "$4 per month",
            "ca$17",
            "$32 or $10",
        ] {
            assert_eq!(usd(bad), None, "{bad}");
        }
    }

    #[test]
    fn remaining_requires_a_label_and_unambiguous_amount() {
        assert_eq!(
            amounts(&["promotional credits", "remaining", "us$3.50 of us$100", ""]),
            Err(UNCLEAR)
        );
        assert_eq!(amounts(&["credit balance", "$4", "credit balance", "$10"]), Err(MULTIPLE));
        for bad in [
            &["credit balance", "buy credits", "$100"][..],
            &["when credit balance reaches", "$10", "bring credit balance back up to", "$25"],
            &["credit balance", "$20.00 spent", "limit", "$50"],
            &["credit balance", "$20", "spent"],
            &["promotional credits", "$10", "of", "$30"],
            &["promotional credits", "granted", "$100.00"],
            &["remaining", "$10 of $50"],
            &["promotional credits", "remaining", "$200 of $100"],
            &["sign in", "billing", "us$100.00"],
        ] {
            assert_eq!(amounts(bad), Err(UNCLEAR));
        }
    }
}
