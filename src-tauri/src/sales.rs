//! Checkout: quote, post (one atomic transaction), void, recent sales, held carts.
//!
//! The cart sent by the UI is only `(product_id, qty_milli)` pairs plus an optional
//! discount and payments. Prices, VAT and totals are always recomputed here from
//! the database; client-side numbers are never trusted.

use chrono::{DateTime, Duration, Utc};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::audit::{self, AuditEntry};
use crate::auth::{Role, SessionUser};
use crate::catalog::{self, Product};
use crate::clock::{manila_date, to_iso};
use crate::error::{AppError, AppResult};
use crate::money;
use crate::pricing::{self, DiscountInput, LineIn, PricedCart};
use crate::qty;
use crate::settings;
use crate::shifts;

/// Most units of one product on one line (10,000).
const MAX_LINE_QTY: i64 = 10_000 * qty::MILLI;
const MAX_LINES: usize = 200;
/// Largest cash tendered accepted: ₱1,000,000.00.
const MAX_TENDER: i64 = 100_000_000;
/// How long a manager's discount approval stays valid for the current sale.
pub const DISCOUNT_APPROVAL_MINUTES: i64 = 30;

// ============================================================== inputs

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CartLineInput {
    pub product_id: i64,
    pub qty_milli: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum PayMethod {
    Cash,
    Gcash,
    Maya,
}

impl PayMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            PayMethod::Cash => "CASH",
            PayMethod::Gcash => "GCASH",
            PayMethod::Maya => "MAYA",
        }
    }

    fn label(self) -> &'static str {
        match self {
            PayMethod::Cash => "Cash",
            PayMethod::Gcash => "GCash",
            PayMethod::Maya => "Maya",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaymentInput {
    pub method: PayMethod,
    /// Cash: amount handed over, as typed.
    pub tendered: Option<String>,
    /// E-wallet: amount paid, as typed (defaults to the remaining balance).
    pub amount: Option<String>,
    /// E-wallet: transaction reference number.
    pub reference: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckoutInput {
    pub lines: Vec<CartLineInput>,
    pub discount: Option<DiscountInput>,
    #[serde(default)]
    pub payments: Vec<PaymentInput>,
}

// ============================================================== loading & pricing

struct LoadedLine {
    product: Product,
    qty_milli: i64,
}

fn load_lines(conn: &Connection, lines: &[CartLineInput]) -> AppResult<Vec<LoadedLine>> {
    if lines.len() > MAX_LINES {
        return Err(AppError::Validation(format!(
            "A sale can have at most {MAX_LINES} lines"
        )));
    }
    lines
        .iter()
        .map(|l| {
            let product = catalog::get_product(conn, l.product_id)?;
            if !product.is_active {
                return Err(AppError::Validation(format!(
                    "{} is archived and can't be sold",
                    product.name
                )));
            }
            if l.qty_milli <= 0 || l.qty_milli > MAX_LINE_QTY {
                return Err(AppError::Validation(format!(
                    "Quantity for {} must be between 0 and 10,000",
                    product.name
                )));
            }
            if !product.is_weighted && l.qty_milli % qty::MILLI != 0 {
                return Err(AppError::Validation(format!(
                    "{} is sold per {}; use a whole number",
                    product.name, product.unit
                )));
            }
            Ok(LoadedLine {
                product,
                qty_milli: l.qty_milli,
            })
        })
        .collect()
}

fn to_pricing(lines: &[LoadedLine]) -> Vec<LineIn> {
    lines
        .iter()
        .map(|l| LineIn {
            product_id: l.product.id,
            name: l.product.name.clone(),
            unit: l.product.unit.clone(),
            unit_price: l.product.price_centavos,
            vat_type: l.product.vat_type,
            sc_pwd_type: l.product.sc_pwd_type,
            qty_milli: l.qty_milli,
        })
        .collect()
}

// ============================================================== payments

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaymentRow {
    pub method: PayMethod,
    pub amount: i64,
    pub tendered: i64,
    pub change: i64,
    pub reference: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Settlement {
    pub rows: Vec<PaymentRow>,
    pub change: i64,
}

fn validate_reference(method: PayMethod, raw: Option<&str>) -> AppResult<String> {
    let r: String = raw
        .unwrap_or_default()
        .trim()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_uppercase();
    let ok =
        (6..=40).contains(&r.len()) && r.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    if !ok {
        return Err(AppError::Validation(format!(
            "Enter the {} reference number (6–40 letters or digits)",
            method.label()
        )));
    }
    Ok(r)
}

/// Turn payment inputs into rows that exactly cover `total`; cash may exceed (change).
pub fn settle(total: i64, payments: &[PaymentInput]) -> AppResult<Settlement> {
    // Every posted sale must carry at least one payment row so it can later be
    // voided or refunded like any other sale; a ₱0.00 sale would have none.
    if total <= 0 {
        return Err(AppError::Validation(
            "The amount due must be more than ₱0.00. Reduce the discount.".into(),
        ));
    }
    if payments.is_empty() {
        return Err(AppError::Validation("Choose a payment method".into()));
    }
    if payments.len() > 3 {
        return Err(AppError::Validation("At most 3 payments per sale".into()));
    }
    if payments
        .iter()
        .filter(|p| p.method == PayMethod::Cash)
        .count()
        > 1
    {
        return Err(AppError::Validation(
            "Only one cash payment per sale".into(),
        ));
    }
    let mut rows = Vec::new();
    let mut non_cash = 0i64;
    for p in payments.iter().filter(|p| p.method != PayMethod::Cash) {
        let reference = validate_reference(p.method, p.reference.as_deref())?;
        let amount = match p.amount.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(a) => money::parse_php(a).map_err(|_| {
                AppError::Validation(format!("{} amount must be like 150.00", p.method.label()))
            })?,
            None => total - non_cash,
        };
        if amount <= 0 {
            return Err(AppError::Validation(format!(
                "{} amount must be more than ₱0.00",
                p.method.label()
            )));
        }
        non_cash += amount;
        if non_cash > total {
            return Err(AppError::Validation(
                "E-wallet payments are more than the amount due".into(),
            ));
        }
        rows.push(PaymentRow {
            method: p.method,
            amount,
            tendered: amount,
            change: 0,
            reference: Some(reference),
        });
    }
    let cash_due = total - non_cash;
    let mut change = 0;
    if let Some(cash) = payments.iter().find(|p| p.method == PayMethod::Cash) {
        let tendered = match cash
            .tendered
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(t) => money::parse_php(t).map_err(|_| {
                AppError::Validation("Cash received must be an amount like 500".into())
            })?,
            None => cash_due,
        };
        if !(0..=MAX_TENDER).contains(&tendered) {
            return Err(AppError::Validation("Cash received is out of range".into()));
        }
        if tendered < cash_due {
            return Err(AppError::Validation(format!(
                "Cash received is short by {}",
                money::format_php(cash_due - tendered)
            )));
        }
        if cash_due > 0 {
            change = tendered - cash_due;
            rows.push(PaymentRow {
                method: PayMethod::Cash,
                amount: cash_due,
                tendered,
                change,
                reference: None,
            });
        }
    } else if cash_due > 0 {
        return Err(AppError::Validation(format!(
            "{} is still due",
            money::format_php(cash_due)
        )));
    }
    Ok(Settlement { rows, change })
}

// ============================================================== quote

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StockWarning {
    pub product_id: i64,
    pub name: String,
    pub available_milli: i64,
    pub requested_milli: i64,
    pub expired_milli: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaymentPreview {
    pub ok: bool,
    pub change: i64,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Quote {
    #[serde(flatten)]
    pub priced: PricedCart,
    pub stock_warnings: Vec<StockWarning>,
    pub payment: Option<PaymentPreview>,
}

fn stock_warnings(conn: &Connection, lines: &[LoadedLine]) -> AppResult<Vec<StockWarning>> {
    let mut out: Vec<StockWarning> = Vec::new();
    let today = manila_date(Utc::now());
    for l in lines.iter().filter(|l| l.product.track_stock) {
        // Same product may appear on several lines: compare the combined quantity.
        let requested: i64 = lines
            .iter()
            .filter(|x| x.product.id == l.product.id)
            .map(|x| x.qty_milli)
            .sum();
        if out.iter().any(|w| w.product_id == l.product.id) {
            continue;
        }
        let expired: i64 = conn.query_row(
            "SELECT COALESCE(SUM(qty_remaining_milli),0) FROM product_batches
             WHERE product_id=?1 AND qty_remaining_milli>0
               AND expiry_date IS NOT NULL AND expiry_date<?2",
            params![l.product.id, today],
            |r| r.get(0),
        )?;
        if requested > l.product.stock_qty_milli || expired > 0 {
            out.push(StockWarning {
                product_id: l.product.id,
                name: l.product.name.clone(),
                available_milli: l.product.stock_qty_milli,
                requested_milli: requested,
                expired_milli: expired,
            });
        }
    }
    Ok(out)
}

/// Price a cart for display. Never writes anything.
pub fn quote(conn: &Connection, input: &CheckoutInput) -> AppResult<Quote> {
    let loaded = load_lines(conn, &input.lines)?;
    let cfg = pricing::load_config(conn)?;
    let priced = pricing::price_cart(&to_pricing(&loaded), input.discount.as_ref(), &cfg)?;
    let payment =
        (!input.payments.is_empty()).then(|| match settle(priced.totals.total, &input.payments) {
            Ok(s) => PaymentPreview {
                ok: true,
                change: s.change,
                message: None,
            },
            Err(e) => PaymentPreview {
                ok: false,
                change: 0,
                message: Some(e.to_string()),
            },
        });
    Ok(Quote {
        stock_warnings: stock_warnings(conn, &loaded)?,
        priced,
        payment,
    })
}

// ============================================================== approvals

/// A manager's approval to apply a discount to the current sale, held server-side.
#[derive(Debug, Clone)]
pub struct DiscountApproval {
    pub approver_id: i64,
    pub discount: DiscountInput,
    pub lines: Vec<CartLineInput>,
    pub at: DateTime<Utc>,
}

/// Who approved the discount on this sale. Managers/owners approve their own.
pub fn discount_approver(
    actor: &SessionUser,
    discount: &DiscountInput,
    lines: &[CartLineInput],
    approval: Option<&DiscountApproval>,
    now: DateTime<Utc>,
) -> AppResult<i64> {
    if actor.role >= Role::Manager {
        return Ok(actor.id);
    }
    match approval {
        Some(a)
            if a.discount == *discount
                && a.lines == lines
                && now - a.at <= Duration::minutes(DISCOUNT_APPROVAL_MINUTES) =>
        {
            Ok(a.approver_id)
        }
        _ => Err(AppError::Forbidden(
            "This discount needs a manager's approval".into(),
        )),
    }
}

pub fn cashier_void_needs_approval(conn: &Connection, actor: &SessionUser) -> AppResult<bool> {
    if actor.role >= Role::Manager {
        return Ok(false);
    }
    Ok(
        crate::settings::get(conn, "security.cashier_void_needs_approval")?.as_deref()
            != Some("false"),
    )
}

/// Audit a line removed / reduced before payment.
pub fn audit_line_void(
    conn: &Connection,
    actor: &SessionUser,
    approver: Option<i64>,
    product_id: i64,
    qty_milli: i64,
    reason: Option<&str>,
) -> AppResult<()> {
    if qty_milli <= 0 || qty_milli > MAX_LINE_QTY {
        return Err(AppError::Validation(
            "Removed quantity must be between 0 and 10,000".into(),
        ));
    }
    let p = catalog::get_product(conn, product_id)?;
    audit::write(
        conn,
        &AuditEntry {
            user_id: Some(actor.id),
            approved_by: approver,
            action: "cart.void_line",
            entity: Some("products"),
            entity_id: Some(product_id.to_string()),
            after: Some(serde_json::json!({
                "name": p.name, "qtyMilli": qty_milli, "unitPriceCentavos": p.price_centavos
            })),
            reason,
            ..Default::default()
        },
    )?;
    Ok(())
}

// ============================================================== post

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PostedSale {
    pub sale_id: i64,
    pub doc_no: String,
    pub posted_at: String,
    pub totals: pricing::Totals,
    pub payments: Vec<PaymentRow>,
    pub change: i64,
    pub drawer_kick_error: Option<String>,
}

/// Next number in a series. Must run inside the caller's transaction; the
/// trigger on `receipt_counters` guarantees a +1 step and the trigger on
/// `sales` ties the sale to this exact number, so numbers are gap-free.
fn next_doc_no(conn: &Connection, base: &str) -> AppResult<(String, i64, String)> {
    let series = crate::terminals::series_key(base);
    conn.execute(
        "UPDATE receipt_counters SET last_seq = last_seq + 1 WHERE series = ?1",
        [&series],
    )?;
    let (prefix, seq): (String, i64) = conn.query_row(
        "SELECT prefix, last_seq FROM receipt_counters WHERE series = ?1",
        [&series],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let doc_no = format!("{prefix}-{seq:08}");
    Ok((series, seq, doc_no))
}

/// Post a sale. `discount_approval` is the server-held approval (if any).
pub fn post_sale(
    conn: &mut Connection,
    actor: &SessionUser,
    input: &CheckoutInput,
    discount_approval: Option<&DiscountApproval>,
    now: DateTime<Utc>,
) -> AppResult<PostedSale> {
    let shift = shifts::current(conn)?
        .ok_or_else(|| AppError::Validation("Open a shift before selling".into()))?;
    let loaded = load_lines(conn, &input.lines)?;
    if loaded.is_empty() {
        return Err(AppError::Validation("The cart is empty".into()));
    }
    let cfg = pricing::load_config(conn)?;
    let priced = pricing::price_cart(&to_pricing(&loaded), input.discount.as_ref(), &cfg)?;
    let approver = match &input.discount {
        Some(d) => {
            pricing::validate_customer(d, &priced)?;
            Some(discount_approver(
                actor,
                d,
                &input.lines,
                discount_approval,
                now,
            )?)
        }
        None => None,
    };
    let t = &priced.totals;
    let settlement = settle(t.total, &input.payments)?;
    let invoice_profile = settings::get_all(conn)?
        .into_iter()
        .filter(|(key, _)| key.starts_with("business.") || key.starts_with("bir."))
        .collect::<std::collections::BTreeMap<_, _>>();
    let invoice_profile_json = serde_json::to_string(&invoice_profile)
        .map_err(|e| AppError::Internal(format!("could not snapshot invoice settings: {e}")))?;
    let ts = to_iso(now);

    let tx = conn.transaction()?;
    let (series, seq, doc_no) = next_doc_no(&tx, "SALE")?;
    let customer = input.discount.as_ref().and_then(DiscountInput::customer);
    tx.execute(
        "INSERT INTO sales (kind, series, seq, doc_no, shift_id, user_id, approved_by, posted_at,
            business_date, gross_centavos, discount_centavos, vat_exemption_centavos,
            vatable_sales_centavos, vat_centavos, vat_exempt_sales_centavos,
            zero_rated_sales_centavos, total_centavos, customer_name, customer_tin,
            invoice_profile_json)
         VALUES ('SALE', ?19, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)",
        params![
            seq,
            doc_no,
            shift.id,
            actor.id,
            approver,
            ts,
            manila_date(now),
            t.gross,
            t.discount,
            t.vat_exemption,
            t.vatable,
            t.vat,
            t.vat_exempt,
            t.zero_rated,
            t.total,
            customer.map(|c| c.customer_name.trim().to_owned()),
            customer.and_then(|c| c.tin.as_deref().map(str::trim).map(str::to_owned)),
            invoice_profile_json,
            series,
        ],
    )?;
    let sale_id = tx.last_insert_rowid();

    for (i, (l, o)) in loaded.iter().zip(&priced.lines).enumerate() {
        tx.execute(
            "INSERT INTO sale_items (sale_id, line_no, product_id, sku, barcode, name, unit,
                vat_type, qty_milli, unit_price_centavos, unit_cost_centavos, gross_centavos,
                discount_centavos, vat_exemption_centavos, vatable_centavos, vat_centavos,
                vat_exempt_centavos, zero_rated_centavos, net_centavos, discount_kind)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)",
            params![
                sale_id,
                i64::try_from(i + 1).unwrap_or(i64::MAX),
                l.product.id,
                l.product.sku,
                l.product.barcode,
                l.product.name,
                l.product.unit,
                l.product.vat_type.as_str(),
                l.qty_milli,
                l.product.price_centavos,
                l.product.cost_centavos,
                o.gross,
                o.discount,
                o.vat_exemption,
                o.vatable,
                o.vat,
                o.vat_exempt,
                o.zero_rated,
                o.net,
                o.discount_kind.map(pricing::LineDiscountKind::as_str),
            ],
        )?;
        if l.product.track_stock {
            tx.execute(
                "UPDATE products SET stock_qty_milli = stock_qty_milli - ?1 WHERE id = ?2",
                params![l.qty_milli, l.product.id],
            )?;
            crate::inventory::record_sale_stock(
                &tx,
                l.product.id,
                l.qty_milli,
                l.product.cost_centavos,
                sale_id,
                actor.id,
                &ts,
            )?;
        }
    }

    if let Some(d) = &input.discount {
        let rate_bp = match d {
            DiscountInput::Percent { rate } => Some(pricing::parse_percent_bp(rate)?),
            DiscountInput::Senior(_) | DiscountInput::Pwd(_) => Some(cfg.sc_pwd_bp),
            DiscountInput::Amount { .. } => None,
        };
        tx.execute(
            "INSERT INTO sale_discounts (sale_id, kind, rate_bp, amount_centavos, customer_name,
                customer_id_no, customer_tin, approved_by)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                sale_id,
                d.kind(),
                rate_bp,
                t.discount,
                customer.map(|c| c.customer_name.trim().to_owned()),
                customer.map(|c| c.id_no.trim().to_owned()),
                customer.and_then(|c| c.tin.as_deref().map(str::trim).map(str::to_owned)),
                approver,
            ],
        )?;
        audit::write(
            &tx,
            &AuditEntry {
                user_id: Some(actor.id),
                approved_by: approver,
                action: "discount.apply",
                entity: Some("sales"),
                entity_id: Some(sale_id.to_string()),
                after: Some(serde_json::json!({
                    "docNo": doc_no, "kind": d.kind(), "amountCentavos": t.discount,
                    "vatExemptionCentavos": t.vat_exemption
                })),
                ..Default::default()
            },
        )?;
    }

    for p in &settlement.rows {
        tx.execute(
            "INSERT INTO payments (sale_id, method, amount_centavos, tendered_centavos,
                change_centavos, reference_no, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                sale_id,
                p.method.as_str(),
                p.amount,
                p.tendered,
                p.change,
                p.reference,
                ts
            ],
        )?;
    }

    tx.execute(
        "UPDATE accumulators SET grand_total_centavos = grand_total_centavos + ?1,
            accumulated_gross_centavos = accumulated_gross_centavos + ?2, updated_at = ?3
         WHERE id = ?4",
        params![t.total, t.gross, ts, crate::terminals::current()],
    )?;
    audit::write(
        &tx,
        &AuditEntry {
            user_id: Some(actor.id),
            approved_by: approver,
            action: "sale.post",
            entity: Some("sales"),
            entity_id: Some(sale_id.to_string()),
            after: Some(serde_json::json!({
                "docNo": doc_no, "totalCentavos": t.total, "lines": t.line_count,
                "methods": settlement.rows.iter().map(|r| r.method.as_str()).collect::<Vec<_>>(),
            })),
            ..Default::default()
        },
    )?;
    tx.commit()?;

    Ok(PostedSale {
        sale_id,
        doc_no,
        posted_at: ts,
        totals: priced.totals,
        change: settlement.change,
        payments: settlement.rows,
        drawer_kick_error: None,
    })
}

