use chrono::Utc;
use tauri::State;

use crate::audit::{self, AuditEntry};
use crate::auth::Role;
use crate::error::{AppError, AppResult};
use crate::sales::{
    self, CartLineInput, CheckoutInput, DiscountApproval, HeldCart, PostedSale, Quote,
    RefundResult, SaleSummary, VoidResult,
};
use crate::shifts::{self, Shift};
use crate::state::AppState;

#[tauri::command]
pub fn shift_current(state: State<'_, AppState>) -> AppResult<Option<Shift>> {
    state.user()?;
    let conn = state.db()?;
    shifts::current(&conn)
}

#[tauri::command]
pub fn shift_summary(state: State<'_, AppState>) -> AppResult<Option<shifts::ShiftSummary>> {
    state.user()?;
    let conn = state.db()?;
    shifts::current_summary(&conn)
}

#[tauri::command]
pub fn cash_move(
    state: State<'_, AppState>,
    kind: String,
    amount: String,
    reason: String,
) -> AppResult<()> {
    let actor = state.user()?;
    let mut conn = state.db()?;
    state.require_license(&conn)?;
    shifts::cash_move(&mut conn, &actor, &kind, &amount, &reason, Utc::now())
}

#[tauri::command]
pub fn shift_close(
    state: State<'_, AppState>,
    counted_cash: String,
    denominations_json: Option<String>,
) -> AppResult<shifts::ShiftSummary> {
    let actor = state.user()?;
    let mut conn = state.db()?;
    shifts::close(
        &mut conn,
        &actor,
        &counted_cash,
        denominations_json,
        Utc::now(),
    )
}

#[tauri::command]
pub fn x_reading(state: State<'_, AppState>) -> AppResult<serde_json::Value> {
    let actor = state.user()?;
    let mut conn = state.db()?;
    shifts::x_reading(&mut conn, &actor, Utc::now())
}

#[tauri::command]
pub fn shift_open(state: State<'_, AppState>, opening_cash: String) -> AppResult<Shift> {
    let actor = state.user()?;
    let mut conn = state.db()?;
    state.require_license(&conn)?;
    shifts::open(&mut conn, &actor, &opening_cash, Utc::now())
}

/// Price the cart (and preview payment) without writing anything.
#[tauri::command]
pub fn checkout_quote(state: State<'_, AppState>, input: CheckoutInput) -> AppResult<Quote> {
    state.user()?;
    let conn = state.db()?;
    sales::quote(&conn, &input)
}

/// Whether removing/reducing a scanned line needs a manager for this user.
#[tauri::command]
pub fn cart_void_needs_approval(state: State<'_, AppState>) -> AppResult<bool> {
    let actor = state.user()?;
    let conn = state.db()?;
    sales::cashier_void_needs_approval(&conn, &actor)
}

