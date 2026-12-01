use chrono::Utc;
use tauri::State;

use crate::auth::Role;
use crate::error::AppResult;
use crate::state::AppState;
use crate::users::{self, NewUser, UserPatch, UserSummary};

#[tauri::command]
pub fn users_list(state: State<'_, AppState>) -> AppResult<Vec<UserSummary>> {
    state.require(Role::Manager)?;
    let conn = state.db()?;
    users::list(&conn, Utc::now())
}

#[tauri::command]
pub fn users_create(state: State<'_, AppState>, input: NewUser) -> AppResult<UserSummary> {
    let actor = state.user()?;
    let mut conn = state.db()?;
    users::create(&mut conn, &actor, &input, Utc::now())
}

#[tauri::command]
pub fn users_update(
    state: State<'_, AppState>,
    id: i64,
    patch: UserPatch,
) -> AppResult<UserSummary> {
    let actor = state.user()?;
    let mut conn = state.db()?;
    users::update(&mut conn, &actor, id, &patch, Utc::now())
}

#[tauri::command]
pub fn users_reset_pin(state: State<'_, AppState>, id: i64, pin: String) -> AppResult<()> {
    let actor = state.user()?;
    let mut conn = state.db()?;
    users::reset_pin(&mut conn, &actor, id, &pin, Utc::now())
}

#[tauri::command]
pub fn users_unlock(state: State<'_, AppState>, id: i64) -> AppResult<()> {
    let actor = state.user()?;
    let mut conn = state.db()?;
    users::unlock(&mut conn, &actor, id, Utc::now())
}

#[tauri::command]
pub fn users_change_own_pin(
    state: State<'_, AppState>,
    current_pin: String,
    new_pin: String,
) -> AppResult<()> {
    let actor = state.user()?;
    let mut conn = state.db()?;
    users::change_own_pin(&mut conn, &actor, &current_pin, &new_pin, Utc::now())
}
