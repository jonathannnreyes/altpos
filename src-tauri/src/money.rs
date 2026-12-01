//! Money is always integer centavos (`i64`). No floating point anywhere.

use crate::error::{AppError, AppResult};

/// Format centavos as Philippine pesos, e.g. `123456` -> `₱1,234.56`.
pub fn format_php(centavos: i64) -> String {
    let negative = centavos < 0;
    let abs = centavos.unsigned_abs();
    let pesos = abs / 100;
    let cents = abs % 100;
    let digits = pesos.to_string();
    let len = digits.len();
    let mut grouped = String::with_capacity(len + len / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    format!("{}₱{grouped}.{cents:02}", if negative { "-" } else { "" })
}

/// Parse a user-entered peso amount (`"1,234.5"`, `"₱20"`, `"0.05"`) into centavos.
/// Rejects more than two decimal places instead of silently rounding.
pub fn parse_php(input: &str) -> AppResult<i64> {
    let cleaned: String = input
        .trim()
        .chars()
        .filter(|c| !matches!(c, '₱' | ',' | ' '))
        .collect();
    let invalid = || AppError::Validation(format!("invalid amount: {input:?}"));
    let (negative, body) = match cleaned.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, cleaned.as_str()),
    };
    let (whole, frac) = body.split_once('.').unwrap_or((body, ""));
    if frac.len() > 2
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
    let frac: i64 = match frac.len() {
        0 => 0,
        1 => frac.parse::<i64>().map_err(|_| invalid())? * 10,
        _ => frac.parse().map_err(|_| invalid())?,
    };
    let value = whole
        .checked_mul(100)
        .and_then(|v| v.checked_add(frac))
        .ok_or_else(invalid)?;
    Ok(if negative { -value } else { value })
}

/// `value * num / den`, rounded half away from zero, computed in i128 to avoid overflow.
/// This is the single rounding primitive used for VAT and percentage discounts.
pub fn mul_div_round(value: i64, num: i64, den: i64) -> AppResult<i64> {
    if den == 0 {
        return Err(AppError::Internal("division by zero".into()));
    }
    let n = i128::from(value) * i128::from(num);
    let d = i128::from(den);
    let q = n / d;
    let r = n % d;
    let adjust = if 2 * r.abs() >= d.abs() {
        if (n < 0) ^ (d < 0) { -1 } else { 1 }
    } else {
        0
    };
    i64::try_from(q + adjust).map_err(|_| AppError::Internal("amount overflow".into()))
}

/// Apply a rate in basis points (1200 = 12%) to an amount, rounded.
pub fn apply_bp(value: i64, rate_bp: i64) -> AppResult<i64> {
    mul_div_round(value, rate_bp, 10_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_with_thousands_and_sign() {
        assert_eq!(format_php(0), "₱0.00");
        assert_eq!(format_php(5), "₱0.05");
        assert_eq!(format_php(100), "₱1.00");
        assert_eq!(format_php(99_999), "₱999.99");
        assert_eq!(format_php(123_456), "₱1,234.56");
        assert_eq!(format_php(100_000_000), "₱1,000,000.00");
        assert_eq!(format_php(-2_550), "-₱25.50");
        assert_eq!(format_php(i64::MIN), "-₱92,233,720,368,547,758.08");
    }

    #[test]
    fn parses_common_inputs() {
        assert_eq!(parse_php("20").ok(), Some(2_000));
        assert_eq!(parse_php("₱1,234.5").ok(), Some(123_450));
        assert_eq!(parse_php(" 0.05 ").ok(), Some(5));
        assert_eq!(parse_php(".5").ok(), Some(50));
        assert_eq!(parse_php("12.").ok(), Some(1_200));
        assert_eq!(parse_php("-3.25").ok(), Some(-325));
    }

    #[test]
    fn rejects_bad_inputs() {
        for bad in [
            "",
            "abc",
            "1.234",
            "1.2.3",
            "-",
            ".",
            "1e3",
            "+5",
            "99999999999999999999",
        ] {
            assert!(parse_php(bad).is_err(), "should reject {bad:?}");
        }
    }

    #[test]
    fn rounds_half_away_from_zero() {
        assert_eq!(mul_div_round(5, 1, 2).ok(), Some(3)); // 2.5 -> 3
        assert_eq!(mul_div_round(-5, 1, 2).ok(), Some(-3)); // -2.5 -> -3
        assert_eq!(mul_div_round(4, 1, 3).ok(), Some(1)); // 1.33 -> 1
        assert_eq!(mul_div_round(5, 1, 3).ok(), Some(2)); // 1.67 -> 2
        assert!(mul_div_round(1, 1, 0).is_err());
    }

    #[test]
    fn vat_from_inclusive_price() {
        // ₱112.00 VAT-inclusive at 12% -> VAT = 112 * 12/112 = ₱12.00
        assert_eq!(mul_div_round(11_200, 1_200, 11_200).ok(), Some(1_200));
        // 20% of ₱99.99 = 19.998 -> ₱20.00
        assert_eq!(apply_bp(9_999, 2_000).ok(), Some(2_000));
    }
}
