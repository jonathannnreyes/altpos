//! Timestamp helpers. Stored timestamps are UTC ISO-8601 with milliseconds,
//! matching SQLite's `strftime('%Y-%m-%dT%H:%M:%fZ', 'now')`.

use chrono::{DateTime, FixedOffset, Offset, SecondsFormat, Utc};

pub fn now_iso() -> String {
    to_iso(Utc::now())
}

pub fn to_iso(t: DateTime<Utc>) -> String {
    t.to_rfc3339_opts(SecondsFormat::Millis, true)
}

pub fn parse_iso(s: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|d| d.with_timezone(&Utc))
}

/// Philippine Standard Time (UTC+8, no DST).
pub fn manila() -> FixedOffset {
    FixedOffset::east_opt(8 * 3600).unwrap_or_else(|| Utc.fix())
}

/// Human time in Manila, e.g. `3:05 PM`.
pub fn manila_time(t: DateTime<Utc>) -> String {
    t.with_timezone(&manila()).format("%-I:%M %p").to_string()
}

/// Business date in Manila, e.g. `2026-01-02`.
pub fn manila_date(t: DateTime<Utc>) -> String {
    t.with_timezone(&manila()).format("%Y-%m-%d").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_roundtrip_and_manila() {
        let t = parse_iso("2026-01-02T07:05:00.000Z").unwrap_or_default();
        assert_eq!(to_iso(t), "2026-01-02T07:05:00.000Z");
        assert_eq!(manila_time(t), "3:05 PM");
        assert!(parse_iso("not a date").is_none());
    }
}
