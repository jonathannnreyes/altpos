//! Authentication & authorization:
//! * argon2id PIN hashing (PHC strings in `users.pin_hash`)
//! * PIN login with attempt counting and temporary lockout
//! * roles (cashier < manager < owner)
//! * one-time, short-lived, action- and context-scoped manager override grants
//!
//! Every outcome that matters (login, failure, lockout, override) is audited.
//! PINs themselves are never logged.

use std::collections::HashMap;

use argon2::Argon2;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use chrono::{DateTime, Duration, Utc};
use rand_core::{OsRng, RngCore};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::audit::{self, AuditEntry};
use crate::clock::{manila_time, parse_iso, to_iso};
use crate::error::{AppError, AppResult};
use crate::settings;

// ---------------------------------------------------------------- roles

/// Declaration order defines privilege: Cashier < Manager < Owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Cashier,
    Manager,
    Owner,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Cashier => "cashier",
            Role::Manager => "manager",
            Role::Owner => "owner",
        }
    }

    pub fn parse(s: &str) -> AppResult<Self> {
        match s {
            "cashier" => Ok(Role::Cashier),
            "manager" => Ok(Role::Manager),
            "owner" => Ok(Role::Owner),
            other => Err(AppError::Internal(format!("unknown role {other:?}"))),
        }
    }
}

/// The signed-in user, held in memory by `AppState` (never persisted).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionUser {
    pub id: i64,
    pub username: String,
    pub full_name: String,
    pub role: Role,
}

impl SessionUser {
    pub fn require(&self, min: Role) -> AppResult<()> {
        if self.role >= min {
            Ok(())
        } else {
            Err(AppError::Forbidden(format!(
                "this action requires {} access",
                min.as_str()
            )))
        }
    }
}

// ---------------------------------------------------------------- PINs

pub const PIN_MIN_LEN: usize = 4;
pub const PIN_MAX_LEN: usize = 6;

/// 4–6 digits, not all the same digit, not a straight run (1234, 9876).
pub fn validate_pin(pin: &str) -> AppResult<()> {
    let d = pin.as_bytes();
    if !(PIN_MIN_LEN..=PIN_MAX_LEN).contains(&d.len()) || !d.iter().all(u8::is_ascii_digit) {
        return Err(AppError::Validation(format!(
            "PIN must be {PIN_MIN_LEN} to {PIN_MAX_LEN} digits"
        )));
    }
    if d.windows(2).all(|w| w[0] == w[1]) {
        return Err(AppError::Validation(
            "PIN can't be the same digit repeated".into(),
        ));
    }
    let ascending = d.windows(2).all(|w| w[1] == w[0] + 1);
    let descending = d.windows(2).all(|w| w[0] == w[1] + 1);
    if ascending || descending {
        return Err(AppError::Validation(
            "PIN can't be a simple sequence like 1234".into(),
        ));
    }
    Ok(())
}

pub fn hash_pin(pin: &str) -> AppResult<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(pin.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| AppError::Internal(format!("PIN hashing failed: {e}")))
}

pub fn verify_pin(hash: &str, pin: &str) -> bool {
    PasswordHash::new(hash).is_ok_and(|parsed| {
        Argon2::default()
            .verify_password(pin.as_bytes(), &parsed)
            .is_ok()
    })
}

// ---------------------------------------------------------------- lockout policy

struct Policy {
    max_attempts: i64,
    lockout_minutes: i64,
}

fn setting_i64(conn: &Connection, key: &str, default: i64) -> AppResult<i64> {
    Ok(settings::get(conn, key)?
        .and_then(|v| v.parse().ok())
        .unwrap_or(default))
}

fn policy(conn: &Connection) -> AppResult<Policy> {
    Ok(Policy {
        max_attempts: setting_i64(conn, "security.max_pin_attempts", 5)?.max(1),
        lockout_minutes: setting_i64(conn, "security.lockout_minutes", 5)?.max(1),
    })
}

struct AuthRow {
    user: SessionUser,
    pin_hash: String,
    is_active: bool,
    failed_attempts: i64,
    locked_until: Option<String>,
}

