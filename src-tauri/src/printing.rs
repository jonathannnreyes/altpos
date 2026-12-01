//! Windows receipt-printer services. Receipts are rendered from stored sale
//! snapshots and sent as RAW text for ESC/POS-compatible thermal printers.

use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use std::collections::BTreeMap;

use crate::error::{AppError, AppResult};
use crate::{qty, settings};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrinterInfo {
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug)]
struct ReceiptLine {
    name: String,
    sku: String,
    unit: String,
    quantity_milli: i64,
    unit_price: i64,
    net: i64,
}

#[derive(Debug)]
struct ReceiptPayment {
    method: String,
    amount: i64,
    reference: Option<String>,
}

#[derive(Debug)]
struct ReceiptData {
    kind: String,
    doc_no: String,
    posted_at: String,
    cashier: String,
    reason: Option<String>,
    gross: i64,
    discount: i64,
    vat_exemption: i64,
    vatable: i64,
    vat: i64,
    exempt: i64,
    zero_rated: i64,
    total: i64,
    customer_name: Option<String>,
    customer_tin: Option<String>,
    customer_id_no: Option<String>,
    invoice_profile: BTreeMap<String, String>,
    has_invoice_profile_snapshot: bool,
    lines: Vec<ReceiptLine>,
    payments: Vec<ReceiptPayment>,
}

fn setting(conn: &Connection, key: &str, fallback: &str) -> AppResult<String> {
    Ok(settings::get(conn, key)?.unwrap_or_else(|| fallback.to_owned()))
}

fn invoice_setting(
    conn: &Connection,
    receipt: &ReceiptData,
    key: &str,
    fallback: &str,
) -> AppResult<String> {
    match receipt.invoice_profile.get(key) {
        Some(value) => Ok(value.clone()),
        None => setting(conn, key, fallback),
    }
}

fn resolve_printer(conn: &Connection) -> AppResult<String> {
    #[cfg(windows)]
    {
        let configured = setting(conn, "printer.name", "")?;
        let printers = altpos_printer_win::list_printers().map_err(AppError::Internal)?;
        if !configured.trim().is_empty() {
            return printers
                .into_iter()
                .find(|p| p.name == configured)
                .map(|p| p.name)
                .ok_or_else(|| {
                    AppError::Validation(format!("Printer {configured:?} is not installed"))
                });
        }
        printers
            .iter()
            .find(|p| p.is_default)
            .or_else(|| printers.first())
            .map(|p| p.name.clone())
            .ok_or_else(|| AppError::Validation("No Windows printer is installed".into()))
    }
    #[cfg(not(windows))]
    {
        let _ = conn;
        Err(AppError::Validation(
            "Printing is supported on Windows only".into(),
        ))
    }
}

pub fn list_printers() -> AppResult<Vec<PrinterInfo>> {
    #[cfg(windows)]
    {
        altpos_printer_win::list_printers()
            .map(|list| {
                list.into_iter()
                    .map(|p| PrinterInfo {
                        name: p.name,
                        is_default: p.is_default,
                    })
                    .collect()
            })
            .map_err(AppError::Internal)
    }
    #[cfg(not(windows))]
    Err(AppError::Validation(
        "Printing is supported on Windows only".into(),
    ))
}

fn raw_print(conn: &Connection, document: &str, bytes: &[u8]) -> AppResult<()> {
    #[cfg(windows)]
    {
        let printer = resolve_printer(conn)?;
        altpos_printer_win::print_raw(&printer, document, bytes).map_err(AppError::Internal)
    }
    #[cfg(not(windows))]
    {
        let _ = (conn, document, bytes);
        Err(AppError::Validation(
            "Printing is supported on Windows only".into(),
        ))
    }
}

pub fn print_test(conn: &Connection) -> AppResult<()> {
    let width = paper_width(conn)?;
    let text = [
        center("ALTPOS PRINT TEST", width),
        center("Printer connection is ready", width),
        line(width),
        center("This is a test page.", width),
    ]
    .concat();
    let bytes = escpos_document(&text);
    raw_print(conn, "AltPOS print test", &bytes)
}