// ============================================================== void

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoidResult {
    pub void_id: i64,
    pub void_doc_no: String,
    pub original_doc_no: String,
    pub total: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RefundResult {
    pub refund_id: i64,
    pub refund_doc_no: String,
    pub original_doc_no: String,
    pub total: i64,
}

/// Refund an entire sale with a separate immutable RF record. Refunds may
/// reference sales from prior shifts, but are always issued on the open shift.
pub fn refund_sale(
    conn: &mut Connection,
    actor: &SessionUser,
    approver: i64,
    sale_id: i64,
    reason: &str,
    now: DateTime<Utc>,
) -> AppResult<RefundResult> {
    let reason = reason.trim();
    if !(3..=200).contains(&reason.chars().count()) {
        return Err(AppError::Validation(
            "Give a reason for the refund (3–200 characters)".into(),
        ));
    }
    let shift =
        shifts::current(conn)?.ok_or_else(|| AppError::Validation("Open a shift first".into()))?;
    let ts = to_iso(now);
    let tx = conn.transaction()?;
    let original: Option<(String, String, i64)> = tx
        .query_row(
            "SELECT kind, doc_no, total_centavos FROM sales WHERE id = ?1",
            [sale_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let (kind, doc_no, total) =
        original.ok_or_else(|| AppError::NotFound(format!("sale {sale_id}")))?;
    if kind != "SALE" || total <= 0 {
        return Err(AppError::Validation(
            "Only posted sales can be refunded".into(),
        ));
    }
    let already_reversed: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM sales WHERE kind IN ('VOID', 'REFUND') AND ref_sale_id = ?1)",
        [sale_id],
        |r| r.get(0),
    )?;
    if already_reversed {
        return Err(AppError::Validation(format!(
            "{doc_no} was already voided or refunded"
        )));
    }

    let (series, seq, refund_doc) = next_doc_no(&tx, "REFUND")?;
    tx.execute(
        "INSERT INTO sales (kind, series, seq, doc_no, ref_sale_id, shift_id, user_id, approved_by,
            posted_at, business_date, gross_centavos, discount_centavos, vat_exemption_centavos,
            vatable_sales_centavos, vat_centavos, vat_exempt_sales_centavos,
            zero_rated_sales_centavos, total_centavos, customer_name, customer_tin, reason,
            invoice_profile_json)
         SELECT 'REFUND', ?10, ?1, ?2, id, ?3, ?4, ?5, ?6, ?7, -gross_centavos,
            -discount_centavos, -vat_exemption_centavos, -vatable_sales_centavos, -vat_centavos,
            -vat_exempt_sales_centavos, -zero_rated_sales_centavos, -total_centavos,
            customer_name, customer_tin, ?8, invoice_profile_json
         FROM sales WHERE id = ?9",
        params![
            seq,
            refund_doc,
            shift.id,
            actor.id,
            approver,
            ts,
            manila_date(now),
            reason,
            sale_id,
            series
        ],
    )?;
    let refund_id = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO sale_items (sale_id, line_no, product_id, sku, barcode, name, unit, vat_type,
            qty_milli, unit_price_centavos, unit_cost_centavos, gross_centavos, discount_centavos,
            vat_exemption_centavos, vatable_centavos, vat_centavos, vat_exempt_centavos,
            zero_rated_centavos, net_centavos, discount_kind)
         SELECT ?1, line_no, product_id, sku, barcode, name, unit, vat_type, -qty_milli,
            unit_price_centavos, unit_cost_centavos, -gross_centavos, -discount_centavos,
            -vat_exemption_centavos, -vatable_centavos, -vat_centavos, -vat_exempt_centavos,
            -zero_rated_centavos, -net_centavos, discount_kind
         FROM sale_items WHERE sale_id = ?2 ORDER BY line_no",
        params![refund_id, sale_id],
    )?;
    tx.execute(
        "INSERT INTO payments (sale_id, method, amount_centavos, tendered_centavos,
            change_centavos, reference_no, created_at)
         SELECT ?1, method, -amount_centavos, 0, 0, reference_no, ?2
         FROM payments WHERE sale_id = ?3",
        params![refund_id, ts, sale_id],
    )?;
    crate::inventory::restore_sale_stock(
        &tx, sale_id, "REFUND", "refund", refund_id, reason, actor.id, &ts,
    )?;
    tx.execute(
        "UPDATE accumulators SET accumulated_refund_centavos = accumulated_refund_centavos + ?1,
            updated_at = ?2 WHERE id = ?3",
        params![total, ts, crate::terminals::current()],
    )?;
    audit::write(
        &tx,
        &AuditEntry {
            user_id: Some(actor.id),
            approved_by: Some(approver),
            action: "sale.refund",
            entity: Some("sales"),
            entity_id: Some(sale_id.to_string()),
            before: Some(serde_json::json!({ "docNo": doc_no, "totalCentavos": total })),
            after: Some(serde_json::json!({ "refundDocNo": refund_doc })),
            reason: Some(reason),
        },
    )?;
    tx.commit()?;
    Ok(RefundResult {
        refund_id,
        refund_doc_no: refund_doc,
        original_doc_no: doc_no,
        total,
    })
}

