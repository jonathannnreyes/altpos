//! Consistent SQLite backup and validated restore inside an app-owned folder.
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, backup::Backup};
use serde::Serialize;

use crate::audit::{self, AuditEntry};
use crate::auth::SessionUser;
use crate::db::migrations;
use crate::error::{AppError, AppResult};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupInfo {
    pub name: String,
    pub bytes: u64,
    pub modified: String,
}

/// File-name prefix for backups made by AltPOS.
pub const BACKUP_PREFIX: &str = "altpos-backup-";
/// Prefix of backups made before the rename from BitPOS; still listed and restorable.
pub const LEGACY_BACKUP_PREFIX: &str = "bitpos-";

pub fn backup_dir(db_path: &Path) -> AppResult<PathBuf> {
    let parent = db_path
        .parent()
        .ok_or_else(|| AppError::Internal("database directory unavailable".into()))?;
    Ok(parent.join("backups"))
}
/// Whether `name` is an app-managed backup file name (current or legacy prefix).
pub fn is_backup_name(name: &str) -> bool {
    (name.starts_with(BACKUP_PREFIX) || name.starts_with(LEGACY_BACKUP_PREFIX))
        && name.ends_with(".sqlite")
        && !name.contains(['/', '\\', ':'])
        && name.len() <= 80
}

/// The part of a backup name after its prefix (starts with the UTC timestamp).
fn stamp(name: &str) -> &str {
    name.strip_prefix(BACKUP_PREFIX)
        .or_else(|| name.strip_prefix(LEGACY_BACKUP_PREFIX))
        .unwrap_or(name)
}

/// Consistent, integrity-checked snapshot of `conn` into the backup folder.
pub fn create(db_path: &Path, conn: &Connection) -> AppResult<BackupInfo> {
    create_named(db_path, conn, "")
}

/// Like [`create`], with a suffix after the timestamp (e.g. `-pre-rename`).
pub fn create_named(db_path: &Path, conn: &Connection, suffix: &str) -> AppResult<BackupInfo> {
    let dir = backup_dir(db_path)?;
    std::fs::create_dir_all(&dir)?;
    let name = format!(
        "{BACKUP_PREFIX}{}{suffix}.sqlite",
        chrono::Utc::now().format("%Y%m%d-%H%M%S-%f")
    );
    let path = dir.join(&name);
    let mut target = Connection::open(&path)?;
    Backup::new(conn, &mut target)?.run_to_completion(5, Duration::from_millis(100), None)?;
    target.close().map_err(|(_, e)| e)?;
    let verify = Connection::open(&path)?;
    let check: String = verify.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    if check != "ok" {
        let _ = std::fs::remove_file(&path);
        return Err(AppError::Internal(format!(
            "backup integrity check failed: {check}"
        )));
    }
    let meta = std::fs::metadata(&path)?;
    Ok(BackupInfo {
        name,
        bytes: meta.len(),
        modified: chrono::Utc::now().to_rfc3339(),
    })
}

pub fn list(db_path: &Path) -> AppResult<Vec<BackupInfo>> {
    let dir = backup_dir(db_path)?;
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if !is_backup_name(&name) || !entry.file_type()?.is_file() {
            continue;
        }
        let meta = entry.metadata()?;
        out.push(BackupInfo {
            name,
            bytes: meta.len(),
            modified: meta
                .modified()
                .ok()
                .map(chrono::DateTime::<chrono::Utc>::from)
                .map(|x| x.to_rfc3339())
                .unwrap_or_default(),
        });
    }
    // Newest first by the timestamp in the name, so legacy BitPOS backups sort
    // among AltPOS ones by date rather than by prefix.
    out.sort_by(|a, b| stamp(&b.name).cmp(stamp(&a.name)));
    Ok(out)
}

