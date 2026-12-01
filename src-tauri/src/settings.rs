//! Key/value settings with a whitelist of editable keys, per-key validation,
//! and a minimum role per key.

use std::collections::BTreeMap;

use rusqlite::{Connection, OptionalExtension, params};

use crate::audit::{self, AuditEntry};
use crate::auth::{Role, SessionUser};
use crate::clock::now_iso;
use crate::error::{AppError, AppResult};

/// Brand presets the admin can choose from. Each is validated for WCAG AA by
/// `scripts/check-contrast.mjs` against `src/theme/palettes.json`; keep in sync.
pub const BRAND_PRESETS: &[&str] = &[
    "shop", "emerald", "teal", "blue", "indigo", "violet", "rose", "orange", "slate",
];

#[derive(Clone, Copy)]
enum Kind {
    Text { max: usize },
    Bool,
    Int { min: i64, max: i64 },
    OneOf(&'static [&'static str]),
}

use Role::{Manager, Owner};

/// Editable keys: (key, kind, minimum role). Anything not listed is read-only.
const SCHEMA: &[(&str, Kind, Role)] = &[
    ("business.name", Kind::Text { max: 80 }, Owner),
    ("business.owner_name", Kind::Text { max: 80 }, Owner),
    ("business.address", Kind::Text { max: 200 }, Owner),
    ("business.tin", Kind::Text { max: 20 }, Owner),
    ("business.vat_registered", Kind::Bool, Owner),
    ("bir.min", Kind::Text { max: 40 }, Owner),
    ("bir.serial_no", Kind::Text { max: 40 }, Owner),
    ("bir.ptu_no", Kind::Text { max: 60 }, Owner),
    ("bir.ptu_date_issued", Kind::Text { max: 10 }, Owner),
    ("bir.accreditation_no", Kind::Text { max: 60 }, Owner),
    ("bir.accreditation_date", Kind::Text { max: 10 }, Owner),
    ("bir.supplier_name", Kind::Text { max: 80 }, Owner),
    ("bir.supplier_address", Kind::Text { max: 200 }, Owner),
    ("bir.supplier_tin", Kind::Text { max: 20 }, Owner),
    ("tax.vat_rate_bp", Kind::Int { min: 0, max: 5_000 }, Owner),
    (
        "tax.sc_pwd_discount_bp",
        Kind::Int {
            min: 0,
            max: 10_000,
        },
        Owner,
    ),
    (
        "security.max_pin_attempts",
        Kind::Int { min: 3, max: 10 },
        Owner,
    ),
    (
        "security.lockout_minutes",
        Kind::Int { min: 1, max: 60 },
        Owner,
    ),
    (
        "security.auto_lock_minutes",
        Kind::Int { min: 0, max: 120 },
        Owner,
    ),
    ("security.cashier_void_needs_approval", Kind::Bool, Owner),
    (
        "tax.bn_discount_bp",
        Kind::Int {
            min: 0,
            max: 10_000,
        },
        Owner,
    ),
    (
        "tax.bn_cap_centavos",
        Kind::Int {
            min: 0,
            max: 100_000_000,
        },
        Owner,
    ),
    ("tax.bn_vat_exempt", Kind::Bool, Owner),
    (
        "receipt.paper_width_mm",
        Kind::OneOf(&["58", "80"]),
        Manager,
    ),
    ("receipt.footer", Kind::Text { max: 200 }, Manager),
    ("printer.name", Kind::Text { max: 120 }, Manager),
    ("printer.kick_drawer", Kind::Bool, Manager),
    ("theme.brand", Kind::OneOf(BRAND_PRESETS), Manager),
    ("app.locale", Kind::OneOf(&["en", "tl"]), Manager),
];

/// Settings that belong to one PC, not the store: its printer and its BIR
/// machine registration. For terminal N they are stored as `terminal.N.<key>`;
/// terminal 1 (the main PC) keeps the plain keys, so single-counter data is unchanged.
const PER_TERMINAL: [&str; 7] = [
    "printer.name",
    "printer.kick_drawer",
    "receipt.paper_width_mm",
    "bir.min",
    "bir.serial_no",
    "bir.ptu_no",
    "bir.ptu_date_issued",
];

/// Where `key` is stored for the current terminal.
fn stored_key(key: &str) -> String {
    match crate::terminals::current() {
        t if t != crate::terminals::MAIN && PER_TERMINAL.contains(&key) => {
            format!("terminal.{t}.{key}")
        }
        _ => key.to_owned(),
    }
}