/// Void a posted sale from the current shift. Creates a separate VOID record
/// (own VD- number) with negated amounts; the original is never modified.
pub fn void_sale(
    conn: &mut Connection,
    actor: &SessionUser,
    approver: i64,
    sale_id: i64,
    reason: &str,
    now: DateTime<Utc>,
) -> AppResult<VoidResult> {
    let reason = reason.trim();
    if !(3..=200).contains(&reason.chars().count()) {
        return Err(AppError::Validation(
            "Give a reason for the void (3–200 characters)".into(),
        ));
    }
    let shift =
        shifts::current(conn)?.ok_or_else(|| AppError::Validation("Open a shift first".into()))?;
    let (kind, doc_no, sale_shift, total): (String, String, i64, i64) = conn
        .query_row(
            "SELECT kind, doc_no, shift_id, total_centavos FROM sales WHERE id = ?1",
            [sale_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("sale {sale_id}")))?;
    if kind != "SALE" {
        return Err(AppError::Validation("Only sales can be voided".into()));
    }
    let already: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM sales WHERE kind IN ('VOID', 'REFUND') AND ref_sale_id = ?1)",
        [sale_id],
        |r| r.get(0),
    )?;
    if already {
        return Err(AppError::Validation(format!(
            "{doc_no} was already voided or refunded"
        )));
    }
    if sale_shift != shift.id {
        return Err(AppError::Validation(
            "Only sales from the current shift can be voided. Earlier sales need a refund.".into(),
        ));
    }
    let ts = to_iso(now);

    let tx = conn.transaction()?;
    let (series, seq, void_doc) = next_doc_no(&tx, "VOID")?;
    tx.execute(
        "INSERT INTO sales (kind, series, seq, doc_no, ref_sale_id, shift_id, user_id, approved_by,
            posted_at, business_date, gross_centavos, discount_centavos, vat_exemption_centavos,
            vatable_sales_centavos, vat_centavos, vat_exempt_sales_centavos,
            zero_rated_sales_centavos, total_centavos, customer_name, customer_tin, reason,
            invoice_profile_json)
         SELECT 'VOID', ?10, ?1, ?2, id, ?3, ?4, ?5, ?6, ?7, -gross_centavos,
            -discount_centavos, -vat_exemption_centavos, -vatable_sales_centavos, -vat_centavos,
            -vat_exempt_sales_centavos, -zero_rated_sales_centavos, -total_centavos,
            customer_name, customer_tin, ?8, invoice_profile_json
         FROM sales WHERE id = ?9",
        params![
            seq,
            void_doc,
            shift.id,
            actor.id,
            approver,
            ts,
            manila_date(now),
            reason,
            sale_id,
            series
        ],
    )?;
    let void_id = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO sale_items (sale_id, line_no, product_id, sku, barcode, name, unit, vat_type,
            qty_milli, unit_price_centavos, unit_cost_centavos, gross_centavos, discount_centavos,
            vat_exemption_centavos, vatable_centavos, vat_centavos, vat_exempt_centavos,
            zero_rated_centavos, net_centavos, discount_kind)
         SELECT ?1, line_no, product_id, sku, barcode, name, unit, vat_type, -qty_milli,
            unit_price_centavos, unit_cost_centavos, -gross_centavos, -discount_centavos,
            -vat_exemption_centavos, -vatable_centavos, -vat_centavos, -vat_exempt_centavos,
            -zero_rated_centavos, -net_centavos, discount_kind
         FROM sale_items WHERE sale_id = ?2 ORDER BY line_no",
        params![void_id, sale_id],
    )?;
    tx.execute(
        "INSERT INTO payments (sale_id, method, amount_centavos, tendered_centavos,
            change_centavos, reference_no, created_at)
         SELECT ?1, method, -amount_centavos, 0, 0, reference_no, ?2
         FROM payments WHERE sale_id = ?3",
        params![void_id, ts, sale_id],
    )?;
    crate::inventory::restore_sale_stock(
        &tx, sale_id, "VOID", "void", void_id, reason, actor.id, &ts,
    )?;
    tx.execute(
        "UPDATE accumulators SET accumulated_void_centavos = accumulated_void_centavos + ?1,
            updated_at = ?2 WHERE id = ?3",
        params![total, ts, crate::terminals::current()],
    )?;
    audit::write(
        &tx,
        &AuditEntry {
            user_id: Some(actor.id),
            approved_by: Some(approver),
            action: "sale.void",
            entity: Some("sales"),
            entity_id: Some(sale_id.to_string()),
            before: Some(serde_json::json!({ "docNo": doc_no, "totalCentavos": total })),
            after: Some(serde_json::json!({ "voidDocNo": void_doc })),
            reason: Some(reason),
        },
    )?;
    tx.commit()?;
    Ok(VoidResult {
        void_id,
        void_doc_no: void_doc,
        original_doc_no: doc_no,
        total,
    })
}

