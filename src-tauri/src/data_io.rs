//! Spreadsheet import / export for products (with starting stock) and
//! suppliers. Accepts .xlsx (also .xls/.ods) and .csv; writes .xlsx or .csv.
//!
//! Import is two-step. The preview runs the real import in a transaction and
//! rolls it back, so it uses exactly the same validation (including duplicate
//! barcodes inside the file) and reports every row. Each row runs in its own
//! savepoint, so one bad row doesn't hide problems in the others. Commit runs
//! it again and saves only if no row has an error (all or nothing).

use std::collections::HashMap;
use std::io::Cursor;

use calamine::{Data, DataType, Reader, open_workbook_auto_from_rs};
use chrono::{DateTime, Utc};
use rusqlite::{Connection, OptionalExtension, params};
use rust_xlsxwriter::{Color, DataValidation, Format, Workbook, Worksheet};
use serde::{Deserialize, Serialize};

use crate::audit::{self, AuditEntry};
use crate::auth::{Role, SessionUser};
use crate::catalog::{self, Product, ProductInput, VatType};
use crate::clock::{manila_date, to_iso};
use crate::error::{AppError, AppResult};
use crate::inventory;
use crate::money;
use crate::pricing::ScPwdType;
use crate::purchasing::{self, SupplierInput};
use crate::qty;

pub const MAX_BYTES: usize = 5 * 1024 * 1024;
pub const MAX_ROWS: usize = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ImportKind {
    Products,
    Suppliers,
}

