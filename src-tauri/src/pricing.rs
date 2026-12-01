//! The pricing engine: VAT split, discounts (SC/PWD, percent, amount), totals.
//!
//! Pure functions over integer centavos — no DB access, no I/O — so every rule
//! is unit-tested. Shelf prices are VAT-inclusive.
//!
//! Rounding: per line (each line's VAT/discount rounded half away from zero to
//! the centavo); sale totals are exact sums of the lines.
//!
//! Invariants (tested for every computed line and for the totals):
//!   net   = vatable + vat + vat_exempt + zero_rated
//!   net   = gross - discount - vat_exemption

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::catalog::VatType;
use crate::error::{AppError, AppResult};
use crate::money::{self, apply_bp, mul_div_round};
use crate::settings;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum ScPwdType {
    #[default]
    None,
    Full,
    Basic,
}

impl ScPwdType {
    pub fn as_str(self) -> &'static str {
        match self {
            ScPwdType::None => "NONE",
            ScPwdType::Full => "FULL",
            ScPwdType::Basic => "BASIC",
        }
    }

    pub fn parse(s: &str) -> AppResult<Self> {
        match s {
            "NONE" => Ok(ScPwdType::None),
            "FULL" => Ok(ScPwdType::Full),
            "BASIC" => Ok(ScPwdType::Basic),
            other => Err(AppError::Internal(format!("unknown SC/PWD type {other:?}"))),
        }
    }
}

/// Tax/discount configuration, read from owner settings.
#[derive(Debug, Clone)]
pub struct PricingConfig {
    pub vat_registered: bool,
    pub vat_rate_bp: i64,
    pub sc_pwd_bp: i64,
    pub bn_bp: i64,
    pub bn_cap_centavos: i64,
    pub bn_vat_exempt: bool,
}

impl Default for PricingConfig {
    fn default() -> Self {
        Self {
            vat_registered: true,
            vat_rate_bp: 1_200,
            sc_pwd_bp: 2_000,
            bn_bp: 500,
            bn_cap_centavos: 250_000,
            bn_vat_exempt: false,
        }
    }
}

pub fn load_config(conn: &Connection) -> AppResult<PricingConfig> {
    let d = PricingConfig::default();
    let int = |k: &str, def: i64| -> AppResult<i64> {
        Ok(settings::get(conn, k)?
            .and_then(|v| v.parse().ok())
            .unwrap_or(def))
    };
    let boolean = |k: &str, def: bool| -> AppResult<bool> {
        Ok(settings::get(conn, k)?.map_or(def, |v| v == "true"))
    };
    Ok(PricingConfig {
        vat_registered: boolean("business.vat_registered", d.vat_registered)?,
        vat_rate_bp: int("tax.vat_rate_bp", d.vat_rate_bp)?,
        sc_pwd_bp: int("tax.sc_pwd_discount_bp", d.sc_pwd_bp)?,
        bn_bp: int("tax.bn_discount_bp", d.bn_bp)?,
        bn_cap_centavos: int("tax.bn_cap_centavos", d.bn_cap_centavos)?,
        bn_vat_exempt: boolean("tax.bn_vat_exempt", d.bn_vat_exempt)?,
    })
}

/// One cart line with the product data pricing needs (always loaded from the DB).
#[derive(Debug, Clone)]
pub struct LineIn {
    pub product_id: i64,
    pub name: String,
    pub unit: String,
    pub unit_price: i64,
    pub vat_type: VatType,
    pub sc_pwd_type: ScPwdType,
    pub qty_milli: i64,
}

/// Customer details required on SC/PWD transactions.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ScPwdCustomer {
    pub customer_name: String,
    /// OSCA / PWD ID number.
    pub id_no: String,
    pub tin: Option<String>,
    /// Cashier confirmed the basic-necessities purchase booklet was presented/updated.
    #[serde(default)]
    pub booklet_confirmed: bool,
}