// ============================================================== recent sales

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaleSummary {
    pub id: i64,
    pub doc_no: String,
    pub kind: String,
    pub posted_at: String,
    pub total: i64,
    pub cashier: String,
    pub methods: String,
    pub voided_by_doc_no: Option<String>,
    pub refunded_by_doc_no: Option<String>,
    pub ref_doc_no: Option<String>,
    pub line_count: i64,
    /// Names of the first few items, for the list row.
    pub items_preview: String,
    pub current_shift: bool,
}

/// Recent posted sales and their compensating records, newest first.
pub fn recent_sales(conn: &Connection, limit: i64) -> AppResult<Vec<SaleSummary>> {
    let current_shift_id = shifts::current(conn)?.map(|s| s.id);
    let mut stmt = conn.prepare(
        "SELECT s.id, s.doc_no, s.kind, s.posted_at, s.total_centavos, u.full_name,
            COALESCE((SELECT GROUP_CONCAT(DISTINCT method) FROM payments p WHERE p.sale_id = s.id), ''),
            (SELECT v.doc_no FROM sales v WHERE v.kind = 'VOID' AND v.ref_sale_id = s.id),
            (SELECT r.doc_no FROM sales r WHERE r.kind = 'REFUND' AND r.ref_sale_id = s.id),
            (SELECT o.doc_no FROM sales o WHERE o.id = s.ref_sale_id),
            (SELECT COUNT(*) FROM sale_items i WHERE i.sale_id = s.id), s.shift_id,
            COALESCE((SELECT GROUP_CONCAT(name, ', ') FROM (SELECT name FROM sale_items n
                WHERE n.sale_id = s.id ORDER BY n.line_no LIMIT 3)), '')
         FROM sales s JOIN users u ON u.id = s.user_id
         ORDER BY s.id DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map(params![limit.clamp(1, 500)], |r| {
        let shift_id: i64 = r.get(11)?;
        Ok(SaleSummary {
            id: r.get(0)?,
            doc_no: r.get(1)?,
            kind: r.get(2)?,
            posted_at: r.get(3)?,
            total: r.get(4)?,
            cashier: r.get(5)?,
            methods: r.get(6)?,
            voided_by_doc_no: r.get(7)?,
            refunded_by_doc_no: r.get(8)?,
            ref_doc_no: r.get(9)?,
            line_count: r.get(10)?,
            items_preview: r.get(12)?,
            current_shift: current_shift_id == Some(shift_id),
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

// ============================================================== sale detail

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DocLink {
    pub id: i64,
    pub doc_no: String,
}

/// Stored totals of a posted record (negated for voids and refunds).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SaleTotals {
    pub gross: i64,
    pub discount: i64,
    pub vat_exemption: i64,
    pub vatable: i64,
    pub vat: i64,
    pub vat_exempt: i64,
    pub zero_rated: i64,
    /// Amount due.
    pub total: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaleItemDetail {
    pub line_no: i64,
    pub product_id: i64,
    pub name: String,
    pub sku: String,
    pub unit: String,
    pub vat_type: String,
    pub qty_milli: i64,
    pub unit_price: i64,
    pub gross: i64,
    pub discount: i64,
    pub vat_exemption: i64,
    pub net: i64,
    pub discount_kind: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaymentDetail {
    pub method: String,
    pub amount: i64,
    pub tendered: i64,
    pub change: i64,
    pub reference: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscountDetail {
    pub kind: String,
    pub rate_bp: Option<i64>,
    pub amount: i64,
    pub customer_name: Option<String>,
    pub customer_id_no: Option<String>,
    pub customer_tin: Option<String>,
    pub approved_by: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub ts: String,
    pub action: String,
    /// Which document of the family (sale, its void or refund) the entry is about.
    pub doc_no: String,
    pub user: Option<String>,
    pub approved_by: Option<String>,
    pub reason: Option<String>,
    pub details: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaleDetail {
    pub id: i64,
    pub doc_no: String,
    pub kind: String,
    pub posted_at: String,
    pub business_date: String,
    pub shift_id: i64,
    pub current_shift: bool,
    pub cashier: String,
    pub approved_by: Option<String>,
    pub reason: Option<String>,
    pub customer_name: Option<String>,
    pub customer_tin: Option<String>,
    /// The original sale, for a VOID or REFUND record.
    pub original: Option<DocLink>,
    pub voided_by: Option<DocLink>,
    pub refunded_by: Option<DocLink>,
    pub totals: SaleTotals,
    pub items: Vec<SaleItemDetail>,
    pub payments: Vec<PaymentDetail>,
    /// Sum of payment amounts (what settled the total).
    pub amount_paid: i64,
    /// Sum of amounts handed over (cash tendered plus e-wallet amounts).
    pub tendered: i64,
    pub change: i64,
    pub discount: Option<DiscountDetail>,
    /// Audit trail for the sale and its void/refund, oldest first.
    pub history: Vec<HistoryEntry>,
}

fn reversal(conn: &Connection, sale_id: i64, kind: &str) -> AppResult<Option<DocLink>> {
    Ok(conn
        .query_row(
            "SELECT id, doc_no FROM sales WHERE kind = ?1 AND ref_sale_id = ?2",
            params![kind, sale_id],
            |r| {
                Ok(DocLink {
                    id: r.get(0)?,
                    doc_no: r.get(1)?,
                })
            },
        )
        .optional()?)
}

/// Everything recorded about one posted record. Read-only.
pub fn sale_detail(conn: &Connection, sale_id: i64) -> AppResult<SaleDetail> {
    let current_shift_id = shifts::current(conn)?.map(|s| s.id);
    #[allow(clippy::type_complexity)]
    let head: Option<(
        String,
        String,
        String,
        String,
        i64,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<i64>,
        SaleTotals,
    )> = conn
        .query_row(
            "SELECT s.doc_no, s.kind, s.posted_at, s.business_date, s.shift_id, u.full_name,
                ap.full_name, s.reason, s.customer_name, s.customer_tin, s.ref_sale_id,
                s.gross_centavos, s.discount_centavos, s.vat_exemption_centavos,
                s.vatable_sales_centavos, s.vat_centavos, s.vat_exempt_sales_centavos,
                s.zero_rated_sales_centavos, s.total_centavos
             FROM sales s JOIN users u ON u.id = s.user_id
             LEFT JOIN users ap ON ap.id = s.approved_by
             WHERE s.id = ?1",
            [sale_id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                    r.get(9)?,
                    r.get(10)?,
                    SaleTotals {
                        gross: r.get(11)?,
                        discount: r.get(12)?,
                        vat_exemption: r.get(13)?,
                        vatable: r.get(14)?,
                        vat: r.get(15)?,
                        vat_exempt: r.get(16)?,
                        zero_rated: r.get(17)?,
                        total: r.get(18)?,
                    },
                ))
            },
        )
        .optional()?;
    let (
        doc_no,
        kind,
        posted_at,
        business_date,
        shift_id,
        cashier,
        approved_by,
        reason,
        customer_name,
        customer_tin,
        ref_sale_id,
        totals,
    ) = head.ok_or_else(|| AppError::NotFound(format!("sale {sale_id}")))?;

    let original = match ref_sale_id {
        Some(id) => Some(DocLink {
            id,
            doc_no: conn.query_row("SELECT doc_no FROM sales WHERE id = ?1", [id], |r| r.get(0))?,
        }),
        None => None,
    };
    let (voided_by, refunded_by) = if kind == "SALE" {
        (
            reversal(conn, sale_id, "VOID")?,
            reversal(conn, sale_id, "REFUND")?,
        )
    } else {
        (None, None)
    };

    let mut stmt = conn.prepare(
        "SELECT line_no, product_id, name, sku, unit, vat_type, qty_milli, unit_price_centavos,
            gross_centavos, discount_centavos, vat_exemption_centavos, net_centavos, discount_kind
         FROM sale_items WHERE sale_id = ?1 ORDER BY line_no",
    )?;
    let items = stmt
        .query_map([sale_id], |r| {
            Ok(SaleItemDetail {
                line_no: r.get(0)?,
                product_id: r.get(1)?,
                name: r.get(2)?,
                sku: r.get(3)?,
                unit: r.get(4)?,
                vat_type: r.get(5)?,
                qty_milli: r.get(6)?,
                unit_price: r.get(7)?,
                gross: r.get(8)?,
                discount: r.get(9)?,
                vat_exemption: r.get(10)?,
                net: r.get(11)?,
                discount_kind: r.get(12)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let mut stmt = conn.prepare(
        "SELECT method, amount_centavos, tendered_centavos, change_centavos, reference_no
         FROM payments WHERE sale_id = ?1 ORDER BY id",
    )?;
    let payments = stmt
        .query_map([sale_id], |r| {
            Ok(PaymentDetail {
                method: r.get(0)?,
                amount: r.get(1)?,
                tendered: r.get(2)?,
                change: r.get(3)?,
                reference: r.get(4)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    // Discounts are stored on the original sale; a void/refund shows the original's.
    let discount_sale = ref_sale_id.unwrap_or(sale_id);
    let discount = conn
        .query_row(
            "SELECT d.kind, d.rate_bp, d.amount_centavos, d.customer_name, d.customer_id_no,
                d.customer_tin, u.full_name
             FROM sale_discounts d LEFT JOIN users u ON u.id = d.approved_by
             WHERE d.sale_id = ?1 LIMIT 1",
            [discount_sale],
            |r| {
                Ok(DiscountDetail {
                    kind: r.get(0)?,
                    rate_bp: r.get(1)?,
                    amount: r.get(2)?,
                    customer_name: r.get(3)?,
                    customer_id_no: r.get(4)?,
                    customer_tin: r.get(5)?,
                    approved_by: r.get(6)?,
                })
            },
        )
        .optional()?;

    // One timeline for the whole family: the original sale and its void/refund.
    let root = ref_sale_id.unwrap_or(sale_id);
    let mut family: Vec<(i64, String)> = vec![(
        root,
        original
            .as_ref()
            .map_or_else(|| doc_no.clone(), |o| o.doc_no.clone()),
    )];
    let root_reversals = if root == sale_id {
        vec![voided_by.clone(), refunded_by.clone()]
    } else {
        vec![
            reversal(conn, root, "VOID")?,
            reversal(conn, root, "REFUND")?,
        ]
    };
    family.extend(
        root_reversals
            .into_iter()
            .flatten()
            .map(|l| (l.id, l.doc_no)),
    );
    let ids: Vec<String> = family.iter().map(|(id, _)| id.to_string()).collect();
    let placeholders = vec!["?"; ids.len()].join(",");
    let mut stmt = conn.prepare(&format!(
        "SELECT a.ts, a.action, a.entity_id, u.full_name, ap.full_name, a.reason, a.after_json
         FROM audit_log a
         LEFT JOIN users u ON u.id = a.user_id
         LEFT JOIN users ap ON ap.id = a.approved_by
         WHERE a.entity = 'sales' AND a.entity_id IN ({placeholders})
         ORDER BY a.id"
    ))?;
    let history = stmt
        .query_map(rusqlite::params_from_iter(ids.iter()), |r| {
            let entity_id: String = r.get(2)?;
            let after: Option<String> = r.get(6)?;
            Ok(HistoryEntry {
                ts: r.get(0)?,
                action: r.get(1)?,
                doc_no: family
                    .iter()
                    .find(|(id, _)| id.to_string() == entity_id)
                    .map(|(_, d)| d.clone())
                    .unwrap_or(entity_id),
                user: r.get(3)?,
                approved_by: r.get(4)?,
                reason: r.get(5)?,
                details: after.and_then(|a| serde_json::from_str(&a).ok()),
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    Ok(SaleDetail {
        id: sale_id,
        current_shift: current_shift_id == Some(shift_id),
        amount_paid: payments.iter().map(|p| p.amount).sum(),
        tendered: payments.iter().map(|p| p.tendered).sum(),
        change: payments.iter().map(|p| p.change).sum(),
        doc_no,
        kind,
        posted_at,
        business_date,
        shift_id,
        cashier,
        approved_by,
        reason,
        customer_name,
        customer_tin,
        original,
        voided_by,
        refunded_by,
        totals,
        items,
        payments,
        discount,
        history,
    })
}

// ============================================================== held carts

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeldCart {
    pub id: i64,
    pub label: String,
    pub user_name: String,
    pub created_at: String,
    pub lines: Vec<CartLineInput>,
}

pub fn hold(
    conn: &Connection,
    actor: &SessionUser,
    label: &str,
    lines: &[CartLineInput],
    now: DateTime<Utc>,
) -> AppResult<i64> {
    if lines.is_empty() {
        return Err(AppError::Validation("Nothing to hold".into()));
    }
    load_lines(conn, lines)?; // same validation as a sale
    let label = label.trim();
    let label = if label.is_empty() {
        format!("Cart {}", crate::clock::manila_time(now))
    } else {
        label.chars().take(40).collect()
    };
    let payload = serde_json::to_string(lines)
        .map_err(|e| AppError::Internal(format!("hold payload: {e}")))?;
    conn.execute(
        "INSERT INTO held_carts (label, user_id, payload_json, created_at, terminal_id)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            label,
            actor.id,
            payload,
            to_iso(now),
            crate::terminals::current()
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn list_held(conn: &Connection) -> AppResult<Vec<HeldCart>> {
    let mut stmt = conn.prepare(
        "SELECT h.id, h.label, u.full_name, h.created_at, h.payload_json
         FROM held_carts h JOIN users u ON u.id = h.user_id
         WHERE h.terminal_id = ?1 ORDER BY h.id",
    )?;
    let raw = stmt
        .query_map([crate::terminals::current()], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    raw.into_iter()
        .map(|(id, label, user_name, created_at, payload)| {
            Ok(HeldCart {
                id,
                label,
                user_name,
                created_at,
                lines: serde_json::from_str(&payload)
                    .map_err(|e| AppError::Internal(format!("held cart {id}: {e}")))?,
            })
        })
        .collect()
}

/// Remove a held cart of this terminal and return its lines (to load into the register).
/// One statement, so two counters can never take the same cart.
pub fn take_held(conn: &Connection, id: i64) -> AppResult<Vec<CartLineInput>> {
    let payload: String = conn
        .query_row(
            "DELETE FROM held_carts WHERE id = ?1 AND terminal_id = ?2 RETURNING payload_json",
            params![id, crate::terminals::current()],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("held cart {id}")))?;
    serde_json::from_str(&payload).map_err(|e| AppError::Internal(format!("held cart {id}: {e}")))
}

// ============================================================== tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::login;
    use crate::auth::tests::{seed_users, t0};
    use crate::db::open_in_memory;
    use crate::pricing::ScPwdCustomer;

    struct Fx {
        conn: Connection,
        owner: SessionUser,
        cashier: SessionUser,
    }

    /// Users + demo catalog + an open shift.
    fn fx() -> AppResult<Fx> {
        let mut conn = open_in_memory()?;
        let owner = seed_users(&mut conn)?;
        crate::catalog::seed_demo(&mut conn, &owner, t0())?;
        shifts::open(&mut conn, &owner, "1000", t0())?;
        let cashier = login(&conn, 3, "2468", t0())?;
        Ok(Fx {
            conn,
            owner,
            cashier,
        })
    }

    fn pid(conn: &Connection, sku: &str) -> AppResult<i64> {
        Ok(
            conn.query_row("SELECT id FROM products WHERE sku = ?1", [sku], |r| {
                r.get(0)
            })?,
        )
    }

    fn stock(conn: &Connection, sku: &str) -> AppResult<i64> {
        Ok(conn.query_row(
            "SELECT stock_qty_milli FROM products WHERE sku = ?1",
            [sku],
            |r| r.get(0),
        )?)
    }

    fn cash(tendered: &str) -> Vec<PaymentInput> {
        vec![PaymentInput {
            method: PayMethod::Cash,
            tendered: Some(tendered.into()),
            amount: None,
            reference: None,
        }]
    }

    fn cart(conn: &Connection, items: &[(&str, i64)]) -> AppResult<Vec<CartLineInput>> {
        items
            .iter()
            .map(|(sku, q)| {
                Ok(CartLineInput {
                    product_id: pid(conn, sku)?,
                    qty_milli: *q,
                })
            })
            .collect()
    }

    #[test]
    fn counters_sell_at_once_with_their_own_series_and_totals() -> AppResult<()> {
        use crate::terminals::with;
        let mut f = fx()?;
        crate::terminals::create(&mut f.conn, "Counter 2", t0())?;
        // Counter 2 opens its own shift while counter 1's is open, but only one.
        with(2, || shifts::open(&mut f.conn, &f.owner, "500", t0()))?;
        assert!(with(2, || shifts::open(&mut f.conn, &f.owner, "0", t0())).is_err());

        let input = CheckoutInput {
            lines: cart(&f.conn, &[("BEV-001", 1_000)])?,
            discount: None,
            payments: cash("100"),
        };
        let a = post_sale(&mut f.conn, &f.cashier, &input, None, t0())?;
        let b = with(2, || post_sale(&mut f.conn, &f.cashier, &input, None, t0()))?;
        let c = with(2, || post_sale(&mut f.conn, &f.cashier, &input, None, t0()))?;
        assert_eq!(
            [a.doc_no.as_str(), b.doc_no.as_str(), c.doc_no.as_str()],
            ["SI-00000001", "SI-02-00000001", "SI-02-00000002"]
        );
        let gt = |conn: &Connection, id: i64| -> AppResult<i64> {
            Ok(conn.query_row(
                "SELECT grand_total_centavos FROM accumulators WHERE id = ?1",
                [id],
                |r| r.get(0),
            )?)
        };
        assert_eq!(gt(&f.conn, 2)?, 2 * gt(&f.conn, 1)?);

        // Counter 1 can't void counter 2's sale: it isn't in counter 1's shift.
        assert!(
            void_sale(
                &mut f.conn,
                &f.owner,
                f.owner.id,
                b.sale_id,
                "wrong counter",
                t0()
            )
            .is_err()
        );
        let v = with(2, || {
            void_sale(&mut f.conn, &f.owner, f.owner.id, b.sale_id, "test", t0())
        })?;
        assert_eq!(v.void_doc_no, "VD-02-00000001");
        Ok(())
    }

    #[test]
    fn held_carts_belong_to_their_counter() -> AppResult<()> {
        use crate::terminals::with;
        let mut f = fx()?;
        crate::terminals::create(&mut f.conn, "Counter 2", t0())?;
        let lines = cart(&f.conn, &[("BEV-001", 1_000)])?;
        let id = with(2, || hold(&f.conn, &f.cashier, "C2", &lines, t0()))?;
        assert!(list_held(&f.conn)?.is_empty());
        assert!(take_held(&f.conn, id).is_err());
        assert_eq!(with(2, || list_held(&f.conn))?.len(), 1);
        assert_eq!(with(2, || take_held(&f.conn, id))?.len(), 1);
        assert!(with(2, || list_held(&f.conn))?.is_empty());
        Ok(())
    }

    #[test]
    fn cash_sale_posts_everything_atomically() -> AppResult<()> {
        let mut f = fx()?;
        let before = stock(&f.conn, "BEV-001")?;
        let input = CheckoutInput {
            lines: cart(&f.conn, &[("BEV-001", 2_000), ("RIC-001", 1_500)])?,
            discount: None,
            payments: cash("500"),
        };
        let s = post_sale(&mut f.conn, &f.cashier, &input, None, t0())?;
        // 2 x 85.00 + 1.5kg x 52.00 = 170.00 + 78.00 = 248.00
        assert_eq!(s.totals.total, 24_800);
        assert_eq!(s.change, 25_200);
        assert_eq!(s.doc_no, "SI-00000001");
        assert_eq!(stock(&f.conn, "BEV-001")?, before - 2_000);
        let (gt, gross): (i64, i64) = f.conn.query_row(
            "SELECT grand_total_centavos, accumulated_gross_centavos FROM accumulators",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        assert_eq!((gt, gross), (24_800, 24_800));
        let items: i64 = f.conn.query_row(
            "SELECT COUNT(*) FROM sale_items WHERE sale_id = ?1",
            [s.sale_id],
            |r| r.get(0),
        )?;
        assert_eq!(items, 2);
        let movements: i64 = f.conn.query_row(
            "SELECT COUNT(*) FROM stock_movements WHERE kind = 'SALE' AND ref_id = ?1",
            [s.sale_id],
            |r| r.get(0),
        )?;
        assert_eq!(movements, 2);
        // Second sale gets the next number — no gaps.
        let s2 = post_sale(&mut f.conn, &f.cashier, &input, None, t0())?;
        assert_eq!(s2.doc_no, "SI-00000002");
        Ok(())
    }

    #[test]
    fn failed_post_leaves_no_trace() -> AppResult<()> {
        let mut f = fx()?;
        let before = stock(&f.conn, "BEV-001")?;
        // Simulate a crash halfway through the transaction.
        f.conn.execute_batch(
            "CREATE TRIGGER boom BEFORE INSERT ON payments BEGIN SELECT RAISE(ABORT, 'boom'); END;",
        )?;
        let input = CheckoutInput {
            lines: cart(&f.conn, &[("BEV-001", 1_000)])?,
            discount: None,
            payments: cash("100"),
        };
        assert!(post_sale(&mut f.conn, &f.cashier, &input, None, t0()).is_err());
        let (sales, last_seq): (i64, i64) = f.conn.query_row(
            "SELECT (SELECT COUNT(*) FROM sales), (SELECT last_seq FROM receipt_counters WHERE series='SALE')",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        assert_eq!((sales, last_seq), (0, 0));
        assert_eq!(stock(&f.conn, "BEV-001")?, before);
        // After the fault clears, numbering continues at 1.
        f.conn.execute_batch("DROP TRIGGER boom;")?;
        let s = post_sale(&mut f.conn, &f.cashier, &input, None, t0())?;
        assert_eq!(s.doc_no, "SI-00000001");
        Ok(())
    }

    #[test]
    fn payment_rules() -> AppResult<()> {
        // Cash short.
        assert!(settle(10_000, &cash("99.99")).is_err());
        // Exact cash, no change.
        assert_eq!(settle(10_000, &cash("100"))?.change, 0);
        // E-wallet needs a reference.
        let gcash = |r: Option<&str>| PaymentInput {
            method: PayMethod::Gcash,
            tendered: None,
            amount: None,
            reference: r.map(Into::into),
        };
        assert!(settle(10_000, &[gcash(None)]).is_err());
        assert!(settle(10_000, &[gcash(Some("12"))]).is_err());
        let s = settle(10_000, &[gcash(Some("1009 876 543 21"))])?;
        assert_eq!(s.rows[0].amount, 10_000);
        assert_eq!(s.rows[0].reference.as_deref(), Some("100987654321"));
        // Split: ₱60 GCash + cash for the rest.
        let split = settle(
            10_000,
            &[
                PaymentInput {
                    amount: Some("60".into()),
                    ..gcash(Some("ABC123456"))
                },
                cash("50").remove(0),
            ],
        )?;
        assert_eq!(split.change, 1_000);
        assert_eq!(split.rows.iter().map(|r| r.amount).sum::<i64>(), 10_000);
        // E-wallet more than due.
        assert!(
            settle(
                10_000,
                &[PaymentInput {
                    amount: Some("101".into()),
                    ..gcash(Some("ABC123456"))
                }]
            )
            .is_err()
        );
        assert!(settle(10_000, &[]).is_err());
        // Nothing due: rejected, so no sale can post without a payment row.
        assert!(settle(0, &cash("0")).is_err());
        assert!(settle(0, &cash("500")).is_err());
        Ok(())
    }

    #[test]
    fn needs_open_shift_and_valid_lines() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        let owner = seed_users(&mut conn)?;
        crate::catalog::seed_demo(&mut conn, &owner, t0())?;
        let input = CheckoutInput {
            lines: cart(&conn, &[("BEV-001", 1_000)])?,
            discount: None,
            payments: cash("100"),
        };
        assert!(post_sale(&mut conn, &owner, &input, None, t0()).is_err());
        shifts::open(&mut conn, &owner, "0", t0())?;
        // Fractional qty on a per-piece item.
        let bad = CheckoutInput {
            lines: cart(&conn, &[("BEV-001", 1_500)])?,
            ..input.clone()
        };
        assert!(post_sale(&mut conn, &owner, &bad, None, t0()).is_err());
        // Archived product.
        let id = pid(&conn, "BEV-001")?;
        crate::catalog::set_product_active(&mut conn, &owner, id, false, t0())?;
        assert!(post_sale(&mut conn, &owner, &input, None, t0()).is_err());
        Ok(())
    }

    #[test]
    fn selling_past_zero_is_allowed_but_warned() -> AppResult<()> {
        let mut f = fx()?;
        // Tomato: 1.2 kg in stock; sell 2 kg.
        let input = CheckoutInput {
            lines: cart(&f.conn, &[("FRS-005", 2_000)])?,
            discount: None,
            payments: cash("500"),
        };
        let q = quote(&f.conn, &input)?;
        assert_eq!(q.stock_warnings.len(), 1);
        post_sale(&mut f.conn, &f.cashier, &input, None, t0())?;
        assert_eq!(stock(&f.conn, "FRS-005")?, -800);
        Ok(())
    }

    #[test]
    fn full_discount_cannot_post_a_zero_sale() -> AppResult<()> {
        let mut f = fx()?;
        let before = stock(&f.conn, "BEV-001")?;
        let input = CheckoutInput {
            lines: cart(&f.conn, &[("BEV-001", 1_000)])?,
            discount: Some(DiscountInput::Percent { rate: "100".into() }),
            payments: cash("0"),
        };
        let q = quote(&f.conn, &input)?;
        assert_eq!(q.priced.totals.total, 0);
        assert!(q.payment.as_ref().is_some_and(|p| !p.ok));
        assert!(post_sale(&mut f.conn, &f.owner, &input, None, t0()).is_err());
        let (sales, last_seq): (i64, i64) = f.conn.query_row(
            "SELECT (SELECT COUNT(*) FROM sales), (SELECT last_seq FROM receipt_counters WHERE series='SALE')",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        assert_eq!((sales, last_seq), (0, 0));
        assert_eq!(stock(&f.conn, "BEV-001")?, before);
        Ok(())
    }

    #[test]
    fn sale_detail_shows_items_payment_change_and_history() -> AppResult<()> {
        let mut f = fx()?;
        let input = CheckoutInput {
            lines: cart(&f.conn, &[("BEV-001", 2_000), ("RIC-001", 1_500)])?,
            discount: None,
            payments: cash("500"),
        };
        let s = post_sale(&mut f.conn, &f.cashier, &input, None, t0())?;
        let d = sale_detail(&f.conn, s.sale_id)?;
        assert_eq!(
            (d.doc_no.as_str(), d.kind.as_str()),
            ("SI-00000001", "SALE")
        );
        assert!(d.current_shift);
        assert_eq!(d.items.len(), 2);
        assert_eq!(d.items[0].line_no, 1);
        assert_eq!(d.items[0].qty_milli, 2_000);
        assert_eq!(d.items[1].qty_milli, 1_500);
        assert_eq!(d.totals.total, s.totals.total);
        assert_eq!(d.totals.gross, s.totals.gross);
        assert_eq!(d.totals.vat, s.totals.vat);
        assert_eq!(d.amount_paid, 24_800);
        assert_eq!(d.tendered, 50_000);
        assert_eq!(d.change, 25_200);
        assert_eq!(d.payments.len(), 1);
        assert_eq!(d.payments[0].method, "CASH");
        assert!(d.discount.is_none());
        assert!(
            d.history
                .iter()
                .any(|h| h.action == "sale.post" && h.doc_no == "SI-00000001" && h.user.is_some())
        );
        assert!(d.voided_by.is_none() && d.refunded_by.is_none() && d.original.is_none());

        let recent = recent_sales(&f.conn, 5)?;
        assert_eq!(recent[0].line_count, 2);
        assert_eq!(recent[0].items_preview.split(", ").count(), 2);
        assert!(matches!(
            sale_detail(&f.conn, 9_999),
            Err(AppError::NotFound(_))
        ));
        Ok(())
    }

    #[test]
    fn sale_detail_shows_discount_customer_and_approver() -> AppResult<()> {
        let mut f = fx()?;
        let input = CheckoutInput {
            lines: cart(&f.conn, &[("CAN-001", 2_000)])?,
            discount: Some(senior()),
            payments: cash("1000"),
        };
        let s = post_sale(&mut f.conn, &f.owner, &input, None, t0())?;
        let d = sale_detail(&f.conn, s.sale_id)?;
        let disc = d
            .discount
            .ok_or_else(|| AppError::Internal("expected a discount".into()))?;
        assert_eq!(disc.kind, "SENIOR");
        assert_eq!(disc.amount, s.totals.discount);
        assert_eq!(disc.customer_name.as_deref(), Some("Lola Nena"));
        assert_eq!(disc.customer_id_no.as_deref(), Some("OSCA-123"));
        assert!(disc.approved_by.is_some());
        assert_eq!(d.change, 100_000 - s.totals.total);
        assert!(d.history.iter().any(|h| h.action == "discount.apply"));
        Ok(())
    }

    #[test]
    fn sale_detail_links_void_and_shares_one_history() -> AppResult<()> {
        let mut f = fx()?;
        let input = CheckoutInput {
            lines: cart(&f.conn, &[("BEV-001", 1_000)])?,
            discount: None,
            payments: cash("100"),
        };
        let s = post_sale(&mut f.conn, &f.cashier, &input, None, t0())?;
        let v = void_sale(&mut f.conn, &f.cashier, 2, s.sale_id, "Wrong item", t0())?;
        audit::write(
            &f.conn,
            &AuditEntry {
                user_id: Some(f.cashier.id),
                action: "receipt.printed",
                entity: Some("sales"),
                entity_id: Some(v.void_id.to_string()),
                ..Default::default()
            },
        )?;

        let original = sale_detail(&f.conn, s.sale_id)?;
        assert_eq!(
            original.voided_by.as_ref().map(|l| l.doc_no.as_str()),
            Some("VD-00000001")
        );
        let void = sale_detail(&f.conn, v.void_id)?;
        assert_eq!(void.kind, "VOID");
        assert_eq!(
            void.original.as_ref().map(|l| l.doc_no.as_str()),
            Some("SI-00000001")
        );
        assert_eq!(void.totals.total, -original.totals.total);
        assert_eq!(void.amount_paid, -original.amount_paid);
        assert_eq!(void.reason.as_deref(), Some("Wrong item"));
        assert!(void.approved_by.is_some());

        // Both views show the same family timeline, each entry tagged with its document.
        for d in [&original, &void] {
            let actions: Vec<(&str, &str)> = d
                .history
                .iter()
                .map(|h| (h.action.as_str(), h.doc_no.as_str()))
                .collect();
            assert!(actions.contains(&("sale.post", "SI-00000001")));
            assert!(actions.contains(&("sale.void", "SI-00000001")));
            assert!(actions.contains(&("receipt.printed", "VD-00000001")));
        }
        let void_entry = original
            .history
            .iter()
            .find(|h| h.action == "sale.void")
            .ok_or_else(|| AppError::Internal("void missing".into()))?;
        assert_eq!(void_entry.reason.as_deref(), Some("Wrong item"));
        assert!(void_entry.approved_by.is_some());
        Ok(())
    }

    fn senior() -> DiscountInput {
        DiscountInput::Senior(ScPwdCustomer {
            customer_name: "Lola Nena".into(),
            id_no: "OSCA-123".into(),
            tin: None,
            booklet_confirmed: true,
        })
    }

    #[test]
    fn discounts_need_approval_for_cashiers() -> AppResult<()> {
        let mut f = fx()?;
        let input = CheckoutInput {
            lines: cart(&f.conn, &[("CAN-001", 2_000)])?, // basic necessity
            discount: Some(senior()),
            payments: cash("1000"),
        };
        assert!(matches!(
            post_sale(&mut f.conn, &f.cashier, &input, None, t0()),
            Err(AppError::Forbidden(_))
        ));
        // Wrong kind / stale approvals are rejected.
        let wrong = DiscountApproval {
            approver_id: 2,
            discount: DiscountInput::Percent { rate: "20".into() },
            lines: input.lines.clone(),
            at: t0(),
        };
        assert!(post_sale(&mut f.conn, &f.cashier, &input, Some(&wrong), t0()).is_err());
        let stale = DiscountApproval {
            discount: senior(),
            ..wrong.clone()
        };
        let late = t0() + Duration::minutes(DISCOUNT_APPROVAL_MINUTES + 1);
        assert!(post_sale(&mut f.conn, &f.cashier, &input, Some(&stale), late).is_err());
        // Valid approval.
        let s = post_sale(&mut f.conn, &f.cashier, &input, Some(&stale), t0())?;
        // 2 x 42.00 = 84.00; 5% = 4.20
        assert_eq!(s.totals.sc_discount, 420);
        let (approved_by, id_no): (i64, String) = f.conn.query_row(
            "SELECT approved_by, customer_id_no FROM sale_discounts WHERE sale_id = ?1",
            [s.sale_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        assert_eq!((approved_by, id_no.as_str()), (2, "OSCA-123"));
        // Owners approve their own discounts.
        assert!(post_sale(&mut f.conn, &f.owner, &input, None, t0()).is_ok());
        Ok(())
    }

    #[test]
    fn void_reverses_everything_once() -> AppResult<()> {
        let mut f = fx()?;
        let before = stock(&f.conn, "BEV-001")?;
        let input = CheckoutInput {
            lines: cart(&f.conn, &[("BEV-001", 3_000)])?,
            discount: None,
            payments: cash("300"),
        };
        let s = post_sale(&mut f.conn, &f.cashier, &input, None, t0())?;
        assert!(void_sale(&mut f.conn, &f.cashier, 2, s.sale_id, "", t0()).is_err());
        let v = void_sale(
            &mut f.conn,
            &f.cashier,
            2,
            s.sale_id,
            "Customer changed mind",
            t0(),
        )?;
        assert_eq!(v.void_doc_no, "VD-00000001");
        assert_eq!(stock(&f.conn, "BEV-001")?, before);
        let (void_total, acc_void, gt): (i64, i64, i64) = f.conn.query_row(
            "SELECT (SELECT total_centavos FROM sales WHERE id = ?1),
                    accumulated_void_centavos, grand_total_centavos FROM accumulators",
            [v.void_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        assert_eq!(void_total, -25_500);
        assert_eq!(acc_void, 25_500);
        assert_eq!(gt, 25_500); // grand total never decreases
        // Original untouched; can't void twice; can't void a void.
        assert!(void_sale(&mut f.conn, &f.cashier, 2, s.sale_id, "again", t0()).is_err());
        assert!(void_sale(&mut f.conn, &f.cashier, 2, v.void_id, "nope", t0()).is_err());
        let recent = recent_sales(&f.conn, 10)?;
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[1].voided_by_doc_no.as_deref(), Some("VD-00000001"));
        Ok(())
    }

    #[test]
    fn refund_restores_stock_and_reconciles_current_shift_and_reports() -> AppResult<()> {
        let mut f = fx()?;
        let before = stock(&f.conn, "BEV-001")?;
        let input = CheckoutInput {
            lines: cart(&f.conn, &[("BEV-001", 1_000)])?,
            discount: None,
            payments: cash("100"),
        };
        let sale = post_sale(&mut f.conn, &f.cashier, &input, None, t0())?;
        let refund = refund_sale(
            &mut f.conn,
            &f.cashier,
            2,
            sale.sale_id,
            "Customer returned item",
            t0(),
        )?;

        assert_eq!(refund.refund_doc_no, "RF-00000001");
        assert_eq!(stock(&f.conn, "BEV-001")?, before);
        let summary = shifts::current_summary(&f.conn)?
            .ok_or_else(|| AppError::Internal("shift should remain open".into()))?;
        assert_eq!(
            summary.expected_cash_centavos,
            summary.shift.opening_cash_centavos
        );
        assert_eq!(summary.cash_reversals_centavos, -sale.totals.total);
        assert_eq!(
            (summary.refund_count, summary.refund_centavos),
            (1, sale.totals.total)
        );
        assert_eq!(summary.first_document.as_deref(), Some("SI-00000001"));
        assert_eq!(summary.last_document.as_deref(), Some("RF-00000001"));

        use crate::report_catalog::{Cell, run};
        let day = "2026-03-01";
        let daily = run(&f.conn, "sales_daily", day, day, day)?;
        let col = |t: &crate::report_catalog::ReportTable, k: &str| {
            t.columns
                .iter()
                .position(|c| c.key == k)
                .unwrap_or(usize::MAX)
        };
        assert_eq!(daily.rows[0][col(&daily, "sales")], Cell::Int(1));
        assert_eq!(daily.rows[0][col(&daily, "net")], Cell::Int(0));
        let sellers = run(&f.conn, "sales_by_product", day, day, day)?;
        assert_eq!(sellers.rows[0][col(&sellers, "qty")], Cell::Int(0));
        assert_eq!(sellers.rows[0][col(&sellers, "net")], Cell::Int(0));
        assert!(crate::inventory::verify_integrity(&f.conn)?.ok);
        Ok(())
    }

    #[test]
    fn held_carts_roundtrip() -> AppResult<()> {
        let f = fx()?;
        let lines = cart(&f.conn, &[("BEV-001", 1_000), ("RIC-001", 2_500)])?;
        assert!(hold(&f.conn, &f.cashier, "", &[], t0()).is_err());
        let id = hold(&f.conn, &f.cashier, "Ate in blue", &lines, t0())?;
        let list = list_held(&f.conn)?;
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].label, "Ate in blue");
        let back = take_held(&f.conn, id)?;
        assert_eq!(back.len(), 2);
        assert_eq!(back[1].qty_milli, 2_500);
        assert!(list_held(&f.conn)?.is_empty());
        assert!(take_held(&f.conn, id).is_err());
        Ok(())
    }

    #[test]
    fn cashier_void_line_approval_setting() -> AppResult<()> {
        let mut f = fx()?;
        assert!(cashier_void_needs_approval(&f.conn, &f.cashier)?);
        assert!(!cashier_void_needs_approval(&f.conn, &f.owner)?);
        crate::settings::set(
            &mut f.conn,
            &f.owner,
            "security.cashier_void_needs_approval",
            "false",
        )?;
        assert!(!cashier_void_needs_approval(&f.conn, &f.cashier)?);
        Ok(())
    }
}