pub fn restore(
    db_path: &Path,
    conn: &mut Connection,
    actor: &SessionUser,
    name: &str,
) -> AppResult<()> {
    if !is_backup_name(name) {
        return Err(AppError::Validation("Invalid backup name".into()));
    }
    let path = backup_dir(db_path)?.join(name);
    let metadata = std::fs::symlink_metadata(&path).map_err(|_| AppError::NotFound(name.into()))?;
    if !metadata.file_type().is_file() {
        return Err(AppError::NotFound(name.into()));
    }
    let source = Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let check: String = source.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    if check != "ok" {
        return Err(AppError::Validation(
            "Backup failed SQLite integrity check".into(),
        ));
    }
    let version = migrations::current_version(&source)?;
    if version > migrations::latest_version() {
        return Err(AppError::Validation(
            "Backup was created by a newer AltPOS version".into(),
        ));
    }
    audit::verify_chain(&source).and_then(|s| {
        if s.ok {
            Ok(s)
        } else {
            Err(AppError::Validation("Backup audit chain is invalid".into()))
        }
    })?;
    // Keep an in-memory SQLite snapshot for immediate rollback if copying,
    // migration, or the post-restore audit append fails.
    let mut rollback = Connection::open_in_memory()?;
    Backup::new(conn, &mut rollback)?.run_to_completion(5, Duration::from_millis(100), None)?;
    let result = (|| {
        Backup::new(&source, conn)?.run_to_completion(5, Duration::from_millis(100), None)?;
        migrations::migrate(conn)?;
        let restored_actor: Option<i64> = conn
            .query_row(
                "SELECT id FROM users WHERE id=?1 AND is_active=1",
                [actor.id],
                |r| r.get(0),
            )
            .ok();
        audit::write(
            conn,
            &AuditEntry {
                user_id: restored_actor,
                action: "backup.restore",
                entity: Some("database"),
                entity_id: Some(name.to_owned()),
                ..Default::default()
            },
        )?;
        Ok(())
    })();
    if let Err(error) = result {
        if let Err(rollback_error) = Backup::new(&rollback, conn)
            .and_then(|backup| backup.run_to_completion(5, Duration::from_millis(100), None))
        {
            return Err(AppError::Internal(format!(
                "restore failed ({error}); rollback also failed ({rollback_error})"
            )));
        }
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::tests::seed_users;
    use crate::db::open_in_memory;
    use crate::settings;

    fn test_root() -> PathBuf {
        std::env::temp_dir().join(format!(
            "altpos-backup-test-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ))
    }

    fn clean(root: &Path) -> std::io::Result<()> {
        if root.exists() {
            for entry in std::fs::read_dir(root)? {
                let path = entry?.path();
                if path.is_dir() {
                    std::fs::remove_dir_all(path)?;
                } else {
                    std::fs::remove_file(path)?;
                }
            }
            std::fs::remove_dir(root)?;
        }
        Ok(())
    }

    #[test]
    fn backup_lists_and_restores_a_verified_database() -> AppResult<()> {
        let root = test_root();
        std::fs::create_dir_all(&root)?;
        let db_path = root.join("altpos.db");
        let result = (|| {
            let mut conn = open_in_memory()?;
            let owner = seed_users(&mut conn)?;
            settings::set(&mut conn, &owner, "theme.brand", "blue")?;
            let backup = create(&db_path, &conn)?;
            assert!(backup.bytes > 0);
            assert_eq!(list(&db_path)?[0].name, backup.name);

            settings::set(&mut conn, &owner, "theme.brand", "orange")?;
            restore(&db_path, &mut conn, &owner, &backup.name)?;
            assert_eq!(
                settings::get(&conn, "theme.brand")?.as_deref(),
                Some("blue")
            );
            assert!(audit::verify_chain(&conn)?.ok);
            Ok(())
        })();
        clean(&root)?;
        result
    }

    #[test]
    fn restore_rejects_path_traversal_without_changing_database() -> AppResult<()> {
        let root = test_root();
        std::fs::create_dir_all(&root)?;
        let db_path = root.join("altpos.db");
        let result = (|| {
            let mut conn = open_in_memory()?;
            let owner = seed_users(&mut conn)?;
            settings::set(&mut conn, &owner, "theme.brand", "orange")?;
            assert!(restore(&db_path, &mut conn, &owner, "..\\outside.sqlite").is_err());
            assert_eq!(
                settings::get(&conn, "theme.brand")?.as_deref(),
                Some("orange")
            );
            assert!(audit::verify_chain(&conn)?.ok);
            Ok(())
        })();
        clean(&root)?;
        result
    }

    #[test]
    fn restore_rolls_back_if_recording_restore_fails() -> AppResult<()> {
        let root = test_root();
        std::fs::create_dir_all(&root)?;
        let db_path = root.join("altpos.db");
        let result = (|| {
            let mut conn = open_in_memory()?;
            let owner = seed_users(&mut conn)?;
            settings::set(&mut conn, &owner, "theme.brand", "blue")?;
            let backup = create(&db_path, &conn)?;
            settings::set(&mut conn, &owner, "theme.brand", "orange")?;

            let backup_path = backup_dir(&db_path)?.join(&backup.name);
            let malicious = Connection::open(&backup_path)?;
            malicious.execute_batch(
                "CREATE TRIGGER reject_restore_audit BEFORE INSERT ON audit_log
                 BEGIN SELECT RAISE(ABORT, 'simulated audit failure'); END;",
            )?;
            drop(malicious);

            assert!(restore(&db_path, &mut conn, &owner, &backup.name).is_err());
            assert_eq!(
                settings::get(&conn, "theme.brand")?.as_deref(),
                Some("orange")
            );
            assert!(audit::verify_chain(&conn)?.ok);
            Ok(())
        })();
        clean(&root)?;
        result
    }
}