fn validate(key: &str, value: &str, actor: &SessionUser) -> AppResult<()> {
    let (kind, min_role) = SCHEMA
        .iter()
        .find(|(k, _, _)| *k == key)
        .map(|(_, kind, role)| (*kind, *role))
        .ok_or_else(|| AppError::Forbidden(format!("setting {key:?} is not editable")))?;
    actor.require(min_role)?;
    let bad = |why: &str| Err(AppError::Validation(format!("{key}: {why}")));
    if key == "business.name" && value.is_empty() {
        return bad("cannot be empty");
    }
    if matches!(key, "bir.ptu_date_issued" | "bir.accreditation_date")
        && !value.is_empty()
        && chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").is_err()
    {
        return bad("must use YYYY-MM-DD");
    }
    match kind {
        Kind::Text { max } if value.chars().count() > max => bad(&format!("max {max} characters")),
        Kind::Text { .. } => Ok(()),
        Kind::Bool if value == "true" || value == "false" => Ok(()),
        Kind::Bool => bad("must be true or false"),
        Kind::Int { min, max } => match value.parse::<i64>() {
            Ok(n) if (min..=max).contains(&n) => Ok(()),
            _ => bad(&format!("must be an integer between {min} and {max}")),
        },
        Kind::OneOf(opts) if opts.contains(&value) => Ok(()),
        Kind::OneOf(opts) => bad(&format!("must be one of {}", opts.join(", "))),
    }
}

/// Every setting as the current terminal sees it: its own per-PC values in
/// place of the main PC's (never the main PC's MIN on another counter's receipt).
pub fn get_all(conn: &Connection) -> AppResult<BTreeMap<String, String>> {
    let mut stmt = conn.prepare("SELECT key, value FROM settings ORDER BY key")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    let all: BTreeMap<String, String> = rows.collect::<Result<_, _>>()?;
    let t = crate::terminals::current();
    let own = format!("terminal.{t}.");
    let mut out = BTreeMap::new();
    for (key, value) in all {
        if let Some(base) = key.strip_prefix(&own) {
            out.insert(base.to_owned(), value);
        } else if !key.starts_with("terminal.")
            && (t == crate::terminals::MAIN || !PER_TERMINAL.contains(&key.as_str()))
        {
            out.entry(key).or_insert(value);
        }
    }
    Ok(out)
}

pub fn get(conn: &Connection, key: &str) -> AppResult<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT value FROM settings WHERE key = ?1",
            [stored_key(key)],
            |r| r.get(0),
        )
        .optional()?)
}

/// Validate (incl. role), write, and audit a setting change atomically.
pub fn set(conn: &mut Connection, actor: &SessionUser, key: &str, value: &str) -> AppResult<()> {
    let value = value.trim();
    validate(key, value, actor)?;
    let tx = conn.transaction()?;
    let before = get(&tx, key)?;
    if before.as_deref() == Some(value) {
        return Ok(()); // no-op, nothing to audit
    }
    let key = stored_key(key);
    let key = key.as_str();
    tx.execute(
        "INSERT INTO settings (key, value, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        params![key, value, now_iso()],
    )?;
    audit::write(
        &tx,
        &AuditEntry {
            user_id: Some(actor.id),
            action: "settings.update",
            entity: Some("settings"),
            entity_id: Some(key.to_owned()),
            before: before.map(serde_json::Value::String),
            after: Some(serde_json::Value::String(value.to_owned())),
            ..Default::default()
        },
    )?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::login;
    use crate::auth::tests::{seed_users, t0};
    use crate::db::open_in_memory;

    fn audits(conn: &Connection) -> AppResult<i64> {
        Ok(conn.query_row(
            "SELECT COUNT(*) FROM audit_log WHERE action = 'settings.update'",
            [],
            |r| r.get(0),
        )?)
    }

    #[test]
    fn updates_and_audits() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        let owner = seed_users(&mut conn)?;
        set(&mut conn, &owner, "theme.brand", "indigo")?;
        assert_eq!(get(&conn, "theme.brand")?.as_deref(), Some("indigo"));
        assert_eq!(audits(&conn)?, 1);
        // Same value again is a no-op.
        set(&mut conn, &owner, "theme.brand", "indigo")?;
        assert_eq!(audits(&conn)?, 1);
        Ok(())
    }

    #[test]
    fn rejects_unknown_and_invalid() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        let owner = seed_users(&mut conn)?;
        assert!(matches!(
            set(&mut conn, &owner, "nope", "x"),
            Err(AppError::Forbidden(_))
        ));
        assert!(set(&mut conn, &owner, "theme.brand", "neon").is_err());
        assert!(set(&mut conn, &owner, "tax.vat_rate_bp", "12.5").is_err());
        assert!(set(&mut conn, &owner, "printer.kick_drawer", "yes").is_err());
        assert!(set(&mut conn, &owner, "receipt.paper_width_mm", "72").is_err());
        assert!(set(&mut conn, &owner, "security.max_pin_attempts", "1").is_err());
        Ok(())
    }

    #[test]
    fn role_gates() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        seed_users(&mut conn)?;
        let manager = login(&conn, 2, "1357", t0())?;
        let cashier = login(&conn, 3, "2468", t0())?;
        assert!(matches!(
            set(&mut conn, &cashier, "theme.brand", "teal"),
            Err(AppError::Forbidden(_))
        ));
        assert!(set(&mut conn, &manager, "theme.brand", "teal").is_ok());
        assert!(matches!(
            set(&mut conn, &manager, "business.tin", "123-456-789-000"),
            Err(AppError::Forbidden(_))
        ));
        Ok(())
    }
}