impl ImportKind {
    fn sheet(self) -> &'static str {
        match self {
            Self::Products => "Products",
            Self::Suppliers => "Suppliers",
        }
    }

    fn slug(self) -> &'static str {
        match self {
            Self::Products => "products",
            Self::Suppliers => "suppliers",
        }
    }

    fn columns(self) -> &'static [Col] {
        match self {
            Self::Products => PRODUCT_COLS,
            Self::Suppliers => SUPPLIER_COLS,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FileFormat {
    Xlsx,
    Csv,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RowAction {
    Create,
    Update,
    Unchanged,
    Error,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportRow {
    /// The row number as shown in Excel (the header is row 1).
    pub row_no: usize,
    pub action: RowAction,
    pub label: String,
    pub messages: Vec<String>,
    pub changes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub kind: ImportKind,
    pub file_name: String,
    pub committed: bool,
    pub created: usize,
    pub updated: usize,
    pub unchanged: usize,
    pub errors: usize,
    /// Column headers that weren't recognised (ignored).
    pub ignored_columns: Vec<String>,
    pub rows: Vec<ImportRow>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportFile {
    pub file_name: String,
    pub mime: String,
    pub bytes: Vec<u8>,
}

// ------------------------------------------------------------------ columns

struct Col {
    key: &'static str,
    header: &'static str,
    aliases: &'static [&'static str],
    required: bool,
    help: &'static str,
    examples: [&'static str; 2],
    /// Allowed values, offered as a drop-down in the Excel template.
    choices: &'static [&'static str],
}

const YES_NO: &[&str] = &["Y", "N"];

const PRODUCT_COLS: &[Col] = &[
    Col {
        key: "sku",
        header: "SKU",
        aliases: &["code", "itemcode", "productcode"],
        required: false,
        help: "Your item code. Matches an existing product to update it. Blank = AltPOS makes one.",
        examples: ["BEV-001", ""],
        choices: &[],
    },
    Col {
        key: "barcode",
        header: "Barcode",
        aliases: &["upc", "ean", "gtin"],
        required: false,
        help: "8–14 digits from the package. Used to match an existing product when SKU is blank.",
        examples: ["4800016644511", ""],
        choices: &[],
    },
    Col {
        key: "name",
        header: "Name",
        aliases: &["productname", "description", "item", "itemname"],
        required: true,
        help: "Product name as it should appear on receipts (required for new products).",
        examples: ["Coke Mismo 290ml", "Rice (Dinorado)"],
        choices: &[],
    },
    Col {
        key: "category",
        header: "Category",
        aliases: &["department", "group"],
        required: false,
        help: "Category name. New names are created automatically.",
        examples: ["Beverages", "Rice & Grains"],
        choices: &[],
    },
    Col {
        key: "unit",
        header: "Unit",
        aliases: &["uom"],
        required: false,
        help: "pc, pack, box, bottle, can, sachet, kg, g, L, mL … Blank = pc.",
        examples: ["pc", "kg"],
        choices: &[],
    },
    Col {
        key: "price",
        header: "Price",
        aliases: &["sellingprice", "srp", "retailprice", "shelfprice"],
        required: true,
        help: "Selling price in pesos, VAT included, e.g. 25.00 (required for new products).",
        examples: ["25", "58.5"],
        choices: &[],
    },
    Col {
        key: "cost",
        header: "Cost",
        aliases: &["unitcost", "puhunan", "costprice"],
        required: false,
        help: "What one unit costs you, in pesos. Used for margins and inventory value.",
        examples: ["19.75", "48"],
        choices: &[],
    },
    Col {
        key: "vat",
        header: "VAT type",
        aliases: &["vat", "tax", "taxtype"],
        required: false,
        help: "VAT, EXEMPT or ZERO. Blank = VAT.",
        examples: ["VAT", "EXEMPT"],
        choices: &["VAT", "EXEMPT", "ZERO"],
    },
    Col {
        key: "scpwd",
        header: "SC/PWD",
        aliases: &["scpwdtype", "seniorpwd", "senior"],
        required: false,
        help: "NONE, FULL (20% + VAT exemption) or BASIC (basic-necessities 5%). Blank = NONE.",
        examples: ["NONE", "BASIC"],
        choices: &["NONE", "FULL", "BASIC"],
    },
    Col {
        key: "weighted",
        header: "Sold by weight",
        aliases: &["weighted", "byweight"],
        required: false,
        help: "Y if sold by kg/g/L/mL (fractions allowed). Blank = N.",
        examples: ["N", "Y"],
        choices: YES_NO,
    },
    Col {
        key: "track",
        header: "Track stock",
        aliases: &["trackstock", "inventory"],
        required: false,
        help: "N for services or items you don't count. Blank = Y.",
        examples: ["Y", "Y"],
        choices: YES_NO,
    },
    Col {
        key: "reorder",
        header: "Reorder level",
        aliases: &["reorderpoint", "minimum", "minstock"],
        required: false,
        help: "Warn when stock falls to this quantity. Blank = no warning.",
        examples: ["24", "10"],
        choices: &[],
    },
    Col {
        key: "stock",
        header: "Stock on hand",
        aliases: &["stock", "onhand", "quantity", "qty", "count"],
        required: false,
        help: "How many you have now. New products start with this; existing products are set to this count (recorded as a stock count). Blank = don't change.",
        examples: ["48", "25.5"],
        choices: &[],
    },
    Col {
        key: "lot",
        header: "Lot no",
        aliases: &["lot", "lotnumber", "batch"],
        required: false,
        help: "Optional lot of the starting stock (new products only).",
        examples: ["", "L2611"],
        choices: &[],
    },
    Col {
        key: "expiry",
        header: "Expiry",
        aliases: &["expirydate", "expiration", "bestbefore"],
        required: false,
        help: "Optional expiry of the starting stock, YYYY-MM-DD (new products only).",
        examples: ["", "2027-06-30"],
        choices: &[],
    },
    Col {
        key: "active",
        header: "Active",
        aliases: &["status", "enabled"],
        required: false,
        help: "N to hide the product from checkout. Blank = Y.",
        examples: ["Y", "Y"],
        choices: YES_NO,
    },
];

const SUPPLIER_COLS: &[Col] = &[
    Col {
        key: "name",
        header: "Name",
        aliases: &["supplier", "suppliername", "company"],
        required: true,
        help: "Supplier name (required). Matches an existing supplier to update it.",
        examples: ["Acme Distributors", "Aling Nena Rice Dealer"],
        choices: &[],
    },
    Col {
        key: "contact",
        header: "Contact person",
        aliases: &["contact", "contactname"],
        required: false,
        help: "Who you talk to.",
        examples: ["Mark Santos", ""],
        choices: &[],
    },
    Col {
        key: "phone",
        header: "Phone",
        aliases: &["mobile", "telephone", "contactno"],
        required: false,
        help: "Phone or mobile number.",
        examples: ["0917 123 4567", ""],
        choices: &[],
    },
    Col {
        key: "email",
        header: "Email",
        aliases: &["emailaddress"],
        required: false,
        help: "Email address.",
        examples: ["orders@acme.ph", ""],
        choices: &[],
    },
    Col {
        key: "address",
        header: "Address",
        aliases: &[],
        required: false,
        help: "Business address.",
        examples: ["12 Rizal Ave, Quezon City", ""],
        choices: &[],
    },
    Col {
        key: "tin",
        header: "TIN",
        aliases: &["taxid"],
        required: false,
        help: "Supplier's TIN.",
        examples: ["123-456-789-000", ""],
        choices: &[],
    },
    Col {
        key: "terms",
        header: "Terms",
        aliases: &["paymentterms"],
        required: false,
        help: "Payment terms, e.g. COD or 30 days.",
        examples: ["30 days", "COD"],
        choices: &[],
    },
    Col {
        key: "notes",
        header: "Notes",
        aliases: &["remarks"],
        required: false,
        help: "Anything else.",
        examples: ["Delivers Tuesdays", ""],
        choices: &[],
    },
    Col {
        key: "active",
        header: "Active",
        aliases: &["status"],
        required: false,
        help: "N to hide from new purchase orders. Blank = Y.",
        examples: ["Y", "Y"],
        choices: YES_NO,
    },
];

fn norm(header: &str) -> String {
    header
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_ascii_lowercase()
}

// ------------------------------------------------------------------ reading files

/// Header row and data rows (with their spreadsheet row numbers).
struct Table {
    header: Vec<String>,
    rows: Vec<(usize, Vec<String>)>,
}

fn is_spreadsheet(file_name: &str, bytes: &[u8]) -> bool {
    let lower = file_name.to_ascii_lowercase();
    bytes.starts_with(b"PK")
        || bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0])
        || [".xlsx", ".xlsm", ".xls", ".ods"]
            .iter()
            .any(|e| lower.ends_with(e))
}

fn read_table(kind: ImportKind, file_name: &str, bytes: &[u8]) -> AppResult<Table> {
    if bytes.is_empty() {
        return Err(AppError::Validation("The file is empty".into()));
    }
    if bytes.len() > MAX_BYTES {
        return Err(AppError::Validation(
            "The file is larger than 5 MB. Split it into smaller files.".into(),
        ));
    }
    let grid = if is_spreadsheet(file_name, bytes) {
        read_workbook(kind, bytes)?
    } else {
        read_csv(bytes)?
    };
    let mut rows = grid
        .into_iter()
        .filter(|(_, cells)| cells.iter().any(|c| !c.is_empty()));
    let (_, header) = rows.next().ok_or_else(|| {
        AppError::Validation("The file has no rows. Use the AltPOS template.".into())
    })?;
    let rows: Vec<_> = rows.collect();
    if rows.len() > MAX_ROWS {
        return Err(AppError::Validation(format!(
            "The file has {} rows; the limit is {MAX_ROWS}. Split it into smaller files.",
            rows.len()
        )));
    }
    Ok(Table { header, rows })
}

fn read_workbook(kind: ImportKind, bytes: &[u8]) -> AppResult<Vec<(usize, Vec<String>)>> {
    let mut book = open_workbook_auto_from_rs(Cursor::new(bytes.to_vec())).map_err(|_| {
        AppError::Validation(
            "This file couldn't be read as a spreadsheet. Save it as .xlsx or .csv and try again."
                .into(),
        )
    })?;
    let names = book.sheet_names();
    let sheet = names
        .iter()
        .find(|n| n.eq_ignore_ascii_case(kind.sheet()))
        .or_else(|| {
            names
                .iter()
                .find(|n| !n.eq_ignore_ascii_case("instructions"))
        })
        .cloned()
        .ok_or_else(|| AppError::Validation("The workbook has no sheets".into()))?;
    let range = book
        .worksheet_range(&sheet)
        .map_err(|e| AppError::Validation(format!("Couldn't read sheet {sheet}: {e}")))?;
    let first_row = range.start().map_or(0, |(r, _)| r as usize);
    Ok(range
        .rows()
        .enumerate()
        .map(|(i, cells)| (first_row + i + 1, cells.iter().map(cell_text).collect()))
        .collect())
}

fn cell_text(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(s) => s.trim().to_owned(),
        Data::Int(i) => i.to_string(),
        Data::Float(f) => float_text(*f),
        Data::Bool(b) => if *b { "Y" } else { "N" }.to_owned(),
        Data::DateTime(_) => cell
            .as_date()
            .map(|d| d.format("%Y-%m-%d").to_string())
            .unwrap_or_default(),
        Data::DateTimeIso(s) => s.chars().take(10).collect(),
        Data::DurationIso(s) => s.clone(),
        Data::Error(_) => "#ERROR".to_owned(),
    }
}

