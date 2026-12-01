//! User management. Permission rules:
//! * managers manage cashiers; only owners manage managers/owners
//! * nobody changes their own role or disables themselves
//! * there is always at least one active owner
//!
//! All changes are audited with before/after snapshots (never PINs).

use chrono::{DateTime, Utc};
use rusqlite::{Connection, ErrorCode, params};
use serde::{Deserialize, Serialize};

use crate::audit::{self, AuditEntry};
use crate::auth::{self, Role, SessionUser, is_locked};
use crate::clock::to_iso;
use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserSummary {
    pub id: i64,
    pub username: String,
    pub full_name: String,
    pub role: Role,
    pub is_active: bool,
    pub is_locked: bool,
    pub last_login_at: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewUser {
    pub full_name: String,
    pub username: String,
    pub role: Role,
    pub pin: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserPatch {
    pub full_name: String,
    pub role: Role,
    pub is_active: bool,
}

const SELECT: &str = "SELECT id, username, full_name, role, is_active, locked_until,
                             last_login_at, created_at FROM users";

fn read_rows(
    conn: &Connection,
    sql: &str,
    args: impl rusqlite::Params,
    now: DateTime<Utc>,
) -> AppResult<Vec<UserSummary>> {
    let mut stmt = conn.prepare(sql)?;
    let raw = stmt
        .query_map(args, |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, bool>(4)?,
                r.get::<_, Option<String>>(5)?,
                r.get::<_, Option<String>>(6)?,
                r.get::<_, String>(7)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    raw.into_iter()
        .map(
            |(
                id,
                username,
                full_name,
                role,
                is_active,
                locked_until,
                last_login_at,
                created_at,
            )| {
                Ok(UserSummary {
                    id,
                    username,
                    full_name,
                    role: Role::parse(&role)?,
                    is_active,
                    is_locked: is_locked(locked_until.as_deref(), now),
                    last_login_at,
                    created_at,
                })
            },
        )
        .collect()
}

/// All users (back office).
pub fn list(conn: &Connection, now: DateTime<Utc>) -> AppResult<Vec<UserSummary>> {
    read_rows(
        conn,
        &format!("{SELECT} ORDER BY is_active DESC, full_name COLLATE NOCASE"),
        [],
        now,
    )
}

/// Active users for the login screen, optionally only those at or above `min`.
pub fn active(conn: &Connection, min: Role, now: DateTime<Utc>) -> AppResult<Vec<UserSummary>> {
    Ok(read_rows(
        conn,
        &format!("{SELECT} WHERE is_active = 1 ORDER BY full_name COLLATE NOCASE"),
        [],
        now,
    )?
    .into_iter()
    .filter(|u| u.role >= min)
    .collect())
}

pub fn get(conn: &Connection, id: i64, now: DateTime<Utc>) -> AppResult<UserSummary> {
    read_rows(conn, &format!("{SELECT} WHERE id = ?1"), [id], now)?
        .into_iter()
        .next()
        .ok_or_else(|| AppError::NotFound(format!("user {id}")))
}

fn validate_username(raw: &str) -> AppResult<String> {
    let u = raw.trim().to_lowercase();
    let ok_chars = u
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'));
    if !(3..=32).contains(&u.len()) || !ok_chars {
        return Err(AppError::Validation(
            "Username must be 3–32 characters: letters, numbers, dot, dash or underscore".into(),
        ));
    }
    Ok(u)
}

fn validate_full_name(raw: &str) -> AppResult<String> {
    let n = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if n.is_empty() || n.chars().count() > 80 {
        return Err(AppError::Validation("Name must be 1–80 characters".into()));
    }
    Ok(n)
}

/// Insert a user row (validated, PIN hashed). No permission checks or audit:
/// callers own those.
pub(crate) fn insert(
    conn: &Connection,
    full_name: &str,
    username: &str,
    role: Role,
    pin: &str,
    now: DateTime<Utc>,
) -> AppResult<i64> {
    let full_name = validate_full_name(full_name)?;
    let username = validate_username(username)?;
    auth::validate_pin(pin)?;
    let hash = auth::hash_pin(pin)?;
    let ts = to_iso(now);
    let res = conn.execute(
        "INSERT INTO users (username, full_name, role, pin_hash, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
        params![username, full_name, role.as_str(), hash, ts],
    );
    match res {
        Ok(_) => Ok(conn.last_insert_rowid()),
        Err(rusqlite::Error::SqliteFailure(e, _)) if e.code == ErrorCode::ConstraintViolation => {
            Err(AppError::Validation(format!(
                "Username \"{username}\" is already taken"
            )))
        }
        Err(e) => Err(e.into()),
    }
}

/// Managers may manage cashiers; managing managers/owners requires an owner.
fn can_manage(actor: &SessionUser, target: Role) -> AppResult<()> {
    actor.require(Role::Manager)?;
    if target >= Role::Manager && actor.role != Role::Owner {
        return Err(AppError::Forbidden(
            "Only an owner can manage manager and owner accounts".into(),
        ));
    }
    Ok(())
}

fn snapshot(u: &UserSummary) -> serde_json::Value {
    serde_json::json!({
        "username": u.username,
        "fullName": u.full_name,
        "role": u.role,
        "isActive": u.is_active,
    })
}

fn active_owner_count(conn: &Connection) -> AppResult<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM users WHERE role = 'owner' AND is_active = 1",
        [],
        |r| r.get(0),
    )?)
}