fn load(conn: &Connection, user_id: i64) -> AppResult<Option<AuthRow>> {
    let row = conn
        .query_row(
            "SELECT id, username, full_name, role, pin_hash, is_active, failed_attempts, locked_until
             FROM users WHERE id = ?1",
            [user_id],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, bool>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, Option<String>>(7)?,
                ))
            },
        )
        .optional()?;
    row.map(
        |(id, username, full_name, role, pin_hash, is_active, failed_attempts, locked_until)| {
            Ok(AuthRow {
                user: SessionUser {
                    id,
                    username,
                    full_name,
                    role: Role::parse(&role)?,
                },
                pin_hash,
                is_active,
                failed_attempts,
                locked_until,
            })
        },
    )
    .transpose()
}

/// Is the account currently locked at `now`?
pub fn is_locked(locked_until: Option<&str>, now: DateTime<Utc>) -> bool {
    locked_until.and_then(parse_iso).is_some_and(|t| t > now)
}

/// Verify `pin` for `user_id`, enforcing the lockout policy.
///
/// Failed attempts are written (and audited) immediately, so this must NOT be
/// called inside a transaction that is rolled back on error.
/// `purpose` names the audit action: `auth.<purpose>_failed`.
pub fn check_pin(
    conn: &Connection,
    user_id: i64,
    pin: &str,
    now: DateTime<Utc>,
    purpose: &str,
) -> AppResult<SessionUser> {
    let row = load(conn, user_id)?.ok_or_else(|| AppError::Auth("Unknown user".into()))?;
    if !row.is_active {
        return Err(AppError::Forbidden("This account is disabled".into()));
    }
    if let Some(until) = row.locked_until.as_deref().and_then(parse_iso)
        && until > now
    {
        return Err(AppError::Locked(format!(
            "Too many wrong PINs. Try again after {}.",
            manila_time(until)
        )));
    }

    if verify_pin(&row.pin_hash, pin) {
        if row.failed_attempts != 0 || row.locked_until.is_some() {
            conn.execute(
                "UPDATE users SET failed_attempts = 0, locked_until = NULL WHERE id = ?1",
                [user_id],
            )?;
        }
        return Ok(row.user);
    }

    let policy = policy(conn)?;
    // An expired lock starts a fresh count.
    let prior = if row.locked_until.is_some() {
        0
    } else {
        row.failed_attempts
    };
    let attempts = prior + 1;
    let locked = attempts >= policy.max_attempts;
    let locked_until = locked.then(|| to_iso(now + Duration::minutes(policy.lockout_minutes)));
    conn.execute(
        "UPDATE users SET failed_attempts = ?1, locked_until = ?2, updated_at = ?3 WHERE id = ?4",
        params![attempts, locked_until, to_iso(now), user_id],
    )?;
    audit::write(
        conn,
        &AuditEntry {
            user_id: Some(user_id),
            action: &format!("auth.{purpose}_failed"),
            entity: Some("users"),
            entity_id: Some(user_id.to_string()),
            after: Some(serde_json::json!({ "attempts": attempts, "locked": locked })),
            ..Default::default()
        },
    )?;

    if locked {
        Err(AppError::Locked(format!(
            "Too many wrong PINs. Account locked for {} minute(s).",
            policy.lockout_minutes
        )))
    } else {
        let left = policy.max_attempts - attempts;
        Err(AppError::Auth(format!(
            "Incorrect PIN. {left} attempt{} left.",
            if left == 1 { "" } else { "s" }
        )))
    }
}

// ---------------------------------------------------------------- login / logout

pub fn needs_setup(conn: &Connection) -> AppResult<bool> {
    let n: i64 = conn.query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0))?;
    Ok(n == 0)
}

pub fn login(
    conn: &Connection,
    user_id: i64,
    pin: &str,
    now: DateTime<Utc>,
) -> AppResult<SessionUser> {
    let user = check_pin(conn, user_id, pin, now, "login")?;
    conn.execute(
        "UPDATE users SET last_login_at = ?1 WHERE id = ?2",
        params![to_iso(now), user.id],
    )?;
    audit::write(
        conn,
        &AuditEntry {
            user_id: Some(user.id),
            action: "auth.login",
            entity: Some("users"),
            entity_id: Some(user.id.to_string()),
            ..Default::default()
        },
    )?;
    Ok(user)
}

