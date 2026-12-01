//! Catalog: categories and products.
//!
//! * Prices are VAT-inclusive shelf prices in centavos; user input is parsed here.
//! * Products are archived, never deleted (sales snapshot them, stock references them).
//! * Every write is audited; price/cost changes get their own `product.price_change`
//!   entry so price history is easy to report on.
//! * Stock levels are NOT edited here — they move only through the stock ledger
//!   (Phase 6) and sales (Phase 4).

use chrono::{DateTime, Utc};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::audit::{self, AuditEntry};
use crate::auth::{Role, SessionUser};
use crate::clock::to_iso;
use crate::error::{AppError, AppResult};
use crate::money::{self, mul_div_round};
use crate::pricing::ScPwdType;
use crate::qty;

pub const UNITS: &[&str] = &[
    "pc", "pack", "box", "bottle", "can", "sachet", "pouch", "jar", "bar", "tray", "dozen", "roll",
    "kg", "g", "L", "mL",
];
/// Units that may be sold by weight/volume (fractional quantities).
pub const MEASURE_UNITS: &[&str] = &["kg", "g", "L", "mL"];

pub const CATEGORY_COLORS: &[&str] = &[
    "#ef4444", "#f97316", "#f59e0b", "#84cc16", "#10b981", "#14b8a6", "#0ea5e9", "#6366f1",
    "#8b5cf6", "#ec4899", "#64748b", "#a16207",
];

/// Upper bound for a single price: ₱1,000,000.00.
const MAX_PRICE: i64 = 100_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum VatType {
    Vat,
    Exempt,
    Zero,
}

impl VatType {
    pub fn as_str(self) -> &'static str {
        match self {
            VatType::Vat => "VAT",
            VatType::Exempt => "EXEMPT",
            VatType::Zero => "ZERO",
        }
    }

    pub fn parse(s: &str) -> AppResult<Self> {
        match s {
            "VAT" => Ok(VatType::Vat),
            "EXEMPT" => Ok(VatType::Exempt),
            "ZERO" => Ok(VatType::Zero),
            other => Err(AppError::Internal(format!("unknown VAT type {other:?}"))),
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogMeta {
    pub units: &'static [&'static str],
    pub measure_units: &'static [&'static str],
    pub category_colors: &'static [&'static str],
}

pub fn meta() -> CatalogMeta {
    CatalogMeta {
        units: UNITS,
        measure_units: MEASURE_UNITS,
        category_colors: CATEGORY_COLORS,
    }
}

// ============================================================== categories

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    pub id: i64,
    pub name: String,
    pub color: Option<String>,
    pub sort_order: i64,
    pub is_active: bool,
    /// Active products in this category.
    pub product_count: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryInput {
    pub name: String,
    pub color: Option<String>,
    pub sort_order: i64,
    pub is_active: bool,
}

const CATEGORY_SELECT: &str = "SELECT c.id, c.name, c.color, c.sort_order, c.is_active,
        (SELECT COUNT(*) FROM products p WHERE p.category_id = c.id AND p.is_active = 1)
     FROM categories c";