/// Excel numbers as plain text: 45 -> "45", 12.35 -> "12.35",
/// 4800016644511 -> "4800016644511" (no exponent).
fn float_text(f: f64) -> String {
    if f.fract() == 0.0 && f.abs() < 1e15 {
        // Whole number within i64 range; the cast is exact.
        #[allow(clippy::cast_possible_truncation)]
        return (f as i64).to_string();
    }
    let s = format!("{f:.6}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// UTF-8 (with or without BOM), else Windows-1252 as Excel saves "CSV" on
/// Filipino/US Windows.
fn decode_text(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_owned(),
        Err(_) => bytes.iter().map(|&b| cp1252(b)).collect(),
    }
}

fn cp1252(b: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž',
        '\u{8f}', '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}',
        'ž', 'Ÿ',
    ];
    match b {
        0x80..=0x9F => HIGH[usize::from(b - 0x80)],
        _ => char::from(b),
    }
}

fn read_csv(bytes: &[u8]) -> AppResult<Vec<(usize, Vec<String>)>> {
    let text = decode_text(bytes);
    let first = text.lines().next().unwrap_or_default();
    let delimiter = if first.matches(';').count() > first.matches(',').count() {
        b';'
    } else {
        b','
    };
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(delimiter)
        .from_reader(text.as_bytes());
    let mut out = Vec::new();
    for (i, record) in reader.records().enumerate() {
        let record = record.map_err(|e| AppError::Validation(format!("Row {}: {e}", i + 1)))?;
        out.push((i + 1, record.iter().map(|c| c.trim().to_owned()).collect()));
    }
    Ok(out)
}

/// Column position of each known field.
fn map_headers(
    kind: ImportKind,
    header: &[String],
) -> AppResult<(HashMap<&'static str, usize>, Vec<String>)> {
    let mut map = HashMap::new();
    let mut ignored = Vec::new();
    for (pos, h) in header.iter().enumerate() {
        let n = norm(h);
        if n.is_empty() {
            continue;
        }
        let col = kind
            .columns()
            .iter()
            .find(|c| norm(c.header) == n || c.key == n || c.aliases.contains(&n.as_str()));
        match col {
            Some(c) => {
                map.entry(c.key).or_insert(pos);
            }
            None => ignored.push(h.clone()),
        }
    }
    for c in kind.columns().iter().filter(|c| c.required) {
        if !map.contains_key(c.key) {
            return Err(AppError::Validation(format!(
                "The file has no \"{}\" column. Download the AltPOS template and copy your data into it.",
                c.header
            )));
        }
    }
    Ok((map, ignored))
}

// ------------------------------------------------------------------ applying rows

struct Row<'a> {
    cells: &'a [String],
    map: &'a HashMap<&'static str, usize>,
}

impl Row<'_> {
    fn get(&self, key: &str) -> &str {
        self.map
            .get(key)
            .and_then(|&i| self.cells.get(i))
            .map_or("", |s| s.trim())
    }
}

fn yes_no(raw: &str, label: &str) -> AppResult<Option<bool>> {
    Ok(match raw.to_ascii_lowercase().as_str() {
        "" => None,
        "y" | "yes" | "true" | "1" | "oo" | "x" => Some(true),
        "n" | "no" | "false" | "0" | "hindi" => Some(false),
        _ => {
            return Err(AppError::Validation(format!(
                "{label} must be Y or N, not \"{raw}\""
            )));
        }
    })
}

fn find_product(tx: &Connection, sku: &str, barcode: &str) -> AppResult<Option<Product>> {
    let by = |col: &str, v: &str| -> AppResult<Option<i64>> {
        if v.is_empty() {
            return Ok(None);
        }
        // `col` is one of two fixed identifiers.
        Ok(tx
            .query_row(
                &format!("SELECT id FROM products WHERE {col} = ?1 COLLATE NOCASE"),
                [v],
                |r| r.get(0),
            )
            .optional()?)
    };
    let id = match by("sku", sku)? {
        Some(id) => Some(id),
        None => by("barcode", barcode)?,
    };
    id.map(|id| catalog::get_product(tx, id)).transpose()
}

fn category_id(
    tx: &Connection,
    actor: &SessionUser,
    name: &str,
    ts: &str,
) -> AppResult<(i64, bool)> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.chars().count() > 40 {
        return Err(AppError::Validation(
            "Category name must be at most 40 characters".into(),
        ));
    }
    if let Some(id) = tx
        .query_row(
            "SELECT id FROM categories WHERE name = ?1 COLLATE NOCASE",
            [&name],
            |r| r.get(0),
        )
        .optional()?
    {
        return Ok((id, false));
    }
    let order: i64 = tx.query_row(
        "SELECT COALESCE(MAX(sort_order), 0) + 10 FROM categories",
        [],
        |r| r.get(0),
    )?;
    tx.execute(
        "INSERT INTO categories (name, sort_order, is_active, created_at, updated_at)
         VALUES (?1, ?2, 1, ?3, ?3)",
        params![name, order, ts],
    )?;
    let id = tx.last_insert_rowid();
    audit::write(
        tx,
        &AuditEntry {
            user_id: Some(actor.id),
            action: "category.create",
            entity: Some("categories"),
            entity_id: Some(id.to_string()),
            after: Some(serde_json::json!({ "name": name, "source": "import" })),
            ..Default::default()
        },
    )?;
    Ok((id, true))
}

fn money_text(c: i64) -> String {
    money::format_php(c)
}

fn input_from(p: &Product) -> ProductInput {
    ProductInput {
        sku: Some(p.sku.clone()),
        barcode: p.barcode.clone(),
        name: p.name.clone(),
        category_id: p.category_id,
        unit: p.unit.clone(),
        price: plain_money(p.price_centavos),
        cost: plain_money(p.cost_centavos),
        vat_type: p.vat_type,
        sc_pwd_type: p.sc_pwd_type,
        is_weighted: p.is_weighted,
        track_stock: p.track_stock,
        reorder_level: qty::format_qty(p.reorder_level_milli),
        is_active: p.is_active,
    }
}

/// 4550 -> "45.50" (no peso sign or thousands separator).
fn plain_money(c: i64) -> String {
    format!("{}.{:02}", c / 100, (c % 100).abs())
}

