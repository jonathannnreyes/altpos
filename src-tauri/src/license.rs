//! Licensing: offline, signed keys tied to one PC (see `altpos-license-core`).
//!
//! - A new install runs as a **trial** for `TRIAL_DAYS` from its first start.
//! - A valid key for this PC makes it **licensed**, until the key's end date
//!   (if it has one).
//! - Otherwise AltPOS is **read-only**: no selling, shifts or stock/catalogue
//!   changes, but sign-in, reports, exports, backups, settings and closing an
//!   open shift still work, so the store's records are never held hostage.
//!
//! The trial starts at the first audit entry (hash-chained, so it can't be
//! quietly edited), and "now" is never earlier than the latest audit entry, so
//! turning the PC clock back doesn't extend a trial or an expired license.

use altpos_license_core as core;
use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::audit::{self, AuditEntry};
use crate::auth::{Role, SessionUser};
use crate::clock::{manila, now_iso, parse_iso};
use crate::error::{AppError, AppResult};
use crate::settings;

/// Public half of the seller's signing key (`npm run license -- pubkey`).
pub const PUBLIC_KEY: [u8; 32] = [
    0xd8, 0xb5, 0xa2, 0xcf, 0xd6, 0x2a, 0x6d, 0xa2, 0x4f, 0x60, 0x51, 0x3b, 0xc5, 0xa7, 0x1c, 0x7b,
    0xb9, 0x03, 0xf3, 0xc7, 0x36, 0xba, 0x54, 0x00, 0x22, 0xfa, 0x7b, 0xa1, 0x56, 0x7d, 0x82, 0xfd,
];

pub const TRIAL_DAYS: i64 = 14;
const KEY_SETTING: &str = "license.key";

pub type Machine = [u8; core::MACHINE_LEN];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LicenseState {
    Licensed,
    Trial,
    Expired,
    TrialOver,
    WrongMachine,
    Invalid,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LicenseStatus {
    pub state: LicenseState,
    pub read_only: bool,
    /// This PC's Machine ID, to send to the seller.
    pub machine_id: String,
    pub customer: Option<String>,
    pub license_no: Option<u32>,
    /// YYYY-MM-DD; `None` for lifetime licenses and trials.
    pub expires_on: Option<String>,
    /// Days left in the trial or before the license ends (0 = last day).
    pub days_left: Option<i64>,
    /// Trial end date (YYYY-MM-DD), during or after the trial.
    pub trial_ends_on: Option<String>,
}

/// This PC's fingerprint.
pub fn this_machine() -> Machine {
    core::machine_hash(&raw_machine_id())
}

#[cfg(windows)]
fn raw_machine_id() -> String {
    use winreg::RegKey;
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY};
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(
            r"SOFTWARE\Microsoft\Cryptography",
            KEY_READ | KEY_WOW64_64KEY,
        )
        .and_then(|k| k.get_value::<String, _>("MachineGuid"))
        .unwrap_or_else(|_| "unknown-windows-machine".to_owned())
}

#[cfg(not(windows))]
fn raw_machine_id() -> String {
    std::fs::read_to_string("/etc/machine-id").unwrap_or_else(|_| "dev-machine".to_owned())
}

fn audit_bound(conn: &Connection, newest: bool) -> AppResult<Option<DateTime<Utc>>> {
    let sql = if newest {
        "SELECT ts FROM audit_log ORDER BY id DESC LIMIT 1"
    } else {
        "SELECT ts FROM audit_log ORDER BY id ASC LIMIT 1"
    };
    let ts: Option<String> = conn.query_row(sql, [], |r| r.get(0)).optional()?;
    Ok(ts.as_deref().and_then(parse_iso))
}

fn manila_day(t: DateTime<Utc>) -> NaiveDate {
    t.with_timezone(&manila()).date_naive()
}