fn read_categories(
    conn: &Connection,
    sql: &str,
    args: impl rusqlite::Params,
) -> AppResult<Vec<Category>> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(args, |r| {
        Ok(Category {
            id: r.get(0)?,
            name: r.get(1)?,
            color: r.get(2)?,
            sort_order: r.get(3)?,
            is_active: r.get(4)?,
            product_count: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn list_categories(conn: &Connection, include_inactive: bool) -> AppResult<Vec<Category>> {
    let filter = if include_inactive {
        ""
    } else {
        " WHERE c.is_active = 1"
    };
    read_categories(
        conn,
        &format!("{CATEGORY_SELECT}{filter} ORDER BY c.sort_order, c.name COLLATE NOCASE"),
        [],
    )
}

fn get_category(conn: &Connection, id: i64) -> AppResult<Category> {
    read_categories(conn, &format!("{CATEGORY_SELECT} WHERE c.id = ?1"), [id])?
        .into_iter()
        .next()
        .ok_or_else(|| AppError::NotFound(format!("category {id}")))
}

fn category_snapshot(c: &Category) -> serde_json::Value {
    serde_json::json!({
        "name": c.name, "color": c.color, "sortOrder": c.sort_order, "isActive": c.is_active
    })
}

pub fn save_category(
    conn: &mut Connection,
    actor: &SessionUser,
    id: Option<i64>,
    input: &CategoryInput,
    now: DateTime<Utc>,
) -> AppResult<Category> {
    actor.require(Role::Manager)?;
    let name = input.name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() || name.chars().count() > 40 {
        return Err(AppError::Validation(
            "Category name must be 1–40 characters".into(),
        ));
    }
    let color = input.color.as_deref().map(str::to_lowercase);
    if let Some(c) = &color
        && !CATEGORY_COLORS.contains(&c.as_str())
    {
        return Err(AppError::Validation("Pick one of the listed colors".into()));
    }
    let ts = to_iso(now);

    let tx = conn.transaction()?;
    let clash: Option<i64> = tx
        .query_row(
            "SELECT id FROM categories WHERE name = ?1 COLLATE NOCASE AND id IS NOT ?2",
            params![name, id],
            |r| r.get(0),
        )
        .optional()?;
    if clash.is_some() {
        return Err(AppError::Validation(format!(
            "A category named \"{name}\" already exists"
        )));
    }

    let (saved_id, before) = match id {
        None => {
            tx.execute(
                "INSERT INTO categories (name, color, sort_order, is_active, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
                params![name, color, input.sort_order, input.is_active, ts],
            )?;
            (tx.last_insert_rowid(), None)
        }
        Some(id) => {
            let before = get_category(&tx, id)?;
            tx.execute(
                "UPDATE categories SET name = ?1, color = ?2, sort_order = ?3, is_active = ?4,
                        updated_at = ?5 WHERE id = ?6",
                params![name, color, input.sort_order, input.is_active, ts, id],
            )?;
            (id, Some(before))
        }
    };
    let after = get_category(&tx, saved_id)?;
    audit::write(
        &tx,
        &AuditEntry {
            user_id: Some(actor.id),
            action: if before.is_some() {
                "category.update"
            } else {
                "category.create"
            },
            entity: Some("categories"),
            entity_id: Some(saved_id.to_string()),
            before: before.as_ref().map(category_snapshot),
            after: Some(category_snapshot(&after)),
            ..Default::default()
        },
    )?;
    tx.commit()?;
    Ok(after)
}

/// Only empty categories can be deleted; otherwise deactivate them.
pub fn delete_category(conn: &mut Connection, actor: &SessionUser, id: i64) -> AppResult<()> {
    actor.require(Role::Manager)?;
    let tx = conn.transaction()?;
    let before = get_category(&tx, id)?;
    let any: i64 = tx.query_row(
        "SELECT COUNT(*) FROM products WHERE category_id = ?1",
        [id],
        |r| r.get(0),
    )?;
    if any > 0 {
        return Err(AppError::Validation(format!(
            "\"{}\" still has {any} product(s). Move them to another category, or deactivate it instead.",
            before.name
        )));
    }
    tx.execute("DELETE FROM categories WHERE id = ?1", [id])?;
    audit::write(
        &tx,
        &AuditEntry {
            user_id: Some(actor.id),
            action: "category.delete",
            entity: Some("categories"),
            entity_id: Some(id.to_string()),
            before: Some(category_snapshot(&before)),
            ..Default::default()
        },
    )?;
    tx.commit()?;
    Ok(())
}

// ============================================================== products

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Product {
    pub id: i64,
    pub sku: String,
    pub barcode: Option<String>,
    pub name: String,
    pub category_id: Option<i64>,
    pub category_name: Option<String>,
    pub category_color: Option<String>,
    pub unit: String,
    pub price_centavos: i64,
    pub cost_centavos: i64,
    /// Gross margin on the VAT-inclusive price, in basis points (None if price is 0).
    pub margin_bp: Option<i64>,
    pub vat_type: VatType,
    pub sc_pwd_type: ScPwdType,
    pub is_weighted: bool,
    pub track_stock: bool,
    pub stock_qty_milli: i64,
    pub reorder_level_milli: i64,
    pub is_low_stock: bool,
    pub is_active: bool,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductInput {
    /// Blank = auto-generate.
    pub sku: Option<String>,
    pub barcode: Option<String>,
    pub name: String,
    pub category_id: Option<i64>,
    pub unit: String,
    /// Peso amount as typed, e.g. "45.50" or "₱1,250".
    pub price: String,
    pub cost: String,
    pub vat_type: VatType,
    #[serde(default)]
    pub sc_pwd_type: ScPwdType,
    pub is_weighted: bool,
    pub track_stock: bool,
    /// Quantity as typed, e.g. "12" or "2.5".
    pub reorder_level: String,
    pub is_active: bool,
}

const PRODUCT_SELECT: &str =
    "SELECT p.id, p.sku, p.barcode, p.name, p.category_id, c.name, c.color,
        p.unit, p.price_centavos, p.cost_centavos, p.vat_type, p.is_weighted, p.track_stock,
        p.stock_qty_milli, p.reorder_level_milli, p.is_active, p.updated_at, p.sc_pwd_type
     FROM products p LEFT JOIN categories c ON c.id = p.category_id";

pub fn margin_bp(price: i64, cost: i64) -> AppResult<Option<i64>> {
    if price <= 0 {
        return Ok(None);
    }
    mul_div_round(price - cost, 10_000, price).map(Some)
}

fn read_products(
    conn: &Connection,
    sql: &str,
    args: impl rusqlite::Params,
) -> AppResult<Vec<Product>> {
    let mut stmt = conn.prepare(sql)?;
    let raw = stmt
        .query_map(args, |r| {
            Ok((
                (
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<i64>>(4)?,
                    r.get::<_, Option<String>>(5)?,
                    r.get::<_, Option<String>>(6)?,
                    r.get::<_, String>(7)?,
                ),
                (
                    r.get::<_, i64>(8)?,
                    r.get::<_, i64>(9)?,
                    r.get::<_, String>(10)?,
                    r.get::<_, bool>(11)?,
                    r.get::<_, bool>(12)?,
                    r.get::<_, i64>(13)?,
                    r.get::<_, i64>(14)?,
                    r.get::<_, bool>(15)?,
                    r.get::<_, String>(16)?,
                    r.get::<_, String>(17)?,
                ),
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    raw.into_iter()
        .map(
            |(
                (id, sku, barcode, name, category_id, category_name, category_color, unit),
                (
                    price,
                    cost,
                    vat,
                    is_weighted,
                    track_stock,
                    stock,
                    reorder,
                    is_active,
                    updated_at,
                    sc_pwd,
                ),
            )| {
                Ok(Product {
                    id,
                    sku,
                    barcode,
                    name,
                    category_id,
                    category_name,
                    category_color,
                    unit,
                    price_centavos: price,
                    cost_centavos: cost,
                    margin_bp: margin_bp(price, cost)?,
                    vat_type: VatType::parse(&vat)?,
                    sc_pwd_type: ScPwdType::parse(&sc_pwd)?,
                    is_weighted,
                    track_stock,
                    stock_qty_milli: stock,
                    reorder_level_milli: reorder,
                    is_low_stock: is_active && track_stock && reorder > 0 && stock <= reorder,
                    is_active,
                    updated_at,
                })
            },
        )
        .collect()
}

/// Every product, including archived (back office).
pub fn list_products(conn: &Connection) -> AppResult<Vec<Product>> {
    read_products(
        conn,
        &format!("{PRODUCT_SELECT} ORDER BY p.name COLLATE NOCASE"),
        [],
    )
}

pub fn get_product(conn: &Connection, id: i64) -> AppResult<Product> {
    read_products(conn, &format!("{PRODUCT_SELECT} WHERE p.id = ?1"), [id])?
        .into_iter()
        .next()
        .ok_or_else(|| AppError::NotFound(format!("product {id}")))
}

fn escape_like(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

/// Active products for the checkout grid: name contains / SKU or barcode starts with.
pub fn search_products(
    conn: &Connection,
    query: &str,
    category_id: Option<i64>,
    limit: i64,
) -> AppResult<Vec<Product>> {
    let q = escape_like(query.trim());
    read_products(
        conn,
        &format!(
            "{PRODUCT_SELECT}
             WHERE p.is_active = 1
               AND (?1 = '' OR p.name LIKE '%' || ?1 || '%' ESCAPE '\\'
                    OR p.sku LIKE ?1 || '%' ESCAPE '\\'
                    OR p.barcode LIKE ?1 || '%' ESCAPE '\\')
               AND (?2 IS NULL OR p.category_id = ?2)
             ORDER BY p.name COLLATE NOCASE
             LIMIT ?3"
        ),
        params![q, category_id, limit.clamp(1, 500)],
    )
}

/// Exact barcode or SKU match among active products (scanner input).
pub fn lookup(conn: &Connection, code: &str) -> AppResult<Option<Product>> {
    let code = code.trim();
    if code.is_empty() {
        return Ok(None);
    }
    Ok(read_products(
        conn,
        &format!(
            "{PRODUCT_SELECT} WHERE p.is_active = 1 AND (p.barcode = ?1 OR p.sku = ?1 COLLATE NOCASE)
             ORDER BY (p.barcode = ?1) DESC LIMIT 1"
        ),
        [code],
    )?
    .into_iter()
    .next())
}

// ---------------------------------------------------------------- validation

/// GS1 check digit for the digits *before* the check digit.
pub fn gtin_check_digit(body: &str) -> Option<u32> {
    let mut sum = 0;
    for (i, ch) in body.chars().rev().enumerate() {
        let d = ch.to_digit(10)?;
        sum += if i % 2 == 0 { d * 3 } else { d };
    }
    Some((10 - sum % 10) % 10)
}

pub fn is_valid_gtin(code: &str) -> bool {
    if !matches!(code.len(), 8 | 12 | 13 | 14) || !code.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let (body, check) = code.split_at(code.len() - 1);
    gtin_check_digit(body) == check.chars().next().and_then(|c| c.to_digit(10))
}

/// Normalize a barcode; standard GTIN lengths must pass the check digit.
fn validate_barcode(raw: Option<&str>) -> AppResult<Option<String>> {
    let Some(code) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let digits = code.bytes().all(|b| b.is_ascii_digit());
    if digits && matches!(code.len(), 8 | 12 | 13 | 14) {
        if !is_valid_gtin(code) {
            return Err(AppError::Validation(format!(
                "Barcode {code} has a wrong check digit — rescan or retype it"
            )));
        }
        return Ok(Some(code.to_owned()));
    }
    let ok = code.len() <= 32 && code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    if !ok {
        return Err(AppError::Validation(
            "Barcode may only contain letters, numbers and dashes (max 32)".into(),
        ));
    }
    Ok(Some(code.to_uppercase()))
}

fn validate_sku(raw: &str) -> AppResult<String> {
    let s = raw.trim().to_uppercase();
    let ok = (1..=32).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
    if !ok {
        return Err(AppError::Validation(
            "SKU must be 1–32 characters: letters, numbers, dash, dot or underscore".into(),
        ));
    }
    Ok(s)
}

fn next_sku(conn: &Connection) -> AppResult<String> {
    let mut n: i64 = conn.query_row("SELECT COALESCE(MAX(id), 0) + 1 FROM products", [], |r| {
        r.get(0)
    })?;
    loop {
        let sku = format!("P{n:05}");
        let taken: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM products WHERE sku = ?1 COLLATE NOCASE)",
            [&sku],
            |r| r.get(0),
        )?;
        if !taken {
            return Ok(sku);
        }
        n += 1;
    }
}

struct ValidProduct {
    sku: Option<String>,
    barcode: Option<String>,
    name: String,
    category_id: Option<i64>,
    unit: String,
    price: i64,
    cost: i64,
    vat_type: VatType,
    is_weighted: bool,
    track_stock: bool,
    reorder: i64,
    is_active: bool,
}

fn validate_product(conn: &Connection, input: &ProductInput) -> AppResult<ValidProduct> {
    let name = input.name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() || name.chars().count() > 120 {
        return Err(AppError::Validation(
            "Product name must be 1–120 characters".into(),
        ));
    }
    let unit = input.unit.trim().to_owned();
    if !UNITS.contains(&unit.as_str()) {
        return Err(AppError::Validation(format!("Unknown unit {unit:?}")));
    }
    if input.is_weighted && !MEASURE_UNITS.contains(&unit.as_str()) {
        return Err(AppError::Validation(
            "Items sold by weight must use kg, g, L or mL".into(),
        ));
    }
    let price = money::parse_php(&input.price)
        .map_err(|_| AppError::Validation("Price must be an amount like 45.50".into()))?;
    if price <= 0 || price > MAX_PRICE {
        return Err(AppError::Validation(
            "Price must be more than ₱0.00 and at most ₱1,000,000.00".into(),
        ));
    }
    let cost = if input.cost.trim().is_empty() {
        0
    } else {
        money::parse_php(&input.cost)
            .map_err(|_| AppError::Validation("Cost must be an amount like 38.00".into()))?
    };
    if !(0..=MAX_PRICE).contains(&cost) {
        return Err(AppError::Validation(
            "Cost must be between ₱0.00 and ₱1,000,000.00".into(),
        ));
    }
    let reorder = if input.reorder_level.trim().is_empty() {
        0
    } else {
        qty::parse_qty(&input.reorder_level, false).map_err(|_| {
            AppError::Validation("Reorder level must be a quantity like 12 or 2.5".into())
        })?
    };
    if !input.is_weighted && reorder % qty::MILLI != 0 {
        return Err(AppError::Validation(
            "Reorder level must be a whole number for items sold per piece".into(),
        ));
    }
    if let Some(cat) = input.category_id {
        let exists: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM categories WHERE id = ?1)",
            [cat],
            |r| r.get(0),
        )?;
        if !exists {
            return Err(AppError::Validation("Unknown category".into()));
        }
    }
    let sku = match input.sku.as_deref().map(str::trim) {
        Some(s) if !s.is_empty() => Some(validate_sku(s)?),
        _ => None,
    };
    Ok(ValidProduct {
        sku,
        barcode: validate_barcode(input.barcode.as_deref())?,
        name,
        category_id: input.category_id,
        unit,
        price,
        cost,
        vat_type: input.vat_type,
        is_weighted: input.is_weighted,
        track_stock: input.track_stock,
        reorder,
        is_active: input.is_active,
    })
}

fn ensure_unique(
    conn: &Connection,
    column: &str,
    value: &str,
    self_id: Option<i64>,
) -> AppResult<()> {
    // `column` is one of two fixed identifiers, never user input.
    let sql =
        format!("SELECT name FROM products WHERE {column} = ?1 COLLATE NOCASE AND id IS NOT ?2");
    let clash: Option<String> = conn
        .query_row(&sql, params![value, self_id], |r| r.get(0))
        .optional()?;
    match clash {
        Some(other) => Err(AppError::Validation(format!(
            "{} {value} is already used by \"{other}\"",
            if column == "barcode" {
                "Barcode"
            } else {
                "SKU"
            }
        ))),
        None => Ok(()),
    }
}

fn product_snapshot(p: &Product) -> serde_json::Value {
    serde_json::json!({
        "sku": p.sku, "barcode": p.barcode, "name": p.name, "categoryId": p.category_id,
        "unit": p.unit, "priceCentavos": p.price_centavos, "costCentavos": p.cost_centavos,
        "vatType": p.vat_type, "scPwdType": p.sc_pwd_type,
        "isWeighted": p.is_weighted, "trackStock": p.track_stock,
        "reorderLevelMilli": p.reorder_level_milli, "isActive": p.is_active,
    })
}

pub fn save_product(
    conn: &mut Connection,
    actor: &SessionUser,
    id: Option<i64>,
    input: &ProductInput,
    now: DateTime<Utc>,
) -> AppResult<Product> {
    actor.require(Role::Manager)?;
    let tx = conn.transaction()?;
    let after = save_product_in_tx(&tx, actor, id, input, &to_iso(now))?;
    tx.commit()?;
    Ok(after)
}

/// Validates, writes and audits a product inside the caller's transaction
/// (shared with the spreadsheet importer). The caller checks the role.
pub(crate) fn save_product_in_tx(
    tx: &Connection,
    actor: &SessionUser,
    id: Option<i64>,
    input: &ProductInput,
    ts: &str,
) -> AppResult<Product> {
    let v = validate_product(tx, input)?;
    let before = id.map(|id| get_product(tx, id)).transpose()?;
    let sku = match (&v.sku, &before) {
        (Some(s), _) => s.clone(),
        (None, Some(b)) => b.sku.clone(),
        (None, None) => next_sku(tx)?,
    };
    ensure_unique(tx, "sku", &sku, id)?;
    if let Some(bc) = &v.barcode {
        ensure_unique(tx, "barcode", bc, id)?;
    }

    let saved_id = match id {
        None => {
            tx.execute(
                "INSERT INTO products (sku, barcode, name, category_id, unit, price_centavos,
                    cost_centavos, vat_type, is_weighted, track_stock, reorder_level_milli,
                    is_active, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?13)",
                params![
                    sku,
                    v.barcode,
                    v.name,
                    v.category_id,
                    v.unit,
                    v.price,
                    v.cost,
                    v.vat_type.as_str(),
                    v.is_weighted,
                    v.track_stock,
                    v.reorder,
                    v.is_active,
                    ts
                ],
            )?;
            tx.last_insert_rowid()
        }
        Some(id) => {
            tx.execute(
                "UPDATE products SET sku = ?1, barcode = ?2, name = ?3, category_id = ?4, unit = ?5,
                    price_centavos = ?6, cost_centavos = ?7, vat_type = ?8, is_weighted = ?9,
                    track_stock = ?10, reorder_level_milli = ?11, is_active = ?12, updated_at = ?13
                 WHERE id = ?14",
                params![
                    sku,
                    v.barcode,
                    v.name,
                    v.category_id,
                    v.unit,
                    v.price,
                    v.cost,
                    v.vat_type.as_str(),
                    v.is_weighted,
                    v.track_stock,
                    v.reorder,
                    v.is_active,
                    ts,
                    id
                ],
            )?;
            id
        }
    };
    tx.execute(
        "UPDATE products SET sc_pwd_type = ?1 WHERE id = ?2",
        params![input.sc_pwd_type.as_str(), saved_id],
    )?;
    let after = get_product(tx, saved_id)?;

    match &before {
        None => audit::write(
            tx,
            &AuditEntry {
                user_id: Some(actor.id),
                action: "product.create",
                entity: Some("products"),
                entity_id: Some(saved_id.to_string()),
                after: Some(product_snapshot(&after)),
                ..Default::default()
            },
        )
        .map(|_| ())?,
        Some(b) => {
            let (bs, as_) = (product_snapshot(b), product_snapshot(&after));
            if bs != as_ {
                audit::write(
                    tx,
                    &AuditEntry {
                        user_id: Some(actor.id),
                        action: "product.update",
                        entity: Some("products"),
                        entity_id: Some(saved_id.to_string()),
                        before: Some(bs),
                        after: Some(as_),
                        ..Default::default()
                    },
                )?;
            }
            if b.price_centavos != after.price_centavos || b.cost_centavos != after.cost_centavos {
                audit::write(
                    tx,
                    &AuditEntry {
                        user_id: Some(actor.id),
                        action: "product.price_change",
                        entity: Some("products"),
                        entity_id: Some(saved_id.to_string()),
                        before: Some(serde_json::json!({
                            "priceCentavos": b.price_centavos, "costCentavos": b.cost_centavos
                        })),
                        after: Some(serde_json::json!({
                            "priceCentavos": after.price_centavos, "costCentavos": after.cost_centavos
                        })),
                        ..Default::default()
                    },
                )?;
            }
        }
    }
    Ok(after)
}

/// Archive (hide from checkout) or restore a product.
pub fn set_product_active(
    conn: &mut Connection,
    actor: &SessionUser,
    id: i64,
    active: bool,
    now: DateTime<Utc>,
) -> AppResult<Product> {
    actor.require(Role::Manager)?;
    let tx = conn.transaction()?;
    let before = get_product(&tx, id)?;
    if before.is_active == active {
        return Ok(before);
    }
    tx.execute(
        "UPDATE products SET is_active = ?1, updated_at = ?2 WHERE id = ?3",
        params![active, to_iso(now), id],
    )?;
    audit::write(
        &tx,
        &AuditEntry {
            user_id: Some(actor.id),
            action: if active {
                "product.restore"
            } else {
                "product.archive"
            },
            entity: Some("products"),
            entity_id: Some(id.to_string()),
            ..Default::default()
        },
    )?;
    let after = get_product(&tx, id)?;
    tx.commit()?;
    Ok(after)
}

// ============================================================== demo seed

/// [sku, name, category, unit, price, cost, vat, has_barcode, opening_stock, reorder]
type SeedRow = (
    String,
    String,
    String,
    String,
    String,
    String,
    String,
    bool,
    String,
    String,
);

#[derive(Deserialize)]
struct SeedFile {
    categories: Vec<(String, String)>,
    products: Vec<SeedRow>,
    /// SKUs marked as basic necessities / prime commodities (SC/PWD special discount).
    #[serde(default)]
    basic_necessities: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeedReport {
    pub categories: usize,
    pub products: usize,
}

/// Demo barcodes use the GS1 restricted-circulation range (prefix 200), which is
/// reserved for in-store use and can never collide with a real product.
pub fn demo_barcode(n: usize) -> String {
    let body = format!("200{n:09}");
    let check = gtin_check_digit(&body).unwrap_or(0);
    format!("{body}{check}")
}

/// Owner-only: load the demo catalog into an empty database.
pub fn seed_demo(
    conn: &mut Connection,
    actor: &SessionUser,
    now: DateTime<Utc>,
) -> AppResult<SeedReport> {
    actor.require(Role::Owner)?;
    let data: SeedFile = serde_json::from_str(include_str!("../seed/demo_catalog.json"))
        .map_err(|e| AppError::Internal(format!("demo catalog is malformed: {e}")))?;
    let ts = to_iso(now);
    let tx = conn.transaction()?;
    let existing: i64 = tx.query_row("SELECT COUNT(*) FROM products", [], |r| r.get(0))?;
    if existing > 0 {
        return Err(AppError::Validation(
            "Demo products can only be loaded into an empty catalog".into(),
        ));
    }
    for (i, (name, color)) in data.categories.iter().enumerate() {
        tx.execute(
            "INSERT INTO categories (name, color, sort_order, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?4)
             ON CONFLICT(name) DO NOTHING",
            params![name, color, i64::try_from(i).unwrap_or(0) * 10, ts],
        )?;
    }
    for (i, (sku, name, cat, unit, price, cost, vat, has_barcode, stock, reorder)) in
        data.products.iter().enumerate()
    {
        let category_id: i64 =
            tx.query_row("SELECT id FROM categories WHERE name = ?1", [cat], |r| {
                r.get(0)
            })?;
        let is_weighted = MEASURE_UNITS.contains(&unit.as_str());
        let price = money::parse_php(price)?;
        let cost = money::parse_php(cost)?;
        let stock = qty::parse_qty(stock, false)?;
        let barcode = has_barcode.then(|| demo_barcode(i + 1));
        tx.execute(
            "INSERT INTO products (sku, barcode, name, category_id, unit, price_centavos,
                cost_centavos, vat_type, is_weighted, track_stock, stock_qty_milli,
                reorder_level_milli, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 1, ?10, ?11, ?12, ?12)",
            params![
                sku,
                barcode,
                name,
                category_id,
                unit,
                price,
                cost,
                VatType::parse(vat)?.as_str(),
                is_weighted,
                stock,
                qty::parse_qty(reorder, false)?,
                ts
            ],
        )?;
        let product_id = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO stock_movements (product_id, kind, qty_delta_milli, unit_cost_centavos,
                ref_type, reason, user_id, created_at)
             VALUES (?1, 'OPENING', ?2, ?3, 'seed', 'Demo opening stock', ?4, ?5)",
            params![product_id, stock, cost, actor.id, ts],
        )?;
    }
    for sku in &data.basic_necessities {
        tx.execute(
            "UPDATE products SET sc_pwd_type = 'BASIC' WHERE sku = ?1",
            [sku],
        )?;
    }
    let report = SeedReport {
        categories: data.categories.len(),
        products: data.products.len(),
    };
    audit::write(
        &tx,
        &AuditEntry {
            user_id: Some(actor.id),
            action: "catalog.seed_demo",
            entity: Some("products"),
            after: Some(serde_json::json!({
                "categories": report.categories, "products": report.products
            })),
            ..Default::default()
        },
    )?;
    tx.commit()?;
    Ok(report)
}

// ============================================================== tests

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::login;
    use crate::auth::tests::{seed_users, t0};
    use crate::db::open_in_memory;

    fn input(name: &str, price: &str) -> ProductInput {
        ProductInput {
            sku: None,
            barcode: None,
            name: name.into(),
            category_id: None,
            unit: "pc".into(),
            price: price.into(),
            cost: "".into(),
            vat_type: VatType::Vat,
            sc_pwd_type: ScPwdType::None,
            is_weighted: false,
            track_stock: true,
            reorder_level: "".into(),
            is_active: true,
        }
    }

    fn count(conn: &Connection, action: &str) -> AppResult<i64> {
        Ok(conn.query_row(
            "SELECT COUNT(*) FROM audit_log WHERE action = ?1",
            [action],
            |r| r.get(0),
        )?)
    }

    #[test]
    fn gtin_check_digits() {
        // Known-good codes: EAN-13, UPC-A, EAN-8, GTIN-14.
        assert!(is_valid_gtin("4006381333931"));
        assert!(is_valid_gtin("036000291452"));
        assert!(is_valid_gtin("96385074"));
        assert!(is_valid_gtin("10012345678902"));
        assert!(!is_valid_gtin("4006381333932"));
        assert!(!is_valid_gtin("400638133393"));
        assert!(is_valid_gtin(&demo_barcode(1)));
        assert!(demo_barcode(42).starts_with("200"));
    }

    #[test]
    fn barcode_validation() {
        assert_eq!(validate_barcode(None).ok(), Some(None));
        assert_eq!(validate_barcode(Some("  ")).ok(), Some(None));
        assert!(validate_barcode(Some("4006381333931")).is_ok());
        assert!(validate_barcode(Some("4006381333932")).is_err());
        // Internal codes are allowed and uppercased.
        assert_eq!(
            validate_barcode(Some("egg-m")).ok().flatten().as_deref(),
            Some("EGG-M")
        );
        assert!(validate_barcode(Some("bad code!")).is_err());
    }

    #[test]
    fn create_auto_sku_and_margin() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        let owner = seed_users(&mut conn)?;
        let mut i = input("  Coca-Cola   1.5L ", "₱85");
        i.cost = "72.00".into();
        i.barcode = Some("4006381333931".into());
        let p = save_product(&mut conn, &owner, None, &i, t0())?;
        assert_eq!(p.name, "Coca-Cola 1.5L");
        assert!(p.sku.starts_with('P'));
        assert_eq!(p.price_centavos, 8_500);
        assert_eq!(p.cost_centavos, 7_200);
        // (85 - 72) / 85 = 15.29%
        assert_eq!(p.margin_bp, Some(1_529));
        assert_eq!(count(&conn, "product.create")?, 1);
        // Same barcode on another product is rejected.
        let mut dup = input("Other", "10");
        dup.barcode = Some("4006381333931".into());
        let err = save_product(&mut conn, &owner, None, &dup, t0());
        assert!(matches!(err, Err(AppError::Validation(ref m)) if m.contains("Coca-Cola")));
        Ok(())
    }

    #[test]
    fn validation_rules() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        let owner = seed_users(&mut conn)?;
        for bad in [
            input("", "10"),
            input("X", "0"),
            input("X", "-5"),
            input("X", "abc"),
            input("X", "10.555"),
        ] {
            assert!(save_product(&mut conn, &owner, None, &bad, t0()).is_err());
        }
        let mut weighted_pc = input("Rice", "52");
        weighted_pc.is_weighted = true;
        assert!(save_product(&mut conn, &owner, None, &weighted_pc, t0()).is_err());
        let mut rice = input("Rice", "52");
        rice.is_weighted = true;
        rice.unit = "kg".into();
        rice.reorder_level = "2.5".into();
        rice.vat_type = VatType::Exempt;
        let p = save_product(&mut conn, &owner, None, &rice, t0())?;
        assert_eq!(p.reorder_level_milli, 2_500);
        let mut frac_pc = input("Soap", "50");
        frac_pc.reorder_level = "2.5".into();
        assert!(save_product(&mut conn, &owner, None, &frac_pc, t0()).is_err());
        Ok(())
    }

    #[test]
    fn price_change_is_audited_separately() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        let owner = seed_users(&mut conn)?;
        let p = save_product(&mut conn, &owner, None, &input("Tuna", "42"), t0())?;
        // Rename only: update audited, no price_change.
        let mut i = input("Century Tuna", "42");
        i.sku = Some(p.sku.clone());
        save_product(&mut conn, &owner, Some(p.id), &i, t0())?;
        assert_eq!(count(&conn, "product.update")?, 1);
        assert_eq!(count(&conn, "product.price_change")?, 0);
        // Price change.
        i.price = "44.50".into();
        let after = save_product(&mut conn, &owner, Some(p.id), &i, t0())?;
        assert_eq!(after.price_centavos, 4_450);
        assert_eq!(count(&conn, "product.price_change")?, 1);
        let (b, a): (String, String) = conn.query_row(
            "SELECT before_json, after_json FROM audit_log WHERE action = 'product.price_change'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        assert!(b.contains("4200") && a.contains("4450"));
        // Saving unchanged data writes nothing.
        save_product(&mut conn, &owner, Some(p.id), &i, t0())?;
        assert_eq!(count(&conn, "product.update")?, 2);
        Ok(())
    }

    #[test]
    fn cashier_cannot_edit_catalog() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        seed_users(&mut conn)?;
        let cashier = login(&conn, 3, "2468", t0())?;
        assert!(matches!(
            save_product(&mut conn, &cashier, None, &input("X", "1"), t0()),
            Err(AppError::Forbidden(_))
        ));
        let cat = CategoryInput {
            name: "Snacks".into(),
            color: None,
            sort_order: 0,
            is_active: true,
        };
        assert!(save_category(&mut conn, &cashier, None, &cat, t0()).is_err());
        Ok(())
    }

    #[test]
    fn categories_lifecycle() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        let owner = seed_users(&mut conn)?;
        let mut ci = CategoryInput {
            name: "Snacks".into(),
            color: Some("#F97316".into()),
            sort_order: 1,
            is_active: true,
        };
        let c = save_category(&mut conn, &owner, None, &ci, t0())?;
        assert_eq!(c.color.as_deref(), Some("#f97316"));
        ci.name = "snacks".into();
        assert!(save_category(&mut conn, &owner, None, &ci, t0()).is_err());
        ci.color = Some("#123456".into());
        ci.name = "Drinks".into();
        assert!(save_category(&mut conn, &owner, None, &ci, t0()).is_err());

        let mut p = input("Chips", "40");
        p.category_id = Some(c.id);
        let prod = save_product(&mut conn, &owner, None, &p, t0())?;
        assert_eq!(list_categories(&conn, false)?[0].product_count, 1);
        assert!(delete_category(&mut conn, &owner, c.id).is_err());
        set_product_active(&mut conn, &owner, prod.id, false, t0())?;
        // Archived products still block deletion (history references them).
        assert!(delete_category(&mut conn, &owner, c.id).is_err());
        assert_eq!(list_categories(&conn, false)?[0].product_count, 0);
        Ok(())
    }

    #[test]
    fn search_and_lookup() -> AppResult<()> {
        let mut conn = open_in_memory()?;
        let owner = seed_users(&mut conn)?;
        let report = seed_demo(&mut conn, &owner, t0())?;
        assert!(report.products >= 50, "demo catalog needs 50+ products");
        // Demo can only be loaded once.
        assert!(seed_demo(&mut conn, &owner, t0()).is_err());

        let canton = search_products(&conn, "canton", None, 50)?;
        assert!(!canton.is_empty());
        assert!(
            canton
                .iter()
                .all(|p| p.name.to_lowercase().contains("canton"))
        );
        // LIKE wildcards are treated literally.
        assert!(search_products(&conn, "%", None, 50)?.is_empty());

        let first = &list_products(&conn)?[0];
        if let Some(bc) = &first.barcode {
            assert_eq!(lookup(&conn, bc)?.map(|p| p.id), Some(first.id));
        }
        assert_eq!(
            lookup(&conn, &first.sku.to_lowercase())?.map(|p| p.id),
            Some(first.id)
        );
        assert!(lookup(&conn, "nope")?.is_none());

        // Every seeded barcode is a valid, unique GTIN; stock ledger matches.
        let all = list_products(&conn)?;
        let mut codes: Vec<_> = all.iter().filter_map(|p| p.barcode.clone()).collect();
        assert!(codes.iter().all(|c| is_valid_gtin(c)));
        let n = codes.len();
        codes.sort();
        codes.dedup();
        assert_eq!(codes.len(), n);
        let mismatched: i64 = conn.query_row(
            "SELECT COUNT(*) FROM products p
             WHERE p.stock_qty_milli != (SELECT COALESCE(SUM(qty_delta_milli), 0)
                                         FROM stock_movements m WHERE m.product_id = p.id)",
            [],
            |r| r.get(0),
        )?;
        assert_eq!(mismatched, 0);
        Ok(())
    }
}