fn product_changes(b: &Product, a: &Product) -> Vec<String> {
    let mut out = Vec::new();
    let mut diff = |label: &str, x: String, y: String| {
        if x != y {
            out.push(format!("{label}: {x} → {y}"));
        }
    };
    diff("SKU", b.sku.clone(), a.sku.clone());
    diff(
        "Barcode",
        b.barcode.clone().unwrap_or_default(),
        a.barcode.clone().unwrap_or_default(),
    );
    diff("Name", b.name.clone(), a.name.clone());
    diff(
        "Category",
        b.category_name.clone().unwrap_or_default(),
        a.category_name.clone().unwrap_or_default(),
    );
    diff("Unit", b.unit.clone(), a.unit.clone());
    diff(
        "Price",
        money_text(b.price_centavos),
        money_text(a.price_centavos),
    );
    diff(
        "Cost",
        money_text(b.cost_centavos),
        money_text(a.cost_centavos),
    );
    diff(
        "VAT",
        b.vat_type.as_str().into(),
        a.vat_type.as_str().into(),
    );
    diff(
        "SC/PWD",
        b.sc_pwd_type.as_str().into(),
        a.sc_pwd_type.as_str().into(),
    );
    diff("Sold by weight", yn(b.is_weighted), yn(a.is_weighted));
    diff("Track stock", yn(b.track_stock), yn(a.track_stock));
    diff(
        "Reorder level",
        qty::format_qty(b.reorder_level_milli),
        qty::format_qty(a.reorder_level_milli),
    );
    diff("Active", yn(b.is_active), yn(a.is_active));
    out
}

fn yn(b: bool) -> String {
    if b { "Y" } else { "N" }.to_owned()
}

fn apply_product(
    tx: &Connection,
    actor: &SessionUser,
    row: &Row<'_>,
    file_name: &str,
    ts: &str,
) -> AppResult<(RowAction, Vec<String>)> {
    let existing = find_product(tx, row.get("sku"), row.get("barcode"))?;
    let mut input = existing.as_ref().map_or_else(
        || ProductInput {
            sku: None,
            barcode: None,
            name: String::new(),
            category_id: None,
            unit: "pc".into(),
            price: String::new(),
            cost: String::new(),
            vat_type: VatType::Vat,
            sc_pwd_type: ScPwdType::None,
            is_weighted: false,
            track_stock: true,
            reorder_level: String::new(),
            is_active: true,
        },
        input_from,
    );
    let mut changes = Vec::new();

    let set = |v: &str| (!v.is_empty()).then(|| v.to_owned());
    if let Some(v) = set(row.get("sku")) {
        input.sku = Some(v);
    }
    if let Some(v) = set(row.get("barcode")) {
        input.barcode = Some(v);
    }
    if let Some(v) = set(row.get("name")) {
        input.name = v;
    }
    if let Some(v) = set(row.get("category")) {
        let (id, created) = category_id(tx, actor, &v, ts)?;
        if created {
            changes.push(format!("New category: {v}"));
        }
        input.category_id = Some(id);
    }
    if let Some(v) = set(row.get("unit")) {
        input.unit = catalog::UNITS
            .iter()
            .find(|u| u.eq_ignore_ascii_case(&v))
            .map_or(v, |u| (*u).to_owned());
    }
    if let Some(v) = set(row.get("price")) {
        input.price = v;
    }
    if let Some(v) = set(row.get("cost")) {
        input.cost = v;
    }
    match row
        .get("vat")
        .to_ascii_uppercase()
        .replace(['-', ' '], "")
        .as_str()
    {
        "" => {}
        "VAT" | "V" | "VATABLE" => input.vat_type = VatType::Vat,
        "EXEMPT" | "VATEXEMPT" | "E" => input.vat_type = VatType::Exempt,
        "ZERO" | "ZERORATED" | "Z" => input.vat_type = VatType::Zero,
        other => {
            return Err(AppError::Validation(format!(
                "VAT type must be VAT, EXEMPT or ZERO, not \"{other}\""
            )));
        }
    }
    match row.get("scpwd").to_ascii_uppercase().as_str() {
        "" => {}
        "NONE" | "NO" | "N" => input.sc_pwd_type = ScPwdType::None,
        "FULL" => input.sc_pwd_type = ScPwdType::Full,
        "BASIC" => input.sc_pwd_type = ScPwdType::Basic,
        other => {
            return Err(AppError::Validation(format!(
                "SC/PWD must be NONE, FULL or BASIC, not \"{other}\""
            )));
        }
    }
    if let Some(v) = yes_no(row.get("weighted"), "Sold by weight")? {
        input.is_weighted = v;
    }
    if let Some(v) = yes_no(row.get("track"), "Track stock")? {
        input.track_stock = v;
    }
    if let Some(v) = yes_no(row.get("active"), "Active")? {
        input.is_active = v;
    }
    if let Some(v) = set(row.get("reorder")) {
        input.reorder_level = v;
    }
    if existing.is_none() {
        if input.name.trim().is_empty() {
            return Err(AppError::Validation(
                "Name is required for a new product".into(),
            ));
        }
        if input.price.trim().is_empty() {
            return Err(AppError::Validation(
                "Price is required for a new product".into(),
            ));
        }
    }

    let saved =
        catalog::save_product_in_tx(tx, actor, existing.as_ref().map(|p| p.id), &input, ts)?;
    if let Some(before) = &existing {
        changes.extend(product_changes(before, &saved));
    }

    // Stock on hand.
    let stock = row.get("stock");
    if !stock.is_empty() {
        let target = qty::parse_qty(stock, false).map_err(|_| {
            AppError::Validation(format!("Stock on hand must be a quantity, not \"{stock}\""))
        })?;
        if !saved.track_stock {
            return Err(AppError::Validation(
                "Stock on hand was given, but Track stock is N".into(),
            ));
        }
        if !saved.is_weighted && target % qty::MILLI != 0 {
            return Err(AppError::Validation(
                "Stock on hand must be a whole number for items sold per piece".into(),
            ));
        }
        match &existing {
            None => {
                if target > 0 {
                    let lot = inventory::parse_lot(Some(row.get("lot")))?;
                    let expiry = inventory::parse_expiry(Some(row.get("expiry")))?;
                    inventory::add_stock_in_tx(
                        tx,
                        actor.id,
                        saved.id,
                        target,
                        saved.cost_centavos,
                        lot.as_deref(),
                        expiry.as_deref(),
                        "OPENING",
                        "import",
                        None,
                        ts,
                    )?;
                    changes.push(format!("Starting stock: {}", qty::format_qty(target)));
                }
            }
            Some(before) => {
                let (previous, delta) = inventory::set_count_in_tx(
                    tx,
                    actor.id,
                    saved.id,
                    target,
                    &format!("Import: {file_name}"),
                    "import",
                    ts,
                )?;
                if delta != 0 {
                    changes.push(format!(
                        "Stock: {} → {}",
                        qty::format_qty(previous),
                        qty::format_qty(target)
                    ));
                }
                let _ = before;
            }
        }
    }

    let action = match (&existing, changes.is_empty()) {
        (None, _) => RowAction::Create,
        (Some(_), true) => RowAction::Unchanged,
        (Some(_), false) => RowAction::Update,
    };
    Ok((action, changes))
}