pub fn create(
    conn: &mut Connection,
    actor: &SessionUser,
    input: &NewUser,
    now: DateTime<Utc>,
) -> AppResult<UserSummary> {
    can_manage(actor, input.role)?;
    let tx = conn.transaction()?;
    let id = insert(
        &tx,
        &input.full_name,
        &input.username,
        input.role,
        &input.pin,
        now,
    )?;
    let created = get(&tx, id, now)?;
    audit::write(
        &tx,
        &AuditEntry {
            user_id: Some(actor.id),
            action: "user.create",
            entity: Some("users"),
            entity_id: Some(id.to_string()),
            after: Some(snapshot(&created)),
            ..Default::default()
        },
    )?;
    tx.commit()?;
    Ok(created)
}

pub fn update(
    conn: &mut Connection,
    actor: &SessionUser,
    id: i64,
    patch: &UserPatch,
    now: DateTime<Utc>,
) -> AppResult<UserSummary> {
    let before = get(conn, id, now)?;
    can_manage(actor, before.role)?;
    can_manage(actor, patch.role)?;
    if id == actor.id && (patch.role != before.role || !patch.is_active) {
        return Err(AppError::Validation(
            "You can't change your own role or disable your own account".into(),
        ));
    }
    let losing_owner = before.role == Role::Owner
        && before.is_active
        && (patch.role != Role::Owner || !patch.is_active);
    if losing_owner && active_owner_count(conn)? <= 1 {
        return Err(AppError::Validation(
            "There must always be at least one active owner".into(),
        ));
    }
    let full_name = validate_full_name(&patch.full_name)?;

    let tx = conn.transaction()?;
    tx.execute(
        "UPDATE users SET full_name = ?1, role = ?2, is_active = ?3, updated_at = ?4 WHERE id = ?5",
        params![
            full_name,
            patch.role.as_str(),
            patch.is_active,
            to_iso(now),
            id
        ],
    )?;
    let after = get(&tx, id, now)?;
    audit::write(
        &tx,
        &AuditEntry {
            user_id: Some(actor.id),
            action: "user.update",
            entity: Some("users"),
            entity_id: Some(id.to_string()),
            before: Some(snapshot(&before)),
            after: Some(snapshot(&after)),
            ..Default::default()
        },
    )?;
    tx.commit()?;
    Ok(after)
}

/// Set a new PIN for someone else (also clears any lockout).
pub fn reset_pin(
    conn: &mut Connection,
    actor: &SessionUser,
    id: i64,
    new_pin: &str,
    now: DateTime<Utc>,
) -> AppResult<()> {
    if id == actor.id {
        return Err(AppError::Validation(
            "Use Change PIN for your own account".into(),
        ));
    }
    let target = get(conn, id, now)?;
    can_manage(actor, target.role)?;
    auth::validate_pin(new_pin)?;
    let hash = auth::hash_pin(new_pin)?;
    let tx = conn.transaction()?;
    tx.execute(
        "UPDATE users SET pin_hash = ?1, failed_attempts = 0, locked_until = NULL, updated_at = ?2
         WHERE id = ?3",
        params![hash, to_iso(now), id],
    )?;
    audit::write(
        &tx,
        &AuditEntry {
            user_id: Some(actor.id),
            action: "user.pin_reset",
            entity: Some("users"),
            entity_id: Some(id.to_string()),
            ..Default::default()
        },
    )?;
    tx.commit()?;
    Ok(())
}

pub fn unlock(
    conn: &mut Connection,
    actor: &SessionUser,
    id: i64,
    now: DateTime<Utc>,
) -> AppResult<()> {
    let target = get(conn, id, now)?;
    can_manage(actor, target.role)?;
    let tx = conn.transaction()?;
    tx.execute(
        "UPDATE users SET failed_attempts = 0, locked_until = NULL, updated_at = ?1 WHERE id = ?2",
        params![to_iso(now), id],
    )?;
    audit::write(
        &tx,
        &AuditEntry {
            user_id: Some(actor.id),
            action: "user.unlock",
            entity: Some("users"),
            entity_id: Some(id.to_string()),
            ..Default::default()
        },
    )?;
    tx.commit()?;
    Ok(())
}

