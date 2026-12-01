use chrono::Utc;
use tauri::State;

use crate::auth::Role;
use crate::data_io::{self, ExportFile, FileFormat, ImportKind, ImportResult};
use crate::error::AppResult;
use crate::state::AppState;

/// Checks a file and reports what importing it would do. Saves nothing.
#[tauri::command]
pub fn import_preview(
    state: State<'_, AppState>,
    kind: ImportKind,
    file_name: String,
    bytes: Vec<u8>,
) -> AppResult<ImportResult> {
    let actor = state.require(Role::Manager)?;
    let mut conn = state.db()?;
    data_io::preview(&mut conn, &actor, kind, &file_name, &bytes, Utc::now())
}

/// Imports the file, all or nothing.
#[tauri::command]
pub fn import_commit(
    state: State<'_, AppState>,
    kind: ImportKind,
    file_name: String,
    bytes: Vec<u8>,
) -> AppResult<ImportResult> {
    let actor = state.require(Role::Manager)?;
    let mut conn = state.db()?;
    state.require_license(&conn)?;
    data_io::commit(&mut conn, &actor, kind, &file_name, &bytes, Utc::now())
}

#[tauri::command]
pub fn import_template(
    state: State<'_, AppState>,
    kind: ImportKind,
    format: FileFormat,
) -> AppResult<ExportFile> {
    state.require(Role::Manager)?;
    data_io::template(kind, format)
}

#[tauri::command]
pub fn data_export(
    state: State<'_, AppState>,
    kind: ImportKind,
    format: FileFormat,
) -> AppResult<ExportFile> {
    let actor = state.require(Role::Manager)?;
    let conn = state.db()?;
    data_io::export(&conn, &actor, kind, format, Utc::now())
}
