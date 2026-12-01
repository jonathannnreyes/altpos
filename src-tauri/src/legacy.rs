//! One-time move of data from the app's former name, BitPOS.
//!
//! BitPOS kept its database at `%APPDATA%\ph.bitpos.app\bitpos.db`. AltPOS uses
//! `%APPDATA%\AltPOS\altpos.db`. On the first AltPOS start, if the new database
//! does not exist yet and an old one does, it is copied across:
//!
//! 1. the old database must pass `PRAGMA integrity_check` (otherwise nothing is
//!    written and startup reports the problem);
//! 2. a verified safety backup (`altpos-backup-<time>-pre-rename.sqlite`) is
//!    written to the new backups folder first;
//! 3. the database is copied with SQLite's online backup API to a temporary
//!    file, checked, then renamed into place, so an interrupted move never
//!    leaves a half-written `altpos.db` that would block a retry;
//! 4. existing BitPOS backups are copied (names unchanged) so they can still be
//!    listed and restored.
//!
//! The old folder is never modified or deleted, so it remains a fallback.

use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags, backup::Backup};
use serde::Serialize;

use crate::backups;
use crate::error::{AppError, AppResult};

/// Folder under the roaming app-data directory (`%APPDATA%`) that holds AltPOS data.
pub const APP_DIR_NAME: &str = "AltPOS";
/// BitPOS's former app-data folder (its Tauri identifier).
pub const LEGACY_DIR_NAME: &str = "ph.bitpos.app";
/// BitPOS's former database file name.
pub const LEGACY_DB_FILE_NAME: &str = "bitpos.db";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacyMigration {
    pub from: String,
    pub to: String,
    pub safety_backup: String,
    pub copied_backups: usize,
}

fn integrity(conn: &Connection) -> AppResult<()> {
    let check: String = conn.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    if check == "ok" {
        Ok(())
    } else {
        Err(AppError::Internal(format!(
            "integrity check failed: {check}"
        )))
    }
}

