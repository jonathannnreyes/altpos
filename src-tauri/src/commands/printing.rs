use rusqlite::OptionalExtension;
use tauri::State;

use crate::audit::{self, AuditEntry};
use crate::auth::Role;
use crate::error::AppResult;
use crate::printing::{self, PrinterInfo};
use crate::state::AppState;

#[tauri::command]
pub fn printers_list(state: State<'_, AppState>) -> AppResult<Vec<PrinterInfo>> {
    state.require(Role::Manager)?;
    printing::list_printers()
}

#[tauri::command]
pub fn print_test(state: State<'_, AppState>) -> AppResult<()> {
    let actor = state.require(Role::Manager)?;
    let conn = state.db()?;
    printing::print_test(&conn)?;
    audit::write(
        &conn,
        &AuditEntry {
            user_id: Some(actor.id),
            action: "printer.test_print",
            entity: Some("printer"),
            ..Default::default()
        },
    )
    .map(|_| ())
}

/// Show what printing this sale would produce, without printing or auditing.
#[tauri::command]
pub fn receipt_preview(
    state: State<'_, AppState>,
    sale_id: i64,
) -> AppResult<printing::ReceiptPreview> {
    state.user()?;
    let conn = state.db()?;
    printing::preview_receipt(&conn, sale_id)
}

#[tauri::command]
pub fn print_receipt(state: State<'_, AppState>, sale_id: i64) -> AppResult<()> {
    let actor = state.user()?;
    let conn = state.db()?;
    let doc_no: String = conn
        .query_row("SELECT doc_no FROM sales WHERE id = ?1", [sale_id], |r| {
            r.get(0)
        })
        .optional()?
        .ok_or_else(|| crate::error::AppError::NotFound(format!("sale {sale_id}")))?;
    let reprint = printing::is_reprint(&conn, sale_id)?;
    audit::write(
        &conn,
        &AuditEntry {
            user_id: Some(actor.id),
            action: "receipt.print_requested",
            entity: Some("sales"),
            entity_id: Some(sale_id.to_string()),
            after: Some(serde_json::json!({"docNo": doc_no, "reprint": reprint})),
            ..Default::default()
        },
    )?;
    if let Err(error) = printing::print_receipt(&conn, sale_id, reprint) {
        audit::write(
            &conn,
            &AuditEntry {
                user_id: Some(actor.id),
                action: "receipt.print_failed",
                entity: Some("sales"),
                entity_id: Some(sale_id.to_string()),
                reason: Some(&error.to_string()),
                ..Default::default()
            },
        )?;
        return Err(error);
    }
    audit::write(
        &conn,
        &AuditEntry {
            user_id: Some(actor.id),
            action: "receipt.printed",
            entity: Some("sales"),
            entity_id: Some(sale_id.to_string()),
            after: Some(serde_json::json!({"docNo": doc_no, "reprint": reprint})),
            ..Default::default()
        },
    )
    .map(|_| ())
}

#[tauri::command]
pub fn drawer_kick(state: State<'_, AppState>) -> AppResult<()> {
    let actor = state.user()?;
    let conn = state.db()?;
    audit::write(
        &conn,
        &AuditEntry {
            user_id: Some(actor.id),
            action: "drawer.kick_requested",
            entity: Some("printer"),
            ..Default::default()
        },
    )?;
    if let Err(error) = printing::kick_drawer(&conn) {
        audit::write(
            &conn,
            &AuditEntry {
                user_id: Some(actor.id),
                action: "drawer.kick_failed",
                entity: Some("printer"),
                reason: Some(&error.to_string()),
                ..Default::default()
            },
        )?;
        return Err(error);
    }
    audit::write(
        &conn,
        &AuditEntry {
            user_id: Some(actor.id),
            action: "drawer.kick",
            entity: Some("printer"),
            ..Default::default()
        },
    )
    .map(|_| ())
}
