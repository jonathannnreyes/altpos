//! Purchasing: suppliers, purchase orders (PO), goods receipts (GR) and
//! returns to supplier (RS).
//!
//! A PO is a DRAFT (editable) until it is marked ORDERED; then its lines are
//! frozen. Deliveries are received against it, in one go or in parts
//! (PARTIAL), until nothing is outstanding (RECEIVED). Cancelling stops what
//! hasn't arrived. Only received quantities enter inventory, as new lots.
//! Receipts and returns are append-only documents; every action is audited in
//! the same transaction.

use chrono::{DateTime, NaiveDate, Utc};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};

use crate::audit::{self, AuditEntry};
use crate::auth::{Role, SessionUser};
use crate::catalog;
use crate::clock::{manila_date, to_iso};
use crate::error::{AppError, AppResult};
use crate::inventory;
use crate::money;
use crate::qty;

const MAX_LINES: usize = 500;

// ------------------------------------------------------------------ types

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SupplierInput {
    pub name: String,
    pub contact_person: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub address: Option<String>,
    pub tin: Option<String>,
    pub terms: Option<String>,
    pub notes: Option<String>,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Supplier {
    pub id: i64,
    pub name: String,
    pub contact_person: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub address: Option<String>,
    pub tin: Option<String>,
    pub terms: Option<String>,
    pub notes: Option<String>,
    pub is_active: bool,
    /// Purchase orders still waiting for delivery.
    pub open_orders: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PoStatus {
    Draft,
    Ordered,
    Partial,
    Received,
    Cancelled,
}

impl PoStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "DRAFT",
            Self::Ordered => "ORDERED",
            Self::Partial => "PARTIAL",
            Self::Received => "RECEIVED",
            Self::Cancelled => "CANCELLED",
        }
    }

    fn parse(s: &str) -> AppResult<Self> {
        Ok(match s.to_ascii_uppercase().as_str() {
            "DRAFT" => Self::Draft,
            "ORDERED" => Self::Ordered,
            "PARTIAL" => Self::Partial,
            "RECEIVED" => Self::Received,
            "CANCELLED" => Self::Cancelled,
            other => return Err(AppError::Validation(format!("unknown PO status {other}"))),
        })
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PoLineInput {
    pub product_id: i64,
    /// Quantity as typed, e.g. "24" or "2.5".
    pub quantity: String,
    /// Blank = the product's current cost.
    pub unit_cost: Option<String>,
    /// Only used by "receive now" (quick receive).
    pub lot_no: Option<String>,
    pub expiry_date: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PoInput {
    pub supplier_id: i64,
    pub order_date: Option<String>,
    pub expected_date: Option<String>,
    pub notes: Option<String>,
    pub lines: Vec<PoLineInput>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiveLineInput {
    pub po_line_id: i64,
    pub quantity: String,
    /// Blank = the PO line's cost.
    pub unit_cost: Option<String>,
    pub lot_no: Option<String>,
    pub expiry_date: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiveInput {
    /// The supplier's delivery receipt / invoice number.
    pub supplier_doc_no: Option<String>,
    pub notes: Option<String>,
    pub lines: Vec<ReceiveLineInput>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReturnLineInput {
    pub gr_line_id: i64,
    pub quantity: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReturnInput {
    pub reason: String,
    pub lines: Vec<ReturnLineInput>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PoSummary {
    pub id: i64,
    pub po_no: String,
    pub supplier_id: i64,
    pub supplier_name: String,
    pub status: PoStatus,
    pub order_date: Option<String>,
    pub expected_date: Option<String>,
    pub line_count: i64,
    pub ordered_centavos: i64,
    pub received_centavos: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PoLine {
    pub id: i64,
    pub line_no: i64,
    pub product_id: i64,
    pub sku: String,
    pub barcode: Option<String>,
    pub name: String,
    pub unit: String,
    pub is_weighted: bool,
    pub qty_ordered_milli: i64,
    pub qty_received_milli: i64,
    pub qty_cancelled_milli: i64,
    pub qty_returned_milli: i64,
    pub qty_outstanding_milli: i64,
    pub unit_cost_centavos: i64,
    pub line_total_centavos: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptLine {
    pub id: i64,
    pub po_line_id: i64,
    pub product_id: i64,
    pub name: String,
    pub unit: String,
    pub qty_milli: i64,
    pub unit_cost_centavos: i64,
    pub lot_no: Option<String>,
    pub expiry_date: Option<String>,
    pub qty_returned_milli: i64,
    /// What can still go back: received − returned, and no more than the lot holds.
    pub qty_returnable_milli: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Receipt {
    pub id: i64,
    pub gr_no: String,
    pub supplier_doc_no: Option<String>,
    pub notes: Option<String>,
    pub received_at: String,
    pub user_name: String,
    pub total_centavos: i64,
    pub lines: Vec<ReceiptLine>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReturnLine {
    pub gr_line_id: i64,
    pub product_id: i64,
    pub name: String,
    pub unit: String,
    pub qty_milli: i64,
    pub unit_cost_centavos: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SupplierReturn {
    pub id: i64,
    pub rs_no: String,
    pub reason: String,
    pub created_at: String,
    pub user_name: String,
    pub total_centavos: i64,
    pub lines: Vec<ReturnLine>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PurchaseOrder {
    pub id: i64,
    pub po_no: String,
    pub supplier_id: i64,
    pub supplier_name: String,
    pub status: PoStatus,
    pub order_date: Option<String>,
    pub expected_date: Option<String>,
    pub notes: Option<String>,
    pub created_by: String,
    pub created_at: String,
    pub ordered_by: Option<String>,
    pub ordered_at: Option<String>,
    pub closed_at: Option<String>,
    pub cancelled_by: Option<String>,
    pub cancel_reason: Option<String>,
    pub ordered_centavos: i64,
    pub received_centavos: i64,
    pub returned_centavos: i64,
    pub lines: Vec<PoLine>,
    pub receipts: Vec<Receipt>,
    pub returns: Vec<SupplierReturn>,
}

/// A suggested line for a new PO (from the reorder list).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestedLine {
    pub product_id: i64,
    pub sku: String,
    pub barcode: Option<String>,
    pub name: String,
    pub unit: String,
    pub is_weighted: bool,
    pub on_hand_milli: i64,
    pub reorder_level_milli: i64,
    pub qty_milli: i64,
    pub unit_cost_centavos: i64,
}

// ------------------------------------------------------------------ helpers

fn text(raw: Option<&str>, label: &str, max: usize) -> AppResult<Option<String>> {
    let value = raw
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|s| !s.is_empty());
    if value.as_ref().is_some_and(|s| s.chars().count() > max) {
        return Err(AppError::Validation(format!(
            "{label} must be at most {max} characters"
        )));
    }
    Ok(value)
}

fn date(raw: Option<&str>, label: &str) -> AppResult<Option<String>> {
    let Some(value) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .ok()
        .filter(|d| d.format("%Y-%m-%d").to_string() == value)
        .ok_or_else(|| AppError::Validation(format!("{label} must use YYYY-MM-DD")))?;
    Ok(Some(value.to_owned()))
}

fn reason(raw: &str) -> AppResult<String> {
    let r = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if !(3..=200).contains(&r.chars().count()) {
        return Err(AppError::Validation(
            "Give a reason (3–200 characters)".into(),
        ));
    }
    Ok(r)
}

fn line_value(qty_milli: i64, cost: i64) -> AppResult<i64> {
    money::mul_div_round(qty_milli, cost, qty::MILLI)
}

/// Whole units for products that aren't sold by weight.
fn check_whole(product: &catalog::Product, amount: i64) -> AppResult<()> {
    if !product.is_weighted && amount % qty::MILLI != 0 {
        return Err(AppError::Validation(format!(
            "{} is counted in whole {}s",
            product.name, product.unit
        )));
    }
    Ok(())
}

fn next_doc_no(tx: &Connection, table: &str, column: &str, prefix: &str) -> AppResult<String> {
    // Table/column names are fixed by the callers, never user input.
    let sql = format!(
        "SELECT COALESCE(MAX(CAST(substr({column}, {}) AS INTEGER)), 0) FROM {table}",
        prefix.len() + 2
    );
    let last: i64 = tx.query_row(&sql, [], |r| r.get(0))?;
    Ok(format!("{prefix}-{:06}", last + 1))
}

fn get_supplier(conn: &Connection, id: i64) -> AppResult<Supplier> {
    conn.query_row(
        &format!("{SUPPLIER_SELECT} WHERE s.id = ?1"),
        [id],
        supplier_row,
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound(format!("supplier {id}")))
}

const SUPPLIER_SELECT: &str = "SELECT s.id, s.name, s.contact_person, s.phone, s.email, s.address,
        s.tin, s.terms, s.notes, s.is_active,
        (SELECT COUNT(*) FROM purchase_orders o WHERE o.supplier_id = s.id
           AND o.status IN ('ORDERED','PARTIAL'))
     FROM suppliers s";

fn supplier_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Supplier> {
    Ok(Supplier {
        id: r.get(0)?,
        name: r.get(1)?,
        contact_person: r.get(2)?,
        phone: r.get(3)?,
        email: r.get(4)?,
        address: r.get(5)?,
        tin: r.get(6)?,
        terms: r.get(7)?,
        notes: r.get(8)?,
        is_active: r.get(9)?,
        open_orders: r.get(10)?,
    })
}

// ------------------------------------------------------------------ suppliers

pub fn list_suppliers(conn: &Connection, include_inactive: bool) -> AppResult<Vec<Supplier>> {
    let sql = format!(
        "{SUPPLIER_SELECT} {} ORDER BY s.is_active DESC, s.name COLLATE NOCASE",
        if include_inactive {
            ""
        } else {
            "WHERE s.is_active = 1"
        }
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], supplier_row)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Normalised, validated supplier fields (shared with the importer).
pub(crate) struct CleanSupplier {
    pub name: String,
    pub contact_person: Option<String>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub address: Option<String>,
    pub tin: Option<String>,
    pub terms: Option<String>,
    pub notes: Option<String>,
    pub is_active: bool,
}

pub(crate) fn clean_supplier(input: &SupplierInput) -> AppResult<CleanSupplier> {
    let name = text(Some(&input.name), "Supplier name", 80)?
        .ok_or_else(|| AppError::Validation("Enter the supplier name".into()))?;
    let email = text(input.email.as_deref(), "Email", 120)?;
    if email
        .as_ref()
        .is_some_and(|e| !e.contains('@') || e.contains(' '))
    {
        return Err(AppError::Validation("Email doesn't look right".into()));
    }
    Ok(CleanSupplier {
        name,
        contact_person: text(input.contact_person.as_deref(), "Contact person", 80)?,
        phone: text(input.phone.as_deref(), "Phone", 40)?,
        email,
        address: text(input.address.as_deref(), "Address", 200)?,
        tin: text(input.tin.as_deref(), "TIN", 20)?,
        terms: text(input.terms.as_deref(), "Terms", 60)?,
        notes: text(input.notes.as_deref(), "Notes", 500)?,
        is_active: input.is_active,
    })
}

/// Inserts or updates a supplier inside the caller's transaction; returns its id.
pub(crate) fn upsert_supplier_in_tx(
    tx: &Connection,
    actor: &SessionUser,
    id: Option<i64>,
    s: &CleanSupplier,
    ts: &str,
) -> AppResult<i64> {
    let clash: Option<i64> = tx
        .query_row(
            "SELECT id FROM suppliers WHERE name = ?1 COLLATE NOCASE AND id IS NOT ?2",
            params![s.name, id],
            |r| r.get(0),
        )
        .optional()?;
    if clash.is_some() {
        return Err(AppError::Validation(format!(
            "A supplier named {} already exists",
            s.name
        )));
    }
    let fields = params![
        s.name,
        s.contact_person,
        s.phone,
        s.email,
        s.address,
        s.tin,
        s.terms,
        s.notes,
        s.is_active,
        ts
    ];
    let (sid, action, before) = match id {
        None => {
            tx.execute(
                "INSERT INTO suppliers (name, contact_person, phone, email, address, tin, terms,
                    notes, is_active, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
                fields,
            )?;
            (tx.last_insert_rowid(), "supplier.create", None)
        }
        Some(sid) => {
            let before = get_supplier(tx, sid)?;
            tx.execute(
                "UPDATE suppliers SET name = ?1, contact_person = ?2, phone = ?3, email = ?4,
                    address = ?5, tin = ?6, terms = ?7, notes = ?8, is_active = ?9, updated_at = ?10
                 WHERE id = ?11",
                params![
                    s.name,
                    s.contact_person,
                    s.phone,
                    s.email,
                    s.address,
                    s.tin,
                    s.terms,
                    s.notes,
                    s.is_active,
                    ts,
                    sid
                ],
            )?;
            (sid, "supplier.update", serde_json::to_value(before).ok())
        }
    };
    let after = get_supplier(tx, sid)?;
    audit::write(
        tx,
        &AuditEntry {
            user_id: Some(actor.id),
            action,
            entity: Some("suppliers"),
            entity_id: Some(sid.to_string()),
            before,
            after: serde_json::to_value(after).ok(),
            ..Default::default()
        },
    )?;
    Ok(sid)
}

pub fn save_supplier(
    conn: &mut Connection,
    actor: &SessionUser,
    id: Option<i64>,
    input: &SupplierInput,
    now: DateTime<Utc>,
) -> AppResult<Supplier> {
    actor.require(Role::Manager)?;
    let clean = clean_supplier(input)?;
    let tx = conn.transaction()?;
    let sid = upsert_supplier_in_tx(&tx, actor, id, &clean, &to_iso(now))?;
    let saved = get_supplier(&tx, sid)?;
    tx.commit()?;
    Ok(saved)
}

// ------------------------------------------------------------------ reading POs

pub fn list_orders(
    conn: &Connection,
    status: Option<&str>,
    supplier_id: Option<i64>,
    query: Option<&str>,
) -> AppResult<Vec<PoSummary>> {
    let status = status
        .filter(|s| !s.is_empty())
        .map(PoStatus::parse)
        .transpose()?;
    let like = query
        .map(str::trim)
        .filter(|q| !q.is_empty())
        .map(|q| format!("%{}%", q.replace('%', "")));
    let mut stmt = conn.prepare(
        "SELECT o.id, o.po_no, o.supplier_id, s.name, o.status, o.order_date, o.expected_date,
            (SELECT COUNT(*) FROM purchase_order_lines l WHERE l.po_id = o.id),
            (SELECT COALESCE(SUM(l.qty_ordered_milli * l.unit_cost_centavos), 0)
               FROM purchase_order_lines l WHERE l.po_id = o.id),
            (SELECT COALESCE(SUM(g.qty_milli * g.unit_cost_centavos), 0)
               FROM goods_receipt_lines g JOIN goods_receipts r ON r.id = g.gr_id
              WHERE r.po_id = o.id),
            o.created_at, o.updated_at
         FROM purchase_orders o JOIN suppliers s ON s.id = o.supplier_id
         WHERE (?1 IS NULL OR o.status = ?1)
           AND (?2 IS NULL OR o.supplier_id = ?2)
           AND (?3 IS NULL OR o.po_no LIKE ?3 OR s.name LIKE ?3
                OR EXISTS (SELECT 1 FROM goods_receipts r WHERE r.po_id = o.id AND r.supplier_doc_no LIKE ?3))
         ORDER BY o.id DESC LIMIT 500",
    )?;
    let rows = stmt.query_map(
        params![status.map(PoStatus::as_str), supplier_id, like],
        |r| {
            Ok((
                PoSummary {
                    id: r.get(0)?,
                    po_no: r.get(1)?,
                    supplier_id: r.get(2)?,
                    supplier_name: r.get(3)?,
                    status: PoStatus::Draft,
                    order_date: r.get(5)?,
                    expected_date: r.get(6)?,
                    line_count: r.get(7)?,
                    ordered_centavos: 0,
                    received_centavos: 0,
                    created_at: r.get(10)?,
                    updated_at: r.get(11)?,
                },
                r.get::<_, String>(4)?,
                r.get::<_, i64>(8)?,
                r.get::<_, i64>(9)?,
            ))
        },
    )?;
    let mut out = Vec::new();
    for row in rows {
        let (mut summary, status, ordered_x, received_x) = row?;
        summary.status = PoStatus::parse(&status)?;
        // Sums are qty_milli × centavos; scale back once, rounding half away from zero.
        summary.ordered_centavos = money::mul_div_round(ordered_x, 1, qty::MILLI)?;
        summary.received_centavos = money::mul_div_round(received_x, 1, qty::MILLI)?;
        out.push(summary);
    }
    Ok(out)
}

fn lines_of(conn: &Connection, po_id: i64) -> AppResult<Vec<PoLine>> {
    let mut stmt = conn.prepare(
        "SELECT l.id, l.line_no, l.product_id, p.sku, p.barcode, p.name, p.unit, p.is_weighted,
            l.qty_ordered_milli, l.qty_received_milli, l.qty_cancelled_milli, l.qty_returned_milli,
            l.unit_cost_centavos
         FROM purchase_order_lines l JOIN products p ON p.id = l.product_id
         WHERE l.po_id = ?1 ORDER BY l.line_no",
    )?;
    let rows = stmt.query_map([po_id], |r| {
        let ordered: i64 = r.get(8)?;
        let received: i64 = r.get(9)?;
        let cancelled: i64 = r.get(10)?;
        Ok(PoLine {
            id: r.get(0)?,
            line_no: r.get(1)?,
            product_id: r.get(2)?,
            sku: r.get(3)?,
            barcode: r.get(4)?,
            name: r.get(5)?,
            unit: r.get(6)?,
            is_weighted: r.get(7)?,
            qty_ordered_milli: ordered,
            qty_received_milli: received,
            qty_cancelled_milli: cancelled,
            qty_returned_milli: r.get(11)?,
            qty_outstanding_milli: ordered - received - cancelled,
            unit_cost_centavos: r.get(12)?,
            line_total_centavos: 0,
        })
    })?;
    let mut lines = rows.collect::<Result<Vec<_>, _>>()?;
    for l in &mut lines {
        l.line_total_centavos = line_value(l.qty_ordered_milli, l.unit_cost_centavos)?;
    }
    Ok(lines)
}

fn receipts_of(conn: &Connection, po_id: i64) -> AppResult<Vec<Receipt>> {
    let mut stmt = conn.prepare(
        "SELECT r.id, r.gr_no, r.supplier_doc_no, r.notes, r.received_at, u.full_name
         FROM goods_receipts r JOIN users u ON u.id = r.user_id
         WHERE r.po_id = ?1 ORDER BY r.id",
    )?;
    let heads = stmt
        .query_map([po_id], |r| {
            Ok(Receipt {
                id: r.get(0)?,
                gr_no: r.get(1)?,
                supplier_doc_no: r.get(2)?,
                notes: r.get(3)?,
                received_at: r.get(4)?,
                user_name: r.get(5)?,
                total_centavos: 0,
                lines: Vec::new(),
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut line_stmt = conn.prepare(
        "SELECT g.id, g.po_line_id, g.product_id, p.name, p.unit, g.qty_milli, g.unit_cost_centavos,
            g.lot_no, g.expiry_date,
            (SELECT COALESCE(SUM(x.qty_milli), 0) FROM supplier_return_lines x WHERE x.gr_line_id = g.id),
            COALESCE((SELECT b.qty_remaining_milli FROM product_batches b WHERE b.id = g.batch_id), 0)
         FROM goods_receipt_lines g JOIN products p ON p.id = g.product_id
         WHERE g.gr_id = ?1 ORDER BY g.id",
    )?;
    let mut out = Vec::with_capacity(heads.len());
    for mut head in heads {
        let lines = line_stmt
            .query_map([head.id], |r| {
                let qty: i64 = r.get(5)?;
                let returned: i64 = r.get(9)?;
                let in_lot: i64 = r.get(10)?;
                Ok(ReceiptLine {
                    id: r.get(0)?,
                    po_line_id: r.get(1)?,
                    product_id: r.get(2)?,
                    name: r.get(3)?,
                    unit: r.get(4)?,
                    qty_milli: qty,
                    unit_cost_centavos: r.get(6)?,
                    lot_no: r.get(7)?,
                    expiry_date: r.get(8)?,
                    qty_returned_milli: returned,
                    qty_returnable_milli: (qty - returned).min(in_lot).max(0),
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        head.total_centavos = lines.iter().try_fold(0_i64, |acc, l| {
            line_value(l.qty_milli, l.unit_cost_centavos).map(|v| acc + v)
        })?;
        head.lines = lines;
        out.push(head);
    }
    Ok(out)
}

fn returns_of(conn: &Connection, po_id: i64) -> AppResult<Vec<SupplierReturn>> {
    let mut stmt = conn.prepare(
        "SELECT r.id, r.rs_no, r.reason, r.created_at, u.full_name
         FROM supplier_returns r JOIN users u ON u.id = r.user_id
         WHERE r.po_id = ?1 ORDER BY r.id",
    )?;
    let heads = stmt
        .query_map([po_id], |r| {
            Ok(SupplierReturn {
                id: r.get(0)?,
                rs_no: r.get(1)?,
                reason: r.get(2)?,
                created_at: r.get(3)?,
                user_name: r.get(4)?,
                total_centavos: 0,
                lines: Vec::new(),
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut line_stmt = conn.prepare(
        "SELECT x.gr_line_id, x.product_id, p.name, p.unit, x.qty_milli, x.unit_cost_centavos
         FROM supplier_return_lines x JOIN products p ON p.id = x.product_id
         WHERE x.return_id = ?1 ORDER BY x.id",
    )?;
    let mut out = Vec::with_capacity(heads.len());
    for mut head in heads {
        let lines = line_stmt
            .query_map([head.id], |r| {
                Ok(ReturnLine {
                    gr_line_id: r.get(0)?,
                    product_id: r.get(1)?,
                    name: r.get(2)?,
                    unit: r.get(3)?,
                    qty_milli: r.get(4)?,
                    unit_cost_centavos: r.get(5)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        head.total_centavos = lines.iter().try_fold(0_i64, |acc, l| {
            line_value(l.qty_milli, l.unit_cost_centavos).map(|v| acc + v)
        })?;
        head.lines = lines;
        out.push(head);
    }
    Ok(out)
}

pub fn get_order(conn: &Connection, id: i64) -> AppResult<PurchaseOrder> {
    let head = conn
        .query_row(
            "SELECT o.id, o.po_no, o.supplier_id, s.name, o.status, o.order_date, o.expected_date,
                o.notes, cu.full_name, o.created_at, ou.full_name, o.ordered_at, o.closed_at,
                xu.full_name, o.cancel_reason
             FROM purchase_orders o
             JOIN suppliers s ON s.id = o.supplier_id
             JOIN users cu ON cu.id = o.created_by
             LEFT JOIN users ou ON ou.id = o.ordered_by
             LEFT JOIN users xu ON xu.id = o.cancelled_by
             WHERE o.id = ?1",
            [id],
            |r| {
                Ok((
                    PurchaseOrder {
                        id: r.get(0)?,
                        po_no: r.get(1)?,
                        supplier_id: r.get(2)?,
                        supplier_name: r.get(3)?,
                        status: PoStatus::Draft,
                        order_date: r.get(5)?,
                        expected_date: r.get(6)?,
                        notes: r.get(7)?,
                        created_by: r.get(8)?,
                        created_at: r.get(9)?,
                        ordered_by: r.get(10)?,
                        ordered_at: r.get(11)?,
                        closed_at: r.get(12)?,
                        cancelled_by: r.get(13)?,
                        cancel_reason: r.get(14)?,
                        ordered_centavos: 0,
                        received_centavos: 0,
                        returned_centavos: 0,
                        lines: Vec::new(),
                        receipts: Vec::new(),
                        returns: Vec::new(),
                    },
                    r.get::<_, String>(4)?,
                ))
            },
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("purchase order {id}")))?;
    let (mut po, status) = head;
    po.status = PoStatus::parse(&status)?;
    po.lines = lines_of(conn, id)?;
    po.receipts = receipts_of(conn, id)?;
    po.returns = returns_of(conn, id)?;
    po.ordered_centavos = po.lines.iter().map(|l| l.line_total_centavos).sum();
    po.received_centavos = po.receipts.iter().map(|r| r.total_centavos).sum();
    po.returned_centavos = po.returns.iter().map(|r| r.total_centavos).sum();
    Ok(po)
}

/// Products at or below their reorder level, with a suggested order quantity
/// (enough to reach twice the reorder level, in whole units).
pub fn suggest_low_stock(conn: &Connection) -> AppResult<Vec<SuggestedLine>> {
    let mut stmt = conn.prepare(
        "SELECT id, sku, barcode, name, unit, is_weighted, stock_qty_milli, reorder_level_milli,
            cost_centavos
         FROM products
         WHERE is_active = 1 AND track_stock = 1 AND reorder_level_milli > 0
           AND stock_qty_milli <= reorder_level_milli
         ORDER BY name COLLATE NOCASE LIMIT 500",
    )?;
    let rows = stmt.query_map([], |r| {
        let on_hand: i64 = r.get(6)?;
        let level: i64 = r.get(7)?;
        let want = (level * 2 - on_hand).max(qty::MILLI);
        // Round up to a whole unit.
        let qty_milli = (want + qty::MILLI - 1) / qty::MILLI * qty::MILLI;
        Ok(SuggestedLine {
            product_id: r.get(0)?,
            sku: r.get(1)?,
            barcode: r.get(2)?,
            name: r.get(3)?,
            unit: r.get(4)?,
            is_weighted: r.get(5)?,
            on_hand_milli: on_hand,
            reorder_level_milli: level,
            qty_milli,
            unit_cost_centavos: r.get(8)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

// ------------------------------------------------------------------ writing POs

struct CleanLine {
    product_id: i64,
    qty: i64,
    cost: i64,
    lot: Option<String>,
    expiry: Option<String>,
}

fn clean_lines(conn: &Connection, lines: &[PoLineInput]) -> AppResult<Vec<CleanLine>> {
    if lines.is_empty() {
        return Err(AppError::Validation("Add at least one item".into()));
    }
    if lines.len() > MAX_LINES {
        return Err(AppError::Validation(format!(
            "A purchase order can have at most {MAX_LINES} items"
        )));
    }
    let mut out: Vec<CleanLine> = Vec::new();
    for line in lines {
        let product = catalog::get_product(conn, line.product_id)?;
        if !product.track_stock {
            return Err(AppError::Validation(format!(
                "{} doesn't track stock, so it can't be purchased into inventory",
                product.name
            )));
        }
        let amount = inventory::parse_quantity(&line.quantity)
            .map_err(|e| AppError::Validation(format!("{}: {e}", product.name)))?;
        check_whole(&product, amount)?;
        let cost = match line
            .unit_cost
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(raw) => inventory::parse_unit_cost(raw)
                .map_err(|e| AppError::Validation(format!("{}: {e}", product.name)))?,
            None => product.cost_centavos,
        };
        let lot = inventory::parse_lot(line.lot_no.as_deref())?;
        let expiry = inventory::parse_expiry(line.expiry_date.as_deref())?;
        // The same product twice becomes one line.
        if let Some(existing) = out.iter_mut().find(|l| l.product_id == product.id) {
            existing.qty += amount;
        } else {
            out.push(CleanLine {
                product_id: product.id,
                qty: amount,
                cost,
                lot,
                expiry,
            });
        }
    }
    Ok(out)
}

fn write_lines(tx: &Connection, po_id: i64, lines: &[CleanLine]) -> AppResult<()> {
    tx.execute("DELETE FROM purchase_order_lines WHERE po_id = ?1", [po_id])?;
    for (i, l) in lines.iter().enumerate() {
        tx.execute(
            "INSERT INTO purchase_order_lines (po_id, line_no, product_id, qty_ordered_milli,
                unit_cost_centavos) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                po_id,
                i64::try_from(i + 1).unwrap_or(i64::MAX),
                l.product_id,
                l.qty,
                l.cost
            ],
        )?;
    }
    Ok(())
}

fn load_status(tx: &Connection, id: i64) -> AppResult<(PoStatus, i64)> {
    let (status, supplier): (String, i64) = tx
        .query_row(
            "SELECT status, supplier_id FROM purchase_orders WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("purchase order {id}")))?;
    Ok((PoStatus::parse(&status)?, supplier))
}

fn check_supplier(tx: &Connection, id: i64) -> AppResult<()> {
    let supplier = get_supplier(tx, id)?;
    if !supplier.is_active {
        return Err(AppError::Validation(format!(
            "{} is inactive. Reactivate the supplier first.",
            supplier.name
        )));
    }
    Ok(())
}

fn audit_po(
    tx: &Connection,
    actor: &SessionUser,
    action: &str,
    po_id: i64,
    reason: Option<&str>,
    after: serde_json::Value,
) -> AppResult<()> {
    audit::write(
        tx,
        &AuditEntry {
            user_id: Some(actor.id),
            action,
            entity: Some("purchase_orders"),
            entity_id: Some(po_id.to_string()),
            reason,
            after: Some(after),
            ..Default::default()
        },
    )?;
    Ok(())
}

fn create_in_tx(
    tx: &Transaction<'_>,
    actor: &SessionUser,
    input: &PoInput,
    lines: &[CleanLine],
    now: DateTime<Utc>,
) -> AppResult<i64> {
    check_supplier(tx, input.supplier_id)?;
    let ts = to_iso(now);
    let order_date =
        date(input.order_date.as_deref(), "Order date")?.unwrap_or_else(|| manila_date(now));
    let expected = date(input.expected_date.as_deref(), "Expected date")?;
    let notes = text(input.notes.as_deref(), "Notes", 500)?;
    let po_no = next_doc_no(tx, "purchase_orders", "po_no", "PO")?;
    tx.execute(
        "INSERT INTO purchase_orders (po_no, supplier_id, status, order_date, expected_date,
            notes, created_by, created_at, updated_at)
         VALUES (?1, ?2, 'DRAFT', ?3, ?4, ?5, ?6, ?7, ?7)",
        params![
            po_no,
            input.supplier_id,
            order_date,
            expected,
            notes,
            actor.id,
            ts
        ],
    )?;
    let id = tx.last_insert_rowid();
    write_lines(tx, id, lines)?;
    audit_po(
        tx,
        actor,
        "purchase.create",
        id,
        None,
        serde_json::json!({ "poNo": po_no, "supplierId": input.supplier_id, "lines": lines.len() }),
    )?;
    Ok(id)
}

pub fn create_order(
    conn: &mut Connection,
    actor: &SessionUser,
    input: &PoInput,
    now: DateTime<Utc>,
) -> AppResult<PurchaseOrder> {
    actor.require(Role::Manager)?;
    let tx = conn.transaction()?;
    let lines = clean_lines(&tx, &input.lines)?;
    let id = create_in_tx(&tx, actor, input, &lines, now)?;
    tx.commit()?;
    get_order(conn, id)
}

pub fn update_draft(
    conn: &mut Connection,
    actor: &SessionUser,
    id: i64,
    input: &PoInput,
    now: DateTime<Utc>,
) -> AppResult<PurchaseOrder> {
    actor.require(Role::Manager)?;
    let tx = conn.transaction()?;
    let (status, _) = load_status(&tx, id)?;
    if status != PoStatus::Draft {
        return Err(AppError::Validation(
            "Only draft purchase orders can be edited. Cancel it and make a new one instead."
                .into(),
        ));
    }
    check_supplier(&tx, input.supplier_id)?;
    let lines = clean_lines(&tx, &input.lines)?;
    let order_date =
        date(input.order_date.as_deref(), "Order date")?.unwrap_or_else(|| manila_date(now));
    tx.execute(
        "UPDATE purchase_orders SET supplier_id = ?1, order_date = ?2, expected_date = ?3,
            notes = ?4, updated_at = ?5 WHERE id = ?6",
        params![
            input.supplier_id,
            order_date,
            date(input.expected_date.as_deref(), "Expected date")?,
            text(input.notes.as_deref(), "Notes", 500)?,
            to_iso(now),
            id
        ],
    )?;
    write_lines(&tx, id, &lines)?;
    audit_po(
        &tx,
        actor,
        "purchase.update",
        id,
        None,
        serde_json::json!({ "supplierId": input.supplier_id, "lines": lines.len() }),
    )?;
    tx.commit()?;
    get_order(conn, id)
}

pub fn delete_draft(conn: &mut Connection, actor: &SessionUser, id: i64) -> AppResult<()> {
    actor.require(Role::Manager)?;
    let tx = conn.transaction()?;
    let (status, _) = load_status(&tx, id)?;
    if status != PoStatus::Draft {
        return Err(AppError::Validation(
            "Only drafts can be deleted. Cancel an ordered purchase order instead.".into(),
        ));
    }
    let po_no: String = tx.query_row(
        "SELECT po_no FROM purchase_orders WHERE id = ?1",
        [id],
        |r| r.get(0),
    )?;
    tx.execute("DELETE FROM purchase_order_lines WHERE po_id = ?1", [id])?;
    tx.execute("DELETE FROM purchase_orders WHERE id = ?1", [id])?;
    audit_po(
        &tx,
        actor,
        "purchase.delete_draft",
        id,
        None,
        serde_json::json!({ "poNo": po_no }),
    )?;
    tx.commit()?;
    Ok(())
}

fn mark_ordered_in_tx(
    tx: &Transaction<'_>,
    actor: &SessionUser,
    id: i64,
    now: DateTime<Utc>,
) -> AppResult<()> {
    let (status, supplier) = load_status(tx, id)?;
    if status != PoStatus::Draft {
        return Err(AppError::Validation(
            "This purchase order was already ordered".into(),
        ));
    }
    check_supplier(tx, supplier)?;
    let lines: i64 = tx.query_row(
        "SELECT COUNT(*) FROM purchase_order_lines WHERE po_id = ?1",
        [id],
        |r| r.get(0),
    )?;
    if lines == 0 {
        return Err(AppError::Validation("Add at least one item".into()));
    }
    let ts = to_iso(now);
    tx.execute(
        "UPDATE purchase_orders SET status = 'ORDERED', ordered_by = ?1, ordered_at = ?2,
            updated_at = ?2 WHERE id = ?3",
        params![actor.id, ts, id],
    )?;
    audit_po(
        tx,
        actor,
        "purchase.order",
        id,
        None,
        serde_json::json!({ "status": "ORDERED" }),
    )
}

pub fn mark_ordered(
    conn: &mut Connection,
    actor: &SessionUser,
    id: i64,
    now: DateTime<Utc>,
) -> AppResult<PurchaseOrder> {
    actor.require(Role::Manager)?;
    let tx = conn.transaction()?;
    mark_ordered_in_tx(&tx, actor, id, now)?;
    tx.commit()?;
    get_order(conn, id)
}

fn refresh_status(tx: &Connection, id: i64, ts: &str) -> AppResult<PoStatus> {
    let (outstanding, received): (i64, i64) = tx.query_row(
        "SELECT COALESCE(SUM(qty_ordered_milli - qty_received_milli - qty_cancelled_milli), 0),
                COALESCE(SUM(qty_received_milli), 0)
         FROM purchase_order_lines WHERE po_id = ?1",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let status = if outstanding > 0 {
        PoStatus::Partial
    } else if received > 0 {
        PoStatus::Received
    } else {
        PoStatus::Cancelled
    };
    tx.execute(
        "UPDATE purchase_orders SET status = ?1, updated_at = ?2,
            closed_at = CASE WHEN ?3 THEN ?2 ELSE closed_at END WHERE id = ?4",
        params![status.as_str(), ts, outstanding == 0, id],
    )?;
    Ok(status)
}

fn receive_in_tx(
    tx: &Transaction<'_>,
    actor: &SessionUser,
    id: i64,
    input: &ReceiveInput,
    now: DateTime<Utc>,
) -> AppResult<String> {
    let (status, supplier_id) = load_status(tx, id)?;
    if !matches!(status, PoStatus::Ordered | PoStatus::Partial) {
        return Err(AppError::Validation(match status {
            PoStatus::Draft => "Mark the purchase order as ordered before receiving".into(),
            _ => "This purchase order is closed; nothing is left to receive".into(),
        }));
    }
    if input.lines.is_empty() {
        return Err(AppError::Validation(
            "Enter at least one quantity to receive".into(),
        ));
    }
    let doc_no = text(
        input.supplier_doc_no.as_deref(),
        "Supplier DR/invoice no.",
        60,
    )?;
    let notes = text(input.notes.as_deref(), "Notes", 500)?;
    let ts = to_iso(now);
    let gr_no = next_doc_no(tx, "goods_receipts", "gr_no", "GR")?;
    tx.execute(
        "INSERT INTO goods_receipts (gr_no, po_id, supplier_id, supplier_doc_no, notes, user_id,
            received_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![gr_no, id, supplier_id, doc_no, notes, actor.id, ts],
    )?;
    let gr_id = tx.last_insert_rowid();
    let mut seen = Vec::new();
    let mut total_value = 0_i64;
    for line in &input.lines {
        if seen.contains(&line.po_line_id) {
            return Err(AppError::Validation(
                "Each item can appear only once".into(),
            ));
        }
        seen.push(line.po_line_id);
        let (product_id, ordered, received, cancelled, po_cost): (i64, i64, i64, i64, i64) = tx
            .query_row(
                "SELECT product_id, qty_ordered_milli, qty_received_milli, qty_cancelled_milli,
                    unit_cost_centavos FROM purchase_order_lines WHERE id = ?1 AND po_id = ?2",
                params![line.po_line_id, id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()?
            .ok_or_else(|| AppError::NotFound(format!("PO line {}", line.po_line_id)))?;
        let product = catalog::get_product(tx, product_id)?;
        let amount = inventory::parse_quantity(&line.quantity)
            .map_err(|e| AppError::Validation(format!("{}: {e}", product.name)))?;
        check_whole(&product, amount)?;
        let outstanding = ordered - received - cancelled;
        if amount > outstanding {
            return Err(AppError::Validation(format!(
                "{}: only {} {} still to receive on this order",
                product.name,
                qty::format_qty(outstanding),
                product.unit
            )));
        }
        let cost = match line
            .unit_cost
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(raw) => inventory::parse_unit_cost(raw)
                .map_err(|e| AppError::Validation(format!("{}: {e}", product.name)))?,
            None => po_cost,
        };
        let lot = inventory::parse_lot(line.lot_no.as_deref())?;
        let expiry = inventory::parse_expiry(line.expiry_date.as_deref())?;
        let added = inventory::add_stock_in_tx(
            tx,
            actor.id,
            product_id,
            amount,
            cost,
            lot.as_deref(),
            expiry.as_deref(),
            "IN",
            "purchase_receipt",
            Some(gr_id),
            &ts,
        )?;
        tx.execute(
            "INSERT INTO goods_receipt_lines (gr_id, po_line_id, product_id, qty_milli,
                unit_cost_centavos, batch_id, lot_no, expiry_date)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                gr_id,
                line.po_line_id,
                product_id,
                amount,
                cost,
                added.batch_id,
                lot,
                expiry
            ],
        )?;
        tx.execute(
            "UPDATE purchase_order_lines SET qty_received_milli = qty_received_milli + ?1
             WHERE id = ?2",
            params![amount, line.po_line_id],
        )?;
        total_value += line_value(amount, cost)?;
    }
    let status = refresh_status(tx, id, &ts)?;
    audit_po(
        tx,
        actor,
        "purchase.receive",
        id,
        None,
        serde_json::json!({
            "grNo": gr_no, "supplierDocNo": doc_no, "lines": input.lines.len(),
            "valueCentavos": total_value, "status": status.as_str()
        }),
    )?;
    Ok(gr_no)
}

pub fn receive(
    conn: &mut Connection,
    actor: &SessionUser,
    id: i64,
    input: &ReceiveInput,
    now: DateTime<Utc>,
) -> AppResult<PurchaseOrder> {
    actor.require(Role::Manager)?;
    let tx = conn.transaction()?;
    receive_in_tx(&tx, actor, id, input, now)?;
    tx.commit()?;
    get_order(conn, id)
}

/// "Receive now": create, order and fully receive a delivery in one step, for
/// goods that arrive without a prior order.
pub fn quick_receive(
    conn: &mut Connection,
    actor: &SessionUser,
    input: &PoInput,
    supplier_doc_no: Option<&str>,
    now: DateTime<Utc>,
) -> AppResult<PurchaseOrder> {
    actor.require(Role::Manager)?;
    let tx = conn.transaction()?;
    let lines = clean_lines(&tx, &input.lines)?;
    let id = create_in_tx(&tx, actor, input, &lines, now)?;
    mark_ordered_in_tx(&tx, actor, id, now)?;
    let line_ids: Vec<i64> = {
        let mut stmt =
            tx.prepare("SELECT id FROM purchase_order_lines WHERE po_id = ?1 ORDER BY line_no")?;
        stmt.query_map([id], |r| r.get(0))?
            .collect::<Result<_, _>>()?
    };
    let receive = ReceiveInput {
        supplier_doc_no: supplier_doc_no.map(str::to_owned),
        notes: None,
        lines: line_ids
            .iter()
            .zip(&lines)
            .map(|(po_line_id, l)| ReceiveLineInput {
                po_line_id: *po_line_id,
                quantity: qty::format_qty(l.qty),
                unit_cost: Some(money::format_php(l.cost).replace(['₱', ','], "")),
                lot_no: l.lot.clone(),
                expiry_date: l.expiry.clone(),
            })
            .collect(),
    };
    receive_in_tx(&tx, actor, id, &receive, now)?;
    tx.commit()?;
    get_order(conn, id)
}

pub fn cancel(
    conn: &mut Connection,
    actor: &SessionUser,
    id: i64,
    why: &str,
    now: DateTime<Utc>,
) -> AppResult<PurchaseOrder> {
    actor.require(Role::Manager)?;
    let why = reason(why)?;
    let tx = conn.transaction()?;
    let (status, _) = load_status(&tx, id)?;
    match status {
        PoStatus::Ordered | PoStatus::Partial => {}
        PoStatus::Draft => {
            return Err(AppError::Validation(
                "This is a draft; delete it instead".into(),
            ));
        }
        PoStatus::Received | PoStatus::Cancelled => {
            return Err(AppError::Validation(
                "This purchase order is already closed".into(),
            ));
        }
    }
    let ts = to_iso(now);
    tx.execute(
        "UPDATE purchase_order_lines
            SET qty_cancelled_milli = qty_ordered_milli - qty_received_milli
          WHERE po_id = ?1",
        [id],
    )?;
    tx.execute(
        "UPDATE purchase_orders SET cancelled_by = ?1, cancel_reason = ?2 WHERE id = ?3",
        params![actor.id, why, id],
    )?;
    let status = refresh_status(&tx, id, &ts)?;
    audit_po(
        &tx,
        actor,
        "purchase.cancel",
        id,
        Some(&why),
        serde_json::json!({ "status": status.as_str() }),
    )?;
    tx.commit()?;
    get_order(conn, id)
}

pub fn return_to_supplier(
    conn: &mut Connection,
    actor: &SessionUser,
    id: i64,
    input: &ReturnInput,
    now: DateTime<Utc>,
) -> AppResult<PurchaseOrder> {
    actor.require(Role::Manager)?;
    let why = reason(&input.reason)?;
    if input.lines.is_empty() {
        return Err(AppError::Validation(
            "Enter at least one quantity to return".into(),
        ));
    }
    let tx = conn.transaction()?;
    let (_, supplier_id) = load_status(&tx, id)?;
    let ts = to_iso(now);
    let rs_no = next_doc_no(&tx, "supplier_returns", "rs_no", "RS")?;
    tx.execute(
        "INSERT INTO supplier_returns (rs_no, po_id, supplier_id, reason, user_id, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![rs_no, id, supplier_id, why, actor.id, ts],
    )?;
    let rs_id = tx.last_insert_rowid();
    let mut seen = Vec::new();
    let mut total_value = 0_i64;
    for line in &input.lines {
        if seen.contains(&line.gr_line_id) {
            return Err(AppError::Validation(
                "Each item can appear only once".into(),
            ));
        }
        seen.push(line.gr_line_id);
        let (po_line_id, product_id, received, cost, batch_id): (i64, i64, i64, i64, Option<i64>) =
            tx.query_row(
                "SELECT g.po_line_id, g.product_id, g.qty_milli, g.unit_cost_centavos, g.batch_id
                 FROM goods_receipt_lines g JOIN goods_receipts r ON r.id = g.gr_id
                 WHERE g.id = ?1 AND r.po_id = ?2",
                params![line.gr_line_id, id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()?
            .ok_or_else(|| AppError::NotFound(format!("received line {}", line.gr_line_id)))?;
        let product = catalog::get_product(&tx, product_id)?;
        let amount = inventory::parse_quantity(&line.quantity)
            .map_err(|e| AppError::Validation(format!("{}: {e}", product.name)))?;
        check_whole(&product, amount)?;
        let returned: i64 = tx.query_row(
            "SELECT COALESCE(SUM(qty_milli), 0) FROM supplier_return_lines WHERE gr_line_id = ?1",
            [line.gr_line_id],
            |r| r.get(0),
        )?;
        if amount > received - returned {
            return Err(AppError::Validation(format!(
                "{}: only {} {} from that delivery can still be returned",
                product.name,
                qty::format_qty((received - returned).max(0)),
                product.unit
            )));
        }
        let batch = batch_id.ok_or_else(|| {
            AppError::Validation(format!(
                "{}: that delivery only filled earlier negative stock; nothing is left to return",
                product.name
            ))
        })?;
        inventory::return_from_batch_in_tx(
            &tx, actor.id, product_id, batch, amount, cost, rs_id, &why, &ts,
        )?;
        tx.execute(
            "INSERT INTO supplier_return_lines (return_id, gr_line_id, product_id, batch_id,
                qty_milli, unit_cost_centavos) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![rs_id, line.gr_line_id, product_id, batch, amount, cost],
        )?;
        tx.execute(
            "UPDATE purchase_order_lines SET qty_returned_milli = qty_returned_milli + ?1
             WHERE id = ?2",
            params![amount, po_line_id],
        )?;
        total_value += line_value(amount, cost)?;
    }
    tx.execute(
        "UPDATE purchase_orders SET updated_at = ?1 WHERE id = ?2",
        params![ts, id],
    )?;
    audit_po(
        &tx,
        actor,
        "purchase.return",
        id,
        Some(&why),
        serde_json::json!({ "rsNo": rs_no, "lines": input.lines.len(), "valueCentavos": total_value }),
    )?;
    tx.commit()?;
    get_order(conn, id)
}

// ------------------------------------------------------------------ tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::tests::{seed_users, t0};
    use crate::db::open_in_memory;

    struct Fx {
        conn: Connection,
        owner: SessionUser,
        supplier: i64,
        cola: i64,
        rice: i64,
    }

    fn fx() -> AppResult<Fx> {
        let mut conn = open_in_memory()?;
        let owner = seed_users(&mut conn)?;
        catalog::seed_demo(&mut conn, &owner, t0())?;
        let supplier = save_supplier(
            &mut conn,
            &owner,
            None,
            &SupplierInput {
                name: "Acme Distributors".into(),
                phone: Some("0917 000 0000".into()),
                is_active: true,
                ..Default::default()
            },
            t0(),
        )?
        .id;
        let id = |sku: &str| -> AppResult<i64> {
            Ok(
                conn.query_row("SELECT id FROM products WHERE sku = ?1", [sku], |r| {
                    r.get(0)
                })?,
            )
        };
        let cola = id("BEV-001")?;
        let rice: i64 = conn.query_row(
            "SELECT id FROM products WHERE track_stock = 1 AND id <> ?1 ORDER BY id LIMIT 1",
            [cola],
            |r| r.get(0),
        )?;
        Ok(Fx {
            conn,
            owner,
            supplier,
            cola,
            rice,
        })
    }

    fn line(product_id: i64, qty: &str, cost: &str) -> PoLineInput {
        PoLineInput {
            product_id,
            quantity: qty.into(),
            unit_cost: Some(cost.into()),
            lot_no: None,
            expiry_date: None,
        }
    }

    fn stock(conn: &Connection, id: i64) -> AppResult<i64> {
        Ok(conn.query_row(
            "SELECT stock_qty_milli FROM products WHERE id = ?1",
            [id],
            |r| r.get(0),
        )?)
    }

    fn order(f: &mut Fx) -> AppResult<PurchaseOrder> {
        let input = PoInput {
            supplier_id: f.supplier,
            order_date: None,
            expected_date: Some("2026-12-05".into()),
            notes: None,
            lines: vec![
                line(f.cola, "24", "18.50"),
                line(f.rice, "10", "40"),
                line(f.cola, "6", "99"), // merged into the first cola line
            ],
        };
        let po = create_order(&mut f.conn, &f.owner, &input, t0())?;
        mark_ordered(&mut f.conn, &f.owner, po.id, t0())
    }

    fn recv(po_line_id: i64, qty: &str) -> ReceiveLineInput {
        ReceiveLineInput {
            po_line_id,
            quantity: qty.into(),
            unit_cost: None,
            lot_no: Some("L1".into()),
            expiry_date: Some("2027-06-30".into()),
        }
    }

    #[test]
    fn order_receive_in_parts_then_close() -> AppResult<()> {
        let mut f = fx()?;
        let po = order(&mut f)?;
        assert_eq!(po.po_no, "PO-000001");
        assert_eq!(po.status, PoStatus::Ordered);
        assert_eq!(po.lines.len(), 2);
        assert_eq!(po.lines[0].qty_ordered_milli, 30_000);
        assert_eq!(po.lines[0].unit_cost_centavos, 1850);
        assert_eq!(po.ordered_centavos, 30 * 1850 + 10 * 4000);

        // Lines are frozen once ordered.
        let edit = PoInput {
            supplier_id: f.supplier,
            order_date: None,
            expected_date: None,
            notes: None,
            lines: vec![line(f.cola, "1", "1")],
        };
        assert!(update_draft(&mut f.conn, &f.owner, po.id, &edit, t0()).is_err());

        let cola_before = stock(&f.conn, f.cola)?;
        let partial = receive(
            &mut f.conn,
            &f.owner,
            po.id,
            &ReceiveInput {
                supplier_doc_no: Some("DR-5531".into()),
                notes: None,
                lines: vec![recv(po.lines[0].id, "20")],
            },
            t0(),
        )?;
        assert_eq!(partial.status, PoStatus::Partial);
        assert_eq!(partial.receipts[0].gr_no, "GR-000001");
        assert_eq!(stock(&f.conn, f.cola)?, cola_before + 20_000);
        let cost: i64 = f.conn.query_row(
            "SELECT cost_centavos FROM products WHERE id = ?1",
            [f.cola],
            |r| r.get(0),
        )?;
        assert_eq!(cost, 1850);

        // Over-receipt is refused.
        let too_many = receive(
            &mut f.conn,
            &f.owner,
            po.id,
            &ReceiveInput {
                lines: vec![recv(po.lines[0].id, "11")],
                ..Default::default()
            },
            t0(),
        );
        assert!(matches!(too_many, Err(AppError::Validation(m)) if m.contains("still to receive")));

        let done = receive(
            &mut f.conn,
            &f.owner,
            po.id,
            &ReceiveInput {
                lines: vec![recv(po.lines[0].id, "10"), recv(po.lines[1].id, "10")],
                ..Default::default()
            },
            t0(),
        )?;
        assert_eq!(done.status, PoStatus::Received);
        assert!(done.closed_at.is_some());
        assert_eq!(done.received_centavos, done.ordered_centavos);
        assert!(crate::inventory::verify_integrity(&f.conn)?.ok);

        let audited: i64 = f.conn.query_row(
            "SELECT COUNT(*) FROM audit_log WHERE action LIKE 'purchase.%'",
            [],
            |r| r.get(0),
        )?;
        assert_eq!(audited, 4); // create, order, receive ×2
        Ok(())
    }

    #[test]
    fn cancel_before_and_after_receiving() -> AppResult<()> {
        let mut f = fx()?;
        let untouched = order(&mut f)?;
        let c = cancel(
            &mut f.conn,
            &f.owner,
            untouched.id,
            "Supplier out of stock",
            t0(),
        )?;
        assert_eq!(c.status, PoStatus::Cancelled);
        assert_eq!(c.cancel_reason.as_deref(), Some("Supplier out of stock"));
        assert!(cancel(&mut f.conn, &f.owner, untouched.id, "again please", t0()).is_err());

        let po = order(&mut f)?;
        receive(
            &mut f.conn,
            &f.owner,
            po.id,
            &ReceiveInput {
                lines: vec![recv(po.lines[0].id, "5")],
                ..Default::default()
            },
            t0(),
        )?;
        let short = cancel(&mut f.conn, &f.owner, po.id, "Rest never came", t0())?;
        assert_eq!(short.status, PoStatus::Received);
        assert_eq!(short.lines[0].qty_cancelled_milli, 25_000);
        assert_eq!(short.lines[1].qty_cancelled_milli, 10_000);
        assert!(short.lines.iter().all(|l| l.qty_outstanding_milli == 0));
        assert!(cancel(&mut f.conn, &f.owner, po.id, "x", t0()).is_err());
        Ok(())
    }

    #[test]
    fn return_to_supplier_reduces_stock_within_limits() -> AppResult<()> {
        let mut f = fx()?;
        let po = order(&mut f)?;
        let po = receive(
            &mut f.conn,
            &f.owner,
            po.id,
            &ReceiveInput {
                lines: vec![recv(po.lines[0].id, "30")],
                ..Default::default()
            },
            t0(),
        )?;
        let gr_line = po.receipts[0].lines[0].id;
        let before = stock(&f.conn, f.cola)?;
        let after = return_to_supplier(
            &mut f.conn,
            &f.owner,
            po.id,
            &ReturnInput {
                reason: "Dented cans".into(),
                lines: vec![ReturnLineInput {
                    gr_line_id: gr_line,
                    quantity: "4".into(),
                }],
            },
            t0(),
        )?;
        assert_eq!(stock(&f.conn, f.cola)?, before - 4_000);
        assert_eq!(after.returns[0].rs_no, "RS-000001");
        assert_eq!(after.returns[0].total_centavos, 4 * 1850);
        assert_eq!(after.lines[0].qty_returned_milli, 4_000);
        assert_eq!(after.receipts[0].lines[0].qty_returnable_milli, 26_000);
        assert!(crate::inventory::verify_integrity(&f.conn)?.ok);
        let kind: String = f.conn.query_row(
            "SELECT kind FROM stock_movements ORDER BY id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )?;
        assert_eq!(kind, "SUPPLIER_RETURN");

        // More than is left from that delivery is refused.
        let too_many = return_to_supplier(
            &mut f.conn,
            &f.owner,
            po.id,
            &ReturnInput {
                reason: "Dented cans".into(),
                lines: vec![ReturnLineInput {
                    gr_line_id: gr_line,
                    quantity: "27".into(),
                }],
            },
            t0(),
        );
        assert!(too_many.is_err());
        // A blank reason is refused.
        let no_reason = return_to_supplier(
            &mut f.conn,
            &f.owner,
            po.id,
            &ReturnInput {
                reason: " ".into(),
                lines: vec![ReturnLineInput {
                    gr_line_id: gr_line,
                    quantity: "1".into(),
                }],
            },
            t0(),
        );
        assert!(no_reason.is_err());
        Ok(())
    }

    #[test]
    fn drafts_edit_and_delete_quick_receive_and_roles() -> AppResult<()> {
        let mut f = fx()?;
        let input = PoInput {
            supplier_id: f.supplier,
            order_date: None,
            expected_date: None,
            notes: Some("call first".into()),
            lines: vec![line(f.cola, "12", "18")],
        };
        let draft = create_order(&mut f.conn, &f.owner, &input, t0())?;
        assert_eq!(draft.status, PoStatus::Draft);
        let edited = update_draft(
            &mut f.conn,
            &f.owner,
            draft.id,
            &PoInput {
                lines: vec![line(f.rice, "3", "41")],
                ..input.clone()
            },
            t0(),
        )?;
        assert_eq!(edited.lines.len(), 1);
        assert_eq!(edited.lines[0].product_id, f.rice);
        // Receiving a draft is refused.
        assert!(
            receive(
                &mut f.conn,
                &f.owner,
                draft.id,
                &ReceiveInput {
                    lines: vec![recv(edited.lines[0].id, "1")],
                    ..Default::default()
                },
                t0()
            )
            .is_err()
        );
        delete_draft(&mut f.conn, &f.owner, draft.id)?;
        assert!(get_order(&f.conn, draft.id).is_err());

        // Fractions of a counted item are refused.
        assert!(
            create_order(
                &mut f.conn,
                &f.owner,
                &PoInput {
                    lines: vec![line(f.cola, "1.5", "18")],
                    ..input.clone()
                },
                t0()
            )
            .is_err()
        );

        let before = stock(&f.conn, f.cola)?;
        let quick = quick_receive(&mut f.conn, &f.owner, &input, Some("SI-889"), t0())?;
        assert_eq!(quick.status, PoStatus::Received);
        assert_eq!(quick.receipts[0].supplier_doc_no.as_deref(), Some("SI-889"));
        assert_eq!(stock(&f.conn, f.cola)?, before + 12_000);

        let cashier = SessionUser {
            role: Role::Cashier,
            ..f.owner.clone()
        };
        assert!(matches!(
            create_order(&mut f.conn, &cashier, &input, t0()),
            Err(AppError::Forbidden(_))
        ));
        Ok(())
    }

    #[test]
    fn suppliers_validate_and_count_open_orders() -> AppResult<()> {
        let mut f = fx()?;
        let dup = save_supplier(
            &mut f.conn,
            &f.owner,
            None,
            &SupplierInput {
                name: "acme distributors".into(),
                is_active: true,
                ..Default::default()
            },
            t0(),
        );
        assert!(dup.is_err());
        let bad_email = save_supplier(
            &mut f.conn,
            &f.owner,
            None,
            &SupplierInput {
                name: "Other".into(),
                email: Some("nope".into()),
                is_active: true,
                ..Default::default()
            },
            t0(),
        );
        assert!(bad_email.is_err());
        order(&mut f)?;
        let list = list_suppliers(&f.conn, false)?;
        assert_eq!(list[0].open_orders, 1);
        assert_eq!(
            list_orders(&f.conn, Some("ordered"), None, Some("acme"))?.len(),
            1
        );
        assert!(!suggest_low_stock(&f.conn)?.iter().any(|l| l.qty_milli <= 0));
        Ok(())
    }
}