pub fn kick_drawer(conn: &Connection) -> AppResult<()> {
    if setting(conn, "printer.kick_drawer", "false")? != "true" {
        return Err(AppError::Validation(
            "Enable cash drawer kick in Settings first".into(),
        ));
    }
    // ESC/POS pulse: pin 2, 25 ms on / 250 ms off. Requires an ESC/POS
    // printer with a compatible drawer port and a connected cash drawer.
    raw_print(conn, "AltPOS cash drawer", &[0x1b, b'p', 0, 25, 250])
}

fn load_receipt(conn: &Connection, sale_id: i64) -> AppResult<ReceiptData> {
    let row = conn
        .query_row(
            "SELECT s.kind, s.doc_no, s.posted_at, u.full_name, s.reason, s.gross_centavos,
            s.discount_centavos, s.vat_exemption_centavos, s.vatable_sales_centavos,
            s.vat_centavos, s.vat_exempt_sales_centavos, s.zero_rated_sales_centavos,
            s.total_centavos, s.customer_name, s.customer_tin,
            (SELECT d.customer_id_no FROM sale_discounts d WHERE d.sale_id = s.id LIMIT 1),
            s.invoice_profile_json
         FROM sales s JOIN users u ON u.id = s.user_id WHERE s.id = ?1",
            [sale_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, i64>(8)?,
                    r.get::<_, i64>(9)?,
                    r.get::<_, i64>(10)?,
                    r.get::<_, i64>(11)?,
                    r.get::<_, i64>(12)?,
                    r.get::<_, Option<String>>(13)?,
                    r.get::<_, Option<String>>(14)?,
                    r.get::<_, Option<String>>(15)?,
                    r.get::<_, String>(16)?,
                ))
            },
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("sale {sale_id}")))?;

    let mut line_stmt = conn.prepare(
        // An amount discount prints once in the totals, not split per item.
        "SELECT name, sku, unit, qty_milli, unit_price_centavos,
                CASE WHEN discount_kind = 'AMOUNT' THEN gross_centavos ELSE net_centavos END
         FROM sale_items WHERE sale_id = ?1 ORDER BY line_no",
    )?;
    let lines = line_stmt
        .query_map([sale_id], |r| {
            Ok(ReceiptLine {
                name: r.get(0)?,
                sku: r.get(1)?,
                unit: r.get(2)?,
                quantity_milli: r.get(3)?,
                unit_price: r.get(4)?,
                net: r.get(5)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let mut pay_stmt = conn.prepare(
        "SELECT method, amount_centavos, reference_no FROM payments WHERE sale_id = ?1 ORDER BY id",
    )?;
    let payments = pay_stmt
        .query_map([sale_id], |r| {
            Ok(ReceiptPayment {
                method: r.get(0)?,
                amount: r.get(1)?,
                reference: r.get(2)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let invoice_profile: BTreeMap<String, String> = serde_json::from_str(&row.16).map_err(|e| {
        AppError::Internal(format!(
            "invalid invoice profile snapshot for sale {sale_id}: {e}"
        ))
    })?;
    let has_invoice_profile_snapshot = !invoice_profile.is_empty();
    Ok(ReceiptData {
        kind: row.0,
        doc_no: row.1,
        posted_at: row.2,
        cashier: row.3,
        reason: row.4,
        gross: row.5,
        discount: row.6,
        vat_exemption: row.7,
        vatable: row.8,
        vat: row.9,
        exempt: row.10,
        zero_rated: row.11,
        total: row.12,
        customer_name: row.13,
        customer_tin: row.14,
        customer_id_no: row.15,
        invoice_profile,
        has_invoice_profile_snapshot,
        lines,
        payments,
    })
}

fn paper_width(conn: &Connection) -> AppResult<usize> {
    Ok(if setting(conn, "receipt.paper_width_mm", "80")? == "58" {
        32
    } else {
        48
    })
}

fn ascii(value: &str) -> String {
    value
        .chars()
        .map(|c| {
            if c.is_ascii() && !c.is_control() {
                c
            } else {
                '?'
            }
        })
        .collect()
}

fn line(width: usize) -> String {
    format!("{}\n", "-".repeat(width))
}

fn center(value: &str, width: usize) -> String {
    let value = ascii(value);
    let value = value.chars().take(width).collect::<String>();
    let left = width.saturating_sub(value.len()) / 2;
    format!("{}{}\n", " ".repeat(left), value)
}

fn money_text(value: i64) -> String {
    let abs = value.unsigned_abs();
    format!(
        "{}P{}.{:02}",
        if value < 0 { "-" } else { "" },
        abs / 100,
        abs % 100
    )
}

fn append_text(out: &mut String, text: &str, width: usize) {
    for line in text.lines() {
        let line = ascii(line);
        let chars: Vec<char> = line.chars().collect();
        if chars.is_empty() {
            out.push('\n');
            continue;
        }
        for chunk in chars.chunks(width) {
            out.extend(chunk.iter());
            out.push('\n');
        }
    }
}

fn pair(out: &mut String, label: &str, amount: i64, width: usize) {
    let value = money_text(amount);
    let left_width = width.saturating_sub(value.len() + 1);
    let label = ascii(label).chars().take(left_width).collect::<String>();
    let gap = width.saturating_sub(label.len() + value.len());
    out.push_str(&format!("{}{}{}\n", label, " ".repeat(gap), value));
}

/// The receipt as plain ASCII text, exactly as sent to the printer between the
/// ESC/POS initialise and cut commands. Printing and preview both use it.
fn render_text(
    conn: &Connection,
    receipt: &ReceiptData,
    reprint: bool,
    width: usize,
) -> AppResult<String> {
    let mut out = String::new();
    let store = invoice_setting(conn, receipt, "business.name", "My Mini Mart")?;
    out.push_str(&center(&store, width));
    if !receipt.has_invoice_profile_snapshot {
        out.push_str(&center("LEGACY PROFILE - VERIFY", width));
    }
    for key in ["business.address", "business.owner_name", "business.tin"] {
        let value = invoice_setting(conn, receipt, key, "")?;
        if !value.trim().is_empty() {
            out.push_str(&center(&value, width));
        }
    }
    let vat_registered =
        invoice_setting(conn, receipt, "business.vat_registered", "true")? == "true";
    out.push_str(&center(
        if vat_registered {
            "VAT REGISTERED"
        } else {
            "NON-VAT"
        },
        width,
    ));
    out.push_str(&line(width));
    let heading = match (receipt.kind.as_str(), vat_registered) {
        ("SALE", true) => "SALES INVOICE",
        ("SALE", false) => "NON-VAT INVOICE",
        ("VOID", _) => "VOID",
        ("REFUND", _) => "REFUND",
        _ => "TRANSACTION",
    };
    out.push_str(&center(heading, width));
    if reprint {
        out.push_str(&center("REPRINT", width));
    }
    out.push_str(&line(width));
    append_text(&mut out, &format!("No: {}", receipt.doc_no), width);
    let posted_time = chrono::DateTime::parse_from_rfc3339(&receipt.posted_at)
        .map(|time| {
            time.with_timezone(&crate::clock::manila())
                .format("%Y-%m-%d %I:%M %p")
                .to_string()
        })
        .unwrap_or_else(|_| receipt.posted_at.clone());
    append_text(&mut out, &format!("Date: {posted_time}"), width);
    append_text(&mut out, &format!("Cashier: {}", receipt.cashier), width);
    if let Some(reason) = &receipt.reason {
        append_text(&mut out, &format!("Reason: {reason}"), width);
    }
    if let Some(name) = &receipt.customer_name {
        append_text(&mut out, &format!("Buyer: {name}"), width);
    }
    if let Some(tin) = &receipt.customer_tin {
        append_text(&mut out, &format!("Buyer TIN: {tin}"), width);
    }
    if let Some(id) = &receipt.customer_id_no {
        append_text(&mut out, &format!("SC/PWD ID: {id}"), width);
    }
    out.push_str(&line(width));

    for item in &receipt.lines {
        append_text(&mut out, &item.name, width);
        let qty = qty::format_qty(item.quantity_milli.unsigned_abs().min(i64::MAX as u64) as i64);
        append_text(
            &mut out,
            &format!(
                "{} {} x {}  {}",
                qty,
                item.unit,
                money_text(item.unit_price),
                money_text(item.net)
            ),
            width,
        );
        if !item.sku.is_empty() {
            append_text(&mut out, &format!("SKU {}", item.sku), width);
        }
    }
    out.push_str(&line(width));
    pair(&mut out, "Gross", receipt.gross, width);
    if receipt.vat_exemption != 0 {
        pair(&mut out, "VAT exemption", -receipt.vat_exemption, width);
    }
    if receipt.discount != 0 {
        pair(&mut out, "Discount", -receipt.discount, width);
    }
    pair(&mut out, "VATable sales", receipt.vatable, width);
    pair(&mut out, "VAT", receipt.vat, width);
    pair(&mut out, "VAT-exempt", receipt.exempt, width);
    pair(&mut out, "Zero-rated", receipt.zero_rated, width);
    pair(&mut out, "TOTAL", receipt.total, width);
    append_text(&mut out, "Less: Withholding Tax", width);
    out.push_str(&line(width));
    for payment in &receipt.payments {
        pair(&mut out, &payment.method, payment.amount, width);
        if let Some(reference) = &payment.reference {
            append_text(&mut out, &format!("Ref: {reference}"), width);
        }
    }
    for key in [
        "bir.min",
        "bir.serial_no",
        "bir.ptu_no",
        "bir.ptu_date_issued",
        "bir.accreditation_no",
        "bir.accreditation_date",
        "bir.supplier_name",
        "bir.supplier_address",
        "bir.supplier_tin",
    ] {
        let value = invoice_setting(conn, receipt, key, "")?;
        if !value.trim().is_empty() {
            append_text(
                &mut out,
                &format!("{}: {}", key.replace("bir.", ""), value),
                width,
            );
        }
    }
    let footer = setting(conn, "receipt.footer", "Thank you!")?;
    out.push_str(&line(width));
    out.push_str(&center(&footer, width));
    append_text(
        &mut out,
        "This document is subject to the store's BIR registration and invoice requirements.",
        width,
    );
    Ok(out)
}

/// Wrap receipt text in ESC/POS initialise (ESC @) and feed-and-cut (GS V).
fn escpos_document(text: &str) -> Vec<u8> {
    let mut bytes = vec![0x1b, b'@'];
    bytes.extend_from_slice(text.as_bytes());
    bytes.extend_from_slice(&[b'\n', b'\n', b'\n', 0x1d, b'V', 66, 0]);
    bytes
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReceiptPreview {
    pub doc_no: String,
    /// Characters per line: 32 for 58 mm paper, 48 for 80 mm.
    pub width: usize,
    pub paper_width_mm: u32,
    /// Whether the next print of this document will be marked REPRINT.
    pub reprint: bool,
    pub text: String,
}

/// Whether printing this sale now would be a reprint (an earlier print succeeded).
pub fn is_reprint(conn: &Connection, sale_id: i64) -> AppResult<bool> {
    let prior: i64 = conn.query_row(
        "SELECT COUNT(*) FROM audit_log
         WHERE action = 'receipt.printed' AND entity = 'sales' AND entity_id = ?1",
        [sale_id.to_string()],
        |r| r.get(0),
    )?;
    Ok(prior > 0)
}

/// The exact text the next print of this sale would produce. Writes nothing.
pub fn preview_receipt(conn: &Connection, sale_id: i64) -> AppResult<ReceiptPreview> {
    let receipt = load_receipt(conn, sale_id)?;
    let width = paper_width(conn)?;
    let reprint = is_reprint(conn, sale_id)?;
    Ok(ReceiptPreview {
        text: render_text(conn, &receipt, reprint, width)?,
        doc_no: receipt.doc_no,
        width,
        paper_width_mm: if width == 32 { 58 } else { 80 },
        reprint,
    })
}

pub fn print_receipt(conn: &Connection, sale_id: i64, reprint: bool) -> AppResult<()> {
    let receipt = load_receipt(conn, sale_id)?;
    let width = paper_width(conn)?;
    let bytes = escpos_document(&render_text(conn, &receipt, reprint, width)?);
    raw_print(conn, &format!("AltPOS {}", receipt.doc_no), &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audit::{self, AuditEntry};
    use crate::auth::tests::{seed_users, t0};
    use crate::db::open_in_memory;
    use crate::sales::{self, CartLineInput, CheckoutInput, PayMethod, PaymentInput};

    fn posted_sale() -> AppResult<(Connection, crate::auth::SessionUser, i64)> {
        let mut conn = open_in_memory()?;
        let owner = seed_users(&mut conn)?;
        crate::catalog::seed_demo(&mut conn, &owner, t0())?;
        crate::shifts::open(&mut conn, &owner, "1000", t0())?;
        let product_id: i64 =
            conn.query_row("SELECT id FROM products WHERE sku = 'BEV-001'", [], |r| {
                r.get(0)
            })?;
        let input = CheckoutInput {
            lines: vec![CartLineInput {
                product_id,
                qty_milli: 2_000,
            }],
            discount: None,
            payments: vec![PaymentInput {
                method: PayMethod::Cash,
                tendered: Some("500".into()),
                amount: None,
                reference: None,
            }],
        };
        let sale = sales::post_sale(&mut conn, &owner, &input, None, t0())?;
        Ok((conn, owner, sale.sale_id))
    }

    #[test]
    fn each_counter_prints_its_own_bir_min() -> AppResult<()> {
        use crate::terminals::with;
        let (mut conn, owner, main_sale) = posted_sale()?;
        crate::terminals::create(&mut conn, "Counter 2", t0())?;
        settings::set(&mut conn, &owner, "bir.min", "MIN-MAIN")?;
        // Counter 2 has no MIN yet: it must not borrow the main PC's.
        assert!(!with(2, || settings::get_all(&conn))?.contains_key("bir.min"));
        with(2, || settings::set(&mut conn, &owner, "bir.min", "MIN-TWO"))?;
        assert_eq!(
            settings::get(&conn, "bir.min")?.as_deref(),
            Some("MIN-MAIN")
        );

        let product_id: i64 =
            conn.query_row("SELECT id FROM products LIMIT 1", [], |r| r.get(0))?;
        let input = CheckoutInput {
            lines: vec![CartLineInput {
                product_id,
                qty_milli: 1_000,
            }],
            discount: None,
            payments: vec![PaymentInput {
                method: PayMethod::Cash,
                tendered: Some("5000".into()),
                amount: None,
                reference: None,
            }],
        };
        let sale = with(2, || -> AppResult<_> {
            crate::shifts::open(&mut conn, &owner, "0", t0())?;
            sales::post_sale(&mut conn, &owner, &input, None, t0())
        })?;
        let text = preview_receipt(&conn, sale.sale_id)?.text;
        assert!(text.contains("SI-02-00000001"));
        assert!(text.contains("MIN-TWO") && !text.contains("MIN-MAIN"));
        // The main PC's earlier sale was snapshotted before any MIN was set.
        assert!(!preview_receipt(&conn, main_sale)?.text.contains("MIN-TWO"));
        Ok(())
    }

    #[test]
    fn amount_discount_prints_once_not_per_item() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        let owner = seed_users(&mut conn)?;
        crate::catalog::seed_demo(&mut conn, &owner, t0())?;
        crate::shifts::open(&mut conn, &owner, "1000", t0())?;
        let ids: Vec<i64> = conn
            .prepare("SELECT id FROM products ORDER BY id LIMIT 2")?
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        let input = CheckoutInput {
            lines: ids
                .iter()
                .map(|&product_id| CartLineInput {
                    product_id,
                    qty_milli: 1_000,
                })
                .collect(),
            discount: Some(crate::pricing::DiscountInput::Amount { amount: "5".into() }),
            payments: vec![PaymentInput {
                method: PayMethod::Cash,
                tendered: Some("5000".into()),
                amount: None,
                reference: None,
            }],
        };
        let sale = sales::post_sale(&mut conn, &owner, &input, None, t0())?;
        let text = preview_receipt(&conn, sale.sale_id)?.text;

        // Still allocated per item behind the scenes (VAT, returns) ...
        let items: Vec<(i64, i64)> = conn
            .prepare("SELECT gross_centavos, net_centavos FROM sale_items WHERE sale_id = ?1")?
            .query_map([sale.sale_id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        assert!(items.iter().all(|&(gross, net)| net < gross));
        // ... but each item prints at full price, and the discount prints once.
        for (gross, _) in &items {
            let price = money_text(*gross);
            assert!(
                text.lines()
                    .any(|l| l.contains(" x ") && l.trim_end().ends_with(&price))
            );
        }
        assert_eq!(text.matches("Discount").count(), 1);
        assert!(text.contains(&money_text(-500)));
        Ok(())
    }

    #[test]
    fn preview_matches_printed_text_and_fits_the_paper() -> AppResult<()> {
        let (mut conn, owner, sale_id) = posted_sale()?;
        let p = preview_receipt(&conn, sale_id)?;
        assert_eq!((p.width, p.paper_width_mm, p.reprint), (48, 80, false));
        assert_eq!(p.doc_no, "SI-00000001");
        assert!(p.text.contains("SALES INVOICE"));
        assert!(p.text.contains("No: SI-00000001"));
        assert!(!p.text.contains("REPRINT"));
        assert!(p.text.lines().all(|l| l.chars().count() <= 48));

        // The printer gets exactly the previewed text, wrapped in ESC @ ... GS V.
        let receipt = load_receipt(&conn, sale_id)?;
        let bytes = escpos_document(&render_text(&conn, &receipt, false, 48)?);
        assert_eq!(&bytes[..2], &[0x1b, b'@']);
        assert_eq!(&bytes[bytes.len() - 4..], &[0x1d, b'V', 66, 0]);
        assert_eq!(&bytes[2..2 + p.text.len()], p.text.as_bytes());

        settings::set(&mut conn, &owner, "receipt.paper_width_mm", "58")?;
        let narrow = preview_receipt(&conn, sale_id)?;
        assert_eq!((narrow.width, narrow.paper_width_mm), (32, 58));
        assert!(narrow.text.lines().all(|l| l.chars().count() <= 32));
        Ok(())
    }

    #[test]
    fn preview_shows_reprint_after_a_successful_print() -> AppResult<()> {
        let (conn, owner, sale_id) = posted_sale()?;
        // A failed attempt does not make the next print a reprint.
        audit::write(
            &conn,
            &AuditEntry {
                user_id: Some(owner.id),
                action: "receipt.print_failed",
                entity: Some("sales"),
                entity_id: Some(sale_id.to_string()),
                ..Default::default()
            },
        )?;
        assert!(!preview_receipt(&conn, sale_id)?.reprint);
        audit::write(
            &conn,
            &AuditEntry {
                user_id: Some(owner.id),
                action: "receipt.printed",
                entity: Some("sales"),
                entity_id: Some(sale_id.to_string()),
                ..Default::default()
            },
        )?;
        let p = preview_receipt(&conn, sale_id)?;
        assert!(p.reprint);
        assert!(p.text.contains("REPRINT"));
        Ok(())
    }

    #[test]
    fn preview_of_unknown_sale_is_not_found() -> AppResult<()> {
        let (conn, _, _) = posted_sale()?;
        assert!(matches!(
            preview_receipt(&conn, 9_999),
            Err(AppError::NotFound(_))
        ));
        Ok(())
    }
}