fn apply_supplier(
    tx: &Connection,
    actor: &SessionUser,
    row: &Row<'_>,
    ts: &str,
) -> AppResult<(RowAction, Vec<String>)> {
    let name = row.get("name");
    if name.is_empty() {
        return Err(AppError::Validation("Name is required".into()));
    }
    let existing = purchasing::list_suppliers(tx, true)?.into_iter().find(|s| {
        s.name
            .eq_ignore_ascii_case(&name.split_whitespace().collect::<Vec<_>>().join(" "))
    });
    let mut input = existing.as_ref().map_or_else(
        || SupplierInput {
            name: name.to_owned(),
            is_active: true,
            ..Default::default()
        },
        |s| SupplierInput {
            name: s.name.clone(),
            contact_person: s.contact_person.clone(),
            phone: s.phone.clone(),
            email: s.email.clone(),
            address: s.address.clone(),
            tin: s.tin.clone(),
            terms: s.terms.clone(),
            notes: s.notes.clone(),
            is_active: s.is_active,
        },
    );
    let set = |v: &str| (!v.is_empty()).then(|| v.to_owned());
    input.name = name.to_owned();
    if let Some(v) = set(row.get("contact")) {
        input.contact_person = Some(v);
    }
    if let Some(v) = set(row.get("phone")) {
        input.phone = Some(v);
    }
    if let Some(v) = set(row.get("email")) {
        input.email = Some(v);
    }
    if let Some(v) = set(row.get("address")) {
        input.address = Some(v);
    }
    if let Some(v) = set(row.get("tin")) {
        input.tin = Some(v);
    }
    if let Some(v) = set(row.get("terms")) {
        input.terms = Some(v);
    }
    if let Some(v) = set(row.get("notes")) {
        input.notes = Some(v);
    }
    if let Some(v) = yes_no(row.get("active"), "Active")? {
        input.is_active = v;
    }
    let clean = purchasing::clean_supplier(&input)?;
    let changes = match &existing {
        None => Vec::new(),
        Some(s) => {
            let mut out = Vec::new();
            let pairs = [
                ("Name", Some(s.name.clone()), Some(clean.name.clone())),
                (
                    "Contact person",
                    s.contact_person.clone(),
                    clean.contact_person.clone(),
                ),
                ("Phone", s.phone.clone(), clean.phone.clone()),
                ("Email", s.email.clone(), clean.email.clone()),
                ("Address", s.address.clone(), clean.address.clone()),
                ("TIN", s.tin.clone(), clean.tin.clone()),
                ("Terms", s.terms.clone(), clean.terms.clone()),
                ("Notes", s.notes.clone(), clean.notes.clone()),
                ("Active", Some(yn(s.is_active)), Some(yn(clean.is_active))),
            ];
            for (label, b, a) in pairs {
                if b != a {
                    out.push(format!(
                        "{label}: {} → {}",
                        b.unwrap_or_default(),
                        a.unwrap_or_default()
                    ));
                }
            }
            out
        }
    };
    if existing.is_some() && changes.is_empty() {
        return Ok((RowAction::Unchanged, changes));
    }
    purchasing::upsert_supplier_in_tx(tx, actor, existing.as_ref().map(|s| s.id), &clean, ts)?;
    Ok((
        if existing.is_some() {
            RowAction::Update
        } else {
            RowAction::Create
        },
        changes,
    ))
}

fn run(
    conn: &mut Connection,
    actor: &SessionUser,
    kind: ImportKind,
    file_name: &str,
    bytes: &[u8],
    commit: bool,
    now: DateTime<Utc>,
) -> AppResult<ImportResult> {
    actor.require(Role::Manager)?;
    let file_name: String = file_name.chars().take(120).collect();
    let table = read_table(kind, &file_name, bytes)?;
    let (map, ignored_columns) = map_headers(kind, &table.header)?;
    let ts = to_iso(now);
    let mut tx = conn.transaction()?;
    let mut rows = Vec::with_capacity(table.rows.len());
    for (row_no, cells) in &table.rows {
        let row = Row { cells, map: &map };
        let label = match kind {
            ImportKind::Products => [row.get("name"), row.get("sku"), row.get("barcode")]
                .into_iter()
                .find(|s| !s.is_empty())
                .unwrap_or("")
                .to_owned(),
            ImportKind::Suppliers => row.get("name").to_owned(),
        };
        let sp = tx.savepoint()?;
        let applied = match kind {
            ImportKind::Products => apply_product(&sp, actor, &row, &file_name, &ts),
            ImportKind::Suppliers => apply_supplier(&sp, actor, &row, &ts),
        };
        match applied {
            Ok((action, changes)) => {
                sp.commit()?;
                rows.push(ImportRow {
                    row_no: *row_no,
                    action,
                    label,
                    messages: Vec::new(),
                    changes,
                });
            }
            Err(e) => {
                // Dropping the savepoint rolls this row back.
                drop(sp);
                let message = match e {
                    AppError::Validation(m) | AppError::NotFound(m) => m,
                    other => other.to_string(),
                };
                rows.push(ImportRow {
                    row_no: *row_no,
                    action: RowAction::Error,
                    label,
                    messages: vec![message],
                    changes: Vec::new(),
                });
            }
        }
    }
    let count = |a: RowAction| rows.iter().filter(|r| r.action == a).count();
    let mut result = ImportResult {
        kind,
        file_name,
        committed: false,
        created: count(RowAction::Create),
        updated: count(RowAction::Update),
        unchanged: count(RowAction::Unchanged),
        errors: count(RowAction::Error),
        ignored_columns,
        rows,
    };
    if !commit {
        tx.rollback()?;
        return Ok(result);
    }
    if result.errors > 0 {
        tx.rollback()?;
        return Err(AppError::Validation(format!(
            "{} row(s) have problems, so nothing was imported. Fix them and try again.",
            result.errors
        )));
    }
    audit::write(
        &tx,
        &AuditEntry {
            user_id: Some(actor.id),
            action: match kind {
                ImportKind::Products => "import.products",
                ImportKind::Suppliers => "import.suppliers",
            },
            entity: Some(kind.slug()),
            after: Some(serde_json::json!({
                "fileName": result.file_name, "created": result.created,
                "updated": result.updated, "unchanged": result.unchanged,
            })),
            ..Default::default()
        },
    )?;
    tx.commit()?;
    result.committed = true;
    Ok(result)
}

