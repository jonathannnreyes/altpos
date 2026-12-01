//! Inventory receiving, count adjustments, stock ledger and stock alerts.
//!
//! On-hand totals live on products for fast checkout; every change is also an
//! append-only stock movement. Received lots are consumed FEFO during sales.

use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use crate::audit::{self, AuditEntry};
use crate::auth::{Role, SessionUser};
use crate::catalog;
use crate::clock::{manila_date, to_iso};
use crate::error::{AppError, AppResult};
use crate::money;
use crate::qty;

const MAX_STOCK_QTY: i64 = 10_000_000 * qty::MILLI;
const MAX_UNIT_COST: i64 = 100_000_000;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiveInput {
    pub product_id: i64,
    pub quantity: String,
    pub unit_cost: String,
    pub lot_no: Option<String>,
    pub expiry_date: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AdjustInput {
    pub product_id: i64,
    /// Physical count, not a delta.
    pub counted_quantity: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StockMutation {
    pub product_id: i64,
    pub product_name: String,
    pub previous_quantity_milli: i64,
    pub new_quantity_milli: i64,
    pub delta_milli: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StockLedgerEntry {
    pub id: i64,
    pub product_id: i64,
    pub product_name: String,
    pub sku: String,
    pub batch_id: Option<i64>,
    pub lot_no: Option<String>,
    pub expiry_date: Option<String>,
    pub kind: String,
    pub quantity_delta_milli: i64,
    pub unit_cost_centavos: i64,
    pub reason: Option<String>,
    pub reference_type: Option<String>,
    pub reference_id: Option<i64>,
    pub user_name: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LowStockAlert {
    pub product_id: i64,
    pub name: String,
    pub sku: String,
    pub unit: String,
    pub quantity_milli: i64,
    pub reorder_level_milli: i64,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExpiringAlert {
    pub batch_id: i64,
    pub product_id: i64,
    pub product_name: String,
    pub sku: String,
    pub lot_no: Option<String>,
    pub expiry_date: String,
    pub quantity_milli: i64,
    pub days_to_expiry: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InventoryIntegrity {
    pub ok: bool,
    pub product_mismatches: Vec<StockIntegrityMismatch>,
    pub batch_mismatches: Vec<BatchIntegrityMismatch>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StockIntegrityMismatch {
    pub product_id: i64,
    pub product_name: String,
    pub on_hand_milli: i64,
    pub ledger_milli: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchIntegrityMismatch {
    pub batch_id: i64,
    pub product_id: i64,
    pub product_name: String,
    pub remaining_milli: i64,
    pub ledger_milli: i64,
}

/// Reconcile product and batch balances against the append-only movement ledger.
pub fn verify_integrity(conn: &Connection) -> AppResult<InventoryIntegrity> {
    let mut products_stmt = conn.prepare(
        "SELECT p.id,p.name,p.stock_qty_milli,COALESCE(SUM(m.qty_delta_milli),0)
         FROM products p LEFT JOIN stock_movements m ON m.product_id=p.id
         WHERE p.track_stock=1 GROUP BY p.id
         HAVING p.stock_qty_milli<>COALESCE(SUM(m.qty_delta_milli),0)
         ORDER BY p.id",
    )?;
    let product_mismatches = products_stmt
        .query_map([], |r| {
            Ok(StockIntegrityMismatch {
                product_id: r.get(0)?,
                product_name: r.get(1)?,
                on_hand_milli: r.get(2)?,
                ledger_milli: r.get(3)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let mut batches_stmt = conn.prepare(
        "SELECT b.id,b.product_id,p.name,b.qty_remaining_milli,
           COALESCE(SUM(m.qty_delta_milli),0)
         FROM product_batches b JOIN products p ON p.id=b.product_id
         LEFT JOIN stock_movements m ON m.batch_id=b.id
         GROUP BY b.id
         HAVING b.qty_remaining_milli<>COALESCE(SUM(m.qty_delta_milli),0)
         ORDER BY b.id",
    )?;
    let batch_mismatches = batches_stmt
        .query_map([], |r| {
            Ok(BatchIntegrityMismatch {
                batch_id: r.get(0)?,
                product_id: r.get(1)?,
                product_name: r.get(2)?,
                remaining_milli: r.get(3)?,
                ledger_milli: r.get(4)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(InventoryIntegrity {
        ok: product_mismatches.is_empty() && batch_mismatches.is_empty(),
        product_mismatches,
        batch_mismatches,
    })
}

fn quantity(raw: &str) -> AppResult<i64> {
    let value = qty::parse_qty(raw, false)?;
    if value <= 0 || value > MAX_STOCK_QTY {
        return Err(AppError::Validation(
            "Quantity must be greater than zero and no more than 10,000,000".into(),
        ));
    }
    Ok(value)
}

fn validate_date(raw: Option<&str>) -> AppResult<Option<String>> {
    let Some(value) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let parsed = NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .map_err(|_| AppError::Validation("Expiry date must use YYYY-MM-DD".into()))?;
    if parsed.format("%Y-%m-%d").to_string() != value {
        return Err(AppError::Validation(
            "Expiry date must use YYYY-MM-DD".into(),
        ));
    }
    Ok(Some(value.to_owned()))
}

fn ensure_stock_product(conn: &Connection, id: i64) -> AppResult<catalog::Product> {
    let product = catalog::get_product(conn, id)?;
    if !product.track_stock {
        return Err(AppError::Validation(format!(
            "{} does not track stock",
            product.name
        )));
    }
    Ok(product)
}

#[allow(clippy::too_many_arguments)]
fn insert_movement(
    conn: &Connection,
    product_id: i64,
    batch_id: Option<i64>,
    kind: &str,
    delta: i64,
    unit_cost: i64,
    ref_type: &str,
    ref_id: Option<i64>,
    reason: Option<&str>,
    user_id: i64,
    at: &str,
) -> AppResult<()> {
    conn.execute(
        "INSERT INTO stock_movements (product_id, batch_id, kind, qty_delta_milli,
            unit_cost_centavos, ref_type, ref_id, reason, user_id, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            product_id, batch_id, kind, delta, unit_cost, ref_type, ref_id, reason, user_id, at
        ],
    )?;
    Ok(())
}

/// Validated receiving quantity (> 0).
pub(crate) fn parse_quantity(raw: &str) -> AppResult<i64> {
    quantity(raw)
}

/// Validated unit cost in centavos, from text like "12.50".
pub(crate) fn parse_unit_cost(raw: &str) -> AppResult<i64> {
    let cost = money::parse_php(raw)
        .map_err(|_| AppError::Validation("Unit cost must be an amount like 12.50".into()))?;
    if !(0..=MAX_UNIT_COST).contains(&cost) {
        return Err(AppError::Validation("Unit cost is out of range".into()));
    }
    Ok(cost)
}

/// Trimmed lot number (blank = none), at most 60 characters.
pub(crate) fn parse_lot(raw: Option<&str>) -> AppResult<Option<String>> {
    let lot = raw.map(str::trim).filter(|s| !s.is_empty());
    if lot.is_some_and(|s| s.chars().count() > 60) {
        return Err(AppError::Validation(
            "Lot number must be at most 60 characters".into(),
        ));
    }
    Ok(lot.map(str::to_owned))
}

/// YYYY-MM-DD expiry date (blank = none).
pub(crate) fn parse_expiry(raw: Option<&str>) -> AppResult<Option<String>> {
    validate_date(raw)
}

/// What adding stock did (see [`add_stock_in_tx`]).
pub(crate) struct Added {
    pub previous_qty: i64,
    pub new_qty: i64,
    pub batch_id: i64,
}

/// Adds received stock inside the caller's transaction: a new lot, the ledger
/// movement(s), the cached on-hand total, and the product's latest cost.
/// `kind` is `IN` (receiving) or `OPENING` (first stock load). `ref_id`
/// defaults to the new lot's id.
#[allow(clippy::too_many_arguments)]
pub(crate) fn add_stock_in_tx(
    tx: &Connection,
    user_id: i64,
    product_id: i64,
    amount: i64,
    cost: i64,
    lot: Option<&str>,
    expiry: Option<&str>,
    kind: &str,
    ref_type: &str,
    ref_id: Option<i64>,
    ts: &str,
) -> AppResult<Added> {
    let product = ensure_stock_product(tx, product_id)?;
    let new_qty = product
        .stock_qty_milli
        .checked_add(amount)
        .filter(|v| *v <= MAX_STOCK_QTY)
        .ok_or_else(|| {
            AppError::Validation(format!(
                "Stock of {} would exceed the supported limit",
                product.name
            ))
        })?;
    // A negative on-hand balance means prior oversold units are being filled by
    // this delivery. Keep only the remaining physical quantity in the lot.
    let batch_stock = amount.min(new_qty.max(0));
    tx.execute(
        "INSERT INTO product_batches (product_id, lot_no, expiry_date, qty_received_milli,
            qty_remaining_milli, unit_cost_centavos, received_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![product_id, lot, expiry, amount, batch_stock, cost, ts],
    )?;
    let batch_id = tx.last_insert_rowid();
    let ref_id = ref_id.or(Some(batch_id));
    tx.execute(
        "UPDATE products SET stock_qty_milli = ?1, cost_centavos = ?2, updated_at = ?3 WHERE id = ?4",
        params![new_qty, cost, ts, product_id],
    )?;
    if batch_stock > 0 {
        insert_movement(
            tx,
            product_id,
            Some(batch_id),
            kind,
            batch_stock,
            cost,
            ref_type,
            ref_id,
            lot,
            user_id,
            ts,
        )?;
    }
    if amount > batch_stock {
        insert_movement(
            tx,
            product_id,
            None,
            kind,
            amount - batch_stock,
            cost,
            ref_type,
            ref_id,
            Some("Filled prior negative stock"),
            user_id,
            ts,
        )?;
    }
    Ok(Added {
        previous_qty: product.stock_qty_milli,
        new_qty,
        batch_id,
    })
}

pub fn receive(
    conn: &mut Connection,
    actor: &SessionUser,
    input: &ReceiveInput,
    now: DateTime<Utc>,
) -> AppResult<StockMutation> {
    actor.require(Role::Manager)?;
    let amount = quantity(&input.quantity)?;
    let cost = parse_unit_cost(&input.unit_cost)?;
    let lot = parse_lot(input.lot_no.as_deref())?;
    let expiry = validate_date(input.expiry_date.as_deref())?;
    let ts = to_iso(now);
    let tx = conn.transaction()?;
    let added = add_stock_in_tx(
        &tx,
        actor.id,
        input.product_id,
        amount,
        cost,
        lot.as_deref(),
        expiry.as_deref(),
        "IN",
        "receiving",
        None,
        &ts,
    )?;
    let product = catalog::get_product(&tx, input.product_id)?;
    audit::write(
        &tx,
        &AuditEntry {
            user_id: Some(actor.id),
            action: "stock.receive",
            entity: Some("products"),
            entity_id: Some(input.product_id.to_string()),
            before: Some(serde_json::json!({ "quantityMilli": added.previous_qty })),
            after: Some(
                serde_json::json!({ "quantityMilli": added.new_qty, "receivedMilli": amount, "batchId": added.batch_id, "lotNo": lot, "expiryDate": expiry, "unitCostCentavos": cost }),
            ),
            ..Default::default()
        },
    )?;
    tx.commit()?;
    Ok(StockMutation {
        product_id: product.id,
        product_name: product.name,
        previous_quantity_milli: added.previous_qty,
        new_quantity_milli: added.new_qty,
        delta_milli: amount,
    })
}

/// Sends stock from one received lot back to the supplier, inside the
/// caller's transaction. Refuses more than the lot still holds.
#[allow(clippy::too_many_arguments)]
pub(crate) fn return_from_batch_in_tx(
    tx: &Connection,
    user_id: i64,
    product_id: i64,
    batch_id: i64,
    amount: i64,
    cost: i64,
    return_id: i64,
    reason: &str,
    ts: &str,
) -> AppResult<()> {
    let (remaining, name): (i64, String) = tx.query_row(
        "SELECT b.qty_remaining_milli, p.name FROM product_batches b
         JOIN products p ON p.id = b.product_id WHERE b.id = ?1 AND b.product_id = ?2",
        params![batch_id, product_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if amount > remaining {
        return Err(AppError::Validation(format!(
            "Only {} of {name} from that delivery is still in stock to return",
            qty::format_qty(remaining)
        )));
    }
    tx.execute(
        "UPDATE product_batches SET qty_remaining_milli = qty_remaining_milli - ?1 WHERE id = ?2",
        params![amount, batch_id],
    )?;
    tx.execute(
        "UPDATE products SET stock_qty_milli = stock_qty_milli - ?1, updated_at = ?2 WHERE id = ?3",
        params![amount, ts, product_id],
    )?;
    insert_movement(
        tx,
        product_id,
        Some(batch_id),
        "SUPPLIER_RETURN",
        -amount,
        cost,
        "supplier_return",
        Some(return_id),
        Some(reason),
        user_id,
        ts,
    )
}

/// Remove quantity from the oldest-dated lots first. Any balance is treated as
/// legacy/unbatched stock, such as opening stock loaded before receiving lots.
#[allow(clippy::too_many_arguments)]
fn consume_lots(
    conn: &Connection,
    product_id: i64,
    amount: i64,
    kind: &str,
    ref_type: &str,
    ref_id: Option<i64>,
    fallback_cost: i64,
    reason: Option<&str>,
    user_id: i64,
    at: &str,
) -> AppResult<()> {
    let mut stmt = conn.prepare(
        "SELECT id, qty_remaining_milli, unit_cost_centavos FROM product_batches
         WHERE product_id = ?1 AND qty_remaining_milli > 0
         ORDER BY CASE WHEN expiry_date IS NULL THEN 1 ELSE 0 END, expiry_date, received_at, id",
    )?;
    let lots = stmt
        .query_map([product_id], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);
    let mut remaining = amount;
    for (batch_id, available, cost) in lots {
        if remaining == 0 {
            break;
        }
        let used = remaining.min(available);
        conn.execute("UPDATE product_batches SET qty_remaining_milli = qty_remaining_milli - ?1 WHERE id = ?2", params![used, batch_id])?;
        insert_movement(
            conn,
            product_id,
            Some(batch_id),
            kind,
            -used,
            cost,
            ref_type,
            ref_id,
            reason,
            user_id,
            at,
        )?;
        remaining -= used;
    }
    if remaining > 0 {
        insert_movement(
            conn,
            product_id,
            None,
            kind,
            -remaining,
            fallback_cost,
            ref_type,
            ref_id,
            reason,
            user_id,
            at,
        )?;
    }
    Ok(())
}

/// Sale hook: allocate each tracked sale line against lots FEFO and write its
/// ledger movements. The caller updates product on-hand in the same transaction.
pub fn record_sale_stock(
    conn: &Connection,
    product_id: i64,
    amount: i64,
    unit_cost: i64,
    sale_id: i64,
    user_id: i64,
    at: &str,
) -> AppResult<()> {
    // Unit cost comes from the sale snapshot for unbatched opening inventory.
    consume_lots(
        conn,
        product_id,
        amount,
        "SALE",
        "sale",
        Some(sale_id),
        unit_cost,
        None,
        user_id,
        at,
    )
}

/// Reverse the exact batch allocations recorded for an earlier sale.
#[allow(clippy::too_many_arguments)]
pub fn restore_sale_stock(
    conn: &Connection,
    original_sale_id: i64,
    reversal_kind: &str,
    reversal_ref_type: &str,
    reversal_id: i64,
    reason: &str,
    user_id: i64,
    at: &str,
) -> AppResult<()> {
    let mut stmt = conn.prepare(
        "SELECT product_id, batch_id, qty_delta_milli, unit_cost_centavos
         FROM stock_movements WHERE kind = 'SALE' AND ref_type = 'sale' AND ref_id = ?1",
    )?;
    let rows = stmt
        .query_map([original_sale_id], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, Option<i64>>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    drop(stmt);
    for (product_id, batch_id, sold_delta, cost) in rows {
        let restored = sold_delta
            .checked_neg()
            .ok_or_else(|| AppError::Internal("invalid stock movement".into()))?;
        if let Some(batch) = batch_id {
            conn.execute("UPDATE product_batches SET qty_remaining_milli = qty_remaining_milli + ?1 WHERE id = ?2", params![restored, batch])?;
        }
        insert_movement(
            conn,
            product_id,
            batch_id,
            reversal_kind,
            restored,
            cost,
            reversal_ref_type,
            Some(reversal_id),
            Some(reason),
            user_id,
            at,
        )?;
        conn.execute(
            "UPDATE products SET stock_qty_milli = stock_qty_milli + ?1 WHERE id = ?2",
            params![restored, product_id],
        )?;
    }
    Ok(())
}

/// Sets a product's on-hand to a counted quantity inside the caller's
/// transaction (ADJUST movements; reductions come out of the oldest lots).
/// Returns the change; 0 means nothing was written.
pub(crate) fn set_count_in_tx(
    tx: &Connection,
    user_id: i64,
    product_id: i64,
    target: i64,
    reason: &str,
    ref_type: &str,
    ts: &str,
) -> AppResult<(i64, i64)> {
    if !(0..=MAX_STOCK_QTY).contains(&target) {
        return Err(AppError::Validation(
            "Counted stock must be between 0 and 10,000,000".into(),
        ));
    }
    let product = ensure_stock_product(tx, product_id)?;
    let delta = target
        .checked_sub(product.stock_qty_milli)
        .ok_or_else(|| AppError::Validation("Stock count is out of range".into()))?;
    if delta == 0 {
        return Ok((product.stock_qty_milli, 0));
    }
    if delta < 0 {
        let reduction = delta
            .checked_neg()
            .ok_or_else(|| AppError::Validation("Stock count is out of range".into()))?;
        consume_lots(
            tx,
            product.id,
            reduction,
            "ADJUST",
            ref_type,
            None,
            product.cost_centavos,
            Some(reason),
            user_id,
            ts,
        )?;
    } else {
        insert_movement(
            tx,
            product.id,
            None,
            "ADJUST",
            delta,
            product.cost_centavos,
            ref_type,
            None,
            Some(reason),
            user_id,
            ts,
        )?;
    }
    tx.execute(
        "UPDATE products SET stock_qty_milli = ?1, updated_at = ?2 WHERE id = ?3",
        params![target, ts, product.id],
    )?;
    Ok((product.stock_qty_milli, delta))
}

pub fn adjust(
    conn: &mut Connection,
    actor: &SessionUser,
    input: &AdjustInput,
    now: DateTime<Utc>,
) -> AppResult<StockMutation> {
    actor.require(Role::Manager)?;
    let reason = input.reason.trim();
    if !(3..=200).contains(&reason.chars().count()) {
        return Err(AppError::Validation(
            "Give a reason for the adjustment (3–200 characters)".into(),
        ));
    }
    let target = qty::parse_qty(&input.counted_quantity, false)?;
    if target > MAX_STOCK_QTY {
        return Err(AppError::Validation(
            "Counted stock exceeds the supported limit".into(),
        ));
    }
    let ts = to_iso(now);
    let tx = conn.transaction()?;
    let (previous, delta) = set_count_in_tx(
        &tx,
        actor.id,
        input.product_id,
        target,
        reason,
        "adjustment",
        &ts,
    )?;
    if delta == 0 {
        return Err(AppError::Validation(
            "Counted quantity matches current stock".into(),
        ));
    }
    let product = catalog::get_product(&tx, input.product_id)?;
    audit::write(
        &tx,
        &AuditEntry {
            user_id: Some(actor.id),
            action: "stock.adjust",
            entity: Some("products"),
            entity_id: Some(product.id.to_string()),
            reason: Some(reason),
            before: Some(serde_json::json!({ "quantityMilli": previous })),
            after: Some(serde_json::json!({ "quantityMilli": target, "deltaMilli": delta })),
            ..Default::default()
        },
    )?;
    tx.commit()?;
    Ok(StockMutation {
        product_id: product.id,
        product_name: product.name,
        previous_quantity_milli: previous,
        new_quantity_milli: target,
        delta_milli: delta,
    })
}

pub fn ledger(
    conn: &Connection,
    product_id: Option<i64>,
    limit: i64,
) -> AppResult<Vec<StockLedgerEntry>> {
    let mut stmt = conn.prepare(
        "SELECT m.id, m.product_id, p.name, p.sku, m.batch_id, m.kind, m.qty_delta_milli,
            b.lot_no, b.expiry_date, m.unit_cost_centavos, m.reason, m.ref_type, m.ref_id,
            u.full_name, m.created_at
         FROM stock_movements m JOIN products p ON p.id = m.product_id
         LEFT JOIN product_batches b ON b.id = m.batch_id
         LEFT JOIN users u ON u.id = m.user_id
         WHERE (?1 IS NULL OR m.product_id = ?1)
         ORDER BY m.id DESC LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![product_id, limit.clamp(1, 1000)], |r| {
        Ok(StockLedgerEntry {
            id: r.get(0)?,
            product_id: r.get(1)?,
            product_name: r.get(2)?,
            sku: r.get(3)?,
            batch_id: r.get(4)?,
            kind: r.get(5)?,
            quantity_delta_milli: r.get(6)?,
            lot_no: r.get(7)?,
            expiry_date: r.get(8)?,
            unit_cost_centavos: r.get(9)?,
            reason: r.get(10)?,
            reference_type: r.get(11)?,
            reference_id: r.get(12)?,
            user_name: r.get(13)?,
            created_at: r.get(14)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn low_stock(conn: &Connection) -> AppResult<Vec<LowStockAlert>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, sku, unit, stock_qty_milli, reorder_level_milli, is_active
         FROM products WHERE track_stock = 1 AND stock_qty_milli <= reorder_level_milli
         ORDER BY is_active DESC, stock_qty_milli, name COLLATE NOCASE",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(LowStockAlert {
            product_id: r.get(0)?,
            name: r.get(1)?,
            sku: r.get(2)?,
            unit: r.get(3)?,
            quantity_milli: r.get(4)?,
            reorder_level_milli: r.get(5)?,
            is_active: r.get(6)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn expiring(
    conn: &Connection,
    days_ahead: i64,
    now: DateTime<Utc>,
) -> AppResult<Vec<ExpiringAlert>> {
    let days = days_ahead.clamp(0, 365);
    let today = manila_date(now);
    let mut stmt = conn.prepare(
        "SELECT b.id, p.id, p.name, p.sku, b.lot_no, b.expiry_date, b.qty_remaining_milli,
            CAST(julianday(b.expiry_date) - julianday(?1) AS INTEGER)
         FROM product_batches b JOIN products p ON p.id = b.product_id
         WHERE b.qty_remaining_milli > 0 AND b.expiry_date IS NOT NULL
           AND b.expiry_date <= date(?1, '+' || ?2 || ' days')
         ORDER BY b.expiry_date, p.name COLLATE NOCASE, b.id",
    )?;
    let rows = stmt.query_map(params![today, days], |r| {
        Ok(ExpiringAlert {
            batch_id: r.get(0)?,
            product_id: r.get(1)?,
            product_name: r.get(2)?,
            sku: r.get(3)?,
            lot_no: r.get(4)?,
            expiry_date: r.get(5)?,
            quantity_milli: r.get(6)?,
            days_to_expiry: r.get(7)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::tests::{seed_users, t0};
    use crate::db::open_in_memory;
    use crate::sales::{self, CheckoutInput, PayMethod, PaymentInput};
    use crate::shifts;

    fn setup() -> AppResult<(Connection, SessionUser, i64)> {
        let mut conn = open_in_memory()?;
        let owner = seed_users(&mut conn)?;
        crate::catalog::seed_demo(&mut conn, &owner, t0())?;
        let product_id: i64 =
            conn.query_row("SELECT id FROM products WHERE sku='BEV-001'", [], |r| {
                r.get(0)
            })?;
        Ok((conn, owner, product_id))
    }

    #[test]
    fn receiving_fills_negative_stock_before_creating_sellable_lot() -> AppResult<()> {
        let (mut conn, owner, product_id) = setup()?;
        adjust(
            &mut conn,
            &owner,
            &AdjustInput {
                product_id,
                counted_quantity: "0".into(),
                reason: "Reset opening count".into(),
            },
            t0(),
        )?;
        shifts::open(&mut conn, &owner, "0", t0())?;
        sales::post_sale(
            &mut conn,
            &owner,
            &CheckoutInput {
                lines: vec![sales::CartLineInput {
                    product_id,
                    qty_milli: 2_000,
                }],
                discount: None,
                payments: vec![PaymentInput {
                    method: PayMethod::Cash,
                    tendered: Some("200".into()),
                    amount: None,
                    reference: None,
                }],
            },
            None,
            t0(),
        )?;
        let result = receive(
            &mut conn,
            &owner,
            &ReceiveInput {
                product_id,
                quantity: "5".into(),
                unit_cost: "12.50".into(),
                lot_no: Some("LOT-A".into()),
                expiry_date: Some("2026-03-02".into()),
            },
            t0(),
        )?;

        assert_eq!(
            (result.previous_quantity_milli, result.new_quantity_milli),
            (-2_000, 3_000)
        );
        let (received, remaining): (i64, i64) = conn.query_row(
            "SELECT qty_received_milli, qty_remaining_milli FROM product_batches WHERE lot_no='LOT-A'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        assert_eq!((received, remaining), (5_000, 3_000));
        assert!(verify_integrity(&conn)?.ok);
        Ok(())
    }

    #[test]
    fn physical_count_consumes_oldest_lots_and_preserves_both_ledgers() -> AppResult<()> {
        let (mut conn, owner, product_id) = setup()?;
        adjust(
            &mut conn,
            &owner,
            &AdjustInput {
                product_id,
                counted_quantity: "0".into(),
                reason: "Reset opening count".into(),
            },
            t0(),
        )?;
        for (lot_no, expiry_date, quantity) in [
            ("LOT-OLD", "2026-03-02", "2"),
            ("LOT-NEW", "2026-03-03", "3"),
        ] {
            receive(
                &mut conn,
                &owner,
                &ReceiveInput {
                    product_id,
                    quantity: quantity.into(),
                    unit_cost: "12.50".into(),
                    lot_no: Some(lot_no.into()),
                    expiry_date: Some(expiry_date.into()),
                },
                t0(),
            )?;
        }
        adjust(
            &mut conn,
            &owner,
            &AdjustInput {
                product_id,
                counted_quantity: "3".into(),
                reason: "Physical count".into(),
            },
            t0(),
        )?;

        let lots: Vec<(String, i64)> = conn
            .prepare(
                "SELECT lot_no, qty_remaining_milli FROM product_batches ORDER BY expiry_date",
            )?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        assert_eq!(lots, vec![("LOT-OLD".into(), 0), ("LOT-NEW".into(), 3_000)]);
        assert!(verify_integrity(&conn)?.ok);
        Ok(())
    }
}
