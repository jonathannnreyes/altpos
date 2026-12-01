//! Owner PIN recovery codes.
//!
//! * 20 symbols from a 30-symbol alphabet without look-alikes (~98 bits),
//!   formatted `XXXXX-XXXXX-XXXXX-XXXXX`.
//! * Stored as an argon2id hash; plaintext is returned exactly once.
//! * Single active code; using it consumes it and issues a new one.
//! * Wrong attempts are throttled (5 → 15-minute lock) and audited.

use chrono::{DateTime, Duration, Utc};
use rand_core::{OsRng, RngCore};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::audit::{self, AuditEntry};
use crate::auth::{self, Role, SessionUser};
use crate::clock::{manila_time, parse_iso, to_iso};
use crate::error::{AppError, AppResult};

const ALPHABET: &[u8; 30] = b"ABCDEFGHJKMNPQRSTVWXYZ23456789";
const CODE_LEN: usize = 20;
const MAX_ATTEMPTS: i64 = 5;
const LOCK_MINUTES: i64 = 15;

/// New random code, formatted in groups of five.
fn new_code() -> String {
    let mut out = String::with_capacity(CODE_LEN + 3);
    let mut produced = 0;
    let mut buf = [0u8; 32];
    while produced < CODE_LEN {
        OsRng.fill_bytes(&mut buf);
        for &b in &buf {
            // Rejection sampling: 240 = 8 * 30 keeps the distribution uniform.
            if b >= 240 || produced == CODE_LEN {
                continue;
            }
            if produced > 0 && produced % 5 == 0 {
                out.push('-');
            }
            out.push(char::from(ALPHABET[usize::from(b % 30)]));
            produced += 1;
        }
    }
    out
}