/// Record lines removed/reduced before payment — one approval covers the batch
/// (e.g. cancelling the whole sale). `qty_milli` is the quantity removed.
#[tauri::command]
pub fn cart_void_lines(
    state: State<'_, AppState>,
    lines: Vec<CartLineInput>,
    token: Option<String>,
    reason: Option<String>,
) -> AppResult<()> {
    let actor = state.user()?;
    let mut conn = state.db()?;
    if lines.is_empty() {
        return Ok(());
    }
    let approver = if sales::cashier_void_needs_approval(&conn, &actor)? {
        let token = token.ok_or_else(|| AppError::Forbidden("Manager approval needed".into()))?;
        Some(state.overrides()?.consume(
            &token,
            "cart.void_line",
            &serde_json::json!({"lines": &lines}),
            Utc::now(),
        )?)
    } else {
        None
    };
    let tx = conn.transaction()?;
    for l in &lines {
        sales::audit_line_void(
            &tx,
            &actor,
            approver,
            l.product_id,
            l.qty_milli,
            reason.as_deref(),
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// Authorize a discount for the sale in progress. Cashiers need an override token;
/// the approval is then held server-side until the sale posts.
#[tauri::command]
pub fn cart_authorize_discount(
    state: State<'_, AppState>,
    discount: crate::pricing::DiscountInput,
    lines: Vec<sales::CartLineInput>,
    token: Option<String>,
) -> AppResult<()> {
    let actor = state.user()?;
    let kind = discount.kind();
    if actor.role >= Role::Manager {
        return Ok(());
    }
    let token = token.ok_or_else(|| AppError::Forbidden("Manager approval needed".into()))?;
    let conn = state.db()?;
    let now = Utc::now();
    let approver = state.overrides()?.consume(
        &token,
        "discount.apply",
        &serde_json::json!({"discount": &discount, "lines": &lines}),
        now,
    )?;
    audit::write(
        &conn,
        &AuditEntry {
            user_id: Some(actor.id),
            approved_by: Some(approver),
            action: "discount.approve",
            entity: Some("discount"),
            entity_id: Some(kind.to_owned()),
            after: Some(serde_json::json!({
                "discount": serde_json::to_value(&discount).map_err(|e| {
                AppError::Internal(format!("could not record approved discount: {e}"))
                })?,
                "lines": serde_json::to_value(&lines).map_err(|e| {
                    AppError::Internal(format!("could not record approved cart: {e}"))
                })?
            })),
            ..Default::default()
        },
    )?;
    *state.discount_approval()? = Some(DiscountApproval {
        approver_id: approver,
        discount,
        lines,
        at: now,
    });
    Ok(())
}

/// Drop any pending discount approval (discount removed or cart cleared).
#[tauri::command]
pub fn cart_clear_discount(state: State<'_, AppState>) -> AppResult<()> {
    state.user()?;
    *state.discount_approval()? = None;
    Ok(())
}

#[tauri::command]
pub fn checkout_post(state: State<'_, AppState>, input: CheckoutInput) -> AppResult<PostedSale> {
    let actor = state.user()?;
    let mut conn = state.db()?;
    state.require_license(&conn)?;
    let approval = state.discount_approval()?.clone();
    let mut posted = sales::post_sale(&mut conn, &actor, &input, approval.as_ref(), Utc::now())?;
    *state.discount_approval()? = None;
    let has_cash = posted
        .payments
        .iter()
        .any(|payment| payment.method == sales::PayMethod::Cash && payment.amount > 0);
    if has_cash {
        posted.drawer_kick_error = match crate::settings::get(&conn, "printer.kick_drawer") {
            Ok(Some(enabled)) if enabled == "true" => {
                let requested = audit::write(
                    &conn,
                    &AuditEntry {
                        user_id: Some(actor.id),
                        action: "drawer.kick_requested",
                        entity: Some("sales"),
                        entity_id: Some(posted.sale_id.to_string()),
                        ..Default::default()
                    },
                );
                match requested {
                    Ok(_) => match crate::printing::kick_drawer(&conn) {
                        Ok(()) => audit::write(
                            &conn,
                            &AuditEntry {
                                user_id: Some(actor.id),
                                action: "drawer.kick",
                                entity: Some("sales"),
                                entity_id: Some(posted.sale_id.to_string()),
                                ..Default::default()
                            },
                        )
                        .err()
                        .map(|e| e.to_string()),
                        Err(e) => {
                            let message = e.to_string();
                            let _ = audit::write(
                                &conn,
                                &AuditEntry {
                                    user_id: Some(actor.id),
                                    action: "drawer.kick_failed",
                                    entity: Some("sales"),
                                    entity_id: Some(posted.sale_id.to_string()),
                                    reason: Some(&message),
                                    ..Default::default()
                                },
                            );
                            Some(message)
                        }
                    },
                    Err(e) => Some(e.to_string()),
                }
            }
            Ok(_) => None,
            Err(e) => Some(e.to_string()),
        };
    }
    Ok(posted)
}

#[tauri::command]
pub fn sales_recent(state: State<'_, AppState>) -> AppResult<Vec<SaleSummary>> {
    state.user()?;
    let conn = state.db()?;
    sales::recent_sales(&conn, 100)
}

/// Full details and history of one posted record (read-only).
#[tauri::command]
pub fn sale_detail(state: State<'_, AppState>, sale_id: i64) -> AppResult<sales::SaleDetail> {
    state.user()?;
    let conn = state.db()?;
    sales::sale_detail(&conn, sale_id)
}

/// Void a posted sale. Cashiers need an override token for action "sale.void".
#[tauri::command]
pub fn sale_void(
    state: State<'_, AppState>,
    sale_id: i64,
    reason: String,
    token: Option<String>,
) -> AppResult<VoidResult> {
    let actor = state.user()?;
    let mut conn = state.db()?;
    state.require_license(&conn)?;
    let now = Utc::now();
    let approver = if actor.role >= Role::Manager {
        actor.id
    } else {
        let token = token.ok_or_else(|| AppError::Forbidden("Manager approval needed".into()))?;
        state.overrides()?.consume(
            &token,
            "sale.void",
            &serde_json::json!({"saleId": sale_id, "reason": reason}),
            now,
        )?
    };
    sales::void_sale(&mut conn, &actor, approver, sale_id, &reason, now)
}

/// Refund an entire posted sale. Managers approve directly; cashiers need an
/// action-scoped manager grant for `sale.refund`.
#[tauri::command]
pub fn sale_refund(
    state: State<'_, AppState>,
    sale_id: i64,
    reason: String,
    token: Option<String>,
) -> AppResult<RefundResult> {
    let actor = state.user()?;
    let mut conn = state.db()?;
    state.require_license(&conn)?;
    let now = Utc::now();
    let approver = if actor.role >= Role::Manager {
        actor.id
    } else {
        let token = token.ok_or_else(|| AppError::Forbidden("Manager approval needed".into()))?;
        state.overrides()?.consume(
            &token,
            "sale.refund",
            &serde_json::json!({"saleId": sale_id, "reason": reason}),
            now,
        )?
    };
    sales::refund_sale(&mut conn, &actor, approver, sale_id, &reason, now)
}

#[tauri::command]
pub fn held_list(state: State<'_, AppState>) -> AppResult<Vec<HeldCart>> {
    state.user()?;
    let conn = state.db()?;
    sales::list_held(&conn)
}

#[tauri::command]
pub fn held_save(
    state: State<'_, AppState>,
    label: String,
    lines: Vec<CartLineInput>,
) -> AppResult<i64> {
    let actor = state.user()?;
    let conn = state.db()?;
    state.require_license(&conn)?;
    sales::hold(&conn, &actor, &label, &lines, Utc::now())
}

#[tauri::command]
pub fn held_take(state: State<'_, AppState>, id: i64) -> AppResult<Vec<CartLineInput>> {
    state.user()?;
    let conn = state.db()?;
    sales::take_held(&conn, id)
}
