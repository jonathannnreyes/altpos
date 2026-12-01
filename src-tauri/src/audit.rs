//! Append-only audit log with a SHA-256 hash chain. Each entry's hash covers the
//! previous hash, so altering or deleting a row (e.g. with an external SQLite
//! editor that bypasses triggers) is detectable by `verify_chain`.

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::clock::now_iso;
use crate::error::AppResult;

pub const GENESIS_HASH: &str = "0000000000000000000000000000000000000000000000000000000000000000";

#[derive(Debug, Default)]
pub struct AuditEntry<'a> {
    pub user_id: Option<i64>,
    pub approved_by: Option<i64>,
    pub action: &'a str,
    pub entity: Option<&'a str>,
    pub entity_id: Option<String>,
    pub before: Option<serde_json::Value>,
    pub after: Option<serde_json::Value>,
    pub reason: Option<&'a str>,
}

/// Fields covered by the hash, in canonical order.
struct HashInput<'a> {
    prev: &'a str,
    ts: &'a str,
    user_id: Option<i64>,
    approved_by: Option<i64>,
    action: &'a str,
    entity: Option<&'a str>,
    entity_id: Option<&'a str>,
    before: Option<&'a str>,
    after: Option<&'a str>,
    reason: Option<&'a str>,
}

impl HashInput<'_> {
    fn digest(&self) -> String {
        let user = self.user_id.map(|v| v.to_string()).unwrap_or_default();
        let approver = self.approved_by.map(|v| v.to_string()).unwrap_or_default();
        let fields: [&str; 10] = [
            self.prev,
            self.ts,
            &user,
            &approver,
            self.action,
            self.entity.unwrap_or_default(),
            self.entity_id.unwrap_or_default(),
            self.before.unwrap_or_default(),
            self.after.unwrap_or_default(),
            self.reason.unwrap_or_default(),
        ];
        let mut h = Sha256::new();
        for f in fields {
            // Length-prefix each field so concatenations are unambiguous.
            h.update((f.len() as u64).to_le_bytes());
            h.update(f.as_bytes());
        }
        hex::encode(h.finalize())
    }
}

/// Append an audit entry. Call inside the same transaction as the change it describes.
pub fn write(conn: &Connection, e: &AuditEntry<'_>) -> AppResult<i64> {
    let prev: String = conn
        .query_row(
            "SELECT hash FROM audit_log ORDER BY id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or_else(|| GENESIS_HASH.to_owned());
    let ts = now_iso();
    let before = e.before.as_ref().map(serde_json::Value::to_string);
    let after = e.after.as_ref().map(serde_json::Value::to_string);
    let hash = HashInput {
        prev: &prev,
        ts: &ts,
        user_id: e.user_id,
        approved_by: e.approved_by,
        action: e.action,
        entity: e.entity,
        entity_id: e.entity_id.as_deref(),
        before: before.as_deref(),
        after: after.as_deref(),
        reason: e.reason,
    }
    .digest();
    conn.execute(
        "INSERT INTO audit_log (ts, user_id, approved_by, action, entity, entity_id,
                                before_json, after_json, reason, prev_hash, hash)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        params![
            ts,
            e.user_id,
            e.approved_by,
            e.action,
            e.entity,
            e.entity_id,
            before,
            after,
            e.reason,
            prev,
            hash
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChainStatus {
    pub entries: i64,
    pub ok: bool,
    pub first_bad_id: Option<i64>,
}

/// Recompute the hash chain from the start.
pub fn verify_chain(conn: &Connection) -> AppResult<ChainStatus> {
    let mut stmt = conn.prepare(
        "SELECT id, ts, user_id, approved_by, action, entity, entity_id,
                before_json, after_json, reason, prev_hash, hash
         FROM audit_log ORDER BY id",
    )?;
    let mut rows = stmt.query([])?;
    let mut expected_prev = GENESIS_HASH.to_owned();
    let mut entries = 0;
    while let Some(r) = rows.next()? {
        entries += 1;
        let id: i64 = r.get(0)?;
        let ts: String = r.get(1)?;
        let action: String = r.get(4)?;
        let entity: Option<String> = r.get(5)?;
        let entity_id: Option<String> = r.get(6)?;
        let before: Option<String> = r.get(7)?;
        let after: Option<String> = r.get(8)?;
        let reason: Option<String> = r.get(9)?;
        let prev: String = r.get(10)?;
        let stored: String = r.get(11)?;
        let recomputed = HashInput {
            prev: &prev,
            ts: &ts,
            user_id: r.get(2)?,
            approved_by: r.get(3)?,
            action: &action,
            entity: entity.as_deref(),
            entity_id: entity_id.as_deref(),
            before: before.as_deref(),
            after: after.as_deref(),
            reason: reason.as_deref(),
        }
        .digest();
        if prev != expected_prev || recomputed != stored {
            return Ok(ChainStatus {
                entries,
                ok: false,
                first_bad_id: Some(id),
            });
        }
        expected_prev = stored;
    }
    Ok(ChainStatus {
        entries,
        ok: true,
        first_bad_id: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;

    #[test]
    fn chain_verifies_and_rows_are_immutable() -> AppResult<()> {
        let conn = open_in_memory()?;
        for i in 0..3 {
            write(
                &conn,
                &AuditEntry {
                    action: "test.action",
                    entity: Some("settings"),
                    entity_id: Some(i.to_string()),
                    after: Some(serde_json::json!({ "i": i })),
                    ..Default::default()
                },
            )?;
        }
        let status = verify_chain(&conn)?;
        assert!(status.ok);
        assert_eq!(status.entries, 3);
        assert!(
            conn.execute("UPDATE audit_log SET reason = 'x'", [])
                .is_err()
        );
        assert!(conn.execute("DELETE FROM audit_log", []).is_err());
        Ok(())
    }

    #[test]
    fn tampering_is_detected() -> AppResult<()> {
        let conn = open_in_memory()?;
        write(
            &conn,
            &AuditEntry {
                action: "a",
                ..Default::default()
            },
        )?;
        write(
            &conn,
            &AuditEntry {
                action: "b",
                ..Default::default()
            },
        )?;
        // Simulate an external editor bypassing the triggers.
        conn.execute_batch(
            "DROP TRIGGER trg_audit_log_no_update;
             UPDATE audit_log SET action = 'tampered' WHERE id = 1;",
        )?;
        let status = verify_chain(&conn)?;
        assert!(!status.ok);
        assert_eq!(status.first_bad_id, Some(1));
        Ok(())
    }
}
