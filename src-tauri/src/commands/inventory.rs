use chrono::Utc;
use tauri::State;

use crate::auth::Role;
use crate::error::AppResult;
use crate::inventory::{
    self, AdjustInput, ExpiringAlert, LowStockAlert, ReceiveInput, StockLedgerEntry, StockMutation,
};
use crate::state::AppState;

#[tauri::command]
pub fn stock_receive(state: State<'_, AppState>, input: ReceiveInput) -> AppResult<StockMutation> {
    let actor = state.require(Role::Manager)?;
    let mut conn = state.db()?;
    state.require_license(&conn)?;
    inventory::receive(&mut conn, &actor, &input, Utc::now())
}

#[tauri::command]
pub fn stock_adjust(state: State<'_, AppState>, input: AdjustInput) -> AppResult<StockMutation> {
    let actor = state.require(Role::Manager)?;
    let mut conn = state.db()?;
    state.require_license(&conn)?;
    inventory::adjust(&mut conn, &actor, &input, Utc::now())
}

#[tauri::command]
pub fn stock_ledger(
    state: State<'_, AppState>,
    product_id: Option<i64>,
    limit: Option<i64>,
) -> AppResult<Vec<StockLedgerEntry>> {
    state.require(Role::Manager)?;
    let conn = state.db()?;
    inventory::ledger(&conn, product_id, limit.unwrap_or(300))
}

#[tauri::command]
pub fn alerts_low_stock(state: State<'_, AppState>) -> AppResult<Vec<LowStockAlert>> {
    state.require(Role::Manager)?;
    let conn = state.db()?;
    inventory::low_stock(&conn)
}

#[tauri::command]
pub fn alerts_expiring(
    state: State<'_, AppState>,
    days_ahead: Option<i64>,
) -> AppResult<Vec<ExpiringAlert>> {
    state.require(Role::Manager)?;
    let conn = state.db()?;
    inventory::expiring(&conn, days_ahead.unwrap_or(30), Utc::now())
}
