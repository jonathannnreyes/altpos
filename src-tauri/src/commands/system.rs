use std::collections::BTreeMap;

use serde::Serialize;
use tauri::State;

use crate::audit;
use crate::db::migrations;
use crate::error::AppResult;
use crate::license;
use crate::settings;
use crate::state::AppState;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: &'static str,
    pub version: &'static str,
    pub db_path: String,
    pub schema_version: i64,
    pub sqlite_version: &'static str,
    pub journal_mode: String,
}

#[tauri::command]
pub fn app_info(state: State<'_, AppState>) -> AppResult<AppInfo> {
    let conn = state.db()?;
    let journal_mode: String = conn.query_row("PRAGMA journal_mode", [], |r| r.get(0))?;
    Ok(AppInfo {
        name: "AltPOS",
        version: env!("CARGO_PKG_VERSION"),
        db_path: state.db_path.display().to_string(),
        schema_version: migrations::current_version(&conn)?,
        sqlite_version: rusqlite::version(),
        journal_mode,
    })
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthReport {
    pub db_ok: bool,
    pub integrity: String,
    pub audit_chain: audit::ChainStatus,
    pub inventory: crate::inventory::InventoryIntegrity,
}

#[tauri::command]
pub fn health_check(state: State<'_, AppState>) -> AppResult<HealthReport> {
    let conn = state.db()?;
    let integrity: String = conn.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
    let audit_chain = audit::verify_chain(&conn)?;
    let inventory = crate::inventory::verify_integrity(&conn)?;
    Ok(HealthReport {
        db_ok: integrity == "ok",
        integrity,
        audit_chain,
        inventory,
    })
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> AppResult<BTreeMap<String, String>> {
    let conn = state.db()?;
    settings::get_all(&conn)
}

#[tauri::command]
pub fn update_setting(state: State<'_, AppState>, key: String, value: String) -> AppResult<()> {
    // Per-key minimum role is enforced in `settings::set`.
    let actor = state.user()?;
    let mut conn = state.db()?;
    settings::set(&mut conn, &actor, &key, &value)
}

/// No sign-in needed: the login screen shows trial days, and the Machine ID isn't secret.
#[tauri::command]
pub fn license_status(state: State<'_, AppState>) -> AppResult<license::LicenseStatus> {
    let conn = state.db()?;
    license::status(&conn, &state.machine, chrono::Utc::now())
}

#[tauri::command]
pub fn license_activate(
    state: State<'_, AppState>,
    key: String,
) -> AppResult<license::LicenseStatus> {
    let actor = state.user()?;
    let mut conn = state.db()?;
    license::activate(&mut conn, &actor, &state.machine, &key)
}
