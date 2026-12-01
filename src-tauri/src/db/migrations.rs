//! Embedded, forward-only SQL migrations tracked with `PRAGMA user_version`.
//! Append new files to `MIGRATIONS`; never edit a migration that has shipped.

use rusqlite::Connection;

use crate::error::{AppError, AppResult};

pub const MIGRATIONS: &[(&str, &str)] = &[
    ("0001_core", include_str!("../../migrations/0001_core.sql")),
    (
        "0002_security",
        include_str!("../../migrations/0002_security.sql"),
    ),
    (
        "0003_recovery",
        include_str!("../../migrations/0003_recovery.sql"),
    ),
    (
        "0004_checkout",
        include_str!("../../migrations/0004_checkout.sql"),
    ),
    (
        "0005_printer",
        include_str!("../../migrations/0005_printer.sql"),
    ),
    (
        "0006_invoice_profile",
        include_str!("../../migrations/0006_invoice_profile.sql"),
    ),
    (
        "0007_purchasing",
        include_str!("../../migrations/0007_purchasing.sql"),
    ),
    (
        "0008_shop_brand",
        include_str!("../../migrations/0008_shop_brand.sql"),
    ),
    (
        "0009_terminals",
        include_str!("../../migrations/0009_terminals.sql"),
    ),
];

pub fn latest_version() -> i64 {
    i64::try_from(MIGRATIONS.len()).unwrap_or(i64::MAX)
}

pub fn current_version(conn: &Connection) -> AppResult<i64> {
    Ok(conn.query_row("PRAGMA user_version", [], |r| r.get(0))?)
}

/// Apply every pending migration, each in its own transaction.
pub fn migrate(conn: &mut Connection) -> AppResult<i64> {
    let current = current_version(conn)?;
    let latest = latest_version();
    if current > latest {
        return Err(AppError::Internal(format!(
            "database schema v{current} is newer than this app (v{latest}); please update AltPOS"
        )));
    }
    for (idx, (name, sql)) in MIGRATIONS.iter().enumerate() {
        let version = i64::try_from(idx + 1).unwrap_or(i64::MAX);
        if version <= current {
            continue;
        }
        let tx = conn.transaction()?;
        tx.execute_batch(sql)
            .map_err(|e| AppError::Internal(format!("migration {name} failed: {e}")))?;
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
    }
    current_version(conn)
}
