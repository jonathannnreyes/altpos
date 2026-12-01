//! SQLite access. Only Rust touches the database.

pub mod migrations;

use std::path::Path;
use std::time::Duration;

use rusqlite::Connection;

use crate::error::AppResult;

pub const DB_FILE_NAME: &str = "altpos.db";

/// Connection pragmas applied to every connection.
fn configure(conn: &Connection) -> AppResult<()> {
    conn.busy_timeout(Duration::from_secs(5))?;
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?; // safe with WAL
    Ok(())
}

/// Open (creating if needed) the on-disk database in WAL mode and migrate it.
pub fn open(path: &Path) -> AppResult<Connection> {
    let mut conn = Connection::open(path)?;
    let _mode: String = conn.query_row("PRAGMA journal_mode = WAL", [], |r| r.get(0))?;
    configure(&conn)?;
    migrations::migrate(&mut conn)?;
    Ok(conn)
}

/// Fresh, migrated in-memory database (tests).
#[cfg(test)]
pub fn open_in_memory() -> AppResult<Connection> {
    let mut conn = Connection::open_in_memory()?;
    configure(&conn)?;
    migrations::migrate(&mut conn)?;
    Ok(conn)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_fresh_db_to_latest() -> AppResult<()> {
        let conn = open_in_memory()?;
        assert_eq!(
            migrations::current_version(&conn)?,
            migrations::latest_version()
        );
        let roles: i64 = conn.query_row("SELECT COUNT(*) FROM roles", [], |r| r.get(0))?;
        assert_eq!(roles, 3);
        Ok(())
    }

    /// 0007 rebuilds stock_movements to allow SUPPLIER_RETURN; existing rows,
    /// ids and the append-only guard must survive.
    #[test]
    fn purchasing_migration_keeps_stock_history() -> AppResult<()> {
        let mut conn = Connection::open_in_memory()?;
        configure(&conn)?;
        for (i, (_, sql)) in migrations::MIGRATIONS.iter().take(6).enumerate() {
            conn.execute_batch(sql)?;
            conn.pragma_update(None, "user_version", i64::try_from(i + 1).unwrap_or(0))?;
        }
        conn.execute_batch(
            "INSERT INTO products (id, sku, name, price_centavos, created_at, updated_at)
               VALUES (7, 'X-1', 'Thing', 100, 't', 't');
             INSERT INTO stock_movements (id, product_id, kind, qty_delta_milli, created_at)
               VALUES (41, 7, 'OPENING', 5000, 't'), (42, 7, 'ADJUST', -1000, 't');",
        )?;
        migrations::migrate(&mut conn)?;
        let rows: Vec<(i64, String, i64)> = conn
            .prepare("SELECT id, kind, qty_delta_milli FROM stock_movements ORDER BY id")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .collect::<Result<_, _>>()?;
        assert_eq!(
            rows,
            vec![(41, "OPENING".into(), 5000), (42, "ADJUST".into(), -1000)]
        );
        conn.execute(
            "INSERT INTO stock_movements (product_id, kind, qty_delta_milli, created_at)
             VALUES (7, 'SUPPLIER_RETURN', -1000, 't')",
            [],
        )?;
        assert!(
            conn.execute("DELETE FROM stock_movements WHERE id = 41", [])
                .is_err()
        );
        Ok(())
    }

    /// 0009 (counters): a single-counter store upgrades with every open shift,
    /// held cart and grand total on Counter 1, and keeps numbering where it was.
    #[test]
    fn terminals_migration_keeps_single_counter_data() -> AppResult<()> {
        let mut conn = Connection::open_in_memory()?;
        configure(&conn)?;
        for (i, (_, sql)) in migrations::MIGRATIONS.iter().take(8).enumerate() {
            conn.execute_batch(sql)?;
            conn.pragma_update(None, "user_version", i64::try_from(i + 1).unwrap_or(0))?;
        }
        fixture(&conn)?;
        conn.execute_batch(
            "UPDATE accumulators SET grand_total_centavos = 100, accumulated_gross_centavos = 100;
             INSERT INTO held_carts (label, user_id, payload_json, created_at)
               VALUES ('Parked', 1, '[]', 'now');",
        )?;
        migrations::migrate(&mut conn)?;

        assert_eq!(crate::shifts::current(&conn)?.map(|s| s.id), Some(1));
        let held: i64 = conn.query_row("SELECT terminal_id FROM held_carts", [], |r| r.get(0))?;
        assert_eq!(held, 1);
        let gt: i64 = conn.query_row(
            "SELECT grand_total_centavos FROM accumulators WHERE id = 1",
            [],
            |r| r.get(0),
        )?;
        assert_eq!(gt, 100);
        // The rebuilt accumulators keep their guards.
        assert!(
            conn.execute("UPDATE accumulators SET grand_total_centavos = 0", [])
                .is_err()
        );
        assert!(conn.execute("DELETE FROM accumulators", []).is_err());
        // Counter 1 keeps its series: the next number follows SI-00000001.
        let next: i64 = conn.query_row(
            "SELECT last_seq FROM receipt_counters WHERE series = 'SALE'",
            [],
            |r| r.get(0),
        )?;
        assert_eq!(next, 1);
        Ok(())
    }

    #[test]
    fn migrate_is_idempotent() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        let v = migrations::migrate(&mut conn)?;
        assert_eq!(v, migrations::latest_version());
        Ok(())
    }

    #[test]
    fn on_disk_db_uses_wal_and_reopens() -> AppResult<()> {
        let dir = std::env::temp_dir().join(format!("altpos-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(DB_FILE_NAME);
        {
            let conn = open(&path)?;
            let mode: String = conn.query_row("PRAGMA journal_mode", [], |r| r.get(0))?;
            assert_eq!(mode, "wal");
        }
        {
            // Second launch: migrations already applied, must be a no-op.
            let conn = open(&path)?;
            assert_eq!(
                migrations::current_version(&conn)?,
                migrations::latest_version()
            );
        }
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    /// Minimal fixture: a user, an open shift and one posted sale.
    fn fixture(conn: &Connection) -> AppResult<()> {
        conn.execute_batch(
            "INSERT INTO users (id, username, full_name, role, pin_hash, created_at, updated_at)
               VALUES (1, 'owner', 'Owner', 'owner', 'x', 'now', 'now');
             INSERT INTO shifts (id, user_id, opened_at, opening_cash_centavos)
               VALUES (1, 1, 'now', 0);
             UPDATE receipt_counters SET last_seq = 1 WHERE series = 'SALE';
             INSERT INTO sales (kind, series, seq, doc_no, shift_id, user_id, posted_at,
                                business_date, gross_centavos, total_centavos)
               VALUES ('SALE', 'SALE', 1, 'SI-00000001', 1, 1, 'now', '2026-01-01', 100, 100);",
        )?;
        Ok(())
    }

    #[test]
    fn sales_are_immutable() -> AppResult<()> {
        let conn = open_in_memory()?;
        fixture(&conn)?;
        assert!(
            conn.execute("UPDATE sales SET total_centavos = 1", [])
                .is_err()
        );
        assert!(conn.execute("DELETE FROM sales", []).is_err());
        Ok(())
    }

    #[test]
    fn receipt_counter_cannot_skip_or_rewind() -> AppResult<()> {
        let conn = open_in_memory()?;
        let skip = "UPDATE receipt_counters SET last_seq = last_seq + 2 WHERE series = 'SALE'";
        assert!(conn.execute(skip, []).is_err());
        let step = "UPDATE receipt_counters SET last_seq = last_seq + 1 WHERE series = 'SALE'";
        conn.execute(step, [])?;
        let rewind = "UPDATE receipt_counters SET last_seq = 0 WHERE series = 'SALE'";
        assert!(conn.execute(rewind, []).is_err());
        assert!(conn.execute("DELETE FROM receipt_counters", []).is_err());
        Ok(())
    }

    #[test]
    fn sale_seq_must_match_counter() -> AppResult<()> {
        let conn = open_in_memory()?;
        fixture(&conn)?;
        // Counter is at 1; inserting seq 5 must fail.
        let res = conn.execute(
            "INSERT INTO sales (kind, series, seq, doc_no, shift_id, user_id, posted_at,
                                business_date, gross_centavos, total_centavos)
             VALUES ('SALE', 'SALE', 5, 'SI-00000005', 1, 1, 'now', '2026-01-01', 1, 1)",
            [],
        );
        assert!(res.is_err());
        Ok(())
    }

    #[test]
    fn accumulators_never_decrease() -> AppResult<()> {
        let conn = open_in_memory()?;
        conn.execute("UPDATE accumulators SET grand_total_centavos = 500", [])?;
        assert!(
            conn.execute("UPDATE accumulators SET grand_total_centavos = 499", [])
                .is_err()
        );
        assert!(conn.execute("DELETE FROM accumulators", []).is_err());
        Ok(())
    }

    #[test]
    fn only_one_open_shift() -> AppResult<()> {
        let conn = open_in_memory()?;
        fixture(&conn)?;
        let res = conn.execute(
            "INSERT INTO shifts (user_id, opened_at, opening_cash_centavos) VALUES (1, 'now', 0)",
            [],
        );
        assert!(res.is_err());
        Ok(())
    }
}