pub fn preview(
    conn: &mut Connection,
    actor: &SessionUser,
    kind: ImportKind,
    file_name: &str,
    bytes: &[u8],
    now: DateTime<Utc>,
) -> AppResult<ImportResult> {
    run(conn, actor, kind, file_name, bytes, false, now)
}

pub fn commit(
    conn: &mut Connection,
    actor: &SessionUser,
    kind: ImportKind,
    file_name: &str,
    bytes: &[u8],
    now: DateTime<Utc>,
) -> AppResult<ImportResult> {
    run(conn, actor, kind, file_name, bytes, true, now)
}

// ------------------------------------------------------------------ writing files

/// A cell for export: text, or a number Excel can add up.
enum Out {
    Text(String),
    Money(i64),
    Qty(i64),
}

impl Out {
    fn text(&self) -> String {
        match self {
            Self::Text(s) => s.clone(),
            Self::Money(c) => plain_money(*c),
            Self::Qty(m) => qty::format_qty(*m).replace(',', ""),
        }
    }
}

fn xlsx_err(e: rust_xlsxwriter::XlsxError) -> AppError {
    AppError::Internal(format!("couldn't build the Excel file: {e}"))
}

fn col_u16(i: usize) -> u16 {
    u16::try_from(i).unwrap_or(u16::MAX)
}

fn row_u32(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(u32::MAX)
}

fn write_sheet(sheet: &mut Worksheet, kind: ImportKind, rows: &[Vec<Out>]) -> AppResult<()> {
    let cols = kind.columns();
    let head = Format::new()
        .set_bold()
        .set_background_color(Color::RGB(0x00E8_EEF7));
    let required = head.clone().set_font_color(Color::RGB(0x00B4_2318));
    let text = Format::new().set_num_format("@");
    let money = Format::new().set_num_format("0.00");
    sheet.set_name(kind.sheet()).map_err(xlsx_err)?;
    for (i, c) in cols.iter().enumerate() {
        let ci = col_u16(i);
        let label = if c.required {
            format!("{} *", c.header)
        } else {
            c.header.to_owned()
        };
        sheet
            .write_string_with_format(0, ci, &label, if c.required { &required } else { &head })
            .map_err(xlsx_err)?;
        let width = match c.key {
            "name" | "address" | "notes" => 32.0,
            "barcode" | "category" | "contact" | "email" => 18.0,
            _ => 13.0,
        };
        sheet.set_column_width(ci, width).map_err(xlsx_err)?;
        // Keep codes as text so leading zeros survive.
        if matches!(c.key, "sku" | "barcode" | "phone" | "tin" | "lot") {
            sheet.set_column_format(ci, &text).map_err(xlsx_err)?;
        }
        if !c.choices.is_empty() {
            let dv = DataValidation::new()
                .allow_list_strings(c.choices)
                .map_err(xlsx_err)?;
            sheet
                .add_data_validation(1, ci, row_u32(MAX_ROWS), ci, &dv)
                .map_err(xlsx_err)?;
        }
    }
    sheet.set_freeze_panes(1, 0).map_err(xlsx_err)?;
    for (r, row) in rows.iter().enumerate() {
        let ri = row_u32(r + 1);
        for (i, cell) in row.iter().enumerate() {
            let ci = col_u16(i);
            match cell {
                Out::Text(s) if s.is_empty() => {}
                Out::Text(s) => {
                    sheet.write_string(ri, ci, s).map_err(xlsx_err)?;
                }
                Out::Money(c) => {
                    #[allow(clippy::cast_precision_loss)]
                    let v = *c as f64 / 100.0;
                    sheet
                        .write_number_with_format(ri, ci, v, &money)
                        .map_err(xlsx_err)?;
                }
                Out::Qty(m) => {
                    #[allow(clippy::cast_precision_loss)]
                    let v = *m as f64 / 1000.0;
                    sheet.write_number(ri, ci, v).map_err(xlsx_err)?;
                }
            }
        }
    }
    Ok(())
}

fn instructions(sheet: &mut Worksheet, kind: ImportKind) -> AppResult<()> {
    let bold = Format::new().set_bold();
    let wrap = Format::new().set_text_wrap();
    sheet.set_name("Instructions").map_err(xlsx_err)?;
    sheet.set_column_width(0, 18.0).map_err(xlsx_err)?;
    sheet.set_column_width(1, 11.0).map_err(xlsx_err)?;
    sheet.set_column_width(2, 90.0).map_err(xlsx_err)?;
    let intro = match kind {
        ImportKind::Products => [
            "How to use this template",
            "1. Fill in the Products sheet, one product per row. Keep the header row as it is.",
            "2. In AltPOS: Products → Import / export → choose this file → check the preview → Import.",
            "3. Rows with a SKU or barcode that already exists update that product. Blank cells leave the current value unchanged.",
            "4. Nothing is saved if any row has a problem: the preview lists each one with its row number.",
        ],
        ImportKind::Suppliers => [
            "How to use this template",
            "1. Fill in the Suppliers sheet, one supplier per row. Keep the header row as it is.",
            "2. In AltPOS: Purchases → Suppliers → Import / export → choose this file → check the preview → Import.",
            "3. A row whose name matches an existing supplier updates it. Blank cells leave the current value unchanged.",
            "4. Nothing is saved if any row has a problem: the preview lists each one with its row number.",
        ],
    };
    for (i, line) in intro.iter().enumerate() {
        if i == 0 {
            sheet
                .write_string_with_format(0, 0, *line, &bold)
                .map_err(xlsx_err)?;
        } else {
            sheet.write_string(row_u32(i), 0, *line).map_err(xlsx_err)?;
        }
    }
    let start = intro.len() + 1;
    for (j, h) in ["Column", "Required", "What to enter"].iter().enumerate() {
        sheet
            .write_string_with_format(row_u32(start), col_u16(j), *h, &bold)
            .map_err(xlsx_err)?;
    }
    for (i, c) in kind.columns().iter().enumerate() {
        let r = row_u32(start + 1 + i);
        sheet.write_string(r, 0, c.header).map_err(xlsx_err)?;
        sheet
            .write_string(r, 1, if c.required { "Yes (new)" } else { "" })
            .map_err(xlsx_err)?;
        sheet
            .write_string_with_format(r, 2, c.help, &wrap)
            .map_err(xlsx_err)?;
    }
    Ok(())
}

