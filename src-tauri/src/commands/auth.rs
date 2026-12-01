use chrono::Utc;
use serde::Serialize;
use tauri::State;

use crate::auth::{self, OverrideGrant, Role, SessionUser};
use crate::error::AppResult;
use crate::recovery::{self, RecoveryResult, RecoveryStatus};
use crate::state::AppState;
use crate::users::{self, UserSummary};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthStatus {
    /// No users exist yet: show first-run owner setup.
    pub needs_setup: bool,
    pub user: Option<SessionUser>,
    /// Active users for the login screen tiles.
    pub users: Vec<UserSummary>,
}

#[tauri::command]
pub fn auth_status(state: State<'_, AppState>) -> AppResult<AuthStatus> {
    let conn = state.db()?;
    Ok(AuthStatus {
        needs_setup: auth::needs_setup(&conn)?,
        user: state.current_user()?,
        users: users::active(&conn, Role::Cashier, Utc::now())?,
    })
}

#[tauri::command]
pub fn auth_bootstrap(
    state: State<'_, AppState>,
    full_name: String,
    username: String,
    pin: String,
) -> AppResult<RecoveryResult> {
    let mut conn = state.db()?;
    let (user, recovery_code) =
        auth::bootstrap_owner(&mut conn, &full_name, &username, &pin, Utc::now())?;
    state.set_session(Some(user.clone()))?;
    Ok(RecoveryResult {
        user,
        recovery_code,
    })
}

/// Forgot-PIN flow for owners (no session required).
#[tauri::command]
pub fn auth_recover(
    state: State<'_, AppState>,
    owner_id: i64,
    code: String,
    new_pin: String,
) -> AppResult<RecoveryResult> {
    let mut conn = state.db()?;
    let res = recovery::recover(&mut conn, owner_id, &code, &new_pin, Utc::now())?;
    state.set_session(Some(res.user.clone()))?;
    Ok(res)
}

#[tauri::command]
pub fn recovery_status(state: State<'_, AppState>) -> AppResult<RecoveryStatus> {
    state.require(Role::Owner)?;
    let conn = state.db()?;
    recovery::status(&conn)
}

#[tauri::command]
pub fn recovery_regenerate(state: State<'_, AppState>, pin: String) -> AppResult<String> {
    let owner = state.require(Role::Owner)?;
    let mut conn = state.db()?;
    recovery::regenerate(&mut conn, &owner, &pin, Utc::now())
}

#[tauri::command]
pub fn auth_login(state: State<'_, AppState>, user_id: i64, pin: String) -> AppResult<SessionUser> {
    let conn = state.db()?;
    let user = auth::login(&conn, user_id, &pin, Utc::now())?;
    state.set_session(Some(user.clone()))?;
    Ok(user)
}

/// `reason`: "manual" (default) or "auto_lock".
#[tauri::command]
pub fn auth_logout(state: State<'_, AppState>, reason: Option<String>) -> AppResult<()> {
    let conn = state.db()?;
    if let Some(user) = state.current_user()? {
        let reason = match reason.as_deref() {
            Some("auto_lock") => "auto_lock",
            _ => "manual",
        };
        auth::logout(&conn, &user, reason)?;
    }
    state.set_session(None)
}

/// Managers/owners who can approve an override (for the approver picker).
#[tauri::command]
pub fn auth_approvers(state: State<'_, AppState>) -> AppResult<Vec<UserSummary>> {
    state.user()?;
    let conn = state.db()?;
    users::active(&conn, Role::Manager, Utc::now())
}

#[tauri::command]
pub fn auth_override(
    state: State<'_, AppState>,
    approver_id: i64,
    pin: String,
    action: String,
    scope: serde_json::Value,
    reason: Option<String>,
) -> AppResult<OverrideGrant> {
    let requester = state.user()?;
    let conn = state.db()?;
    let mut store = state.overrides()?;
    auth::grant_override(
        &conn,
        &mut store,
        &requester,
        approver_id,
        &pin,
        &action,
        &scope,
        reason.as_deref(),
        Utc::now(),
    )
}
