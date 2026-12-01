//! Management report catalog.
//!
//! Every report is a read-only query that returns a typed [`ReportTable`]
//! (columns, rows, optional totals). The Reports screen renders any table the
//! same way, and [`to_csv`] turns the same table into a spreadsheet-friendly CSV,
//! so what is shown and what is downloaded can never differ.
//!
//! Conventions:
//! - Sales reports filter on the Manila business date stored with each record.
//!   Inventory and cash records are filtered on their timestamp's Manila date.
//! - "Net sales" is after discounts, VAT exemption, voids and refunds: voids
//!   and refunds are stored as negated records, so plain sums net them out.
//! - Margin and inventory value use the unit cost recorded at the time
//!   (sale line snapshot or product cost). They are estimates, not books.

use rusqlite::types::ValueRef;
use rusqlite::{Connection, ToSql, params};
use serde::Serialize;

use crate::error::{AppError, AppResult};

// ============================================================== model

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ColKind {
    Text,
    /// Integer centavos.
    Money,
    /// Integer milli-units.
    Qty,
    Int,
    /// Basis points (1234 = 12.34%).
    Percent,
    /// UTC ISO-8601 timestamp; shown and exported in Manila time.
    DateTime,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Column {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: ColKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum Cell {
    Int(i64),
    Text(String),
    Empty,
}

impl Cell {
    fn int(&self) -> i64 {
        match self {
            Cell::Int(v) => *v,
            _ => 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Category {
    Sales,
    Profit,
    Tax,
    Inventory,
    Purchasing,
    Cash,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportDef {
    pub id: &'static str,
    pub category: Category,
    pub title: &'static str,
    pub description: &'static str,
    /// False for "as of now" reports; the date range is then ignored.
    pub uses_dates: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReportTable {
    #[serde(flatten)]
    pub def: ReportDef,
    pub from: String,
    pub to: String,
    /// Manila date the report was run ("as of" for inventory reports).
    pub as_of: String,
    pub columns: Vec<Column>,
    pub rows: Vec<Vec<Cell>>,
    pub totals: Option<Vec<Cell>>,
    pub notes: Vec<&'static str>,
}

const fn def(
    id: &'static str,
    category: Category,
    title: &'static str,
    description: &'static str,
    uses_dates: bool,
) -> ReportDef {
    ReportDef {
        id,
        category,
        title,
        description,
        uses_dates,
    }
}

use Category::{Cash, Inventory, Profit, Purchasing, Sales, Tax};

pub const CATALOG: &[ReportDef] = &[
    def(
        "sales_daily",
        Sales,
        "Daily sales summary",
        "Per business day: sales count, gross sales, discounts, voids, refunds, net sales, VAT and average sale.",
        true,
    ),
    def(
        "sales_hourly",
        Sales,
        "Sales by hour",
        "Busiest hours of the day (Manila time): sales count, net sales, share and average sale.",
        true,
    ),
    def(
        "sales_by_product",
        Sales,
        "Sales by product",
        "Every product sold: quantity, gross, discounts, net sales and share of total, best sellers first.",
        true,
    ),
    def(
        "sales_by_category",
        Sales,
        "Sales by category",
        "Net sales, estimated cost and margin, and share of sales for each category.",
        true,
    ),
    def(
        "sales_by_cashier",
        Sales,
        "Sales by cashier",
        "Sales count, net sales, average sale, discounts given, voids and refunds for each user.",
        true,
    ),
    def(
        "payment_methods",
        Sales,
        "Payment methods",
        "Cash, GCash and Maya collected per day, after voids and refunds.",
        true,
    ),
    def(
        "discounts",
        Sales,
        "Discounts given (SC/PWD and promos)",
        "Every discounted sale with type, customer, ID number, discount, VAT exemption and approver.",
        true,
    ),
    def(
        "voids_refunds",
        Sales,
        "Voids and refunds",
        "Every void and refund with its original document, amount, reason, cashier and approver.",
        true,
    ),
    def(
        "slow_movers",
        Sales,
        "Slow-moving and non-moving items",
        "Products with stock on hand that did not sell in the period, with their value at cost.",
        true,
    ),
    def(
        "margin_by_product",
        Profit,
        "Estimated margin by product",
        "Net sales, estimated cost, margin and margin % per product, highest margin first.",
        true,
    ),
    def(
        "vat_summary",
        Tax,
        "VAT summary",
        "Per business day: VATable sales, VAT, VAT-exempt and zero-rated sales, and SC/PWD VAT exemption.",
        true,
    ),
    def(
        "inventory_valuation",
        Inventory,
        "Inventory valuation",
        "Stock on hand now, valued at cost and at shelf price, by category.",
        false,
    ),
    def(
        "reorder",
        Inventory,
        "Reorder list",
        "Products at or below their reorder level, with quantity sold in the period.",
        true,
    ),
    def(
        "expiring_lots",
        Inventory,
        "Expired and expiring lots",
        "Lots with stock that are expired or expire within 60 days, soonest first.",
        false,
    ),
    def(
        "stock_movement",
        Inventory,
        "Stock movement summary",
        "Per product: opening balance, received, sold, returned, adjusted and closing balance for the period.",
        true,
    ),
    def(
        "stock_adjustments",
        Inventory,
        "Stock adjustments (shrinkage)",
        "Physical-count corrections with quantity, value at cost, reason and who made them.",
        true,
    ),
    def(
        "receiving",
        Inventory,
        "Stock received",
        "Deliveries recorded: quantity, unit cost, total cost, lot and expiry, with the purchase order and supplier.",
        true,
    ),
    def(
        "purchases_by_supplier",
        Purchasing,
        "Purchases by supplier",
        "Per supplier: deliveries received, value received, value returned, net purchases and orders still open.",
        true,
    ),
    def(
        "open_purchase_orders",
        Purchasing,
        "Open purchase orders",
        "Orders still waiting for delivery: what is still to come, its value, and how many days overdue.",
        false,
    ),
    def(
        "supplier_returns",
        Purchasing,
        "Returns to supplier",
        "Stock sent back to suppliers: return no., order, product, quantity, value, reason and who did it.",
        true,
    ),
    def(
        "shifts",
        Cash,
        "Shift and cash count summary",
        "Each shift: who opened and closed it, opening cash, sales, expected and counted cash, and variance.",
        true,
    ),
    def(
        "cash_movements",
        Cash,
        "Cash in and cash out",
        "Every cash-in and cash-out with amount, reason, user and approver.",
        true,
    ),
];

pub fn find(id: &str) -> AppResult<&'static ReportDef> {
    CATALOG
        .iter()
        .find(|d| d.id == id)
        .ok_or_else(|| AppError::NotFound(format!("report {id}")))
}

// ============================================================== helpers

const fn col(key: &'static str, label: &'static str, kind: ColKind) -> Column {
    Column { key, label, kind }
}
use ColKind::{DateTime, Int, Money, Percent, Qty, Text};

/// Run `sql` and read every column as a [`Cell`].
fn query(conn: &Connection, sql: &str, args: &[&dyn ToSql]) -> AppResult<Vec<Vec<Cell>>> {
    let mut stmt = conn.prepare(sql)?;
    let n = stmt.column_count();
    let rows = stmt.query_map(args, |r| {
        (0..n)
            .map(|i| {
                Ok(match r.get_ref(i)? {
                    ValueRef::Integer(v) => Cell::Int(v),
                    ValueRef::Real(v) => Cell::Int(v.round() as i64),
                    ValueRef::Text(v) => Cell::Text(String::from_utf8_lossy(v).into_owned()),
                    ValueRef::Null | ValueRef::Blob(_) => Cell::Empty,
                })
            })
            .collect::<Result<Vec<_>, rusqlite::Error>>()
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn idx(columns: &[Column], key: &str) -> usize {
    columns.iter().position(|c| c.key == key).unwrap_or(0)
}

/// `part / whole` in basis points, rounded half away from zero; 0 when `whole` is 0.
fn bp(part: i64, whole: i64) -> i64 {
    if whole == 0 {
        return 0;
    }
    let (p, w) = (i128::from(part) * 10_000, i128::from(whole));
    let q = (p.abs() * 2 + w.abs()) / (w.abs() * 2);
    let q = if (p < 0) != (w < 0) { -q } else { q };
    i64::try_from(q).unwrap_or(0)
}

fn sum(rows: &[Vec<Cell>], i: usize) -> i64 {
    rows.iter().map(|r| r[i].int()).sum()
}

/// A totals row: "TOTAL" in the first column, sums in `keys`, blank elsewhere.
fn totals(columns: &[Column], rows: &[Vec<Cell>], keys: &[&str]) -> Vec<Cell> {
    columns
        .iter()
        .enumerate()
        .map(|(i, c)| {
            if i == 0 {
                Cell::Text("TOTAL".into())
            } else if keys.contains(&c.key) {
                Cell::Int(sum(rows, i))
            } else {
                Cell::Empty
            }
        })
        .collect()
}

/// Append a computed column to every row (and to totals, if given).
fn push_computed(
    rows: &mut [Vec<Cell>],
    total: Option<&mut Vec<Cell>>,
    f: impl Fn(&[Cell]) -> Cell,
) {
    for r in rows.iter_mut() {
        let v = f(r);
        r.push(v);
    }
    if let Some(t) = total {
        let v = f(t);
        t.push(v);
    }
}

const SALES_NOTE: &str = "Net sales are after discounts, SC/PWD VAT exemption, voids and refunds. Operational figures; confirm definitions with your accountant before filing.";
const COST_NOTE: &str = "Cost and margin use the unit cost recorded in AltPOS at the time. They are estimates, not accounting figures.";

// ============================================================== run

/// Run a report. `today` is the Manila date, used by "as of now" reports.
pub fn run(
    conn: &Connection,
    id: &str,
    from: &str,
    to: &str,
    today: &str,
) -> AppResult<ReportTable> {
    let def = find(id)?.clone();
    let (from, to) = if def.uses_dates {
        (from.to_owned(), to.to_owned())
    } else {
        (today.to_owned(), today.to_owned())
    };
    let (f, t) = (from.as_str(), to.as_str());
    let mut notes: Vec<&'static str> = Vec::new();
    let mut total: Option<Vec<Cell>> = None;

    let (columns, rows) = match id {
        "sales_daily" => {
            let mut columns = vec![
                col("date", "Date", Text),
                col("sales", "Sales", Int),
                col("gross", "Gross sales", Money),
                col("discounts", "Discounts", Money),
                col("vatExemption", "SC/PWD VAT exemption", Money),
                col("voids", "Voids", Int),
                col("voidAmount", "Voided amount", Money),
                col("refunds", "Refunds", Int),
                col("refundAmount", "Refunded amount", Money),
                col("net", "Net sales", Money),
                col("vat", "VAT", Money),
            ];
            let mut rows = query(
                conn,
                "SELECT business_date,
                    COUNT(CASE WHEN kind='SALE' THEN 1 END),
                    COALESCE(SUM(CASE WHEN kind='SALE' THEN gross_centavos END),0),
                    COALESCE(SUM(CASE WHEN kind='SALE' THEN discount_centavos END),0),
                    COALESCE(SUM(CASE WHEN kind='SALE' THEN vat_exemption_centavos END),0),
                    COUNT(CASE WHEN kind='VOID' THEN 1 END),
                    -COALESCE(SUM(CASE WHEN kind='VOID' THEN total_centavos END),0),
                    COUNT(CASE WHEN kind='REFUND' THEN 1 END),
                    -COALESCE(SUM(CASE WHEN kind='REFUND' THEN total_centavos END),0),
                    COALESCE(SUM(total_centavos),0),
                    COALESCE(SUM(vat_centavos),0)
                 FROM sales WHERE business_date BETWEEN ?1 AND ?2
                 GROUP BY business_date ORDER BY business_date",
                params![f, t],
            )?;
            let mut tot = totals(
                &columns,
                &rows,
                &[
                    "sales",
                    "gross",
                    "discounts",
                    "vatExemption",
                    "voids",
                    "voidAmount",
                    "refunds",
                    "refundAmount",
                    "net",
                    "vat",
                ],
            );
            let (si, ni) = (idx(&columns, "sales"), idx(&columns, "net"));
            columns.push(col("average", "Average sale", Money));
            push_computed(&mut rows, Some(&mut tot), |r| {
                let n = r[si].int();
                Cell::Int(if n == 0 { 0 } else { r[ni].int() / n })
            });
            total = Some(tot);
            notes.push(SALES_NOTE);
            notes.push("Average sale = net sales ÷ number of sales.");
            (columns, rows)
        }
        "sales_hourly" => {
            let mut columns = vec![
                col("hour", "Hour", Text),
                col("sales", "Sales", Int),
                col("net", "Net sales", Money),
            ];
            let mut rows = query(
                conn,
                "SELECT printf('%02d:00–%02d:59', h, h), sales, net FROM (
                    SELECT CAST(strftime('%H', posted_at, '+8 hours') AS INTEGER) AS h,
                        COUNT(CASE WHEN kind='SALE' THEN 1 END) AS sales,
                        COALESCE(SUM(total_centavos),0) AS net
                    FROM sales WHERE business_date BETWEEN ?1 AND ?2 GROUP BY h)
                 ORDER BY h",
                params![f, t],
            )?;
            let mut tot = totals(&columns, &rows, &["sales", "net"]);
            let grand = tot[2].int();
            columns.push(col("share", "Share of net sales", Percent));
            columns.push(col("average", "Average sale", Money));
            push_computed(&mut rows, Some(&mut tot), |r| {
                Cell::Int(bp(r[2].int(), grand))
            });
            push_computed(&mut rows, Some(&mut tot), |r| {
                let n = r[1].int();
                Cell::Int(if n == 0 { 0 } else { r[2].int() / n })
            });
            total = Some(tot);
            notes.push(SALES_NOTE);
            (columns, rows)
        }
        "sales_by_product" => {
            let mut columns = vec![
                col("sku", "SKU", Text),
                col("product", "Product", Text),
                col("category", "Category", Text),
                col("unit", "Unit", Text),
                col("qty", "Quantity sold", Qty),
                col("gross", "Gross", Money),
                col("discounts", "Discounts", Money),
                col("net", "Net sales", Money),
            ];
            let mut rows = query(
                conn,
                "SELECT i.sku, i.name, COALESCE(c.name,'Uncategorized'), i.unit,
                    SUM(i.qty_milli), SUM(i.gross_centavos),
                    SUM(i.discount_centavos + i.vat_exemption_centavos), SUM(i.net_centavos)
                 FROM sale_items i JOIN sales s ON s.id = i.sale_id
                 LEFT JOIN products p ON p.id = i.product_id
                 LEFT JOIN categories c ON c.id = p.category_id
                 WHERE s.business_date BETWEEN ?1 AND ?2
                 GROUP BY i.product_id ORDER BY SUM(i.net_centavos) DESC, i.name",
                params![f, t],
            )?;
            let mut tot = totals(&columns, &rows, &["gross", "discounts", "net"]);
            let ni = idx(&columns, "net");
            let grand = tot[ni].int();
            columns.push(col("share", "Share of net sales", Percent));
            push_computed(&mut rows, Some(&mut tot), |r| {
                Cell::Int(bp(r[ni].int(), grand))
            });
            total = Some(tot);
            notes.push(
                "Quantities are net of voids and refunds. Discounts include SC/PWD VAT exemption.",
            );
            (columns, rows)
        }
        "sales_by_category" => {
            let mut columns = vec![
                col("category", "Category", Text),
                col("products", "Products sold", Int),
                col("net", "Net sales", Money),
                col("cost", "Estimated cost", Money),
            ];
            let mut rows = query(
                conn,
                "SELECT COALESCE(c.name,'Uncategorized'), COUNT(DISTINCT i.product_id),
                    SUM(i.net_centavos), SUM(i.unit_cost_centavos * i.qty_milli / 1000)
                 FROM sale_items i JOIN sales s ON s.id = i.sale_id
                 LEFT JOIN products p ON p.id = i.product_id
                 LEFT JOIN categories c ON c.id = p.category_id
                 WHERE s.business_date BETWEEN ?1 AND ?2
                 GROUP BY c.id ORDER BY SUM(i.net_centavos) DESC",
                params![f, t],
            )?;
            let mut tot = totals(&columns, &rows, &["net", "cost"]);
            let grand = tot[2].int();
            columns.push(col("margin", "Estimated margin", Money));
            columns.push(col("marginPct", "Margin %", Percent));
            columns.push(col("share", "Share of net sales", Percent));
            push_computed(&mut rows, Some(&mut tot), |r| {
                Cell::Int(r[2].int() - r[3].int())
            });
            push_computed(&mut rows, Some(&mut tot), |r| {
                Cell::Int(bp(r[4].int(), r[2].int()))
            });
            push_computed(&mut rows, Some(&mut tot), |r| {
                Cell::Int(bp(r[2].int(), grand))
            });
            total = Some(tot);
            notes.push(COST_NOTE);
            (columns, rows)
        }
        "sales_by_cashier" => {
            let mut columns = vec![
                col("user", "User", Text),
                col("sales", "Sales", Int),
                col("salesAmount", "Sales amount", Money),
                col("discounts", "Discounts given", Money),
                col("voids", "Voids", Int),
                col("voidAmount", "Voided amount", Money),
                col("refunds", "Refunds", Int),
                col("refundAmount", "Refunded amount", Money),
                col("net", "Net sales", Money),
            ];
            let mut rows = query(
                conn,
                "SELECT u.full_name,
                    COUNT(CASE WHEN s.kind='SALE' THEN 1 END),
                    COALESCE(SUM(CASE WHEN s.kind='SALE' THEN s.total_centavos END),0),
                    COALESCE(SUM(CASE WHEN s.kind='SALE' THEN s.discount_centavos + s.vat_exemption_centavos END),0),
                    COUNT(CASE WHEN s.kind='VOID' THEN 1 END),
                    -COALESCE(SUM(CASE WHEN s.kind='VOID' THEN s.total_centavos END),0),
                    COUNT(CASE WHEN s.kind='REFUND' THEN 1 END),
                    -COALESCE(SUM(CASE WHEN s.kind='REFUND' THEN s.total_centavos END),0),
                    COALESCE(SUM(s.total_centavos),0)
                 FROM sales s JOIN users u ON u.id = s.user_id
                 WHERE s.business_date BETWEEN ?1 AND ?2
                 GROUP BY s.user_id ORDER BY 9 DESC",
                params![f, t],
            )?;
            let mut tot = totals(
                &columns,
                &rows,
                &[
                    "sales",
                    "salesAmount",
                    "discounts",
                    "voids",
                    "voidAmount",
                    "refunds",
                    "refundAmount",
                    "net",
                ],
            );
            columns.push(col("average", "Average sale", Money));
            push_computed(&mut rows, Some(&mut tot), |r| {
                let n = r[1].int();
                Cell::Int(if n == 0 { 0 } else { r[2].int() / n })
            });
            total = Some(tot);
            notes.push("Voids and refunds count against the user who processed them, not the original cashier.");
            (columns, rows)
        }
        "payment_methods" => {
            let columns = vec![
                col("date", "Date", Text),
                col("cash", "Cash", Money),
                col("gcash", "GCash", Money),
                col("maya", "Maya", Money),
                col("other", "Other", Money),
                col("total", "Total collected", Money),
            ];
            let rows = query(
                conn,
                "SELECT s.business_date,
                    COALESCE(SUM(CASE WHEN p.method='CASH' THEN p.amount_centavos END),0),
                    COALESCE(SUM(CASE WHEN p.method='GCASH' THEN p.amount_centavos END),0),
                    COALESCE(SUM(CASE WHEN p.method='MAYA' THEN p.amount_centavos END),0),
                    COALESCE(SUM(CASE WHEN p.method NOT IN ('CASH','GCASH','MAYA') THEN p.amount_centavos END),0),
                    COALESCE(SUM(p.amount_centavos),0)
                 FROM payments p JOIN sales s ON s.id = p.sale_id
                 WHERE s.business_date BETWEEN ?1 AND ?2
                 GROUP BY s.business_date ORDER BY s.business_date",
                params![f, t],
            )?;
            total = Some(totals(
                &columns,
                &rows,
                &["cash", "gcash", "maya", "other", "total"],
            ));
            notes.push(
                "Amounts are what settled each sale (cash net of change), minus voids and refunds.",
            );
            (columns, rows)
        }
        "discounts" => {
            let columns = vec![
                col("postedAt", "Date and time", DateTime),
                col("doc", "Document", Text),
                col("kind", "Type", Text),
                col("customer", "Customer", Text),
                col("idNo", "ID no.", Text),
                col("tin", "TIN", Text),
                col("gross", "Gross", Money),
                col("discount", "Discount", Money),
                col("vatExemption", "VAT exemption", Money),
                col("total", "Amount paid", Money),
                col("approvedBy", "Approved by", Text),
                col("cashier", "Cashier", Text),
                col("reversedBy", "Voided / refunded by", Text),
            ];
            let rows = query(
                conn,
                "SELECT s.posted_at, s.doc_no, d.kind, COALESCE(d.customer_name,''),
                    COALESCE(d.customer_id_no,''), COALESCE(d.customer_tin,''),
                    s.gross_centavos, d.amount_centavos, s.vat_exemption_centavos, s.total_centavos,
                    COALESCE(ap.full_name,''), u.full_name,
                    COALESCE((SELECT r.doc_no FROM sales r WHERE r.ref_sale_id = s.id
                        AND r.kind IN ('VOID','REFUND')),'')
                 FROM sale_discounts d JOIN sales s ON s.id = d.sale_id
                 JOIN users u ON u.id = s.user_id
                 LEFT JOIN users ap ON ap.id = d.approved_by
                 WHERE s.kind = 'SALE' AND s.business_date BETWEEN ?1 AND ?2
                 ORDER BY s.id",
                params![f, t],
            )?;
            total = Some(totals(
                &columns,
                &rows,
                &["gross", "discount", "vatExemption", "total"],
            ));
            notes.push("Sales later voided or refunded are still listed (see the last column) and included in the totals.");
            (columns, rows)
        }
        "voids_refunds" => {
            let columns = vec![
                col("postedAt", "Date and time", DateTime),
                col("doc", "Document", Text),
                col("kind", "Type", Text),
                col("original", "Original document", Text),
                col("originalDate", "Original date", Text),
                col("amount", "Amount", Money),
                col("reason", "Reason", Text),
                col("user", "Processed by", Text),
                col("approvedBy", "Approved by", Text),
            ];
            let rows = query(
                conn,
                "SELECT s.posted_at, s.doc_no, s.kind, o.doc_no, o.business_date, -s.total_centavos,
                    COALESCE(s.reason,''), u.full_name, COALESCE(ap.full_name,'')
                 FROM sales s JOIN sales o ON o.id = s.ref_sale_id
                 JOIN users u ON u.id = s.user_id
                 LEFT JOIN users ap ON ap.id = s.approved_by
                 WHERE s.kind IN ('VOID','REFUND') AND s.business_date BETWEEN ?1 AND ?2
                 ORDER BY s.id",
                params![f, t],
            )?;
            total = Some(totals(&columns, &rows, &["amount"]));
            (columns, rows)
        }
        "slow_movers" => {
            let columns = vec![
                col("sku", "SKU", Text),
                col("product", "Product", Text),
                col("category", "Category", Text),
                col("onHand", "On hand", Qty),
                col("unitCost", "Unit cost", Money),
                col("value", "Value at cost", Money),
                col("lastSold", "Last sold", Text),
            ];
            let rows = query(
                conn,
                "SELECT p.sku, p.name, COALESCE(c.name,'Uncategorized'), p.stock_qty_milli,
                    p.cost_centavos, p.stock_qty_milli * p.cost_centavos / 1000,
                    COALESCE((SELECT MAX(s.business_date) FROM sale_items i
                        JOIN sales s ON s.id = i.sale_id
                        WHERE i.product_id = p.id AND s.kind = 'SALE'), 'Never')
                 FROM products p LEFT JOIN categories c ON c.id = p.category_id
                 WHERE p.is_active = 1 AND p.track_stock = 1 AND p.stock_qty_milli > 0
                   AND NOT EXISTS (SELECT 1 FROM sale_items i JOIN sales s ON s.id = i.sale_id
                        WHERE i.product_id = p.id AND s.kind = 'SALE'
                          AND s.business_date BETWEEN ?1 AND ?2)
                 ORDER BY p.stock_qty_milli * p.cost_centavos DESC, p.name",
                params![f, t],
            )?;
            total = Some(totals(&columns, &rows, &["value"]));
            notes.push(COST_NOTE);
            (columns, rows)
        }
        "margin_by_product" => {
            let mut columns = vec![
                col("sku", "SKU", Text),
                col("product", "Product", Text),
                col("category", "Category", Text),
                col("qty", "Quantity sold", Qty),
                col("net", "Net sales", Money),
                col("cost", "Estimated cost", Money),
            ];
            let mut rows = query(
                conn,
                "SELECT i.sku, i.name, COALESCE(c.name,'Uncategorized'), SUM(i.qty_milli),
                    SUM(i.net_centavos), SUM(i.unit_cost_centavos * i.qty_milli / 1000)
                 FROM sale_items i JOIN sales s ON s.id = i.sale_id
                 LEFT JOIN products p ON p.id = i.product_id
                 LEFT JOIN categories c ON c.id = p.category_id
                 WHERE s.business_date BETWEEN ?1 AND ?2
                 GROUP BY i.product_id
                 ORDER BY SUM(i.net_centavos) - SUM(i.unit_cost_centavos * i.qty_milli / 1000) DESC",
                params![f, t],
            )?;
            let mut tot = totals(&columns, &rows, &["net", "cost"]);
            columns.push(col("margin", "Estimated margin", Money));
            columns.push(col("marginPct", "Margin %", Percent));
            push_computed(&mut rows, Some(&mut tot), |r| {
                Cell::Int(r[4].int() - r[5].int())
            });
            push_computed(&mut rows, Some(&mut tot), |r| {
                Cell::Int(bp(r[6].int(), r[4].int()))
            });
            total = Some(tot);
            notes.push(COST_NOTE);
            notes.push("Net sales include VAT; cost is as entered. Ask your accountant how to treat VAT in margins.");
            (columns, rows)
        }
        "vat_summary" => {
            let columns = vec![
                col("date", "Date", Text),
                col("vatable", "VATable sales", Money),
                col("vat", "VAT", Money),
                col("exempt", "VAT-exempt sales", Money),
                col("zeroRated", "Zero-rated sales", Money),
                col("vatExemption", "SC/PWD VAT exemption", Money),
                col("total", "Net sales", Money),
            ];
            let rows = query(
                conn,
                "SELECT business_date, COALESCE(SUM(vatable_sales_centavos),0),
                    COALESCE(SUM(vat_centavos),0), COALESCE(SUM(vat_exempt_sales_centavos),0),
                    COALESCE(SUM(zero_rated_sales_centavos),0), COALESCE(SUM(vat_exemption_centavos),0),
                    COALESCE(SUM(total_centavos),0)
                 FROM sales WHERE business_date BETWEEN ?1 AND ?2
                 GROUP BY business_date ORDER BY business_date",
                params![f, t],
            )?;
            total = Some(totals(
                &columns,
                &rows,
                &[
                    "vatable",
                    "vat",
                    "exempt",
                    "zeroRated",
                    "vatExemption",
                    "total",
                ],
            ));
            notes.push(SALES_NOTE);
            (columns, rows)
        }
        "inventory_valuation" => {
            let mut columns = vec![
                col("category", "Category", Text),
                col("sku", "SKU", Text),
                col("product", "Product", Text),
                col("unit", "Unit", Text),
                col("onHand", "On hand", Qty),
                col("unitCost", "Unit cost", Money),
                col("costValue", "Value at cost", Money),
                col("price", "Shelf price", Money),
                col("retailValue", "Value at shelf price", Money),
            ];
            let mut rows = query(
                conn,
                "SELECT COALESCE(c.name,'Uncategorized'), p.sku, p.name, p.unit, p.stock_qty_milli,
                    p.cost_centavos, p.stock_qty_milli * p.cost_centavos / 1000,
                    p.price_centavos, p.stock_qty_milli * p.price_centavos / 1000
                 FROM products p LEFT JOIN categories c ON c.id = p.category_id
                 WHERE p.track_stock = 1 AND p.stock_qty_milli <> 0
                 ORDER BY COALESCE(c.name,'Uncategorized') COLLATE NOCASE, p.name COLLATE NOCASE",
                &[],
            )?;
            let mut tot = totals(&columns, &rows, &["costValue", "retailValue"]);
            columns.push(col("potentialMargin", "Potential margin", Money));
            push_computed(&mut rows, Some(&mut tot), |r| {
                Cell::Int(r[8].int() - r[6].int())
            });
            total = Some(tot);
            notes.push(COST_NOTE);
            notes.push("Negative on-hand quantities (sold before receiving) reduce the totals; correct them with a count.");
            (columns, rows)
        }
        "reorder" => {
            let columns = vec![
                col("sku", "SKU", Text),
                col("product", "Product", Text),
                col("category", "Category", Text),
                col("unit", "Unit", Text),
                col("onHand", "On hand", Qty),
                col("reorderLevel", "Reorder level", Qty),
                col("short", "Below level by", Qty),
                col("sold", "Sold in period", Qty),
            ];
            let rows = query(
                conn,
                "SELECT p.sku, p.name, COALESCE(c.name,'Uncategorized'), p.unit, p.stock_qty_milli,
                    p.reorder_level_milli, p.reorder_level_milli - p.stock_qty_milli,
                    COALESCE((SELECT SUM(i.qty_milli) FROM sale_items i JOIN sales s ON s.id = i.sale_id
                        WHERE i.product_id = p.id AND s.business_date BETWEEN ?1 AND ?2),0)
                 FROM products p LEFT JOIN categories c ON c.id = p.category_id
                 WHERE p.is_active = 1 AND p.track_stock = 1 AND p.stock_qty_milli <= p.reorder_level_milli
                 ORDER BY p.reorder_level_milli - p.stock_qty_milli DESC, p.name",
                params![f, t],
            )?;
            notes.push(
                "On hand and reorder level are as of now; 'Sold in period' uses the date range.",
            );
            (columns, rows)
        }
        "expiring_lots" => {
            let columns = vec![
                col("expiry", "Expiry date", Text),
                col("daysLeft", "Days left", Int),
                col("sku", "SKU", Text),
                col("product", "Product", Text),
                col("lot", "Lot", Text),
                col("remaining", "Remaining", Qty),
                col("unitCost", "Unit cost", Money),
                col("value", "Value at cost", Money),
            ];
            let rows = query(
                conn,
                "SELECT b.expiry_date, CAST(julianday(b.expiry_date) - julianday(?1) AS INTEGER),
                    p.sku, p.name, COALESCE(b.lot_no,''), b.qty_remaining_milli,
                    b.unit_cost_centavos, b.qty_remaining_milli * b.unit_cost_centavos / 1000
                 FROM product_batches b JOIN products p ON p.id = b.product_id
                 WHERE b.qty_remaining_milli > 0 AND b.expiry_date IS NOT NULL
                   AND b.expiry_date <= date(?1, '+60 days')
                 ORDER BY b.expiry_date, p.name",
                params![today],
            )?;
            total = Some(totals(&columns, &rows, &["value"]));
            notes.push("Negative 'Days left' means the lot has already expired. Check it and pull it from the shelf.");
            (columns, rows)
        }
        "stock_movement" => {
            let columns = vec![
                col("sku", "SKU", Text),
                col("product", "Product", Text),
                col("unit", "Unit", Text),
                col("opening", "Opening", Qty),
                col("received", "Received", Qty),
                col("sold", "Sold", Qty),
                col("returned", "Returned (void/refund)", Qty),
                col("toSupplier", "Returned to supplier", Qty),
                col("adjusted", "Adjusted", Qty),
                col("closing", "Closing", Qty),
            ];
            let rows = query(
                conn,
                "SELECT sku, name, unit, opening, received, sold, returned, to_supplier, adjusted, closing FROM (
                    SELECT p.sku, p.name, p.unit,
                      COALESCE(SUM(CASE WHEN d < ?1 THEN m.qty_delta_milli END),0) AS opening,
                      COALESCE(SUM(CASE WHEN d BETWEEN ?1 AND ?2 AND m.kind IN ('IN','OPENING') THEN m.qty_delta_milli END),0) AS received,
                      -COALESCE(SUM(CASE WHEN d BETWEEN ?1 AND ?2 AND m.kind = 'SALE' THEN m.qty_delta_milli END),0) AS sold,
                      COALESCE(SUM(CASE WHEN d BETWEEN ?1 AND ?2 AND m.kind IN ('VOID','REFUND') THEN m.qty_delta_milli END),0) AS returned,
                      -COALESCE(SUM(CASE WHEN d BETWEEN ?1 AND ?2 AND m.kind = 'SUPPLIER_RETURN' THEN m.qty_delta_milli END),0) AS to_supplier,
                      COALESCE(SUM(CASE WHEN d BETWEEN ?1 AND ?2 AND m.kind = 'ADJUST' THEN m.qty_delta_milli END),0) AS adjusted,
                      COALESCE(SUM(CASE WHEN d <= ?2 THEN m.qty_delta_milli END),0) AS closing
                    FROM (SELECT *, date(created_at, '+8 hours') AS d FROM stock_movements) m
                    JOIN products p ON p.id = m.product_id
                    GROUP BY p.id)
                 WHERE opening <> 0 OR received <> 0 OR sold <> 0 OR returned <> 0
                    OR to_supplier <> 0 OR adjusted <> 0 OR closing <> 0
                 ORDER BY name COLLATE NOCASE",
                params![f, t],
            )?;
            notes.push("Closing = opening + received − sold + returned − returned to supplier + adjusted. Units differ per product, so there are no totals.");
            (columns, rows)
        }
        "stock_adjustments" => {
            let columns = vec![
                col("at", "Date and time", DateTime),
                col("sku", "SKU", Text),
                col("product", "Product", Text),
                col("lot", "Lot", Text),
                col("qty", "Quantity change", Qty),
                col("unitCost", "Unit cost", Money),
                col("value", "Value change", Money),
                col("reason", "Reason", Text),
                col("user", "By", Text),
            ];
            let rows = query(
                conn,
                "SELECT m.created_at, p.sku, p.name, COALESCE(b.lot_no,''), m.qty_delta_milli,
                    m.unit_cost_centavos, m.qty_delta_milli * m.unit_cost_centavos / 1000,
                    COALESCE(m.reason,''), COALESCE(u.full_name,'')
                 FROM stock_movements m JOIN products p ON p.id = m.product_id
                 LEFT JOIN product_batches b ON b.id = m.batch_id
                 LEFT JOIN users u ON u.id = m.user_id
                 WHERE m.kind = 'ADJUST' AND date(m.created_at, '+8 hours') BETWEEN ?1 AND ?2
                 ORDER BY m.id",
                params![f, t],
            )?;
            total = Some(totals(&columns, &rows, &["value"]));
            notes.push("Negative values are stock lost (shrinkage); positive values are stock found. A count across several lots shows one row per lot.");
            (columns, rows)
        }
        "receiving" => {
            let columns = vec![
                col("at", "Date and time", DateTime),
                col("sku", "SKU", Text),
                col("product", "Product", Text),
                col("qty", "Quantity", Qty),
                col("unitCost", "Unit cost", Money),
                col("value", "Total cost", Money),
                col("lot", "Lot", Text),
                col("expiry", "Expiry", Text),
                col("supplier", "Supplier", Text),
                col("poNo", "PO no.", Text),
                col("grNo", "Receipt no.", Text),
                col("docNo", "Supplier DR/invoice", Text),
                col("user", "Received by", Text),
            ];
            let rows = query(
                conn,
                "SELECT m.created_at, p.sku, p.name, m.qty_delta_milli, m.unit_cost_centavos,
                    m.qty_delta_milli * m.unit_cost_centavos / 1000, COALESCE(b.lot_no,''),
                    COALESCE(b.expiry_date,''), COALESCE(s.name,''), COALESCE(o.po_no,''),
                    COALESCE(g.gr_no,''), COALESCE(g.supplier_doc_no,''), COALESCE(u.full_name,'')
                 FROM stock_movements m JOIN products p ON p.id = m.product_id
                 LEFT JOIN product_batches b ON b.id = m.batch_id
                 LEFT JOIN users u ON u.id = m.user_id
                 LEFT JOIN goods_receipts g ON m.ref_type = 'purchase_receipt' AND g.id = m.ref_id
                 LEFT JOIN purchase_orders o ON o.id = g.po_id
                 LEFT JOIN suppliers s ON s.id = g.supplier_id
                 WHERE m.kind = 'IN' AND date(m.created_at, '+8 hours') BETWEEN ?1 AND ?2
                 ORDER BY m.id",
                params![f, t],
            )?;
            total = Some(totals(&columns, &rows, &["value"]));
            (columns, rows)
        }
        "purchases_by_supplier" => {
            let columns = vec![
                col("supplier", "Supplier", Text),
                col("deliveries", "Deliveries", Int),
                col("received", "Received value", Money),
                col("returned", "Returned value", Money),
                col("net", "Net purchases", Money),
                col("open", "Open orders", Int),
            ];
            let rows = query(
                conn,
                "SELECT name, deliveries, received, returned, received - returned, open FROM (
                    SELECT s.name,
                      (SELECT COUNT(*) FROM goods_receipts g WHERE g.supplier_id = s.id
                         AND date(g.received_at, '+8 hours') BETWEEN ?1 AND ?2) AS deliveries,
                      (SELECT COALESCE(SUM((l.qty_milli * l.unit_cost_centavos + 500) / 1000), 0)
                         FROM goods_receipt_lines l JOIN goods_receipts g ON g.id = l.gr_id
                        WHERE g.supplier_id = s.id
                          AND date(g.received_at, '+8 hours') BETWEEN ?1 AND ?2) AS received,
                      (SELECT COALESCE(SUM((x.qty_milli * x.unit_cost_centavos + 500) / 1000), 0)
                         FROM supplier_return_lines x JOIN supplier_returns r ON r.id = x.return_id
                        WHERE r.supplier_id = s.id
                          AND date(r.created_at, '+8 hours') BETWEEN ?1 AND ?2) AS returned,
                      (SELECT COUNT(*) FROM purchase_orders o WHERE o.supplier_id = s.id
                         AND o.status IN ('ORDERED','PARTIAL')) AS open
                    FROM suppliers s)
                 WHERE deliveries > 0 OR returned > 0 OR open > 0
                 ORDER BY received - returned DESC, name COLLATE NOCASE",
                params![f, t],
            )?;
            total = Some(totals(
                &columns,
                &rows,
                &["deliveries", "received", "returned", "net", "open"],
            ));
            notes.push("Values are at the cost on each delivery. 'Open orders' counts orders still waiting for delivery today, whatever the dates.");
            (columns, rows)
        }
        "open_purchase_orders" => {
            let columns = vec![
                col("poNo", "PO no.", Text),
                col("supplier", "Supplier", Text),
                col("status", "Status", Text),
                col("orderDate", "Order date", Text),
                col("expected", "Expected", Text),
                col("overdue", "Days overdue", Int),
                col("items", "Items still to come", Int),
                col("outstanding", "Value still to come", Money),
            ];
            let rows = query(
                conn,
                "SELECT o.po_no, s.name,
                    CASE o.status WHEN 'PARTIAL' THEN 'Partly received' ELSE 'Ordered' END,
                    COALESCE(o.order_date,''), COALESCE(o.expected_date,''),
                    CASE WHEN o.expected_date IS NOT NULL AND o.expected_date < ?1
                         THEN CAST(julianday(?1) - julianday(o.expected_date) AS INTEGER) ELSE 0 END,
                    (SELECT COUNT(*) FROM purchase_order_lines l WHERE l.po_id = o.id
                       AND l.qty_ordered_milli > l.qty_received_milli + l.qty_cancelled_milli),
                    (SELECT COALESCE(SUM(((l.qty_ordered_milli - l.qty_received_milli - l.qty_cancelled_milli)
                              * l.unit_cost_centavos + 500) / 1000), 0)
                       FROM purchase_order_lines l WHERE l.po_id = o.id)
                 FROM purchase_orders o JOIN suppliers s ON s.id = o.supplier_id
                 WHERE o.status IN ('ORDERED','PARTIAL')
                 ORDER BY COALESCE(o.expected_date, '9999'), o.id",
                params![today],
            )?;
            total = Some(totals(&columns, &rows, &["items", "outstanding"]));
            notes.push("Follow up overdue orders with the supplier, or cancel what won't come under Purchases.");
            (columns, rows)
        }
        "supplier_returns" => {
            let columns = vec![
                col("at", "Date and time", DateTime),
                col("rsNo", "Return no.", Text),
                col("poNo", "PO no.", Text),
                col("supplier", "Supplier", Text),
                col("sku", "SKU", Text),
                col("product", "Product", Text),
                col("qty", "Quantity", Qty),
                col("unitCost", "Unit cost", Money),
                col("value", "Value", Money),
                col("reason", "Reason", Text),
                col("user", "By", Text),
            ];
            let rows = query(
                conn,
                "SELECT r.created_at, r.rs_no, o.po_no, s.name, p.sku, p.name, x.qty_milli,
                    x.unit_cost_centavos, (x.qty_milli * x.unit_cost_centavos + 500) / 1000,
                    r.reason, u.full_name
                 FROM supplier_return_lines x
                 JOIN supplier_returns r ON r.id = x.return_id
                 JOIN purchase_orders o ON o.id = r.po_id
                 JOIN suppliers s ON s.id = r.supplier_id
                 JOIN products p ON p.id = x.product_id
                 JOIN users u ON u.id = r.user_id
                 WHERE date(r.created_at, '+8 hours') BETWEEN ?1 AND ?2
                 ORDER BY r.id, x.id",
                params![f, t],
            )?;
            total = Some(totals(&columns, &rows, &["value"]));
            (columns, rows)
        }
        "shifts" => {
            let columns = vec![
                col("shift", "Shift", Int),
                col("openedAt", "Opened", DateTime),
                col("openedBy", "Opened by", Text),
                col("openingCash", "Opening cash", Money),
                col("sales", "Sales", Int),
                col("net", "Net sales", Money),
                col("closedAt", "Closed", DateTime),
                col("closedBy", "Closed by", Text),
                col("expected", "Expected cash", Money),
                col("counted", "Counted cash", Money),
                col("variance", "Variance", Money),
                col("status", "Status", Text),
            ];
            let rows = query(
                conn,
                "SELECT s.id, s.opened_at, u.full_name, s.opening_cash_centavos,
                    (SELECT COUNT(*) FROM sales x WHERE x.shift_id = s.id AND x.kind = 'SALE'),
                    (SELECT COALESCE(SUM(x.total_centavos),0) FROM sales x WHERE x.shift_id = s.id),
                    s.closed_at, COALESCE(cu.full_name,''), s.expected_cash_centavos,
                    s.counted_cash_centavos, s.variance_centavos, s.status
                 FROM shifts s JOIN users u ON u.id = s.user_id
                 LEFT JOIN users cu ON cu.id = s.closed_by
                 WHERE date(s.opened_at, '+8 hours') BETWEEN ?1 AND ?2
                 ORDER BY s.id",
                params![f, t],
            )?;
            total = Some(totals(&columns, &rows, &["sales", "net", "variance"]));
            notes.push("Variance = counted − expected cash. Negative means the drawer was short. Open shifts have no count yet.");
            (columns, rows)
        }
        "cash_movements" => {
            let columns = vec![
                col("at", "Date and time", DateTime),
                col("shift", "Shift", Int),
                col("cashIn", "Cash in", Money),
                col("cashOut", "Cash out", Money),
                col("reason", "Reason", Text),
                col("user", "By", Text),
                col("approvedBy", "Approved by", Text),
            ];
            let rows = query(
                conn,
                "SELECT m.created_at, m.shift_id,
                    CASE WHEN m.kind = 'IN' THEN m.amount_centavos ELSE 0 END,
                    CASE WHEN m.kind = 'OUT' THEN m.amount_centavos ELSE 0 END,
                    m.reason, u.full_name, COALESCE(ap.full_name,'')
                 FROM cash_movements m JOIN users u ON u.id = m.user_id
                 LEFT JOIN users ap ON ap.id = m.approved_by
                 WHERE date(m.created_at, '+8 hours') BETWEEN ?1 AND ?2
                 ORDER BY m.id",
                params![f, t],
            )?;
            total = Some(totals(&columns, &rows, &["cashIn", "cashOut"]));
            (columns, rows)
        }
        _ => return Err(AppError::NotFound(format!("report {id}"))),
    };

    // An empty report has nothing to total.
    if rows.is_empty() {
        total = None;
    }
    Ok(ReportTable {
        def,
        from,
        to,
        as_of: today.to_owned(),
        columns,
        rows,
        totals: total,
        notes,
    })
}

// ============================================================== CSV

fn money_text(c: i64) -> String {
    let sign = if c < 0 { "-" } else { "" };
    let a = c.unsigned_abs();
    format!("{sign}{}.{:02}", a / 100, a % 100)
}

fn qty_text(m: i64) -> String {
    let sign = if m < 0 { "-" } else { "" };
    let a = m.unsigned_abs();
    format!("{sign}{}.{:03}", a / 1000, a % 1000)
}

fn manila_text(iso: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(iso)
        .map(|t| {
            t.with_timezone(&crate::clock::manila())
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|_| iso.to_owned())
}

fn cell_text(c: &Cell, kind: ColKind) -> String {
    match (c, kind) {
        (Cell::Empty, _) => String::new(),
        (Cell::Int(v), ColKind::Money) => money_text(*v),
        (Cell::Int(v), ColKind::Qty) => qty_text(*v),
        (Cell::Int(v), ColKind::Percent) => money_text(*v), // bp -> "12.34"
        (Cell::Int(v), _) => v.to_string(),
        (Cell::Text(s), ColKind::DateTime) => manila_text(s),
        (Cell::Text(s), _) => s.clone(),
    }
}

/// CSV of the table: header row, data rows and a totals row. Money is in
/// pesos ("1234.50"), quantities in units ("1.500"), percentages as "12.34",
/// and times in Manila time, so the file opens cleanly in a spreadsheet.
pub fn to_csv(table: &ReportTable) -> String {
    let header: Vec<String> = table
        .columns
        .iter()
        .map(|c| match c.kind {
            ColKind::Money => format!("{} (PHP)", c.label),
            ColKind::Percent => format!("{} (%)", c.label),
            _ => c.label.to_owned(),
        })
        .collect();
    let mut out = crate::reports::csv_row(&header);
    let line = |r: &[Cell]| -> Vec<String> {
        r.iter()
            .zip(&table.columns)
            .map(|(c, col)| cell_text(c, col.kind))
            .collect()
    };
    for r in &table.rows {
        out.push_str(&crate::reports::csv_row(&line(r)));
    }
    if let Some(t) = &table.totals {
        out.push_str(&crate::reports::csv_row(&line(t)));
    }
    out
}

// ============================================================== tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::login;
    use crate::auth::tests::{seed_users, t0};
    use crate::db::open_in_memory;
    use crate::inventory::{self, AdjustInput, ReceiveInput};
    use crate::pricing::{DiscountInput, ScPwdCustomer};
    use crate::purchasing;
    use crate::sales::{self, CartLineInput, CheckoutInput, PayMethod, PaymentInput};
    use crate::shifts;

    const DAY: &str = "2026-03-01";

    fn pid(conn: &Connection, sku: &str) -> AppResult<i64> {
        Ok(
            conn.query_row("SELECT id FROM products WHERE sku = ?1", [sku], |r| {
                r.get(0)
            })?,
        )
    }

    fn line(product_id: i64, qty_milli: i64) -> CartLineInput {
        CartLineInput {
            product_id,
            qty_milli,
        }
    }

    fn cash(t: &str) -> Vec<PaymentInput> {
        vec![PaymentInput {
            method: PayMethod::Cash,
            tendered: Some(t.into()),
            amount: None,
            reference: None,
        }]
    }

    /// A full day: three sales (cash, GCash, senior discount), a void, a
    /// refund, a delivery, a count correction, cash in/out and a closed shift.
    fn busy_day() -> AppResult<Connection> {
        let mut conn = open_in_memory()?;
        let owner = seed_users(&mut conn)?;
        crate::catalog::seed_demo(&mut conn, &owner, t0())?;
        shifts::open(&mut conn, &owner, "1000", t0())?;
        let cashier = login(&conn, 3, "2468", t0())?;
        let (bev, ric, can) = (
            pid(&conn, "BEV-001")?,
            pid(&conn, "RIC-001")?,
            pid(&conn, "CAN-001")?,
        );

        let a = sales::post_sale(
            &mut conn,
            &cashier,
            &CheckoutInput {
                lines: vec![line(bev, 2_000), line(ric, 1_500)],
                discount: None,
                payments: cash("500"),
            },
            None,
            t0(),
        )?;
        sales::post_sale(
            &mut conn,
            &cashier,
            &CheckoutInput {
                lines: vec![line(bev, 1_000)],
                discount: None,
                payments: vec![PaymentInput {
                    method: PayMethod::Gcash,
                    tendered: None,
                    amount: None,
                    reference: Some("1009876543".into()),
                }],
            },
            None,
            t0(),
        )?;
        sales::post_sale(
            &mut conn,
            &owner,
            &CheckoutInput {
                lines: vec![line(can, 2_000)],
                discount: Some(DiscountInput::Senior(ScPwdCustomer {
                    customer_name: "Lola Nena".into(),
                    id_no: "OSCA-123".into(),
                    tin: None,
                    booklet_confirmed: true,
                })),
                payments: cash("1000"),
            },
            None,
            t0(),
        )?;
        let c = sales::post_sale(
            &mut conn,
            &cashier,
            &CheckoutInput {
                lines: vec![line(ric, 1_000)],
                discount: None,
                payments: cash("100"),
            },
            None,
            t0(),
        )?;
        sales::void_sale(&mut conn, &cashier, 2, c.sale_id, "Wrong item", t0())?;
        sales::refund_sale(&mut conn, &cashier, 2, a.sale_id, "Returned", t0())?;

        inventory::receive(
            &mut conn,
            &owner,
            &ReceiveInput {
                product_id: bev,
                quantity: "24".into(),
                unit_cost: "60".into(),
                lot_no: Some("L-1".into()),
                expiry_date: Some("2026-03-20".into()),
            },
            t0(),
        )?;
        // A purchase order: 12 cans ordered at ₱30, 10 delivered, 2 sent back.
        let supplier = purchasing::save_supplier(
            &mut conn,
            &owner,
            None,
            &purchasing::SupplierInput {
                name: "Acme Distributors".into(),
                is_active: true,
                ..Default::default()
            },
            t0(),
        )?;
        let po = purchasing::create_order(
            &mut conn,
            &owner,
            &purchasing::PoInput {
                supplier_id: supplier.id,
                order_date: None,
                expected_date: Some("2026-01-01".into()),
                notes: None,
                lines: vec![purchasing::PoLineInput {
                    product_id: can,
                    quantity: "12".into(),
                    unit_cost: Some("30".into()),
                    lot_no: None,
                    expiry_date: None,
                }],
            },
            t0(),
        )?;
        purchasing::mark_ordered(&mut conn, &owner, po.id, t0())?;
        let po = purchasing::receive(
            &mut conn,
            &owner,
            po.id,
            &purchasing::ReceiveInput {
                supplier_doc_no: Some("DR-77".into()),
                notes: None,
                lines: vec![purchasing::ReceiveLineInput {
                    po_line_id: po.lines[0].id,
                    quantity: "10".into(),
                    unit_cost: None,
                    lot_no: None,
                    expiry_date: None,
                }],
            },
            t0(),
        )?;
        purchasing::return_to_supplier(
            &mut conn,
            &owner,
            po.id,
            &purchasing::ReturnInput {
                reason: "Dented".into(),
                lines: vec![purchasing::ReturnLineInput {
                    gr_line_id: po.receipts[0].lines[0].id,
                    quantity: "2".into(),
                }],
            },
            t0(),
        )?;
        inventory::adjust(
            &mut conn,
            &owner,
            &AdjustInput {
                product_id: ric,
                counted_quantity: "10".into(),
                reason: "Monthly count".into(),
            },
            t0(),
        )?;
        shifts::cash_move(&mut conn, &owner, "IN", "200", "Change fund", t0())?;
        shifts::cash_move(&mut conn, &owner, "OUT", "50", "Ice delivery", t0())?;
        shifts::close(&mut conn, &owner, "1500", None, t0())?;
        Ok(conn)
    }

    fn col_total(t: &ReportTable, key: &str) -> i64 {
        let i = idx(&t.columns, key);
        t.totals.as_ref().map_or(0, |r| r[i].int())
    }

    #[test]
    fn every_report_runs_and_is_well_formed() -> AppResult<()> {
        let conn = busy_day()?;
        for d in CATALOG {
            let t = run(&conn, d.id, DAY, DAY, DAY)?;
            assert!(!t.columns.is_empty(), "{}", d.id);
            for r in &t.rows {
                assert_eq!(r.len(), t.columns.len(), "{} row width", d.id);
            }
            if let Some(tot) = &t.totals {
                assert_eq!(tot.len(), t.columns.len(), "{} totals width", d.id);
            }
            let csv = to_csv(&t);
            let lines = csv.lines().count();
            let expected = 1 + t.rows.len() + usize::from(t.totals.is_some());
            assert_eq!(lines, expected, "{} csv lines", d.id);
        }
        assert!(run(&conn, "nope", DAY, DAY, DAY).is_err());
        Ok(())
    }

    #[test]
    fn sales_reports_reconcile_with_each_other() -> AppResult<()> {
        let conn = busy_day()?;
        let net: i64 = conn.query_row(
            "SELECT SUM(total_centavos) FROM sales WHERE business_date = ?1",
            [DAY],
            |r| r.get(0),
        )?;
        let daily = run(&conn, "sales_daily", DAY, DAY, DAY)?;
        assert_eq!(col_total(&daily, "net"), net);
        assert_eq!(col_total(&daily, "sales"), 4);
        assert_eq!(
            (col_total(&daily, "voids"), col_total(&daily, "refunds")),
            (1, 1)
        );
        // gross − discounts − VAT exemption − voids − refunds = net
        assert_eq!(
            col_total(&daily, "gross")
                - col_total(&daily, "discounts")
                - col_total(&daily, "vatExemption")
                - col_total(&daily, "voidAmount")
                - col_total(&daily, "refundAmount"),
            net
        );
        for (id, key) in [
            ("sales_by_product", "net"),
            ("sales_by_category", "net"),
            ("sales_by_cashier", "net"),
            ("payment_methods", "total"),
            ("vat_summary", "total"),
            ("sales_hourly", "net"),
            ("margin_by_product", "net"),
        ] {
            assert_eq!(col_total(&run(&conn, id, DAY, DAY, DAY)?, key), net, "{id}");
        }
        // Shares add up to 100% (within rounding).
        let cat = run(&conn, "sales_by_category", DAY, DAY, DAY)?;
        let si = idx(&cat.columns, "share");
        let shares: i64 = cat.rows.iter().map(|r| r[si].int()).sum();
        assert!((9_990..=10_010).contains(&shares), "{shares}");
        // Hourly: everything at 09:00 Manila.
        let hourly = run(&conn, "sales_hourly", DAY, DAY, DAY)?;
        assert_eq!(hourly.rows[0][0], Cell::Text("09:00–09:59".into()));
        // A day with no sales is empty and has no totals.
        let empty = run(&conn, "sales_daily", "2026-04-01", "2026-04-30", DAY)?;
        assert!(empty.rows.is_empty() && empty.totals.is_none());
        Ok(())
    }

    #[test]
    fn detail_reports_list_discounts_reversals_and_cash() -> AppResult<()> {
        let conn = busy_day()?;
        let disc = run(&conn, "discounts", DAY, DAY, DAY)?;
        assert_eq!(disc.rows.len(), 1);
        assert_eq!(
            disc.rows[0][idx(&disc.columns, "kind")],
            Cell::Text("SENIOR".into())
        );
        assert_eq!(
            disc.rows[0][idx(&disc.columns, "idNo")],
            Cell::Text("OSCA-123".into())
        );

        let rev = run(&conn, "voids_refunds", DAY, DAY, DAY)?;
        assert_eq!(rev.rows.len(), 2);
        assert!(
            rev.rows
                .iter()
                .all(|r| r[idx(&rev.columns, "amount")].int() > 0)
        );

        let cash = run(&conn, "cash_movements", DAY, DAY, DAY)?;
        assert_eq!(
            (col_total(&cash, "cashIn"), col_total(&cash, "cashOut")),
            (20_000, 5_000)
        );

        let shifts = run(&conn, "shifts", DAY, DAY, DAY)?;
        assert_eq!(shifts.rows.len(), 1);
        assert_eq!(
            shifts.rows[0][idx(&shifts.columns, "status")],
            Cell::Text("CLOSED".into())
        );
        let pay = run(&conn, "payment_methods", DAY, DAY, DAY)?;
        let gcash = col_total(&pay, "gcash");
        assert!(gcash > 0);
        Ok(())
    }

    #[test]
    fn inventory_reports_match_the_stock_ledger() -> AppResult<()> {
        let conn = busy_day()?;
        let mv = run(&conn, "stock_movement", DAY, DAY, DAY)?;
        let (si, ci) = (idx(&mv.columns, "sku"), idx(&mv.columns, "closing"));
        for sku in ["BEV-001", "RIC-001", "CAN-001"] {
            let on_hand: i64 = conn.query_row(
                "SELECT stock_qty_milli FROM products WHERE sku = ?1",
                [sku],
                |r| r.get(0),
            )?;
            let row = mv
                .rows
                .iter()
                .find(|r| r[si] == Cell::Text(sku.into()))
                .ok_or_else(|| AppError::Internal(format!("{sku} missing")))?;
            assert_eq!(row[ci].int(), on_hand, "{sku}");
            // closing = opening + received − sold + returned − to supplier + adjusted
            let g = |k: &str| row[idx(&mv.columns, k)].int();
            assert_eq!(
                g("opening") + g("received") - g("sold") + g("returned") - g("toSupplier")
                    + g("adjusted"),
                g("closing"),
                "{sku}"
            );
        }
        let can = mv
            .rows
            .iter()
            .find(|r| r[si] == Cell::Text("CAN-001".into()))
            .ok_or_else(|| AppError::Internal("CAN-001 missing".into()))?;
        assert_eq!(can[idx(&mv.columns, "toSupplier")].int(), 2_000);

        let rec = run(&conn, "receiving", DAY, DAY, DAY)?;
        assert_eq!(rec.rows.len(), 2);
        assert_eq!(col_total(&rec, "value"), 24 * 6_000 + 10 * 3_000);
        assert!(
            rec.rows
                .iter()
                .any(|r| r[idx(&rec.columns, "docNo")] == Cell::Text("DR-77".into()))
        );

        let by_supplier = run(&conn, "purchases_by_supplier", DAY, DAY, DAY)?;
        assert_eq!(col_total(&by_supplier, "received"), 30_000);
        assert_eq!(col_total(&by_supplier, "returned"), 6_000);
        assert_eq!(col_total(&by_supplier, "net"), 24_000);
        assert_eq!(col_total(&by_supplier, "open"), 1);
        let open = run(&conn, "open_purchase_orders", "", "", DAY)?;
        assert_eq!(col_total(&open, "outstanding"), 2 * 3_000);
        let returns = run(&conn, "supplier_returns", DAY, DAY, DAY)?;
        assert_eq!(col_total(&returns, "value"), 6_000);
        assert!(crate::inventory::verify_integrity(&conn)?.ok);
        let adj = run(&conn, "stock_adjustments", DAY, DAY, DAY)?;
        assert!(!adj.rows.is_empty());
        let exp = run(&conn, "expiring_lots", "", "", DAY)?;
        assert!(
            exp.rows
                .iter()
                .any(|r| r[idx(&exp.columns, "lot")] == Cell::Text("L-1".into()))
        );
        let val = run(&conn, "inventory_valuation", "", "", DAY)?;
        assert!(col_total(&val, "costValue") > 0);
        assert_eq!(val.from, DAY);
        Ok(())
    }

    #[test]
    fn csv_formats_money_quantity_percent_and_time() -> AppResult<()> {
        let conn = busy_day()?;
        let t = run(&conn, "voids_refunds", DAY, DAY, DAY)?;
        let csv = to_csv(&t);
        let mut lines = csv.lines();
        let header = lines.next().unwrap_or_default();
        assert!(header.contains("\"Amount (PHP)\""));
        let first = lines.next().unwrap_or_default();
        assert!(first.starts_with("\"2026-03-01 09:00\""), "{first}");
        assert_eq!(money_text(-12_345), "-123.45");
        assert_eq!(qty_text(1_500), "1.500");
        assert_eq!(bp(1, 3), 3_333);
        assert_eq!(bp(-1, 3), -3_333);
        // Negative amounts stay numeric in spreadsheets (no formula-guard quote).
        assert_eq!(
            crate::reports::csv_row(&["-123.45".into()]),
            "\"-123.45\"\r\n"
        );
        Ok(())
    }
}
