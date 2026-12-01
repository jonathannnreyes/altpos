use tauri::State;

use crate::auth::Role;
use crate::backups::{self, BackupInfo};
use crate::error::AppResult;
use crate::state::AppState;

#[tauri::command]
pub fn backup_create(state: State<'_, AppState>) -> AppResult<BackupInfo> {
    let actor = state.require(Role::Manager)?;
    let conn = state.db()?;
    crate::audit::write(
        &conn,
        &crate::audit::AuditEntry {
            user_id: Some(actor.id),
            action: "backup.create_requested",
            entity: Some("database"),
            ..Default::default()
        },
    )?;
    let backup = backups::create(&state.db_path, &conn)?;
    crate::audit::write(
        &conn,
        &crate::audit::AuditEntry {
            user_id: Some(actor.id),
            action: "backup.create",
            entity: Some("database"),
            entity_id: Some(backup.name.clone()),
            ..Default::default()
        },
    )?;
    Ok(backup)
}
#[tauri::command]
pub fn backup_list(state: State<'_, AppState>) -> AppResult<Vec<BackupInfo>> {
    state.require(Role::Manager)?;
    backups::list(&state.db_path)
}
#[tauri::command]
pub fn backup_restore(state: State<'_, AppState>, name: String) -> AppResult<()> {
    let actor = state.require(Role::Owner)?;
    let mut conn = state.db()?;
    crate::audit::write(
        &conn,
        &crate::audit::AuditEntry {
            user_id: Some(actor.id),
            action: "backup.restore_requested",
            entity: Some("database"),
            entity_id: Some(name.clone()),
            ..Default::default()
        },
    )?;
    // Always preserve the current database before replacing it, so a bad
    // operational restore can be reversed without manual WAL file handling.
    backups::create(&state.db_path, &conn)?;
    backups::restore(&state.db_path, &mut conn, &actor, &name)?;
    drop(conn);
    // Restore may replace account/role records; never keep a session from the
    // database that was just replaced.
    state.set_session(None)
}