pub fn logout(conn: &Connection, user: &SessionUser, reason: &str) -> AppResult<()> {
    audit::write(
        conn,
        &AuditEntry {
            user_id: Some(user.id),
            action: "auth.logout",
            entity: Some("users"),
            entity_id: Some(user.id.to_string()),
            reason: Some(reason),
            ..Default::default()
        },
    )?;
    Ok(())
}

/// First-run only: create the initial owner account. Returns the owner and
/// their first recovery code (plaintext, to be shown once).
pub fn bootstrap_owner(
    conn: &mut Connection,
    full_name: &str,
    username: &str,
    pin: &str,
    now: DateTime<Utc>,
) -> AppResult<(SessionUser, String)> {
    let tx = conn.transaction()?;
    if !needs_setup(&tx)? {
        return Err(AppError::Forbidden("AltPOS is already set up".into()));
    }
    let id = crate::users::insert(&tx, full_name, username, Role::Owner, pin, now)?;
    let user = load(&tx, id)?
        .ok_or_else(|| AppError::Internal("owner not created".into()))?
        .user;
    audit::write(
        &tx,
        &AuditEntry {
            user_id: Some(id),
            action: "auth.bootstrap",
            entity: Some("users"),
            entity_id: Some(id.to_string()),
            after: Some(serde_json::json!({ "username": user.username, "role": "owner" })),
            ..Default::default()
        },
    )?;
    tx.execute(
        "UPDATE users SET last_login_at = ?1 WHERE id = ?2",
        params![to_iso(now), id],
    )?;
    let code = crate::recovery::generate(&tx, id, now)?;
    tx.commit()?;
    Ok((user, code))
}

// ---------------------------------------------------------------- manager override

pub const OVERRIDE_TTL_SECS: i64 = 60;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverrideGrant {
    pub token: String,
    pub approver_id: i64,
    pub approver_name: String,
    pub action: String,
    pub expires_at: String,
}

struct PendingGrant {
    approver_id: i64,
    action: String,
    scope: String,
    expires_at: DateTime<Utc>,
}

/// In-memory, single-use approval tokens. Lost on restart by design.
#[derive(Default)]
pub struct OverrideStore {
    grants: HashMap<String, PendingGrant>,
}

impl OverrideStore {
    fn issue(
        &mut self,
        approver_id: i64,
        action: &str,
        scope: &serde_json::Value,
        now: DateTime<Utc>,
    ) -> (String, DateTime<Utc>) {
        self.grants.retain(|_, g| g.expires_at > now);
        let mut bytes = [0u8; 16];
        OsRng.fill_bytes(&mut bytes);
        let token = hex::encode(bytes);
        let expires_at = now + Duration::seconds(OVERRIDE_TTL_SECS);
        self.grants.insert(
            token.clone(),
            PendingGrant {
                approver_id,
                action: action.to_owned(),
                scope: scope.to_string(),
                expires_at,
            },
        );
        (token, expires_at)
    }

    /// Redeem a token for `action`. Returns the approver's user id.
    /// The token is removed whether or not it was valid.
    pub fn consume(
        &mut self,
        token: &str,
        action: &str,
        scope: &serde_json::Value,
        now: DateTime<Utc>,
    ) -> AppResult<i64> {
        let invalid = || AppError::Forbidden("Manager approval is missing or expired".into());
        let grant = self.grants.remove(token).ok_or_else(invalid)?;
        let requested_scope = scope.to_string();
        if grant.action != action || grant.scope != requested_scope || grant.expires_at <= now {
            return Err(invalid());
        }
        Ok(grant.approver_id)
    }

    pub fn clear(&mut self) {
        self.grants.clear();
    }
}

fn validate_action(action: &str) -> AppResult<()> {
    let ok = !action.is_empty()
        && action.len() <= 64
        && action
            .chars()
            .all(|c| c.is_ascii_lowercase() || c == '.' || c == '_');
    if ok {
        Ok(())
    } else {
        Err(AppError::Validation(format!("invalid action {action:?}")))
    }
}