/// A sale-level discount as entered at the counter. One per sale: SC/PWD
/// discounts don't stack with promos.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "UPPERCASE")]
pub enum DiscountInput {
    Senior(ScPwdCustomer),
    Pwd(ScPwdCustomer),
    /// Percent as typed, e.g. "10" or "12.5".
    Percent {
        rate: String,
    },
    /// Peso amount as typed, e.g. "50".
    Amount {
        amount: String,
    },
}

impl DiscountInput {
    pub fn kind(&self) -> &'static str {
        match self {
            DiscountInput::Senior(_) => "SENIOR",
            DiscountInput::Pwd(_) => "PWD",
            DiscountInput::Percent { .. } => "PERCENT",
            DiscountInput::Amount { .. } => "AMOUNT",
        }
    }

    pub fn customer(&self) -> Option<&ScPwdCustomer> {
        match self {
            DiscountInput::Senior(c) | DiscountInput::Pwd(c) => Some(c),
            _ => None,
        }
    }
}

/// Which rule produced a line's discount.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LineDiscountKind {
    ScPwdFull,
    ScPwdBasic,
    Percent,
    Amount,
}

impl LineDiscountKind {
    pub fn as_str(self) -> &'static str {
        match self {
            LineDiscountKind::ScPwdFull => "SC_PWD_FULL",
            LineDiscountKind::ScPwdBasic => "SC_PWD_BASIC",
            LineDiscountKind::Percent => "PERCENT",
            LineDiscountKind::Amount => "AMOUNT",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LineOut {
    pub product_id: i64,
    pub name: String,
    pub unit: String,
    pub qty_milli: i64,
    pub unit_price: i64,
    pub vat_type: VatType,
    pub gross: i64,
    pub discount: i64,
    pub discount_kind: Option<LineDiscountKind>,
    pub vat_exemption: i64,
    pub vatable: i64,
    pub vat: i64,
    pub vat_exempt: i64,
    pub zero_rated: i64,
    pub net: i64,
}

#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Totals {
    pub gross: i64,
    pub discount: i64,
    pub vat_exemption: i64,
    pub vatable: i64,
    pub vat: i64,
    pub vat_exempt: i64,
    pub zero_rated: i64,
    /// Amount due.
    pub total: i64,
    pub sc_discount: i64,
    pub pwd_discount: i64,
    pub other_discount: i64,
    pub line_count: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PricedCart {
    pub lines: Vec<LineOut>,
    pub totals: Totals,
    /// Non-blocking notes for the cashier (e.g. "no eligible items").
    pub notices: Vec<String>,
}

fn vat_portion(amount: i64, cfg: &PricingConfig) -> AppResult<i64> {
    mul_div_round(amount, cfg.vat_rate_bp, 10_000 + cfg.vat_rate_bp)
}

/// Parse a percent like "12.5" into basis points (1250).
pub fn parse_percent_bp(s: &str) -> AppResult<i64> {
    let bp = money::parse_php(s.trim().trim_end_matches('%')).map_err(|_| {
        AppError::Validation("Discount percent must be a number like 10 or 12.5".into())
    })?;
    if !(1..=10_000).contains(&bp) {
        return Err(AppError::Validation(
            "Discount percent must be between 0.01% and 100%".into(),
        ));
    }
    Ok(bp)
}

/// Split a line's after-discount amount into VATable/VAT/exempt/zero-rated.
fn classify(out: &mut LineOut, amount: i64, cfg: &PricingConfig) -> AppResult<()> {
    if !cfg.vat_registered {
        // Non-VAT registrant: no VAT is charged on any sale.
        out.vat_exempt = amount;
        return Ok(());
    }
    match out.vat_type {
        VatType::Vat => {
            out.vat = vat_portion(amount, cfg)?;
            out.vatable = amount - out.vat;
        }
        VatType::Exempt => out.vat_exempt = amount,
        VatType::Zero => out.zero_rated = amount,
    }
    Ok(())
}

/// Remove VAT from a VAT line for an exempt customer. Returns (base, vat_removed).
fn strip_vat(gross: i64, vat_type: VatType, cfg: &PricingConfig) -> AppResult<(i64, i64)> {
    if cfg.vat_registered && vat_type == VatType::Vat {
        let v = vat_portion(gross, cfg)?;
        Ok((gross - v, v))
    } else {
        Ok((gross, 0))
    }
}

/// Price a cart. `discount` must already be validated for its customer fields
/// by the caller when posting; quoting tolerates incomplete customer data.
pub fn price_cart(
    lines: &[LineIn],
    discount: Option<&DiscountInput>,
    cfg: &PricingConfig,
) -> AppResult<PricedCart> {
    let mut notices = Vec::new();
    let mut out_lines = Vec::with_capacity(lines.len());

    // Gross per line first (needed for proportional amount discounts).
    let mut grosses = Vec::with_capacity(lines.len());
    for l in lines {
        if l.qty_milli <= 0 {
            return Err(AppError::Validation(format!(
                "Quantity for {} must be more than zero",
                l.name
            )));
        }
        grosses.push(mul_div_round(l.unit_price, l.qty_milli, 1_000)?);
    }
    let total_gross: i64 = grosses.iter().sum();

    // Resolve sale-level discount parameters.
    let percent_bp = match discount {
        Some(DiscountInput::Percent { rate }) => Some(parse_percent_bp(rate)?),
        _ => None,
    };
    let amount_off = match discount {
        Some(DiscountInput::Amount { amount }) => {
            let a = money::parse_php(amount).map_err(|_| {
                AppError::Validation("Discount amount must be like 50 or 25.50".into())
            })?;
            if a <= 0 {
                return Err(AppError::Validation(
                    "Discount amount must be more than ₱0.00".into(),
                ));
            }
            if a > total_gross {
                return Err(AppError::Validation(
                    "Discount can't be larger than the sale".into(),
                ));
            }
            Some(a)
        }
        _ => None,
    };
    let sc_pwd = matches!(
        discount,
        Some(DiscountInput::Senior(_) | DiscountInput::Pwd(_))
    );
    let mut bn_cap_left = cfg.bn_cap_centavos.max(0);
    let mut amount_left = amount_off.unwrap_or(0);
    let mut gross_left = total_gross;

    for (l, &gross) in lines.iter().zip(&grosses) {
        let mut o = LineOut {
            product_id: l.product_id,
            name: l.name.clone(),
            unit: l.unit.clone(),
            qty_milli: l.qty_milli,
            unit_price: l.unit_price,
            vat_type: l.vat_type,
            gross,
            discount: 0,
            discount_kind: None,
            vat_exemption: 0,
            vatable: 0,
            vat: 0,
            vat_exempt: 0,
            zero_rated: 0,
            net: 0,
        };

        if sc_pwd && l.sc_pwd_type == ScPwdType::Full {
            // General rule: VAT removed, then the SC/PWD rate off the VAT-exclusive price.
            let (base, vat_removed) = strip_vat(gross, l.vat_type, cfg)?;
            o.vat_exemption = vat_removed;
            o.discount = apply_bp(base, cfg.sc_pwd_bp)?;
            o.discount_kind = Some(LineDiscountKind::ScPwdFull);
            o.net = base - o.discount;
            if l.vat_type == VatType::Zero && cfg.vat_registered {
                o.zero_rated = o.net;
            } else {
                o.vat_exempt = o.net;
            }
        } else if sc_pwd && l.sc_pwd_type == ScPwdType::Basic {
            // Basic necessities: special rate on the eligible (capped) portion.
            if cfg.bn_vat_exempt {
                let (base, vat_removed) = strip_vat(gross, l.vat_type, cfg)?;
                let eligible = base.min(bn_cap_left);
                bn_cap_left -= eligible;
                o.vat_exemption = vat_removed;
                o.discount = apply_bp(eligible, cfg.bn_bp)?;
                o.net = base - o.discount;
                o.vat_exempt = o.net;
            } else {
                let eligible = gross.min(bn_cap_left);
                bn_cap_left -= eligible;
                o.discount = apply_bp(eligible, cfg.bn_bp)?;
                o.net = gross - o.discount;
                let net = o.net;
                classify(&mut o, net, cfg)?;
            }
            if o.discount > 0 {
                o.discount_kind = Some(LineDiscountKind::ScPwdBasic);
            }
        } else {
            let disc = if let Some(bp) = percent_bp {
                apply_bp(gross, bp)?
            } else if amount_off.is_some() {
                // Proportional share; the last line absorbs rounding so the sum is exact.
                let share = if gross_left == gross {
                    amount_left
                } else {
                    mul_div_round(amount_left, gross, gross_left)?.min(gross)
                };
                amount_left -= share;
                gross_left -= gross;
                share
            } else {
                0
            };
            o.discount = disc;
            if disc > 0 {
                o.discount_kind = Some(if percent_bp.is_some() {
                    LineDiscountKind::Percent
                } else {
                    LineDiscountKind::Amount
                });
            }
            o.net = gross - disc;
            let net = o.net;
            classify(&mut o, net, cfg)?;
        }
        out_lines.push(o);
    }

    let mut t = Totals {
        line_count: i64::try_from(out_lines.len()).unwrap_or(i64::MAX),
        ..Default::default()
    };
    for o in &out_lines {
        t.gross += o.gross;
        t.discount += o.discount;
        t.vat_exemption += o.vat_exemption;
        t.vatable += o.vatable;
        t.vat += o.vat;
        t.vat_exempt += o.vat_exempt;
        t.zero_rated += o.zero_rated;
        t.total += o.net;
    }
    match discount {
        Some(DiscountInput::Senior(_)) => t.sc_discount = t.discount,
        Some(DiscountInput::Pwd(_)) => t.pwd_discount = t.discount,
        Some(_) => t.other_discount = t.discount,
        None => {}
    }
    if sc_pwd && !lines.is_empty() && t.discount == 0 && t.vat_exemption == 0 {
        notices.push("No item in this sale is eligible for the SC/PWD discount.".into());
    }
    if sc_pwd
        && lines.iter().any(|l| l.sc_pwd_type == ScPwdType::Basic)
        && bn_cap_left == 0
        && cfg.bn_cap_centavos > 0
    {
        notices.push("Basic-necessities discount cap reached for this sale.".into());
    }
    Ok(PricedCart {
        lines: out_lines,
        totals: t,
        notices,
    })
}

/// Validate SC/PWD customer fields before posting.
pub fn validate_customer(d: &DiscountInput, priced: &PricedCart) -> AppResult<()> {
    let Some(c) = d.customer() else {
        return Ok(());
    };
    let name = c.customer_name.trim();
    let id = c.id_no.trim();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(AppError::Validation(
            "Enter the customer's full name (max 80 characters)".into(),
        ));
    }
    if id.is_empty() || id.chars().count() > 40 {
        return Err(AppError::Validation(
            "Enter the OSCA / PWD ID number (max 40 characters)".into(),
        ));
    }
    if priced.totals.discount == 0 && priced.totals.vat_exemption == 0 {
        return Err(AppError::Validation(
            "No item in this sale is eligible for the SC/PWD discount".into(),
        ));
    }
    let used_basic = priced
        .lines
        .iter()
        .any(|l| l.discount_kind == Some(LineDiscountKind::ScPwdBasic));
    if used_basic && !c.booklet_confirmed {
        return Err(AppError::Validation(
            "Confirm the customer's purchase booklet for basic necessities".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(price: i64, qty_milli: i64, vat: VatType, sc: ScPwdType) -> LineIn {
        LineIn {
            product_id: 1,
            name: "Item".into(),
            unit: "pc".into(),
            unit_price: price,
            vat_type: vat,
            sc_pwd_type: sc,
            qty_milli,
        }
    }

    fn cust() -> ScPwdCustomer {
        ScPwdCustomer {
            customer_name: "Lola Nena".into(),
            id_no: "OSCA-12345".into(),
            tin: None,
            booklet_confirmed: true,
        }
    }

    fn assert_invariants(p: &PricedCart) {
        for l in &p.lines {
            assert_eq!(
                l.net,
                l.vatable + l.vat + l.vat_exempt + l.zero_rated,
                "{l:?}"
            );
            assert_eq!(l.net, l.gross - l.discount - l.vat_exemption, "{l:?}");
        }
        let t = &p.totals;
        assert_eq!(t.total, t.vatable + t.vat + t.vat_exempt + t.zero_rated);
        assert_eq!(t.total, t.gross - t.discount - t.vat_exemption);
        assert_eq!(
            t.discount,
            t.sc_discount + t.pwd_discount + t.other_discount
        );
    }

    #[test]
    fn plain_vat_sale() -> AppResult<()> {
        let cfg = PricingConfig::default();
        // ₱112.00 x 1: VAT = 12.00, VATable = 100.00
        let p = price_cart(
            &[line(11_200, 1_000, VatType::Vat, ScPwdType::None)],
            None,
            &cfg,
        )?;
        assert_eq!(p.totals.vat, 1_200);
        assert_eq!(p.totals.vatable, 10_000);
        assert_eq!(p.totals.total, 11_200);
        assert_invariants(&p);
        Ok(())
    }

    #[test]
    fn vat_rounds_per_line() -> AppResult<()> {
        let cfg = PricingConfig::default();
        // ₱25.00 -> VAT 2.678… -> 2.68; three such lines: 8.04 (not 8.04 vs 8.03 drift).
        let l = line(2_500, 1_000, VatType::Vat, ScPwdType::None);
        let p = price_cart(&[l.clone(), l.clone(), l], None, &cfg)?;
        assert!(p.lines.iter().all(|x| x.vat == 268));
        assert_eq!(p.totals.vat, 804);
        assert_invariants(&p);
        Ok(())
    }

    #[test]
    fn mixed_vat_types_and_weighted_qty() -> AppResult<()> {
        let cfg = PricingConfig::default();
        let p = price_cart(
            &[
                line(8_500, 2_000, VatType::Vat, ScPwdType::None), // 2 x 85.00
                line(5_200, 1_500, VatType::Exempt, ScPwdType::None), // 1.5 kg rice x 52.00
                line(1_000, 1_000, VatType::Zero, ScPwdType::None),
            ],
            None,
            &cfg,
        )?;
        assert_eq!(p.lines[0].gross, 17_000);
        assert_eq!(p.lines[1].gross, 7_800);
        assert_eq!(p.totals.vat_exempt, 7_800);
        assert_eq!(p.totals.zero_rated, 1_000);
        assert_eq!(p.totals.total, 25_800);
        assert_invariants(&p);
        Ok(())
    }

    #[test]
    fn senior_full_rule_removes_vat_then_20_percent() -> AppResult<()> {
        let cfg = PricingConfig::default();
        let p = price_cart(
            &[line(11_200, 1_000, VatType::Vat, ScPwdType::Full)],
            Some(&DiscountInput::Senior(cust())),
            &cfg,
        )?;
        let l = &p.lines[0];
        // 112.00 -> VAT 12.00 removed -> 100.00 -> 20% = 20.00 -> 80.00
        assert_eq!(l.vat_exemption, 1_200);
        assert_eq!(l.discount, 2_000);
        assert_eq!(l.net, 8_000);
        assert_eq!(l.vat, 0);
        assert_eq!(l.vat_exempt, 8_000);
        assert_eq!(p.totals.sc_discount, 2_000);
        assert_invariants(&p);
        Ok(())
    }

    #[test]
    fn pwd_full_rule_on_exempt_item_has_no_vat_to_remove() -> AppResult<()> {
        let cfg = PricingConfig::default();
        let p = price_cart(
            &[line(10_000, 1_000, VatType::Exempt, ScPwdType::Full)],
            Some(&DiscountInput::Pwd(cust())),
            &cfg,
        )?;
        assert_eq!(p.lines[0].vat_exemption, 0);
        assert_eq!(p.lines[0].discount, 2_000);
        assert_eq!(p.totals.pwd_discount, 2_000);
        assert_invariants(&p);
        Ok(())
    }

    #[test]
    fn basic_necessities_special_rate_with_cap() -> AppResult<()> {
        let cfg = PricingConfig {
            bn_cap_centavos: 10_000, // ₱100 cap for the test
            ..Default::default()
        };
        let p = price_cart(
            &[
                line(6_000, 1_000, VatType::Vat, ScPwdType::Basic), // 60: fully eligible
                line(8_000, 1_000, VatType::Vat, ScPwdType::Basic), // 80: only 40 eligible
                line(5_000, 1_000, VatType::Vat, ScPwdType::None),  // not eligible
            ],
            Some(&DiscountInput::Senior(cust())),
            &cfg,
        )?;
        // 5% of 60.00 = 3.00; 5% of 40.00 = 2.00
        assert_eq!(p.lines[0].discount, 300);
        assert_eq!(p.lines[1].discount, 200);
        assert_eq!(p.lines[2].discount, 0);
        // VAT still applies (bn_vat_exempt = false) on the discounted amount.
        assert_eq!(p.lines[0].vat, mul_div_round(5_700, 1_200, 11_200)?);
        assert_eq!(p.lines[0].vat_exemption, 0);
        assert!(p.notices.iter().any(|n| n.contains("cap")));
        assert_invariants(&p);
        Ok(())
    }

    #[test]
    fn basic_necessities_vat_exempt_variant() -> AppResult<()> {
        let cfg = PricingConfig {
            bn_vat_exempt: true,
            ..Default::default()
        };
        let p = price_cart(
            &[line(11_200, 1_000, VatType::Vat, ScPwdType::Basic)],
            Some(&DiscountInput::Senior(cust())),
            &cfg,
        )?;
        assert_eq!(p.lines[0].vat_exemption, 1_200);
        assert_eq!(p.lines[0].discount, 500); // 5% of 100.00
        assert_eq!(p.lines[0].net, 9_500);
        assert_invariants(&p);
        Ok(())
    }

    #[test]
    fn sc_on_ineligible_items_changes_nothing() -> AppResult<()> {
        let cfg = PricingConfig::default();
        let d = DiscountInput::Senior(cust());
        let p = price_cart(
            &[line(5_000, 1_000, VatType::Vat, ScPwdType::None)],
            Some(&d),
            &cfg,
        )?;
        assert_eq!(p.totals.total, 5_000);
        assert!(!p.notices.is_empty());
        assert!(validate_customer(&d, &p).is_err());
        Ok(())
    }

    #[test]
    fn customer_fields_and_booklet_required() -> AppResult<()> {
        let cfg = PricingConfig::default();
        let lines = [line(5_000, 1_000, VatType::Vat, ScPwdType::Basic)];
        let mut c = cust();
        c.booklet_confirmed = false;
        let d = DiscountInput::Senior(c.clone());
        let p = price_cart(&lines, Some(&d), &cfg)?;
        assert!(validate_customer(&d, &p).is_err());
        c.booklet_confirmed = true;
        c.id_no = "  ".into();
        let d = DiscountInput::Senior(c);
        assert!(validate_customer(&d, &p).is_err());
        Ok(())
    }

    #[test]
    fn percent_discount_per_line() -> AppResult<()> {
        let cfg = PricingConfig::default();
        let p = price_cart(
            &[
                line(2_500, 1_000, VatType::Vat, ScPwdType::None),
                line(5_200, 1_000, VatType::Exempt, ScPwdType::None),
            ],
            Some(&DiscountInput::Percent { rate: "10".into() }),
            &cfg,
        )?;
        assert_eq!(p.lines[0].discount, 250);
        assert_eq!(p.lines[1].discount, 520);
        assert_eq!(p.totals.other_discount, 770);
        assert_eq!(p.totals.total, 6_930);
        assert_invariants(&p);
        assert!(
            price_cart(
                &[],
                Some(&DiscountInput::Percent { rate: "0".into() }),
                &cfg
            )
            .is_err()
        );
        assert!(
            price_cart(
                &[],
                Some(&DiscountInput::Percent { rate: "101".into() }),
                &cfg
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn amount_discount_splits_exactly() -> AppResult<()> {
        let cfg = PricingConfig::default();
        // ₱10.00 off a ₱30.00 sale split over three ₱10.00 lines: 3.33/3.33/3.34
        let l = line(1_000, 1_000, VatType::Vat, ScPwdType::None);
        let p = price_cart(
            &[l.clone(), l.clone(), l],
            Some(&DiscountInput::Amount {
                amount: "10".into(),
            }),
            &cfg,
        )?;
        let shares: Vec<i64> = p.lines.iter().map(|x| x.discount).collect();
        assert_eq!(shares.iter().sum::<i64>(), 1_000);
        assert!(shares.iter().all(|s| (333..=334).contains(s)));
        assert_eq!(p.totals.total, 2_000);
        assert_invariants(&p);
        // Can't exceed the sale.
        let big = price_cart(
            &[line(1_000, 1_000, VatType::Vat, ScPwdType::None)],
            Some(&DiscountInput::Amount {
                amount: "10.01".into(),
            }),
            &cfg,
        );
        assert!(big.is_err());
        Ok(())
    }

    #[test]
    fn non_vat_registrant_charges_no_vat() -> AppResult<()> {
        let cfg = PricingConfig {
            vat_registered: false,
            ..Default::default()
        };
        let p = price_cart(
            &[line(11_200, 1_000, VatType::Vat, ScPwdType::Full)],
            Some(&DiscountInput::Senior(cust())),
            &cfg,
        )?;
        assert_eq!(p.totals.vat, 0);
        assert_eq!(p.lines[0].vat_exemption, 0);
        assert_eq!(p.lines[0].discount, 2_240); // 20% of 112.00
        assert_invariants(&p);
        Ok(())
    }

    #[test]
    fn rejects_zero_qty() {
        let cfg = PricingConfig::default();
        assert!(price_cart(&[line(100, 0, VatType::Vat, ScPwdType::None)], None, &cfg).is_err());
    }

    #[test]
    fn invariants_hold_for_many_random_like_carts() -> AppResult<()> {
        // Deterministic pseudo-random sweep over prices/qty/types/discounts.
        let cfg = PricingConfig::default();
        let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let vats = [VatType::Vat, VatType::Exempt, VatType::Zero];
        let scs = [ScPwdType::None, ScPwdType::Full, ScPwdType::Basic];
        for _ in 0..500 {
            let n = 1 + (next() % 6) as usize;
            let lines: Vec<LineIn> = (0..n)
                .map(|_| {
                    line(
                        1 + (next() % 50_000) as i64,
                        1 + (next() % 5_000) as i64,
                        vats[(next() % 3) as usize],
                        scs[(next() % 3) as usize],
                    )
                })
                .collect();
            let d = match next() % 5 {
                0 => None,
                1 => Some(DiscountInput::Senior(cust())),
                2 => Some(DiscountInput::Pwd(cust())),
                3 => Some(DiscountInput::Percent { rate: "7.5".into() }),
                _ => Some(DiscountInput::Amount {
                    amount: "0.01".into(),
                }),
            };
            let p = price_cart(&lines, d.as_ref(), &cfg)?;
            assert_invariants(&p);
            assert!(p.lines.iter().all(|l| l.net >= 0 && l.discount >= 0));
        }
        Ok(())
    }
}