/// Copy a BitPOS database into place for AltPOS, if one exists and AltPOS has
/// no database yet. Returns what was moved, or `None` when there was nothing to do.
pub fn migrate_from_bitpos(
    legacy_dir: &Path,
    new_db_path: &Path,
) -> AppResult<Option<LegacyMigration>> {
    if new_db_path.exists() {
        return Ok(None);
    }
    let legacy_db = legacy_dir.join(LEGACY_DB_FILE_NAME);
    if !legacy_db.is_file() {
        return Ok(None);
    }
    let fail = |step: &str, e: AppError| {
        AppError::Internal(format!(
            "Could not move BitPOS data from {} ({step}): {e}. The old data was not changed.",
            legacy_db.display()
        ))
    };

    // Open without CREATE so a vanished file can never become an empty database.
    let source = Connection::open_with_flags(&legacy_db, OpenFlags::SQLITE_OPEN_READ_WRITE)
        .map_err(|e| fail("open", e.into()))?;
    source
        .busy_timeout(Duration::from_secs(5))
        .map_err(|e| fail("open", e.into()))?;
    integrity(&source).map_err(|e| fail("check", e))?;

    let new_dir = new_db_path
        .parent()
        .ok_or_else(|| AppError::Internal("database directory unavailable".into()))?;
    std::fs::create_dir_all(new_dir)?;

    // 1. Safety backup first.
    let safety = backups::create_named(new_db_path, &source, "-pre-rename")
        .map_err(|e| fail("safety backup", e))?;

    // 2. Copy to a temporary file, verify, then rename into place.
    let tmp: PathBuf = new_db_path.with_extension("db.migrating");
    if tmp.exists() {
        std::fs::remove_file(&tmp)?;
    }
    let copy = (|| -> AppResult<()> {
        let mut target = Connection::open(&tmp)?;
        Backup::new(&source, &mut target)?.run_to_completion(
            64,
            Duration::from_millis(50),
            None,
        )?;
        integrity(&target)?;
        target.close().map_err(|(_, e)| e)?;
        std::fs::rename(&tmp, new_db_path)?;
        Ok(())
    })();
    if let Err(e) = copy {
        let _ = std::fs::remove_file(&tmp);
        return Err(fail("copy", e));
    }

    // 3. Bring the old backups along so they stay restorable.
    let mut copied_backups = 0;
    let legacy_backups = legacy_dir.join("backups");
    if legacy_backups.is_dir() {
        let new_backups = backups::backup_dir(new_db_path)?;
        for entry in std::fs::read_dir(&legacy_backups)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if !backups::is_backup_name(&name) || !entry.file_type()?.is_file() {
                continue;
            }
            let target = new_backups.join(&name);
            if !target.exists() {
                std::fs::copy(entry.path(), &target)?;
                copied_backups += 1;
            }
        }
    }

    Ok(Some(LegacyMigration {
        from: legacy_db.display().to_string(),
        to: new_db_path.display().to_string(),
        safety_backup: safety.name,
        copied_backups,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::tests::seed_users;

    fn temp_root(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "altpos-legacy-{tag}-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ))
    }

    fn users(path: &Path) -> AppResult<i64> {
        let conn = Connection::open(path)?;
        Ok(conn.query_row("SELECT COUNT(*) FROM users", [], |r| r.get(0))?)
    }

    #[test]
    fn moves_bitpos_data_with_safety_backup_and_old_backups() -> AppResult<()> {
        let root = temp_root("move");
        let legacy = root.join(LEGACY_DIR_NAME);
        let new_db = root.join(APP_DIR_NAME).join(crate::db::DB_FILE_NAME);
        let result = (|| -> AppResult<()> {
            std::fs::create_dir_all(legacy.join("backups"))?;
            let legacy_db = legacy.join(LEGACY_DB_FILE_NAME);
            {
                let mut conn = crate::db::open(&legacy_db)?;
                seed_users(&mut conn)?;
                conn.execute(
                    &format!(
                        "VACUUM INTO '{}'",
                        legacy
                            .join("backups")
                            .join("bitpos-20260101-000000-000000.sqlite")
                            .display()
                    ),
                    [],
                )?;
            }
            let before = std::fs::read(&legacy_db)?;
            let expected_users = users(&legacy_db)?;

            let moved = migrate_from_bitpos(&legacy, &new_db)?
                .ok_or_else(|| AppError::Internal("expected a migration".into()))?;
            assert_eq!(moved.copied_backups, 1);
            assert!(moved.safety_backup.starts_with(backups::BACKUP_PREFIX));
            assert!(moved.safety_backup.ends_with("-pre-rename.sqlite"));

            // Same data, migrated schema and a valid audit chain at the new path.
            let conn = crate::db::open(&new_db)?;
            assert!(crate::audit::verify_chain(&conn)?.ok);
            drop(conn);
            assert_eq!(users(&new_db)?, expected_users);

            // Safety backup and the old backup are both listed.
            let listed: Vec<String> = backups::list(&new_db)?
                .into_iter()
                .map(|b| b.name)
                .collect();
            assert_eq!(listed.len(), 2);
            assert!(listed.contains(&moved.safety_backup));
            assert!(listed.contains(&"bitpos-20260101-000000-000000.sqlite".to_owned()));
            // Newest first: the safety backup was made now, the old one in 2026-01.
            assert_eq!(listed[0], moved.safety_backup);

            // No temporary file left; the old database is still in place and opens.
            assert!(!new_db.with_extension("db.migrating").exists());
            assert!(legacy_db.is_file());
            assert!(!before.is_empty());
            assert_eq!(users(&legacy_db)?, expected_users);

            // Runs once only.
            assert!(migrate_from_bitpos(&legacy, &new_db)?.is_none());
            Ok(())
        })();
        let _ = std::fs::remove_dir_all(&root);
        result
    }

    #[test]
    fn does_nothing_without_bitpos_data() -> AppResult<()> {
        let root = temp_root("none");
        let new_db = root.join(APP_DIR_NAME).join(crate::db::DB_FILE_NAME);
        let result = migrate_from_bitpos(&root.join(LEGACY_DIR_NAME), &new_db);
        let created = new_db.exists();
        let _ = std::fs::remove_dir_all(&root);
        assert!(result?.is_none());
        assert!(!created);
        Ok(())
    }

    #[test]
    fn corrupt_bitpos_database_is_left_alone_and_reported() -> AppResult<()> {
        let root = temp_root("corrupt");
        let legacy = root.join(LEGACY_DIR_NAME);
        let new_db = root.join(APP_DIR_NAME).join(crate::db::DB_FILE_NAME);
        std::fs::create_dir_all(&legacy)?;
        let legacy_db = legacy.join(LEGACY_DB_FILE_NAME);
        std::fs::write(
            &legacy_db,
            b"this is not a sqlite database at all, just text....",
        )?;
        let result = migrate_from_bitpos(&legacy, &new_db);
        let created = new_db.exists();
        let untouched = std::fs::read(&legacy_db)?;
        let _ = std::fs::remove_dir_all(&root);
        assert!(result.is_err());
        assert!(!created);
        assert_eq!(
            untouched,
            b"this is not a sqlite database at all, just text....".to_vec()
        );
        Ok(())
    }
}
