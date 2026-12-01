//! Quantities are integer milli-units (1 pc = 1000, 0.250 kg = 250).

use crate::error::{AppError, AppResult};

pub const MILLI: i64 = 1000;

/// Parse a user-entered quantity ("12", "0.25", "1,000.5") into milli-units.
/// At most three decimals; negatives allowed only when `allow_negative`.
pub fn parse_qty(input: &str, allow_negative: bool) -> AppResult<i64> {
    let cleaned: String = input
        .trim()
        .chars()
        .filter(|c| !matches!(c, ',' | ' '))
        .collect();
    let invalid = || AppError::Validation(format!("invalid quantity: {input:?}"));
    let (negative, body) = match cleaned.strip_prefix('-') {
        Some(rest) if allow_negative => (true, rest),
        Some(_) => return Err(AppError::Validation("quantity can't be negative".into())),
        None => (false, cleaned.as_str()),
    };
    let (whole, frac) = body.split_once('.').unwrap_or((body, ""));
    if frac.len() > 3
        || (whole.is_empty() && frac.is_empty())
        || !whole.chars().all(|c| c.is_ascii_digit())
        || !frac.chars().all(|c| c.is_ascii_digit())
    {
        return Err(invalid());
    }
    let whole: i64 = if whole.is_empty() {
        0
    } else {
        whole.parse().map_err(|_| invalid())?
    };
    let mut frac_val: i64 = if frac.is_empty() {
        0
    } else {
        frac.parse().map_err(|_| invalid())?
    };
    for _ in frac.len()..3 {
        frac_val *= 10;
    }
    let v = whole
        .checked_mul(MILLI)
        .and_then(|v| v.checked_add(frac_val))
        .ok_or_else(invalid)?;
    Ok(if negative { -v } else { v })
}

/// Format milli-units without trailing zeros: 1500 -> "1.5", 2000 -> "2".
pub fn format_qty(milli: i64) -> String {
    let sign = if milli < 0 { "-" } else { "" };
    let abs = milli.unsigned_abs();
    let whole = abs / 1000;
    let frac = abs % 1000;
    if frac == 0 {
        format!("{sign}{whole}")
    } else {
        let f = format!("{frac:03}");
        format!("{sign}{whole}.{}", f.trim_end_matches('0'))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_format() {
        assert_eq!(parse_qty("12", false).ok(), Some(12_000));
        assert_eq!(parse_qty("0.25", false).ok(), Some(250));
        assert_eq!(parse_qty(".5", false).ok(), Some(500));
        assert_eq!(parse_qty("1,000.125", false).ok(), Some(1_000_125));
        assert_eq!(parse_qty("-2", true).ok(), Some(-2_000));
        assert!(parse_qty("-2", false).is_err());
        assert!(parse_qty("1.2345", false).is_err());
        assert!(parse_qty("abc", false).is_err());
        assert!(parse_qty("", false).is_err());
        assert_eq!(format_qty(1_500), "1.5");
        assert_eq!(format_qty(2_000), "2");
        assert_eq!(format_qty(250), "0.25");
        assert_eq!(format_qty(-1_005), "-1.005");
    }
}
