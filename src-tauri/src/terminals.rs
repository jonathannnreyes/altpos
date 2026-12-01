//! Terminals (counters). Terminal 1 is the main PC; every other counter talks
//! to it over the store LAN.
//!
//! Which terminal a call acts for is per-thread context: it defaults to 1
//! (the local app), and the network server sets it per request with [`with`].
//! Domain code reads it with [`current`] instead of taking it as a parameter,
//! so a counter's shift, invoice series and accumulator all follow from it.

use std::cell::Cell;

use chrono::{DateTime, Utc};
use rusqlite::{Connection, params};
use serde::Serialize;

use crate::clock::to_iso;
use crate::error::{AppError, AppResult};

/// The main PC. Existing single-counter data belongs to it.
pub const MAIN: i64 = 1;

thread_local! {
    static TERMINAL: Cell<i64> = const { Cell::new(MAIN) };
}

/// The terminal the current call acts for.
pub fn current() -> i64 {
    TERMINAL.with(Cell::get)
}

/// Run `f` as terminal `id`, restoring the previous terminal afterwards (even on panic).
pub fn with<R>(id: i64, f: impl FnOnce() -> R) -> R {
    struct Restore(i64);
    impl Drop for Restore {
        fn drop(&mut self) {
            TERMINAL.with(|t| t.set(self.0));
        }
    }
    let _restore = Restore(TERMINAL.with(|t| t.replace(id)));
    f()
}

/// Receipt-counter key for a document series: terminal 1 keeps the original
/// keys (SALE → SI-00000001); terminal N uses SALE-0N (→ SI-0N-00000001).
pub fn series_key(base: &str) -> String {
    match current() {
        MAIN => base.to_owned(),
        t => format!("{base}-{t:02}"),
    }
}

/// Series that each terminal numbers on its own: (key, prefix).
const SERIES: [(&str, &str); 3] = [("SALE", "SI"), ("VOID", "VD"), ("REFUND", "RF")];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Terminal {
    pub id: i64,
    pub name: String,
    pub paired: bool,
    pub revoked: bool,
}

/// Add a counter with its own invoice series and accumulator, in one transaction.
pub fn create(conn: &mut Connection, name: &str, now: DateTime<Utc>) -> AppResult<Terminal> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 40 {
        return Err(AppError::Validation(
            "Counter name is required (max 40 characters)".into(),
        ));
    }
    let ts = to_iso(now);
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO terminals (name, created_at) VALUES (?1, ?2)",
        params![name, ts],
    )?;
    let id = tx.last_insert_rowid();
    if id > 99 {
        return Err(AppError::Validation(
            "A store can have at most 99 counters".into(),
        ));
    }
    for (base, prefix) in SERIES {
        tx.execute(
            "INSERT INTO receipt_counters (series, prefix, last_seq) VALUES (?1, ?2, 0)",
            params![format!("{base}-{id:02}"), format!("{prefix}-{id:02}")],
        )?;
    }
    tx.execute(
        "INSERT INTO accumulators (id, updated_at) VALUES (?1, ?2)",
        params![id, ts],
    )?;
    tx.commit()?;
    Ok(Terminal {
        id,
        name: name.to_owned(),
        paired: false,
        revoked: false,
    })
}

pub fn list(conn: &Connection) -> AppResult<Vec<Terminal>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, token_hash IS NOT NULL, revoked_at IS NOT NULL FROM terminals ORDER BY id",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok(Terminal {
                id: r.get(0)?,
                name: r.get(1)?,
                paired: r.get(2)?,
                revoked: r.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::tests::t0;
    use crate::db::open_in_memory;

    #[test]
    fn with_sets_and_restores_the_terminal() {
        assert_eq!(current(), MAIN);
        assert_eq!(series_key("SALE"), "SALE");
        with(2, || {
            assert_eq!(current(), 2);
            assert_eq!(series_key("SALE"), "SALE-02");
        });
        assert_eq!(current(), MAIN);
        let _ = std::panic::catch_unwind(|| with(3, || panic!("boom")));
        assert_eq!(current(), MAIN);
    }

    #[test]
    fn create_adds_series_and_accumulator() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        let t = create(&mut conn, "Counter 2", t0())?;
        assert_eq!(t.id, 2);
        let prefixes: Vec<String> = conn
            .prepare(
                "SELECT prefix FROM receipt_counters WHERE series LIKE '%-02' ORDER BY series",
            )?
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        assert_eq!(prefixes, ["RF-02", "SI-02", "VD-02"]);
        let acc: i64 =
            conn.query_row("SELECT COUNT(*) FROM accumulators WHERE id = 2", [], |r| {
                r.get(0)
            })?;
        assert_eq!(acc, 1);
        assert_eq!(list(&conn)?.len(), 2);
        assert!(create(&mut conn, "  ", t0()).is_err());
        Ok(())
    }
}