fn build(
    kind: ImportKind,
    format: FileFormat,
    rows: &[Vec<Out>],
    with_instructions: bool,
    base_name: &str,
) -> AppResult<ExportFile> {
    match format {
        FileFormat::Csv => {
            let mut w = csv::Writer::from_writer(Vec::new());
            w.write_record(kind.columns().iter().map(|c| c.header))
                .map_err(|e| AppError::Internal(e.to_string()))?;
            for row in rows {
                w.write_record(row.iter().map(Out::text))
                    .map_err(|e| AppError::Internal(e.to_string()))?;
            }
            let body = w
                .into_inner()
                .map_err(|e| AppError::Internal(e.to_string()))?;
            // BOM so Excel opens accented names correctly.
            let mut bytes = vec![0xEF, 0xBB, 0xBF];
            bytes.extend(body);
            Ok(ExportFile {
                file_name: format!("{base_name}.csv"),
                mime: "text/csv".into(),
                bytes,
            })
        }
        FileFormat::Xlsx => {
            let mut book = Workbook::new();
            write_sheet(book.add_worksheet(), kind, rows)?;
            if with_instructions {
                instructions(book.add_worksheet(), kind)?;
            }
            Ok(ExportFile {
                file_name: format!("{base_name}.xlsx"),
                mime: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".into(),
                bytes: book.save_to_buffer().map_err(xlsx_err)?,
            })
        }
    }
}

/// An empty template with two example rows and an Instructions sheet.
pub fn template(kind: ImportKind, format: FileFormat) -> AppResult<ExportFile> {
    let rows: Vec<Vec<Out>> = (0..2)
        .map(|i| {
            kind.columns()
                .iter()
                .map(|c| Out::Text(c.examples[i].to_owned()))
                .collect()
        })
        .collect();
    build(
        kind,
        format,
        &rows,
        true,
        &format!("altpos-{}-template", kind.slug()),
    )
}

/// Current products or suppliers, in the template's columns.
pub fn export(
    conn: &Connection,
    actor: &SessionUser,
    kind: ImportKind,
    format: FileFormat,
    now: DateTime<Utc>,
) -> AppResult<ExportFile> {
    actor.require(Role::Manager)?;
    let rows: Vec<Vec<Out>> = match kind {
        ImportKind::Products => catalog::list_products(conn)?
            .into_iter()
            .map(|p| {
                let mut row = Vec::with_capacity(PRODUCT_COLS.len());
                for c in PRODUCT_COLS {
                    row.push(match c.key {
                        "sku" => Out::Text(p.sku.clone()),
                        "barcode" => Out::Text(p.barcode.clone().unwrap_or_default()),
                        "name" => Out::Text(p.name.clone()),
                        "category" => Out::Text(p.category_name.clone().unwrap_or_default()),
                        "unit" => Out::Text(p.unit.clone()),
                        "price" => Out::Money(p.price_centavos),
                        "cost" => Out::Money(p.cost_centavos),
                        "vat" => Out::Text(p.vat_type.as_str().into()),
                        "scpwd" => Out::Text(p.sc_pwd_type.as_str().into()),
                        "weighted" => Out::Text(yn(p.is_weighted)),
                        "track" => Out::Text(yn(p.track_stock)),
                        "reorder" => Out::Qty(p.reorder_level_milli),
                        "stock" if p.track_stock => Out::Qty(p.stock_qty_milli),
                        "active" => Out::Text(yn(p.is_active)),
                        _ => Out::Text(String::new()),
                    });
                }
                row
            })
            .collect(),
        ImportKind::Suppliers => purchasing::list_suppliers(conn, true)?
            .into_iter()
            .map(|s| {
                vec![
                    Out::Text(s.name),
                    Out::Text(s.contact_person.unwrap_or_default()),
                    Out::Text(s.phone.unwrap_or_default()),
                    Out::Text(s.email.unwrap_or_default()),
                    Out::Text(s.address.unwrap_or_default()),
                    Out::Text(s.tin.unwrap_or_default()),
                    Out::Text(s.terms.unwrap_or_default()),
                    Out::Text(s.notes.unwrap_or_default()),
                    Out::Text(yn(s.is_active)),
                ]
            })
            .collect(),
    };
    let file = build(
        kind,
        format,
        &rows,
        false,
        &format!("altpos-{}-{}", kind.slug(), manila_date(now)),
    )?;
    audit::write(
        conn,
        &AuditEntry {
            user_id: Some(actor.id),
            action: match kind {
                ImportKind::Products => "export.products",
                ImportKind::Suppliers => "export.suppliers",
            },
            entity: Some(kind.slug()),
            after: Some(serde_json::json!({ "fileName": file.file_name, "rows": rows.len() })),
            ..Default::default()
        },
    )?;
    Ok(file)
}