/// Change your own PIN; the current PIN is verified (and counts toward lockout).
pub fn change_own_pin(
    conn: &mut Connection,
    actor: &SessionUser,
    current_pin: &str,
    new_pin: &str,
    now: DateTime<Utc>,
) -> AppResult<()> {
    auth::validate_pin(new_pin)?;
    if current_pin == new_pin {
        return Err(AppError::Validation(
            "New PIN must be different from the current one".into(),
        ));
    }
    // Outside any transaction so failed attempts persist.
    auth::check_pin(conn, actor.id, current_pin, now, "pin_change")?;
    let hash = auth::hash_pin(new_pin)?;
    let tx = conn.transaction()?;
    tx.execute(
        "UPDATE users SET pin_hash = ?1, updated_at = ?2 WHERE id = ?3",
        params![hash, to_iso(now), actor.id],
    )?;
    audit::write(
        &tx,
        &AuditEntry {
            user_id: Some(actor.id),
            action: "user.pin_change",
            entity: Some("users"),
            entity_id: Some(actor.id.to_string()),
            ..Default::default()
        },
    )?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::tests::{seed_users, t0};
    use crate::auth::{login, verify_pin};
    use crate::db::open_in_memory;

    fn session(conn: &Connection, id: i64, pin: &str) -> AppResult<SessionUser> {
        login(conn, id, pin, t0())
    }

    fn new_user(role: Role) -> NewUser {
        NewUser {
            full_name: "  New   Person ".into(),
            username: "New.Person".into(),
            role,
            pin: "8642".into(),
        }
    }

    #[test]
    fn create_normalizes_and_audits() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        let owner = seed_users(&mut conn)?;
        let u = create(&mut conn, &owner, &new_user(Role::Cashier), t0())?;
        assert_eq!(u.username, "new.person");
        assert_eq!(u.full_name, "New Person");
        let dup = create(&mut conn, &owner, &new_user(Role::Cashier), t0());
        assert!(matches!(dup, Err(AppError::Validation(ref m)) if m.contains("taken")));
        let audits: i64 = conn.query_row(
            "SELECT COUNT(*) FROM audit_log WHERE action = 'user.create'",
            [],
            |r| r.get(0),
        )?;
        assert_eq!(audits, 1);
        Ok(())
    }

    #[test]
    fn permission_matrix() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        seed_users(&mut conn)?;
        let manager = session(&conn, 2, "1357")?;
        let cashier = session(&conn, 3, "2468")?;

        // Cashier can't manage anyone.
        assert!(matches!(
            create(&mut conn, &cashier, &new_user(Role::Cashier), t0()),
            Err(AppError::Forbidden(_))
        ));
        // Manager can create cashiers but not managers/owners.
        assert!(create(&mut conn, &manager, &new_user(Role::Cashier), t0()).is_ok());
        let mut m = new_user(Role::Manager);
        m.username = "another".into();
        assert!(matches!(
            create(&mut conn, &manager, &m, t0()),
            Err(AppError::Forbidden(_))
        ));
        // Manager can't promote a cashier to manager or reset the owner's PIN.
        let promote = UserPatch {
            full_name: "Cara".into(),
            role: Role::Manager,
            is_active: true,
        };
        assert!(update(&mut conn, &manager, 3, &promote, t0()).is_err());
        assert!(reset_pin(&mut conn, &manager, 1, "9753", t0()).is_err());
        // Manager can reset a cashier PIN.
        reset_pin(&mut conn, &manager, 3, "9753", t0())?;
        assert!(session(&conn, 3, "9753").is_ok());
        Ok(())
    }

    #[test]
    fn self_and_last_owner_protection() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        let owner = seed_users(&mut conn)?;
        let demote_self = UserPatch {
            full_name: "Olive".into(),
            role: Role::Manager,
            is_active: true,
        };
        assert!(update(&mut conn, &owner, owner.id, &demote_self, t0()).is_err());

        // Second owner exists → first owner may be demoted by the second.
        let mut o2 = new_user(Role::Owner);
        o2.username = "owner2".into();
        let second = create(&mut conn, &owner, &o2, t0())?;
        let owner2 = session(&conn, second.id, "8642")?;
        update(&mut conn, &owner2, owner.id, &demote_self, t0())?;

        // Now owner2 is the only owner; the (now manager) Olive can't touch owners at all.
        let olive = session(&conn, owner.id, "2580")?;
        let disable = UserPatch {
            full_name: "New Person".into(),
            role: Role::Owner,
            is_active: false,
        };
        assert!(update(&mut conn, &olive, second.id, &disable, t0()).is_err());
        Ok(())
    }

    #[test]
    fn change_own_pin_requires_current() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        seed_users(&mut conn)?;
        let cashier = session(&conn, 3, "2468")?;
        assert!(change_own_pin(&mut conn, &cashier, "0000", "8642", t0()).is_err());
        assert!(change_own_pin(&mut conn, &cashier, "2468", "2468", t0()).is_err());
        change_own_pin(&mut conn, &cashier, "2468", "8642", t0())?;
        let hash: String =
            conn.query_row("SELECT pin_hash FROM users WHERE id = 3", [], |r| r.get(0))?;
        assert!(verify_pin(&hash, "8642"));
        Ok(())
    }

    #[test]
    fn unlock_clears_lockout() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        let owner = seed_users(&mut conn)?;
        for _ in 0..5 {
            let _ = login(&conn, 3, "1111", t0());
        }
        assert!(get(&conn, 3, t0())?.is_locked);
        unlock(&mut conn, &owner, 3, t0())?;
        assert!(!get(&conn, 3, t0())?.is_locked);
        assert!(session(&conn, 3, "2468").is_ok());
        Ok(())
    }
}