/// Status against a given public key (tests use their own keypair).
pub fn status_with(
    conn: &Connection,
    public: &core::Public,
    machine: &Machine,
    now: DateTime<Utc>,
) -> AppResult<LicenseStatus> {
    let effective_now = audit_bound(conn, true)?.map_or(now, |last| now.max(last));
    let today = manila_day(effective_now);
    let trial_start = audit_bound(conn, false)?.map_or(today, manila_day);
    let trial_end = trial_start + chrono::Days::new(u64::try_from(TRIAL_DAYS).unwrap_or(0));
    let trial_left = (trial_end - today).num_days() - 1;

    let mut status = LicenseStatus {
        state: LicenseState::Trial,
        read_only: false,
        machine_id: core::format_machine_id(machine),
        customer: None,
        license_no: None,
        expires_on: None,
        days_left: Some(trial_left),
        trial_ends_on: Some(trial_end.to_string()),
    };

    let key_problem = match settings::get(conn, KEY_SETTING)? {
        None => None,
        Some(text) => match core::verify(public, &text) {
            Err(_) => Some(LicenseState::Invalid),
            Ok(lic) => {
                status.customer = Some(lic.customer.clone());
                status.license_no = Some(lic.license_no);
                status.expires_on = lic.expires.map(|d| d.to_string());
                if lic.machine != *machine {
                    Some(LicenseState::WrongMachine)
                } else if lic.expires.is_some_and(|end| end < today) {
                    Some(LicenseState::Expired)
                } else {
                    status.state = LicenseState::Licensed;
                    status.days_left = lic.expires.map(|end| (end - today).num_days());
                    status.trial_ends_on = None;
                    return Ok(status);
                }
            }
        },
    };

    // No usable key: the trial applies while it lasts.
    if trial_left >= 0 {
        return Ok(status);
    }
    status.read_only = true;
    status.days_left = None;
    status.state = key_problem.unwrap_or(LicenseState::TrialOver);
    Ok(status)
}

pub fn status(
    conn: &Connection,
    machine: &Machine,
    now: DateTime<Utc>,
) -> AppResult<LicenseStatus> {
    status_with(conn, &production_key()?, machine, now)
}

fn production_key() -> AppResult<core::Public> {
    core::public_key(&PUBLIC_KEY).map_err(|e| AppError::Internal(e.to_string()))
}

/// The plain-language reason AltPOS is read-only.
pub fn read_only_reason(status: &LicenseStatus) -> String {
    let why = match status.state {
        LicenseState::Expired => format!(
            "the license expired on {}",
            status.expires_on.as_deref().unwrap_or("its end date")
        ),
        LicenseState::TrialOver => "the free trial has ended".to_owned(),
        LicenseState::WrongMachine => "the license key is for a different PC".to_owned(),
        LicenseState::Invalid => "the saved license key isn't valid".to_owned(),
        LicenseState::Licensed | LicenseState::Trial => "no valid license".to_owned(),
    };
    format!(
        "AltPOS is in read-only mode: {why}. Reports, backups and closing the shift still work. \
         The owner can enter a license key in Settings → License."
    )
}

/// Refuses store-changing actions while unlicensed.
pub fn require_active_with(
    conn: &Connection,
    public: &core::Public,
    machine: &Machine,
    now: DateTime<Utc>,
) -> AppResult<()> {
    let status = status_with(conn, public, machine, now)?;
    if status.read_only {
        return Err(AppError::Unlicensed(read_only_reason(&status)));
    }
    Ok(())
}

pub fn require_active(conn: &Connection, machine: &Machine) -> AppResult<()> {
    require_active_with(conn, &production_key()?, machine, Utc::now())
}

/// Checks a key for this PC and saves it (owner only, audited).
pub fn activate_with(
    conn: &mut Connection,
    actor: &SessionUser,
    public: &core::Public,
    machine: &Machine,
    key: &str,
    now: DateTime<Utc>,
) -> AppResult<LicenseStatus> {
    actor.require(Role::Owner)?;
    let key = key.trim();
    let lic =
        core::verify(public, key).map_err(|e| AppError::Validation(capitalize(&e.to_string())))?;
    if lic.machine != *machine {
        return Err(AppError::Validation(format!(
            "This key is for another PC (Machine ID {}). This PC's Machine ID is {}.",
            core::format_machine_id(&lic.machine),
            core::format_machine_id(machine)
        )));
    }
    let today = manila_day(audit_bound(conn, true)?.map_or(now, |last| now.max(last)));
    if let Some(end) = lic.expires.filter(|end| *end < today) {
        return Err(AppError::Validation(format!(
            "This key expired on {end}. Ask your AltPOS supplier for a renewal."
        )));
    }

    let tx = conn.transaction()?;
    let before = settings::get(&tx, KEY_SETTING)?;
    tx.execute(
        "INSERT INTO settings (key, value, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        params![KEY_SETTING, key, now_iso()],
    )?;
    audit::write(
        &tx,
        &AuditEntry {
            user_id: Some(actor.id),
            action: "license.activate",
            entity: Some("license"),
            entity_id: Some(lic.license_no.to_string()),
            before: before.map(|_| serde_json::json!({ "replacedKey": true })),
            after: Some(serde_json::json!({
                "licenseNo": lic.license_no,
                "customer": lic.customer,
                "expiresOn": lic.expires.map(|d| d.to_string()),
            })),
            ..Default::default()
        },
    )?;
    tx.commit()?;
    status_with(conn, public, machine, now)
}

