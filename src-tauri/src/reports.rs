//! Read-only sales summaries and CSV export builders.
use rusqlite::{Connection, params};
use serde::Serialize;

use crate::audit::{self, ChainStatus};
use crate::error::AppResult;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Kpis {
    pub sales_today: i64,
    pub transactions_today: i64,
    pub average_sale_today: i64,
    pub low_stock_count: i64,
    pub expiring_count: i64,
}

pub fn kpis(conn: &Connection, today: &str) -> AppResult<Kpis> {
    let (sales_today, transactions_today): (i64, i64) = conn.query_row(
        "SELECT COALESCE(SUM(total_centavos),0), COUNT(CASE WHEN kind='SALE' THEN 1 END) FROM sales WHERE business_date=?1",
        [today], |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let low_stock_count: i64 = conn.query_row("SELECT COUNT(*) FROM products WHERE track_stock=1 AND stock_qty_milli<=reorder_level_milli", [], |r| r.get(0))?;
    let expiring_count: i64 = conn.query_row("SELECT COUNT(*) FROM product_batches WHERE qty_remaining_milli>0 AND expiry_date<=date(?1,'+30 days')", [today], |r| r.get(0))?;
    Ok(Kpis {
        sales_today,
        transactions_today,
        average_sale_today: if transactions_today == 0 {
            0
        } else {
            sales_today / transactions_today
        },
        low_stock_count,
        expiring_count,
    })
}

/// Plain decimal such as `-123.45` (a number in a spreadsheet, not a formula).
fn is_decimal(s: &str) -> bool {
    let body = s.strip_prefix('-').unwrap_or(s);
    let mut parts = body.splitn(2, '.');
    let whole = parts.next().unwrap_or_default();
    let frac = parts.next();
    !whole.is_empty()
        && whole.bytes().all(|b| b.is_ascii_digit())
        && frac.is_none_or(|f| !f.is_empty() && f.bytes().all(|b| b.is_ascii_digit()))
}

fn csv_cell(s: &str) -> String {
    // Quoting alone does not stop spreadsheet formula execution. Preserve
    // integer fields as numbers and prefix suspicious text values with `'`.
    let trimmed = s.trim_start();
    let is_number = trimmed.parse::<i64>().is_ok() || is_decimal(trimmed);
    let unsafe_text = !is_number
        && trimmed
            .chars()
            .next()
            .is_some_and(|c| matches!(c, '=' | '+' | '-' | '@' | '\t' | '\r'));
    let safe = if unsafe_text {
        format!("'{s}")
    } else {
        s.to_owned()
    };
    format!("\"{}\"", safe.replace('"', "\"\""))
}
pub(crate) fn csv_row(values: &[String]) -> String {
    values
        .iter()
        .map(|v| csv_cell(v))
        .collect::<Vec<_>>()
        .join(",")
        + "\r\n"
}

pub fn journal_csv(conn: &Connection, from: &str, to: &str) -> AppResult<String> {
    let mut out = csv_row(&[
        "Date".into(),
        "Document".into(),
        "Type".into(),
        "Reference".into(),
        "Cashier".into(),
        "Gross centavos".into(),
        "Discount centavos".into(),
        "VATable centavos".into(),
        "VAT centavos".into(),
        "VAT exempt centavos".into(),
        "Zero rated centavos".into(),
        "Total centavos".into(),
        "Payments".into(),
    ]);
    let mut stmt=conn.prepare("SELECT s.business_date,s.doc_no,s.kind,COALESCE(r.doc_no,''),u.full_name,s.gross_centavos,s.discount_centavos,s.vatable_sales_centavos,s.vat_centavos,s.vat_exempt_sales_centavos,s.zero_rated_sales_centavos,s.total_centavos,COALESCE((SELECT GROUP_CONCAT(method||':'||amount_centavos,';') FROM payments p WHERE p.sale_id=s.id),'') FROM sales s JOIN users u ON u.id=s.user_id LEFT JOIN sales r ON r.id=s.ref_sale_id WHERE s.business_date BETWEEN ?1 AND ?2 ORDER BY s.id")?;
    let rows = stmt.query_map(params![from, to], |r| {
        let mut fields = Vec::new();
        for i in 0..13 {
            fields.push(r.get::<_, StringOrNumber>(i)?.to_string());
        }
        Ok(fields)
    })?;
    for row in rows {
        out.push_str(&csv_row(&row?));
    }
    Ok(out)
}

enum StringOrNumber {
    Text(String),
    Num(i64),
}
impl std::fmt::Display for StringOrNumber {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Text(v) => f.write_str(v),
            Self::Num(v) => write!(f, "{v}"),
        }
    }
}
impl rusqlite::types::FromSql for StringOrNumber {
    fn column_result(value: rusqlite::types::ValueRef<'_>) -> rusqlite::types::FromSqlResult<Self> {
        Ok(match value {
            rusqlite::types::ValueRef::Text(v) => {
                Self::Text(String::from_utf8_lossy(v).into_owned())
            }
            rusqlite::types::ValueRef::Integer(v) => Self::Num(v),
            _ => Self::Text(String::new()),
        })
    }
}

pub fn audit_csv(conn: &Connection, from: &str, to: &str) -> AppResult<String> {
    let mut out = csv_row(&[
        "ID".into(),
        "Timestamp".into(),
        "User ID".into(),
        "Approver ID".into(),
        "Action".into(),
        "Entity".into(),
        "Entity ID".into(),
        "Before JSON".into(),
        "After JSON".into(),
        "Reason".into(),
        "Previous hash".into(),
        "Hash".into(),
    ]);
    let mut stmt=conn.prepare("SELECT id,ts,COALESCE(user_id,''),COALESCE(approved_by,''),action,COALESCE(entity,''),COALESCE(entity_id,''),COALESCE(before_json,''),COALESCE(after_json,''),COALESCE(reason,''),prev_hash,hash FROM audit_log WHERE date(ts, '+8 hours') BETWEEN ?1 AND ?2 ORDER BY id")?;
    let rows = stmt.query_map(params![from, to], |r| {
        let mut v = Vec::new();
        for i in 0..12 {
            v.push(r.get::<_, StringOrNumber>(i)?.to_string());
        }
        Ok(v)
    })?;
    for row in rows {
        out.push_str(&csv_row(&row?));
    }
    Ok(out)
}

pub fn verify(conn: &Connection) -> AppResult<ChainStatus> {
    audit::verify_chain(conn)
}