// ------------------------------------------------------------------ tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::tests::{seed_users, t0};
    use crate::db::open_in_memory;

    fn csv_bytes(text: &str) -> Vec<u8> {
        text.as_bytes().to_vec()
    }

    fn stock_of(conn: &Connection, sku: &str) -> AppResult<i64> {
        Ok(conn.query_row(
            "SELECT stock_qty_milli FROM products WHERE sku = ?1",
            [sku],
            |r| r.get(0),
        )?)
    }

    const NEW_PRODUCTS: &str = "SKU,Barcode,Name,Category,Unit,Price,Cost,VAT type,Sold by weight,Stock on hand,Lot no,Expiry\n\
        T-1,,Test Soap,Personal Care,pc,25,19.75,VAT,N,48,,\n\
        T-2,,Test Rice,Grains,kg,58.50,48,exempt,Y,25.5,L1,2027-06-30\n";

    #[test]
    fn preview_writes_nothing_and_commit_creates_with_opening_stock() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        let owner = seed_users(&mut conn)?;
        let bytes = csv_bytes(NEW_PRODUCTS);
        let p = preview(
            &mut conn,
            &owner,
            ImportKind::Products,
            "new.csv",
            &bytes,
            t0(),
        )?;
        assert_eq!((p.created, p.errors), (2, 0), "{:?}", p.rows);
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM products", [], |r| r.get(0))?;
        assert_eq!(count, 0, "preview must not save");

        let c = commit(
            &mut conn,
            &owner,
            ImportKind::Products,
            "new.csv",
            &bytes,
            t0(),
        )?;
        assert!(c.committed);
        assert_eq!(stock_of(&conn, "T-1")?, 48_000);
        assert_eq!(stock_of(&conn, "T-2")?, 25_500);
        let (kind, lot): (String, Option<String>) = conn.query_row(
            "SELECT m.kind, b.lot_no FROM stock_movements m JOIN products p ON p.id = m.product_id
             LEFT JOIN product_batches b ON b.id = m.batch_id WHERE p.sku = 'T-2'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        assert_eq!((kind.as_str(), lot.as_deref()), ("OPENING", Some("L1")));
        let cats: i64 = conn.query_row("SELECT COUNT(*) FROM categories", [], |r| r.get(0))?;
        assert_eq!(cats, 2);
        assert!(crate::inventory::verify_integrity(&conn)?.ok);
        Ok(())
    }

    #[test]
    fn updates_keep_blank_cells_and_count_stock() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        let owner = seed_users(&mut conn)?;
        commit(
            &mut conn,
            &owner,
            ImportKind::Products,
            "new.csv",
            &csv_bytes(NEW_PRODUCTS),
            t0(),
        )?;
        // Price change, blank cost (kept), new count; second row unchanged.
        let update = "SKU,Name,Price,Cost,Stock on hand\nT-1,,27,,40\nT-2,,,,\n";
        let p = commit(
            &mut conn,
            &owner,
            ImportKind::Products,
            "update.csv",
            &csv_bytes(update),
            t0(),
        )?;
        assert_eq!((p.updated, p.unchanged), (1, 1), "{:?}", p.rows);
        let changes = &p.rows[0].changes;
        assert!(changes.iter().any(|c| c.starts_with("Price")));
        assert!(changes.iter().any(|c| c.starts_with("Stock")));
        let (price, cost, name): (i64, i64, String) = conn.query_row(
            "SELECT price_centavos, cost_centavos, name FROM products WHERE sku='T-1'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        assert_eq!((price, cost, name.as_str()), (2700, 1975, "Test Soap"));
        assert_eq!(stock_of(&conn, "T-1")?, 40_000);
        let reason: String = conn.query_row(
            "SELECT reason FROM stock_movements WHERE kind='ADJUST' ORDER BY id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )?;
        assert_eq!(reason, "Import: update.csv");
        Ok(())
    }

    #[test]
    fn bad_rows_are_reported_and_block_the_whole_import() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        let owner = seed_users(&mut conn)?;
        let file = "Name,Price,VAT type,Stock on hand,Unit\n\
            Good,10,,5,pc\n\
            No price,,,,pc\n\
            Bad vat,10,MAYBE,,pc\n\
            Half,10,,1.5,pc\n";
        let p = preview(
            &mut conn,
            &owner,
            ImportKind::Products,
            "x.csv",
            &csv_bytes(file),
            t0(),
        )?;
        assert_eq!((p.created, p.errors), (1, 3));
        assert_eq!(p.rows[1].row_no, 3);
        assert!(p.rows[1].messages[0].contains("Price is required"));
        assert!(p.rows[2].messages[0].contains("VAT type"));
        assert!(p.rows[3].messages[0].contains("whole number"));
        assert!(
            commit(
                &mut conn,
                &owner,
                ImportKind::Products,
                "x.csv",
                &csv_bytes(file),
                t0()
            )
            .is_err()
        );
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM products", [], |r| r.get(0))?;
        assert_eq!(count, 0);
        // Missing the Name column altogether.
        assert!(
            preview(
                &mut conn,
                &owner,
                ImportKind::Products,
                "x.csv",
                &csv_bytes("Price\n1\n"),
                t0()
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn xlsx_export_round_trips_as_unchanged() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        let owner = seed_users(&mut conn)?;
        catalog::seed_demo(&mut conn, &owner, t0())?;
        for format in [FileFormat::Xlsx, FileFormat::Csv] {
            let file = export(&conn, &owner, ImportKind::Products, format, t0())?;
            let p = preview(
                &mut conn,
                &owner,
                ImportKind::Products,
                &file.file_name,
                &file.bytes,
                t0(),
            )?;
            assert_eq!(
                p.errors,
                0,
                "{:?}",
                p.rows.iter().find(|r| !r.messages.is_empty())
            );
            assert_eq!(
                p.created + p.updated,
                0,
                "{:?}",
                p.rows.iter().find(|r| !r.changes.is_empty())
            );
            assert!(p.unchanged > 10);
        }
        Ok(())
    }

    #[test]
    fn templates_parse_and_suppliers_import() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        let owner = seed_users(&mut conn)?;
        for kind in [ImportKind::Products, ImportKind::Suppliers] {
            let t = template(kind, FileFormat::Xlsx)?;
            let p = preview(&mut conn, &owner, kind, &t.file_name, &t.bytes, t0())?;
            assert_eq!((p.created, p.errors), (2, 0), "{kind:?}: {:?}", p.rows);
        }
        let file = "Name,Phone,Terms\nAcme,0917,COD\nacme,,30 days\n";
        let p = commit(
            &mut conn,
            &owner,
            ImportKind::Suppliers,
            "s.csv",
            &csv_bytes(file),
            t0(),
        )?;
        assert_eq!((p.created, p.updated), (1, 1), "{:?}", p.rows);
        let s = &purchasing::list_suppliers(&conn, true)?[0];
        assert_eq!(
            (s.phone.as_deref(), s.terms.as_deref()),
            (Some("0917"), Some("30 days"))
        );
        Ok(())
    }

    #[test]
    fn excel_numbers_and_windows_csv() {
        assert_eq!(float_text(45.0), "45");
        assert_eq!(float_text(12.35), "12.35");
        assert_eq!(float_text(4_800_016_644_511.0), "4800016644511");
        assert_eq!(decode_text(&[b'N', 0xF1, b'o']), "Nño");
        assert_eq!(decode_text("\u{feff}Ñ".as_bytes()), "Ñ");
    }
}