pub fn activate(
    conn: &mut Connection,
    actor: &SessionUser,
    machine: &Machine,
    key: &str,
) -> AppResult<LicenseStatus> {
    activate_with(conn, actor, &production_key()?, machine, key, Utc::now())
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::tests::seed_users;
    use crate::db::open_in_memory;
    use rand_core::{OsRng, RngCore};

    struct Fx {
        conn: Connection,
        owner: SessionUser,
        secret: core::Secret,
        machine: Machine,
        start: DateTime<Utc>,
    }

    fn fx() -> AppResult<Fx> {
        let mut conn = open_in_memory()?;
        let owner = seed_users(&mut conn)?;
        // Test only: lift the append-only guard so entries can be back-dated.
        conn.execute("DROP TRIGGER trg_audit_log_no_update", [])?;
        let mut bytes = [0u8; 32];
        OsRng.fill_bytes(&mut bytes);
        // Entries written during a test (e.g. activation) use the real clock,
        // so dates are relative to now. The trial starts today.
        let start = Utc::now();
        conn.execute(
            "UPDATE audit_log SET ts = ?1",
            [crate::clock::to_iso(start)],
        )?;
        Ok(Fx {
            conn,
            owner,
            secret: core::signing_key(&bytes),
            machine: core::machine_hash("this-pc"),
            start,
        })
    }

    fn at(start: DateTime<Utc>, days: u64) -> DateTime<Utc> {
        start + chrono::Days::new(days)
    }

    fn key(f: &Fx, machine: Machine, expires: Option<NaiveDate>) -> AppResult<String> {
        let lic = core::License {
            license_no: 7,
            machine,
            issued: manila_day(f.start),
            expires,
            customer: "Test Store".into(),
        };
        core::issue(&f.secret, &lic).map_err(|e| AppError::Internal(e.to_string()))
    }

    fn st(f: &Fx, now: DateTime<Utc>) -> AppResult<LicenseStatus> {
        status_with(&f.conn, &f.secret.verifying_key(), &f.machine, now)
    }

    #[test]
    fn trial_runs_then_ends() -> AppResult<()> {
        let f = fx()?;
        let s = st(&f, at(f.start, 0))?;
        assert_eq!(s.state, LicenseState::Trial);
        assert_eq!(s.days_left, Some(TRIAL_DAYS - 1));
        assert!(!s.read_only);

        let last = st(&f, at(f.start, 13))?;
        assert_eq!((last.state, last.days_left), (LicenseState::Trial, Some(0)));

        let over = st(&f, at(f.start, 14))?;
        assert_eq!(over.state, LicenseState::TrialOver);
        assert!(over.read_only);
        let err = require_active_with(
            &f.conn,
            &f.secret.verifying_key(),
            &f.machine,
            at(f.start, 14),
        );
        assert!(matches!(err, Err(AppError::Unlicensed(msg)) if msg.contains("trial has ended")));
        Ok(())
    }

    #[test]
    fn lifetime_and_expiring_licenses() -> AppResult<()> {
        let mut f = fx()?;
        let public = f.secret.verifying_key();
        let lifetime = key(&f, f.machine, None)?;
        let s = activate_with(
            &mut f.conn,
            &f.owner,
            &public,
            &f.machine,
            &lifetime,
            at(f.start, 20),
        )?;
        assert_eq!(s.state, LicenseState::Licensed);
        assert_eq!(
            (s.customer.as_deref(), s.license_no),
            (Some("Test Store"), Some(7))
        );
        assert_eq!((s.expires_on.clone(), s.days_left), (None, None));
        assert!(!st(&f, at(f.start, 4000))?.read_only);

        let yearly = key(&f, f.machine, Some(manila_day(at(f.start, 40))))?;
        activate_with(
            &mut f.conn,
            &f.owner,
            &public,
            &f.machine,
            &yearly,
            at(f.start, 20),
        )?;
        let s = st(&f, at(f.start, 20))?;
        assert_eq!((s.state, s.days_left), (LicenseState::Licensed, Some(20)));
        let s = st(&f, at(f.start, 41))?;
        assert_eq!(s.state, LicenseState::Expired);
        assert!(s.read_only);
        Ok(())
    }

    #[test]
    fn activation_checks_machine_expiry_role_and_audits() -> AppResult<()> {
        let mut f = fx()?;
        let public = f.secret.verifying_key();

        let other = key(&f, core::machine_hash("other-pc"), None)?;
        let err = activate_with(
            &mut f.conn,
            &f.owner,
            &public,
            &f.machine,
            &other,
            at(f.start, 1),
        );
        assert!(matches!(err, Err(AppError::Validation(m)) if m.contains("another PC")));

        let stale = key(&f, f.machine, Some(manila_day(at(f.start, 4))))?;
        let err = activate_with(
            &mut f.conn,
            &f.owner,
            &public,
            &f.machine,
            &stale,
            at(f.start, 10),
        );
        assert!(matches!(err, Err(AppError::Validation(m)) if m.contains("expired")));

        let err = activate_with(
            &mut f.conn,
            &f.owner,
            &public,
            &f.machine,
            "ALTPOS1-XYZ",
            at(f.start, 1),
        );
        assert!(matches!(err, Err(AppError::Validation(_))));

        let manager = SessionUser {
            role: Role::Manager,
            ..f.owner.clone()
        };
        let good = key(&f, f.machine, None)?;
        let err = activate_with(
            &mut f.conn,
            &manager,
            &public,
            &f.machine,
            &good,
            at(f.start, 1),
        );
        assert!(matches!(err, Err(AppError::Forbidden(_))));
        assert_eq!(settings::get(&f.conn, KEY_SETTING)?, None);

        activate_with(
            &mut f.conn,
            &f.owner,
            &public,
            &f.machine,
            &good,
            at(f.start, 1),
        )?;
        let audited: String = f.conn.query_row(
            "SELECT after_json FROM audit_log WHERE action = 'license.activate'",
            [],
            |r| r.get(0),
        )?;
        assert!(audited.contains("\"licenseNo\":7"));
        // The generic settings command can't be used to plant a key.
        assert!(settings::set(&mut f.conn, &f.owner, KEY_SETTING, &good).is_err());
        Ok(())
    }

    #[test]
    fn restored_on_another_pc_or_bad_key_is_read_only_after_trial() -> AppResult<()> {
        let mut f = fx()?;
        let public = f.secret.verifying_key();
        let good = key(&f, f.machine, None)?;
        activate_with(
            &mut f.conn,
            &f.owner,
            &public,
            &f.machine,
            &good,
            at(f.start, 1),
        )?;

        let new_pc = core::machine_hash("new-pc");
        let s = status_with(&f.conn, &public, &new_pc, at(f.start, 30))?;
        assert_eq!(s.state, LicenseState::WrongMachine);
        assert!(s.read_only);
        // Still within the trial window, a wrong-machine key doesn't block.
        assert!(!status_with(&f.conn, &public, &new_pc, at(f.start, 2))?.read_only);

        f.conn.execute(
            "UPDATE settings SET value = 'garbage' WHERE key = ?1",
            [KEY_SETTING],
        )?;
        assert_eq!(st(&f, at(f.start, 30))?.state, LicenseState::Invalid);
        Ok(())
    }

    #[test]
    fn turning_the_clock_back_does_not_help() -> AppResult<()> {
        let f = fx()?;
        // Something was recorded on day 20 (after the trial)...
        audit::write(
            &f.conn,
            &AuditEntry {
                action: "app.start",
                ..Default::default()
            },
        )?;
        f.conn.execute(
            "UPDATE audit_log SET ts = ?1 WHERE id = (SELECT MAX(id) FROM audit_log)",
            [crate::clock::to_iso(at(f.start, 20))],
        )?;
        // ...then the PC clock is set back to day 3.
        assert_eq!(st(&f, at(f.start, 3))?.state, LicenseState::TrialOver);
        Ok(())
    }
}
