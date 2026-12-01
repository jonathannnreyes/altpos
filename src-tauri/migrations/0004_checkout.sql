-- Phase 4: checkout.

-- How a product is treated under a Senior Citizen / PWD discount:
--   NONE  : not eligible
--   FULL  : general rule (RA 9994 / RA 10754): VAT removed, then tax.sc_pwd_discount_bp off
--   BASIC : basic necessities / prime commodities special discount (tax.bn_*), capped
-- Rates/caps are owner settings because they must be confirmed with BIR / an accountant.
ALTER TABLE products ADD COLUMN sc_pwd_type TEXT NOT NULL DEFAULT 'NONE'
    CHECK (sc_pwd_type IN ('NONE', 'FULL', 'BASIC'));

-- Which rule each discounted line used (for receipts and Z-reading breakdowns).
ALTER TABLE sale_items ADD COLUMN discount_kind TEXT;

INSERT INTO settings (key, value, updated_at) VALUES
    ('tax.bn_discount_bp',               '500',    strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    ('tax.bn_cap_centavos',              '250000', strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    ('tax.bn_vat_exempt',                'false',  strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    ('security.cashier_void_needs_approval', 'true', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));