/// A manager/owner approves `action` for the signed-in `requester` by PIN.
#[allow(clippy::too_many_arguments)]
pub fn grant_override(
    conn: &Connection,
    store: &mut OverrideStore,
    requester: &SessionUser,
    approver_id: i64,
    pin: &str,
    action: &str,
    scope: &serde_json::Value,
    reason: Option<&str>,
    now: DateTime<Utc>,
) -> AppResult<OverrideGrant> {
    validate_action(action)?;
    let approver = check_pin(conn, approver_id, pin, now, "override")?;
    if approver.role < Role::Manager {
        return Err(AppError::Forbidden(
            "Only a manager or owner can approve this".into(),
        ));
    }
    let (token, expires_at) = store.issue(approver.id, action, scope, now);
    audit::write(
        conn,
        &AuditEntry {
            user_id: Some(requester.id),
            approved_by: Some(approver.id),
            action: "auth.override_granted",
            entity: Some("override"),
            entity_id: Some(action.to_owned()),
            reason,
            ..Default::default()
        },
    )?;
    Ok(OverrideGrant {
        token,
        approver_id: approver.id,
        approver_name: approver.full_name,
        action: action.to_owned(),
        expires_at: to_iso(expires_at),
    })
}

// ---------------------------------------------------------------- tests

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::db::open_in_memory;

    pub(crate) fn t0() -> DateTime<Utc> {
        parse_iso("2026-03-01T01:00:00.000Z").unwrap_or_default()
    }

    /// Creates owner(1, PIN 2580), manager(2, 1357), cashier(3, 2468).
    pub(crate) fn seed_users(conn: &mut Connection) -> AppResult<SessionUser> {
        let (owner, _code) = bootstrap_owner(conn, "Olive Owner", "owner", "2580", t0())?;
        crate::users::insert(
            conn,
            "Mario Manager",
            "manager",
            Role::Manager,
            "1357",
            t0(),
        )?;
        crate::users::insert(conn, "Cara Cashier", "cashier", Role::Cashier, "2468", t0())?;
        Ok(owner)
    }

    fn count(conn: &Connection, action: &str) -> AppResult<i64> {
        Ok(conn.query_row(
            "SELECT COUNT(*) FROM audit_log WHERE action = ?1",
            [action],
            |r| r.get(0),
        )?)
    }

    #[test]
    fn pin_rules() {
        for ok in ["2580", "13579", "908172", "0012"] {
            assert!(validate_pin(ok).is_ok(), "{ok} should be valid");
        }
        for bad in [
            "", "123", "1234567", "12a4", "0000", "1234", "4321", "456789", " 2580",
        ] {
            assert!(validate_pin(bad).is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn hash_and_verify() -> AppResult<()> {
        let h = hash_pin("2580")?;
        assert!(h.starts_with("$argon2id$"));
        assert!(verify_pin(&h, "2580"));
        assert!(!verify_pin(&h, "2581"));
        assert!(!verify_pin("garbage", "2580"));
        // Salted: same PIN hashes differently.
        assert_ne!(h, hash_pin("2580")?);
        Ok(())
    }

    #[test]
    fn bootstrap_only_once() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        assert!(needs_setup(&conn)?);
        let (owner, _code) = bootstrap_owner(&mut conn, "Olive", "olive", "2580", t0())?;
        assert_eq!(owner.role, Role::Owner);
        assert!(!needs_setup(&conn)?);
        let again = bootstrap_owner(&mut conn, "Eve", "eve", "2580", t0());
        assert!(matches!(again, Err(AppError::Forbidden(_))));
        assert_eq!(count(&conn, "auth.bootstrap")?, 1);
        Ok(())
    }

    #[test]
    fn login_success_and_failure_are_audited() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        seed_users(&mut conn)?;
        let user = login(&conn, 3, "2468", t0())?;
        assert_eq!(user.username, "cashier");
        assert_eq!(count(&conn, "auth.login")?, 1);

        let err = login(&conn, 3, "9999", t0());
        assert!(matches!(err, Err(AppError::Auth(ref m)) if m.contains("4 attempts left")));
        assert_eq!(count(&conn, "auth.login_failed")?, 1);
        // No PIN material in the audit log.
        let leaked: i64 = conn.query_row(
            "SELECT COUNT(*) FROM audit_log WHERE COALESCE(after_json,'') LIKE '%9999%'
                OR COALESCE(after_json,'') LIKE '%2468%'",
            [],
            |r| r.get(0),
        )?;
        assert_eq!(leaked, 0);
        Ok(())
    }

    #[test]
    fn lockout_then_expiry() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        seed_users(&mut conn)?;
        for _ in 0..4 {
            assert!(matches!(
                login(&conn, 3, "1111", t0()),
                Err(AppError::Auth(_))
            ));
        }
        // 5th failure locks.
        assert!(matches!(
            login(&conn, 3, "1111", t0()),
            Err(AppError::Locked(_))
        ));
        // Even the right PIN is refused while locked.
        let during = t0() + Duration::minutes(4);
        assert!(matches!(
            login(&conn, 3, "2468", during),
            Err(AppError::Locked(_))
        ));
        // After the lockout window the right PIN works and the counter resets.
        let after = t0() + Duration::minutes(6);
        assert!(login(&conn, 3, "2468", after).is_ok());
        let (attempts, locked): (i64, Option<String>) = conn.query_row(
            "SELECT failed_attempts, locked_until FROM users WHERE id = 3",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        assert_eq!(attempts, 0);
        assert!(locked.is_none());
        Ok(())
    }

    #[test]
    fn disabled_user_cannot_login() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        seed_users(&mut conn)?;
        conn.execute("UPDATE users SET is_active = 0 WHERE id = 3", [])?;
        assert!(matches!(
            login(&conn, 3, "2468", t0()),
            Err(AppError::Forbidden(_))
        ));
        Ok(())
    }

    #[test]
    fn override_grant_and_consume() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        seed_users(&mut conn)?;
        let cashier = login(&conn, 3, "2468", t0())?;
        let mut store = OverrideStore::default();
        let scope = serde_json::Value::Null;

        // Cashier cannot approve, even with the right PIN.
        let by_cashier = grant_override(
            &conn,
            &mut store,
            &cashier,
            3,
            "2468",
            "sale.void",
            &scope,
            None,
            t0(),
        );
        assert!(matches!(by_cashier, Err(AppError::Forbidden(_))));

        // Wrong manager PIN counts as a failed attempt.
        let wrong = grant_override(
            &conn,
            &mut store,
            &cashier,
            2,
            "0000",
            "sale.void",
            &scope,
            None,
            t0(),
        );
        assert!(wrong.is_err());
        assert_eq!(count(&conn, "auth.override_failed")?, 1);

        let g = grant_override(
            &conn,
            &mut store,
            &cashier,
            2,
            "1357",
            "sale.void",
            &scope,
            Some("customer changed mind"),
            t0(),
        )?;
        assert_eq!(g.approver_id, 2);
        assert_eq!(count(&conn, "auth.override_granted")?, 1);

        // Wrong action burns the token.
        assert!(
            store
                .consume(&g.token, "discount.apply", &scope, t0())
                .is_err()
        );
        assert!(store.consume(&g.token, "sale.void", &scope, t0()).is_err());

        // Fresh token: single use, scoped, expires.
        let sale_scope = serde_json::json!({"saleId": 7, "reason": "customer changed mind"});
        let g2 = grant_override(
            &conn,
            &mut store,
            &cashier,
            1,
            "2580",
            "sale.void",
            &sale_scope,
            None,
            t0(),
        )?;
        assert!(
            store
                .consume(
                    &g2.token,
                    "sale.void",
                    &serde_json::json!({"saleId": 7, "reason": "different reason"}),
                    t0(),
                )
                .is_err()
        );
        assert!(
            store
                .consume(&g2.token, "sale.void", &sale_scope, t0())
                .is_err()
        );

        let g3 = grant_override(
            &conn,
            &mut store,
            &cashier,
            2,
            "1357",
            "sale.void",
            &sale_scope,
            None,
            t0(),
        )?;
        assert_eq!(store.consume(&g3.token, "sale.void", &sale_scope, t0())?, 2);

        let g4 = grant_override(
            &conn,
            &mut store,
            &cashier,
            2,
            "1357",
            "sale.void",
            &scope,
            None,
            t0(),
        )?;
        let late = t0() + Duration::seconds(OVERRIDE_TTL_SECS + 1);
        assert!(store.consume(&g4.token, "sale.void", &scope, late).is_err());
        Ok(())
    }

    #[test]
    fn role_ordering() {
        assert!(Role::Owner > Role::Manager && Role::Manager > Role::Cashier);
        let cashier = SessionUser {
            id: 1,
            username: "c".into(),
            full_name: "C".into(),
            role: Role::Cashier,
        };
        assert!(cashier.require(Role::Cashier).is_ok());
        assert!(cashier.require(Role::Manager).is_err());
    }
}
