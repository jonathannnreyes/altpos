//! Shift lifecycle, cash movements and immutable X/Z readings.

use chrono::{DateTime, Utc};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

use crate::audit::{self, AuditEntry};
use crate::auth::{Role, SessionUser};
use crate::clock::to_iso;
use crate::error::{AppError, AppResult};
use crate::money;

/// Max opening float: ₱1,000,000.00.
const MAX_OPENING: i64 = 100_000_000;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shift {
    pub id: i64,
    pub user_id: i64,
    pub user_name: String,
    pub opened_at: String,
    pub opening_cash_centavos: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShiftSummary {
    pub shift: Shift,
    pub expected_cash_centavos: i64,
    pub gross_centavos: i64,
    pub discounts_centavos: i64,
    pub senior_discount_centavos: i64,
    pub pwd_discount_centavos: i64,
    pub other_discount_centavos: i64,
    pub net_sales_centavos: i64,
    pub vatable_centavos: i64,
    pub vat_centavos: i64,
    pub vat_exempt_centavos: i64,
    pub zero_rated_centavos: i64,
    pub cash_sales_centavos: i64,
    pub cash_reversals_centavos: i64,
    pub cash_in_centavos: i64,
    pub cash_out_centavos: i64,
    pub non_cash_centavos: i64,
    pub sale_count: i64,
    pub void_count: i64,
    pub void_centavos: i64,
    pub refund_count: i64,
    pub refund_centavos: i64,
    pub first_document: Option<String>,
    pub last_document: Option<String>,
    pub payment_totals: Vec<PaymentTotal>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PaymentTotal {
    pub method: String,
    pub amount_centavos: i64,
}

fn summary(conn: &Connection, shift: Shift) -> AppResult<ShiftSummary> {
    let (cash_sales, cash_reversals, cash_in, cash_out, non_cash, sale_count): (i64, i64, i64, i64, i64, i64) = conn.query_row(
        "SELECT
          COALESCE((SELECT SUM(p.amount_centavos) FROM payments p JOIN sales s ON s.id=p.sale_id WHERE s.shift_id=?1 AND s.kind='SALE' AND p.method='CASH'),0),
          COALESCE((SELECT SUM(p.amount_centavos) FROM payments p JOIN sales s ON s.id=p.sale_id WHERE s.shift_id=?1 AND s.kind IN ('VOID','REFUND') AND p.method='CASH'),0),
          COALESCE((SELECT SUM(amount_centavos) FROM cash_movements WHERE shift_id=?1 AND kind='IN'),0),
          COALESCE((SELECT SUM(amount_centavos) FROM cash_movements WHERE shift_id=?1 AND kind='OUT'),0),
          COALESCE((SELECT SUM(CASE WHEN p.method<>'CASH' THEN p.amount_centavos ELSE 0 END) FROM payments p JOIN sales s ON s.id=p.sale_id WHERE s.shift_id=?1),0),
          (SELECT COUNT(*) FROM sales WHERE shift_id=?1 AND kind='SALE')",
        [shift.id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?))
    )?;
    let (
        gross,
        discounts,
        net_sales,
        vatable,
        vat,
        exempt,
        zero_rated,
        void_count,
        void_amount,
        refund_count,
        refund_amount,
    ): (i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64) = conn.query_row(
        "SELECT COALESCE(SUM(gross_centavos),0), COALESCE(SUM(discount_centavos),0),
          COALESCE(SUM(total_centavos),0), COALESCE(SUM(vatable_sales_centavos),0),
          COALESCE(SUM(vat_centavos),0), COALESCE(SUM(vat_exempt_sales_centavos),0),
          COALESCE(SUM(zero_rated_sales_centavos),0),
          COUNT(CASE WHEN kind='VOID' THEN 1 END),
          -COALESCE(SUM(CASE WHEN kind='VOID' THEN total_centavos ELSE 0 END),0),
          COUNT(CASE WHEN kind='REFUND' THEN 1 END),
          -COALESCE(SUM(CASE WHEN kind='REFUND' THEN total_centavos ELSE 0 END),0)
         FROM sales WHERE shift_id=?1",
        [shift.id],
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
            ))
        },
    )?;
    let mut payment_stmt = conn.prepare(
        "SELECT p.method, COALESCE(SUM(p.amount_centavos),0)
         FROM payments p JOIN sales s ON s.id=p.sale_id
         WHERE s.shift_id=?1 GROUP BY p.method ORDER BY p.method",
    )?;
    let payment_totals = payment_stmt
        .query_map([shift.id], |r| {
            Ok(PaymentTotal {
                method: r.get(0)?,
                amount_centavos: r.get(1)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let (senior_discount, pwd_discount, other_discount): (i64, i64, i64) = conn.query_row(
        "SELECT
          COALESCE(SUM(CASE WHEN d.kind='SENIOR' THEN
            CASE WHEN s.kind='SALE' THEN d.amount_centavos ELSE -d.amount_centavos END ELSE 0 END),0),
          COALESCE(SUM(CASE WHEN d.kind='PWD' THEN
            CASE WHEN s.kind='SALE' THEN d.amount_centavos ELSE -d.amount_centavos END ELSE 0 END),0),
          COALESCE(SUM(CASE WHEN d.kind IN ('PERCENT','AMOUNT') THEN
            CASE WHEN s.kind='SALE' THEN d.amount_centavos ELSE -d.amount_centavos END ELSE 0 END),0)
         FROM sales s
         LEFT JOIN sale_discounts d ON d.sale_id=CASE WHEN s.kind='SALE' THEN s.id ELSE s.ref_sale_id END
         WHERE s.shift_id=?1",
        [shift.id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let first_document = conn
        .query_row(
            "SELECT doc_no FROM sales WHERE shift_id=?1 ORDER BY id LIMIT 1",
            [shift.id],
            |r| r.get(0),
        )
        .optional()?;
    let last_document = conn
        .query_row(
            "SELECT doc_no FROM sales WHERE shift_id=?1 ORDER BY id DESC LIMIT 1",
            [shift.id],
            |r| r.get(0),
        )
        .optional()?;
    Ok(ShiftSummary {
        expected_cash_centavos: shift.opening_cash_centavos + cash_sales + cash_reversals + cash_in
            - cash_out,
        shift,
        gross_centavos: gross,
        discounts_centavos: discounts,
        senior_discount_centavos: senior_discount,
        pwd_discount_centavos: pwd_discount,
        other_discount_centavos: other_discount,
        net_sales_centavos: net_sales,
        vatable_centavos: vatable,
        vat_centavos: vat,
        vat_exempt_centavos: exempt,
        zero_rated_centavos: zero_rated,
        cash_sales_centavos: cash_sales,
        cash_reversals_centavos: cash_reversals,
        cash_in_centavos: cash_in,
        cash_out_centavos: cash_out,
        non_cash_centavos: non_cash,
        sale_count,
        void_count,
        void_centavos: void_amount,
        refund_count,
        refund_centavos: refund_amount,
        first_document,
        last_document,
        payment_totals,
    })
}

pub fn current_summary(conn: &Connection) -> AppResult<Option<ShiftSummary>> {
    current(conn)?.map(|s| summary(conn, s)).transpose()
}

pub fn cash_move(
    conn: &mut Connection,
    actor: &SessionUser,
    kind: &str,
    amount: &str,
    reason: &str,
    now: DateTime<Utc>,
) -> AppResult<()> {
    let amount = money::parse_php(amount)
        .map_err(|_| AppError::Validation("Enter a valid amount".into()))?;
    let reason = reason.trim();
    if !matches!(kind, "IN" | "OUT")
        || amount <= 0
        || amount > MAX_OPENING
        || reason.chars().count() < 3
        || reason.chars().count() > 200
    {
        return Err(AppError::Validation(
            "Cash movement needs a valid amount, direction, and 3–200 character reason".into(),
        ));
    }
    if kind == "OUT" {
        actor.require(Role::Manager)?;
    }
    let tx = conn.transaction()?;
    let shift = current(&tx)?.ok_or_else(|| AppError::Validation("Open a shift first".into()))?;
    tx.execute("INSERT INTO cash_movements (shift_id,kind,amount_centavos,reason,user_id,approved_by,created_at) VALUES (?1,?2,?3,?4,?5,?6,?7)", params![shift.id,kind,amount,reason,actor.id,if kind=="OUT" {Some(actor.id)} else {None},to_iso(now)])?;
    audit::write(
        &tx,
        &AuditEntry {
            user_id: Some(actor.id),
            approved_by: if kind == "OUT" { Some(actor.id) } else { None },
            action: if kind == "OUT" { "cash.out" } else { "cash.in" },
            entity: Some("shifts"),
            entity_id: Some(shift.id.to_string()),
            reason: Some(reason),
            after: Some(serde_json::json!({"amountCentavos":amount})),
            ..Default::default()
        },
    )?;
    tx.commit()?;
    Ok(())
}

pub fn close(
    conn: &mut Connection,
    actor: &SessionUser,
    counted: &str,
    denominations: Option<String>,
    now: DateTime<Utc>,
) -> AppResult<ShiftSummary> {
    let counted = money::parse_php(counted)
        .map_err(|_| AppError::Validation("Enter a valid counted cash amount".into()))?;
    if !(0..=MAX_OPENING).contains(&counted) {
        return Err(AppError::Validation("Counted cash is out of range".into()));
    }
    let tx = conn.transaction()?;
    let shift = current(&tx)?.ok_or_else(|| AppError::Validation("No open shift".into()))?;
    if actor.id != shift.user_id {
        actor.require(Role::Manager)?;
    }
    let totals = summary(&tx, shift)?;
    let variance = counted - totals.expected_cash_centavos;
    tx.execute("UPDATE shifts SET status='CLOSED',closed_at=?1,closed_by=?2,expected_cash_centavos=?3,counted_cash_centavos=?4,variance_centavos=?5,denominations_json=?6 WHERE id=?7",params![to_iso(now),actor.id,totals.expected_cash_centavos,counted,variance,denominations,totals.shift.id])?;
    audit::write(
        &tx,
        &AuditEntry {
            user_id: Some(actor.id),
            action: "shift.close",
            entity: Some("shifts"),
            entity_id: Some(totals.shift.id.to_string()),
            before: Some(serde_json::json!({"expectedCashCentavos":totals.expected_cash_centavos})),
            after: Some(
                serde_json::json!({"countedCashCentavos":counted,"varianceCentavos":variance}),
            ),
            ..Default::default()
        },
    )?;
    tx.commit()?;
    Ok(totals)
}

pub fn x_reading(
    conn: &mut Connection,
    actor: &SessionUser,
    now: DateTime<Utc>,
) -> AppResult<serde_json::Value> {
    let tx = conn.transaction()?;
    let shift = current(&tx)?.ok_or_else(|| AppError::Validation("No open shift".into()))?;
    let totals = summary(&tx, shift)?;
    let mut payload = serde_json::to_value(&totals)
        .map_err(|e| AppError::Internal(format!("could not serialize X reading: {e}")))?;
    payload["createdAt"] = serde_json::Value::String(to_iso(now));
    tx.execute(
        "INSERT INTO x_readings(shift_id,payload_json,user_id,created_at) VALUES(?1,?2,?3,?4)",
        params![totals.shift.id, payload.to_string(), actor.id, to_iso(now)],
    )?;
    audit::write(
        &tx,
        &AuditEntry {
            user_id: Some(actor.id),
            action: "reading.x",
            entity: Some("shifts"),
            entity_id: Some(totals.shift.id.to_string()),
            after: Some(payload.clone()),
            ..Default::default()
        },
    )?;
    tx.commit()?;
    Ok(payload)
}

pub fn current(conn: &Connection) -> AppResult<Option<Shift>> {
    Ok(conn
        .query_row(
            "SELECT s.id, s.user_id, u.full_name, s.opened_at, s.opening_cash_centavos
             FROM shifts s JOIN users u ON u.id = s.user_id
             WHERE s.status = 'OPEN' AND s.terminal_id = ?1",
            [crate::terminals::current()],
            |r| {
                Ok(Shift {
                    id: r.get(0)?,
                    user_id: r.get(1)?,
                    user_name: r.get(2)?,
                    opened_at: r.get(3)?,
                    opening_cash_centavos: r.get(4)?,
                })
            },
        )
        .optional()?)
}

pub fn open(
    conn: &mut Connection,
    actor: &SessionUser,
    opening_cash: &str,
    now: DateTime<Utc>,
) -> AppResult<Shift> {
    let cash = if opening_cash.trim().is_empty() {
        0
    } else {
        money::parse_php(opening_cash).map_err(|_| {
            AppError::Validation("Opening cash must be an amount like 1000 or 1,500.00".into())
        })?
    };
    if !(0..=MAX_OPENING).contains(&cash) {
        return Err(AppError::Validation(
            "Opening cash must be between ₱0.00 and ₱1,000,000.00".into(),
        ));
    }
    let tx = conn.transaction()?;
    if current(&tx)?.is_some() {
        return Err(AppError::Validation("A shift is already open".into()));
    }
    tx.execute(
        "INSERT INTO shifts (user_id, opened_at, opening_cash_centavos, terminal_id)
         VALUES (?1, ?2, ?3, ?4)",
        params![actor.id, to_iso(now), cash, crate::terminals::current()],
    )?;
    let id = tx.last_insert_rowid();
    audit::write(
        &tx,
        &AuditEntry {
            user_id: Some(actor.id),
            action: "shift.open",
            entity: Some("shifts"),
            entity_id: Some(id.to_string()),
            after: Some(serde_json::json!({ "openingCashCentavos": cash })),
            ..Default::default()
        },
    )?;
    let shift = current(&tx)?.ok_or_else(|| AppError::Internal("shift not opened".into()))?;
    tx.commit()?;
    Ok(shift)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::tests::{seed_users, t0};
    use crate::db::open_in_memory;

    #[test]
    fn open_once() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        let owner = seed_users(&mut conn)?;
        assert!(current(&conn)?.is_none());
        let s = open(&mut conn, &owner, "1,000", t0())?;
        assert_eq!(s.opening_cash_centavos, 100_000);
        assert!(open(&mut conn, &owner, "0", t0()).is_err());
        assert!(open(&mut conn, &owner, "-5", t0()).is_err());
        Ok(())
    }
}