/// Uppercase, drop separators/spaces. Hashing and verification use this form.
fn normalize(code: &str) -> String {
    code.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

/// Revoke any active code and create a new one. Returns the plaintext.
/// Call inside the caller's transaction.
pub fn generate(conn: &Connection, created_by: i64, now: DateTime<Utc>) -> AppResult<String> {
    let code = new_code();
    let hash = auth::hash_pin(&normalize(&code))?;
    let ts = to_iso(now);
    conn.execute(
        "UPDATE recovery_codes SET revoked_at = ?1 WHERE used_at IS NULL AND revoked_at IS NULL",
        [&ts],
    )?;
    conn.execute(
        "INSERT INTO recovery_codes (code_hash, created_at, created_by) VALUES (?1, ?2, ?3)",
        params![hash, ts, created_by],
    )?;
    audit::write(
        conn,
        &AuditEntry {
            user_id: Some(created_by),
            action: "auth.recovery_generated",
            entity: Some("recovery_codes"),
            entity_id: Some(conn.last_insert_rowid().to_string()),
            ..Default::default()
        },
    )?;
    Ok(code)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryStatus {
    pub active: bool,
    pub created_at: Option<String>,
}

pub fn status(conn: &Connection) -> AppResult<RecoveryStatus> {
    let created_at: Option<String> = conn
        .query_row(
            "SELECT created_at FROM recovery_codes WHERE used_at IS NULL AND revoked_at IS NULL",
            [],
            |r| r.get(0),
        )
        .optional()?;
    Ok(RecoveryStatus {
        active: created_at.is_some(),
        created_at,
    })
}

/// Owner re-confirms their PIN, then gets a fresh code (old one revoked).
pub fn regenerate(
    conn: &mut Connection,
    owner: &SessionUser,
    pin: &str,
    now: DateTime<Utc>,
) -> AppResult<String> {
    owner.require(Role::Owner)?;
    auth::check_pin(conn, owner.id, pin, now, "recovery_regenerate")?;
    let tx = conn.transaction()?;
    let code = generate(&tx, owner.id, now)?;
    tx.commit()?;
    Ok(code)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryResult {
    pub user: SessionUser,
    /// The replacement code — show once, the old one no longer works.
    pub recovery_code: String,
}

/// Reset an owner's PIN with the recovery code. Signs that owner in.
pub fn recover(
    conn: &mut Connection,
    owner_id: i64,
    code: &str,
    new_pin: &str,
    now: DateTime<Utc>,
) -> AppResult<RecoveryResult> {
    let (failed, locked_until): (i64, Option<String>) = conn.query_row(
        "SELECT failed_attempts, locked_until FROM recovery_state WHERE id = 1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if let Some(until) = locked_until.as_deref().and_then(parse_iso)
        && until > now
    {
        return Err(AppError::Locked(format!(
            "Too many wrong recovery codes. Try again after {}.",
            manila_time(until)
        )));
    }
    auth::validate_pin(new_pin)?;

    let owner = crate::users::get(conn, owner_id, now)?;
    if owner.role != Role::Owner || !owner.is_active {
        return Err(AppError::Forbidden(
            "Recovery codes can only reset an active owner's PIN".into(),
        ));
    }

    let active: Option<(i64, String)> = conn
        .query_row(
            "SELECT id, code_hash FROM recovery_codes WHERE used_at IS NULL AND revoked_at IS NULL",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let normalized = normalize(code);
    let matched = active
        .as_ref()
        .filter(|(_, hash)| normalized.len() == CODE_LEN && auth::verify_pin(hash, &normalized));

    let Some((code_id, _)) = matched else {
        // Record the failure outside any transaction so it sticks.
        let prior = if locked_until.is_some() { 0 } else { failed };
        let attempts = prior + 1;
        let lock = attempts >= MAX_ATTEMPTS;
        conn.execute(
            "UPDATE recovery_state SET failed_attempts = ?1, locked_until = ?2 WHERE id = 1",
            params![
                attempts,
                lock.then(|| to_iso(now + Duration::minutes(LOCK_MINUTES)))
            ],
        )?;
        audit::write(
            conn,
            &AuditEntry {
                user_id: Some(owner_id),
                action: "auth.recovery_failed",
                entity: Some("users"),
                entity_id: Some(owner_id.to_string()),
                after: Some(serde_json::json!({ "attempts": attempts, "locked": lock })),
                ..Default::default()
            },
        )?;
        return Err(if lock {
            AppError::Locked(format!(
                "Too many wrong recovery codes. Locked for {LOCK_MINUTES} minutes."
            ))
        } else {
            AppError::Auth("That recovery code isn't valid.".into())
        });
    };
    let code_id = *code_id;

    let hash = auth::hash_pin(new_pin)?;
    let ts = to_iso(now);
    let tx = conn.transaction()?;
    tx.execute(
        "UPDATE users SET pin_hash = ?1, failed_attempts = 0, locked_until = NULL,
                          last_login_at = ?2, updated_at = ?2 WHERE id = ?3",
        params![hash, ts, owner_id],
    )?;
    tx.execute(
        "UPDATE recovery_codes SET used_at = ?1, used_by = ?2 WHERE id = ?3",
        params![ts, owner_id, code_id],
    )?;
    tx.execute(
        "UPDATE recovery_state SET failed_attempts = 0, locked_until = NULL WHERE id = 1",
        [],
    )?;
    audit::write(
        &tx,
        &AuditEntry {
            user_id: Some(owner_id),
            action: "auth.recovery_used",
            entity: Some("users"),
            entity_id: Some(owner_id.to_string()),
            ..Default::default()
        },
    )?;
    let recovery_code = generate(&tx, owner_id, now)?;
    tx.commit()?;

    Ok(RecoveryResult {
        user: SessionUser {
            id: owner.id,
            username: owner.username,
            full_name: owner.full_name,
            role: owner.role,
        },
        recovery_code,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::tests::{seed_users, t0};
    use crate::auth::{bootstrap_owner, login};
    use crate::db::open_in_memory;

    #[test]
    fn code_format_and_normalization() {
        let c = new_code();
        assert_eq!(c.len(), 23);
        assert_eq!(c.matches('-').count(), 3);
        let n = normalize(&c);
        assert_eq!(n.len(), CODE_LEN);
        assert!(n.bytes().all(|b| ALPHABET.contains(&b)));
        assert_eq!(normalize(" ab-cd 12 "), "ABCD12");
        assert_ne!(new_code(), new_code());
    }

    #[test]
    fn bootstrap_issues_code_and_recovery_resets_pin() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        let (owner, code) = bootstrap_owner(&mut conn, "Olive", "olive", "2580", t0())?;
        assert!(status(&conn)?.active);

        // Lower-case and spaces are accepted.
        let typed = code.to_lowercase().replace('-', " ");
        let res = recover(&mut conn, owner.id, &typed, "9731", t0())?;
        assert_eq!(res.user.id, owner.id);
        assert_ne!(res.recovery_code, code);
        assert!(login(&conn, owner.id, "9731", t0()).is_ok());

        // The old code is spent; the new one works.
        assert!(recover(&mut conn, owner.id, &code, "8642", t0()).is_err());
        assert!(recover(&mut conn, owner.id, &res.recovery_code, "8642", t0()).is_ok());
        Ok(())
    }

    #[test]
    fn only_owners_and_throttled() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        seed_users(&mut conn)?;
        let owner = login(&conn, 1, "2580", t0())?;
        let code = regenerate(&mut conn, &owner, "2580", t0())?;

        // Can't reset a manager's PIN with the owner recovery code.
        assert!(matches!(
            recover(&mut conn, 2, &code, "9731", t0()),
            Err(AppError::Forbidden(_))
        ));

        for _ in 0..4 {
            assert!(matches!(
                recover(&mut conn, 1, "AAAAA-AAAAA-AAAAA-AAAAA", "9731", t0()),
                Err(AppError::Auth(_))
            ));
        }
        assert!(matches!(
            recover(&mut conn, 1, "AAAAA-AAAAA-AAAAA-AAAAA", "9731", t0()),
            Err(AppError::Locked(_))
        ));
        // Even the right code is refused while locked…
        assert!(matches!(
            recover(&mut conn, 1, &code, "9731", t0()),
            Err(AppError::Locked(_))
        ));
        // …and works after the window.
        let later = t0() + Duration::minutes(LOCK_MINUTES + 1);
        assert!(recover(&mut conn, 1, &code, "9731", later).is_ok());
        Ok(())
    }

    #[test]
    fn regenerate_needs_owner_pin() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        seed_users(&mut conn)?;
        let owner = login(&conn, 1, "2580", t0())?;
        let manager = login(&conn, 2, "1357", t0())?;
        assert!(regenerate(&mut conn, &manager, "1357", t0()).is_err());
        assert!(regenerate(&mut conn, &owner, "0000", t0()).is_err());
        let first = regenerate(&mut conn, &owner, "2580", t0())?;
        let second = regenerate(&mut conn, &owner, "2580", t0())?;
        // Regenerating revokes the previous code.
        assert!(recover(&mut conn, 1, &first, "9731", t0()).is_err());
        assert!(recover(&mut conn, 1, &second, "9731", t0()).is_ok());
        let codes_in_audit: i64 = conn.query_row(
            "SELECT COUNT(*) FROM audit_log WHERE COALESCE(after_json,'') LIKE ?1",
            [format!("%{}%", normalize(&second))],
            |r| r.get(0),
        )?;
        assert_eq!(codes_in_audit, 0);
        Ok(())
    }
}
