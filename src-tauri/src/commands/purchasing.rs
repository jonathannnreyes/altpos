use chrono::Utc;
use tauri::State;

use crate::auth::Role;
use crate::error::AppResult;
use crate::purchasing::{
    self, PoInput, PoSummary, PurchaseOrder, ReceiveInput, ReturnInput, SuggestedLine, Supplier,
    SupplierInput,
};
use crate::state::AppState;

#[tauri::command]
pub fn suppliers_list(
    state: State<'_, AppState>,
    include_inactive: Option<bool>,
) -> AppResult<Vec<Supplier>> {
    state.require(Role::Manager)?;
    let conn = state.db()?;
    purchasing::list_suppliers(&conn, include_inactive.unwrap_or(false))
}

#[tauri::command]
pub fn supplier_save(
    state: State<'_, AppState>,
    id: Option<i64>,
    input: SupplierInput,
) -> AppResult<Supplier> {
    let actor = state.require(Role::Manager)?;
    let mut conn = state.db()?;
    state.require_license(&conn)?;
    purchasing::save_supplier(&mut conn, &actor, id, &input, Utc::now())
}

#[tauri::command]
pub fn po_list(
    state: State<'_, AppState>,
    status: Option<String>,
    supplier_id: Option<i64>,
    query: Option<String>,
) -> AppResult<Vec<PoSummary>> {
    state.require(Role::Manager)?;
    let conn = state.db()?;
    purchasing::list_orders(&conn, status.as_deref(), supplier_id, query.as_deref())
}

#[tauri::command]
pub fn po_get(state: State<'_, AppState>, id: i64) -> AppResult<PurchaseOrder> {
    state.require(Role::Manager)?;
    let conn = state.db()?;
    purchasing::get_order(&conn, id)
}

#[tauri::command]
pub fn po_suggest_low_stock(state: State<'_, AppState>) -> AppResult<Vec<SuggestedLine>> {
    state.require(Role::Manager)?;
    let conn = state.db()?;
    purchasing::suggest_low_stock(&conn)
}

#[tauri::command]
pub fn po_create(state: State<'_, AppState>, input: PoInput) -> AppResult<PurchaseOrder> {
    let actor = state.require(Role::Manager)?;
    let mut conn = state.db()?;
    state.require_license(&conn)?;
    purchasing::create_order(&mut conn, &actor, &input, Utc::now())
}

#[tauri::command]
pub fn po_update(state: State<'_, AppState>, id: i64, input: PoInput) -> AppResult<PurchaseOrder> {
    let actor = state.require(Role::Manager)?;
    let mut conn = state.db()?;
    state.require_license(&conn)?;
    purchasing::update_draft(&mut conn, &actor, id, &input, Utc::now())
}

#[tauri::command]
pub fn po_delete(state: State<'_, AppState>, id: i64) -> AppResult<()> {
    let actor = state.require(Role::Manager)?;
    let mut conn = state.db()?;
    state.require_license(&conn)?;
    purchasing::delete_draft(&mut conn, &actor, id)
}

#[tauri::command]
pub fn po_mark_ordered(state: State<'_, AppState>, id: i64) -> AppResult<PurchaseOrder> {
    let actor = state.require(Role::Manager)?;
    let mut conn = state.db()?;
    state.require_license(&conn)?;
    purchasing::mark_ordered(&mut conn, &actor, id, Utc::now())
}

#[tauri::command]
pub fn po_receive(
    state: State<'_, AppState>,
    id: i64,
    input: ReceiveInput,
) -> AppResult<PurchaseOrder> {
    let actor = state.require(Role::Manager)?;
    let mut conn = state.db()?;
    state.require_license(&conn)?;
    purchasing::receive(&mut conn, &actor, id, &input, Utc::now())
}

#[tauri::command]
pub fn po_quick_receive(
    state: State<'_, AppState>,
    input: PoInput,
    supplier_doc_no: Option<String>,
) -> AppResult<PurchaseOrder> {
    let actor = state.require(Role::Manager)?;
    let mut conn = state.db()?;
    state.require_license(&conn)?;
    purchasing::quick_receive(
        &mut conn,
        &actor,
        &input,
        supplier_doc_no.as_deref(),
        Utc::now(),
    )
}

#[tauri::command]
pub fn po_cancel(state: State<'_, AppState>, id: i64, reason: String) -> AppResult<PurchaseOrder> {
    let actor = state.require(Role::Manager)?;
    let mut conn = state.db()?;
    state.require_license(&conn)?;
    purchasing::cancel(&mut conn, &actor, id, &reason, Utc::now())
}

#[tauri::command]
pub fn po_return(
    state: State<'_, AppState>,
    id: i64,
    input: ReturnInput,
) -> AppResult<PurchaseOrder> {
    let actor = state.require(Role::Manager)?;
    let mut conn = state.db()?;
    state.require_license(&conn)?;
    purchasing::return_to_supplier(&mut conn, &actor, id, &input, Utc::now())
}
