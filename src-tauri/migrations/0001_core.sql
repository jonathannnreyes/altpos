-- AltPOS core schema (v1)
-- Conventions:
--   * Money      : INTEGER centavos (₱1.00 = 100). Never REAL.
--   * Quantities : INTEGER milli-units (1 pc = 1000, 0.250 kg = 250). Never REAL.
--   * Rates      : INTEGER basis points (12% VAT = 1200).
--   * Timestamps : TEXT ISO-8601 UTC with milliseconds, written by Rust.
--   * Posted records (sales, payments, journals, audit) are append-only and
--     guarded by triggers. Corrections are new rows (VOID / REFUND / ADJUST).

-- ---------------------------------------------------------------------------
-- Settings (key/value). Business identity, BIR details, printer, theme, ...
-- ---------------------------------------------------------------------------
CREATE TABLE settings (
    key         TEXT PRIMARY KEY,
    value       TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

-- ---------------------------------------------------------------------------
-- Users & roles
-- ---------------------------------------------------------------------------
CREATE TABLE roles (
    code  TEXT PRIMARY KEY,          -- cashier | manager | owner
    name  TEXT NOT NULL,
    rank  INTEGER NOT NULL UNIQUE    -- higher = more privileged
);

CREATE TABLE users (
    id               INTEGER PRIMARY KEY,
    username         TEXT NOT NULL UNIQUE COLLATE NOCASE,
    full_name        TEXT NOT NULL,
    role             TEXT NOT NULL REFERENCES roles(code),
    pin_hash         TEXT NOT NULL,              -- argon2id PHC string
    is_active        INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    failed_attempts  INTEGER NOT NULL DEFAULT 0,
    locked_until     TEXT,
    last_login_at    TEXT,
    created_at       TEXT NOT NULL,
    updated_at       TEXT NOT NULL
);

-- ---------------------------------------------------------------------------
-- Audit log (append-only, SHA-256 hash chained for tamper evidence)
-- ---------------------------------------------------------------------------
CREATE TABLE audit_log (
    id           INTEGER PRIMARY KEY,
    ts           TEXT NOT NULL,
    user_id      INTEGER REFERENCES users(id),
    approved_by  INTEGER REFERENCES users(id),   -- manager override, if any
    action       TEXT NOT NULL,                  -- e.g. sale.void, product.price_change
    entity       TEXT,                           -- table / domain object
    entity_id    TEXT,
    before_json  TEXT,
    after_json   TEXT,
    reason       TEXT,
    prev_hash    TEXT NOT NULL,
    hash         TEXT NOT NULL UNIQUE
);
CREATE INDEX idx_audit_ts ON audit_log(ts);
CREATE INDEX idx_audit_action ON audit_log(action);

-- ---------------------------------------------------------------------------
-- Catalog
-- ---------------------------------------------------------------------------
CREATE TABLE categories (
    id          INTEGER PRIMARY KEY,
    name        TEXT NOT NULL UNIQUE COLLATE NOCASE,
    color       TEXT,
    sort_order  INTEGER NOT NULL DEFAULT 0,
    is_active   INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

CREATE TABLE products (
    id                   INTEGER PRIMARY KEY,
    sku                  TEXT NOT NULL UNIQUE COLLATE NOCASE,
    barcode              TEXT UNIQUE,
    name                 TEXT NOT NULL,
    category_id          INTEGER REFERENCES categories(id),
    unit                 TEXT NOT NULL DEFAULT 'pc',
    price_centavos       INTEGER NOT NULL CHECK (price_centavos >= 0),   -- VAT-inclusive shelf price
    cost_centavos        INTEGER NOT NULL DEFAULT 0 CHECK (cost_centavos >= 0),
    vat_type             TEXT NOT NULL DEFAULT 'VAT' CHECK (vat_type IN ('VAT', 'EXEMPT', 'ZERO')),
    is_weighted          INTEGER NOT NULL DEFAULT 0 CHECK (is_weighted IN (0, 1)),
    track_stock          INTEGER NOT NULL DEFAULT 1 CHECK (track_stock IN (0, 1)),
    stock_qty_milli      INTEGER NOT NULL DEFAULT 0,                     -- cached; source of truth = stock_movements
    reorder_level_milli  INTEGER NOT NULL DEFAULT 0,
    is_active            INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    created_at           TEXT NOT NULL,
    updated_at           TEXT NOT NULL
);
CREATE INDEX idx_products_name ON products(name);
CREATE INDEX idx_products_category ON products(category_id);

-- Lots / expiry tracking
CREATE TABLE product_batches (
    id                    INTEGER PRIMARY KEY,
    product_id            INTEGER NOT NULL REFERENCES products(id),
    lot_no                TEXT,
    expiry_date           TEXT,                  -- YYYY-MM-DD
    qty_received_milli    INTEGER NOT NULL CHECK (qty_received_milli > 0),
    qty_remaining_milli   INTEGER NOT NULL CHECK (qty_remaining_milli >= 0),
    unit_cost_centavos    INTEGER NOT NULL DEFAULT 0,
    received_at           TEXT NOT NULL
);
CREATE INDEX idx_batches_expiry ON product_batches(expiry_date);
CREATE INDEX idx_batches_product ON product_batches(product_id);

-- Stock ledger (append-only)
CREATE TABLE stock_movements (
    id                  INTEGER PRIMARY KEY,
    product_id          INTEGER NOT NULL REFERENCES products(id),
    batch_id            INTEGER REFERENCES product_batches(id),
    kind                TEXT NOT NULL CHECK (kind IN ('OPENING', 'IN', 'SALE', 'VOID', 'REFUND', 'ADJUST')),
    qty_delta_milli     INTEGER NOT NULL,
    unit_cost_centavos  INTEGER NOT NULL DEFAULT 0,
    ref_type            TEXT,                    -- sale | adjustment | receiving
    ref_id              INTEGER,
    reason              TEXT,
    user_id             INTEGER REFERENCES users(id),
    created_at          TEXT NOT NULL
);
CREATE INDEX idx_stock_mov_product ON stock_movements(product_id, created_at);

-- ---------------------------------------------------------------------------
-- Shifts & cash
-- ---------------------------------------------------------------------------
CREATE TABLE shifts (
    id                       INTEGER PRIMARY KEY,
    user_id                  INTEGER NOT NULL REFERENCES users(id),
    opened_at                TEXT NOT NULL,
    opening_cash_centavos    INTEGER NOT NULL CHECK (opening_cash_centavos >= 0),
    closed_at                TEXT,
    closed_by                INTEGER REFERENCES users(id),
    expected_cash_centavos   INTEGER,
    counted_cash_centavos    INTEGER,
    variance_centavos        INTEGER,
    denominations_json       TEXT,
    status                   TEXT NOT NULL DEFAULT 'OPEN' CHECK (status IN ('OPEN', 'CLOSED'))
);
-- Only one open shift per terminal.
CREATE UNIQUE INDEX idx_one_open_shift ON shifts(status) WHERE status = 'OPEN';

CREATE TABLE cash_movements (
    id               INTEGER PRIMARY KEY,
    shift_id         INTEGER NOT NULL REFERENCES shifts(id),
    kind             TEXT NOT NULL CHECK (kind IN ('IN', 'OUT')),
    amount_centavos  INTEGER NOT NULL CHECK (amount_centavos > 0),
    reason           TEXT NOT NULL,
    user_id          INTEGER NOT NULL REFERENCES users(id),
    approved_by      INTEGER REFERENCES users(id),
    created_at       TEXT NOT NULL
);

-- ---------------------------------------------------------------------------
-- Sales (posted transactions; append-only)
-- ---------------------------------------------------------------------------
-- Gap-free document counters, one per series (SALE, VOID, REFUND, Z).
CREATE TABLE receipt_counters (
    series    TEXT PRIMARY KEY,
    prefix    TEXT NOT NULL,
    last_seq  INTEGER NOT NULL DEFAULT 0 CHECK (last_seq >= 0)
);

CREATE TABLE sales (
    id                         INTEGER PRIMARY KEY,
    kind                       TEXT NOT NULL CHECK (kind IN ('SALE', 'VOID', 'REFUND')),
    series                     TEXT NOT NULL REFERENCES receipt_counters(series),
    seq                        INTEGER NOT NULL,
    doc_no                     TEXT NOT NULL UNIQUE,      -- formatted, e.g. SI-00000001
    ref_sale_id                INTEGER REFERENCES sales(id),  -- original sale for VOID/REFUND
    shift_id                   INTEGER NOT NULL REFERENCES shifts(id),
    user_id                    INTEGER NOT NULL REFERENCES users(id),
    approved_by                INTEGER REFERENCES users(id),
    posted_at                  TEXT NOT NULL,
    business_date              TEXT NOT NULL,             -- YYYY-MM-DD (local)
    gross_centavos             INTEGER NOT NULL,          -- sum of line gross (VAT-inclusive)
    discount_centavos          INTEGER NOT NULL DEFAULT 0,
    vat_exemption_centavos     INTEGER NOT NULL DEFAULT 0, -- VAT removed for SC/PWD
    vatable_sales_centavos     INTEGER NOT NULL DEFAULT 0, -- net of VAT
    vat_centavos               INTEGER NOT NULL DEFAULT 0,
    vat_exempt_sales_centavos  INTEGER NOT NULL DEFAULT 0,
    zero_rated_sales_centavos  INTEGER NOT NULL DEFAULT 0,
    total_centavos             INTEGER NOT NULL,          -- amount due
    customer_name              TEXT,
    customer_tin               TEXT,
    customer_address           TEXT,
    reason                     TEXT,
    UNIQUE (series, seq)
);
CREATE INDEX idx_sales_posted ON sales(posted_at);
CREATE INDEX idx_sales_bizdate ON sales(business_date);
CREATE INDEX idx_sales_shift ON sales(shift_id);

CREATE TABLE sale_items (
    id                       INTEGER PRIMARY KEY,
    sale_id                  INTEGER NOT NULL REFERENCES sales(id),
    line_no                  INTEGER NOT NULL,
    product_id               INTEGER REFERENCES products(id),
    sku                      TEXT NOT NULL,              -- snapshots: catalog may change later
    barcode                  TEXT,
    name                     TEXT NOT NULL,
    unit                     TEXT NOT NULL,
    vat_type                 TEXT NOT NULL CHECK (vat_type IN ('VAT', 'EXEMPT', 'ZERO')),
    qty_milli                INTEGER NOT NULL,
    unit_price_centavos      INTEGER NOT NULL,
    unit_cost_centavos       INTEGER NOT NULL DEFAULT 0,
    gross_centavos           INTEGER NOT NULL,
    discount_centavos        INTEGER NOT NULL DEFAULT 0,
    vat_exemption_centavos   INTEGER NOT NULL DEFAULT 0,
    vatable_centavos         INTEGER NOT NULL DEFAULT 0,
    vat_centavos             INTEGER NOT NULL DEFAULT 0,
    vat_exempt_centavos      INTEGER NOT NULL DEFAULT 0,
    zero_rated_centavos      INTEGER NOT NULL DEFAULT 0,
    net_centavos             INTEGER NOT NULL,
    UNIQUE (sale_id, line_no)
);
CREATE INDEX idx_sale_items_product ON sale_items(product_id);

CREATE TABLE sale_discounts (
    id                INTEGER PRIMARY KEY,
    sale_id           INTEGER NOT NULL REFERENCES sales(id),
    sale_item_id      INTEGER REFERENCES sale_items(id),   -- NULL = whole-sale discount
    kind              TEXT NOT NULL CHECK (kind IN ('SENIOR', 'PWD', 'PERCENT', 'AMOUNT')),
    rate_bp           INTEGER,
    amount_centavos   INTEGER NOT NULL CHECK (amount_centavos >= 0),
    customer_name     TEXT,
    customer_id_no    TEXT,           -- OSCA / PWD ID number
    customer_tin      TEXT,
    approved_by       INTEGER REFERENCES users(id)
);

CREATE TABLE payments (
    id                 INTEGER PRIMARY KEY,
    sale_id            INTEGER NOT NULL REFERENCES sales(id),
    method             TEXT NOT NULL CHECK (method IN ('CASH', 'GCASH', 'MAYA', 'CARD', 'OTHER')),
    amount_centavos    INTEGER NOT NULL,
    tendered_centavos  INTEGER NOT NULL DEFAULT 0,
    change_centavos    INTEGER NOT NULL DEFAULT 0 CHECK (change_centavos >= 0),
    reference_no       TEXT,
    created_at         TEXT NOT NULL
);
CREATE INDEX idx_payments_sale ON payments(sale_id);

-- Parked carts (not posted; mutable and deletable).
CREATE TABLE held_carts (
    id            INTEGER PRIMARY KEY,
    label         TEXT NOT NULL,
    user_id       INTEGER NOT NULL REFERENCES users(id),
    payload_json  TEXT NOT NULL,
    created_at    TEXT NOT NULL
);

-- ---------------------------------------------------------------------------
-- Readings & accumulators
-- ---------------------------------------------------------------------------
-- Singleton row (id = 1). Grand totals never decrease.
CREATE TABLE accumulators (
    id                            INTEGER PRIMARY KEY CHECK (id = 1),
    grand_total_centavos          INTEGER NOT NULL DEFAULT 0,   -- accumulated net sales since go-live
    accumulated_gross_centavos    INTEGER NOT NULL DEFAULT 0,
    accumulated_void_centavos     INTEGER NOT NULL DEFAULT 0,
    accumulated_refund_centavos   INTEGER NOT NULL DEFAULT 0,
    reset_counter                 INTEGER NOT NULL DEFAULT 0,
    updated_at                    TEXT NOT NULL
);

CREATE TABLE x_readings (
    id            INTEGER PRIMARY KEY,
    shift_id      INTEGER NOT NULL REFERENCES shifts(id),
    payload_json  TEXT NOT NULL,
    user_id       INTEGER NOT NULL REFERENCES users(id),
    created_at    TEXT NOT NULL
);

CREATE TABLE z_readings (
    id                          INTEGER PRIMARY KEY,
    z_no                        INTEGER NOT NULL UNIQUE,
    business_date               TEXT NOT NULL UNIQUE,
    first_doc_no                TEXT,
    last_doc_no                 TEXT,
    beginning_grand_total       INTEGER NOT NULL,
    ending_grand_total          INTEGER NOT NULL,
    gross_centavos              INTEGER NOT NULL,
    net_centavos                INTEGER NOT NULL,
    vatable_sales_centavos      INTEGER NOT NULL,
    vat_centavos                INTEGER NOT NULL,
    vat_exempt_sales_centavos   INTEGER NOT NULL,
    zero_rated_sales_centavos   INTEGER NOT NULL,
    sc_discount_centavos        INTEGER NOT NULL,
    pwd_discount_centavos       INTEGER NOT NULL,
    other_discount_centavos     INTEGER NOT NULL,
    void_count                  INTEGER NOT NULL,
    void_centavos               INTEGER NOT NULL,
    refund_count                INTEGER NOT NULL,
    refund_centavos             INTEGER NOT NULL,
    payload_json                TEXT NOT NULL,
    user_id                     INTEGER NOT NULL REFERENCES users(id),
    created_at                  TEXT NOT NULL
);

-- ---------------------------------------------------------------------------
-- Immutability guards
-- ---------------------------------------------------------------------------
CREATE TRIGGER trg_audit_log_no_update BEFORE UPDATE ON audit_log
BEGIN SELECT RAISE(ABORT, 'audit_log is append-only'); END;
CREATE TRIGGER trg_audit_log_no_delete BEFORE DELETE ON audit_log
BEGIN SELECT RAISE(ABORT, 'audit_log is append-only'); END;

CREATE TRIGGER trg_sales_no_update BEFORE UPDATE ON sales
BEGIN SELECT RAISE(ABORT, 'sales are immutable'); END;
CREATE TRIGGER trg_sales_no_delete BEFORE DELETE ON sales
BEGIN SELECT RAISE(ABORT, 'sales are immutable'); END;

CREATE TRIGGER trg_sale_items_no_update BEFORE UPDATE ON sale_items
BEGIN SELECT RAISE(ABORT, 'sale_items are immutable'); END;
CREATE TRIGGER trg_sale_items_no_delete BEFORE DELETE ON sale_items
BEGIN SELECT RAISE(ABORT, 'sale_items are immutable'); END;

CREATE TRIGGER trg_sale_discounts_no_update BEFORE UPDATE ON sale_discounts
BEGIN SELECT RAISE(ABORT, 'sale_discounts are immutable'); END;
CREATE TRIGGER trg_sale_discounts_no_delete BEFORE DELETE ON sale_discounts
BEGIN SELECT RAISE(ABORT, 'sale_discounts are immutable'); END;

CREATE TRIGGER trg_payments_no_update BEFORE UPDATE ON payments
BEGIN SELECT RAISE(ABORT, 'payments are immutable'); END;
CREATE TRIGGER trg_payments_no_delete BEFORE DELETE ON payments
BEGIN SELECT RAISE(ABORT, 'payments are immutable'); END;

CREATE TRIGGER trg_stock_movements_no_update BEFORE UPDATE ON stock_movements
BEGIN SELECT RAISE(ABORT, 'stock_movements are append-only'); END;
CREATE TRIGGER trg_stock_movements_no_delete BEFORE DELETE ON stock_movements
BEGIN SELECT RAISE(ABORT, 'stock_movements are append-only'); END;

CREATE TRIGGER trg_cash_movements_no_update BEFORE UPDATE ON cash_movements
BEGIN SELECT RAISE(ABORT, 'cash_movements are append-only'); END;
CREATE TRIGGER trg_cash_movements_no_delete BEFORE DELETE ON cash_movements
BEGIN SELECT RAISE(ABORT, 'cash_movements are append-only'); END;

CREATE TRIGGER trg_x_readings_no_update BEFORE UPDATE ON x_readings
BEGIN SELECT RAISE(ABORT, 'x_readings are immutable'); END;
CREATE TRIGGER trg_x_readings_no_delete BEFORE DELETE ON x_readings
BEGIN SELECT RAISE(ABORT, 'x_readings are immutable'); END;

CREATE TRIGGER trg_z_readings_no_update BEFORE UPDATE ON z_readings
BEGIN SELECT RAISE(ABORT, 'z_readings are immutable'); END;
CREATE TRIGGER trg_z_readings_no_delete BEFORE DELETE ON z_readings
BEGIN SELECT RAISE(ABORT, 'z_readings are immutable'); END;

-- Counters may only advance by exactly one (no gaps, no rewinds).
CREATE TRIGGER trg_receipt_counters_step BEFORE UPDATE OF last_seq ON receipt_counters
WHEN NEW.last_seq <> OLD.last_seq + 1
BEGIN SELECT RAISE(ABORT, 'receipt counter must advance by exactly 1'); END;
CREATE TRIGGER trg_receipt_counters_no_delete BEFORE DELETE ON receipt_counters
BEGIN SELECT RAISE(ABORT, 'receipt counters cannot be deleted'); END;

-- A posted sale's seq must be the counter's current value (ties number to counter).
CREATE TRIGGER trg_sales_seq_matches_counter BEFORE INSERT ON sales
WHEN NEW.seq <> (SELECT last_seq FROM receipt_counters WHERE series = NEW.series)
BEGIN SELECT RAISE(ABORT, 'sale seq does not match receipt counter'); END;

-- Accumulators never go backwards and the row cannot be removed.
CREATE TRIGGER trg_accumulators_monotonic BEFORE UPDATE ON accumulators
WHEN NEW.grand_total_centavos < OLD.grand_total_centavos
  OR NEW.accumulated_gross_centavos < OLD.accumulated_gross_centavos
  OR NEW.accumulated_void_centavos < OLD.accumulated_void_centavos
  OR NEW.accumulated_refund_centavos < OLD.accumulated_refund_centavos
  OR NEW.reset_counter < OLD.reset_counter
BEGIN SELECT RAISE(ABORT, 'accumulators cannot decrease'); END;
CREATE TRIGGER trg_accumulators_no_delete BEFORE DELETE ON accumulators
BEGIN SELECT RAISE(ABORT, 'accumulators cannot be deleted'); END;

-- Closed shifts are frozen.
CREATE TRIGGER trg_shifts_frozen BEFORE UPDATE ON shifts
WHEN OLD.status = 'CLOSED'
BEGIN SELECT RAISE(ABORT, 'closed shifts cannot be modified'); END;
CREATE TRIGGER trg_shifts_no_delete BEFORE DELETE ON shifts
BEGIN SELECT RAISE(ABORT, 'shifts cannot be deleted'); END;

-- ---------------------------------------------------------------------------
-- Seed reference data
-- ---------------------------------------------------------------------------
INSERT INTO roles (code, name, rank) VALUES
    ('cashier', 'Cashier', 10),
    ('manager', 'Manager', 20),
    ('owner',   'Owner',   30);

INSERT INTO receipt_counters (series, prefix, last_seq) VALUES
    ('SALE',   'SI',  0),
    ('VOID',   'VD',  0),
    ('REFUND', 'RF',  0),
    ('Z',      'Z',   0);

INSERT INTO accumulators (id, updated_at)
VALUES (1, strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));

INSERT INTO settings (key, value, updated_at) VALUES
    ('business.name',            'My Mini Mart',  strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    ('business.owner_name',      '',              strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    ('business.address',         '',              strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    ('business.tin',             '',              strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    ('business.vat_registered',  'true',          strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    ('bir.min',                  '',              strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    ('bir.serial_no',            '',              strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    ('bir.ptu_no',               '',              strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    ('bir.ptu_date_issued',      '',              strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    ('bir.accreditation_no',     '',              strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    ('bir.accreditation_date',   '',              strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    ('bir.supplier_name',        '',              strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    ('bir.supplier_address',     '',              strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    ('bir.supplier_tin',         '',              strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    ('tax.vat_rate_bp',          '1200',          strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    ('tax.sc_pwd_discount_bp',   '2000',          strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    ('receipt.paper_width_mm',   '80',            strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    ('receipt.footer',           'Thank you, come again!', strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    ('printer.name',             '',              strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    ('printer.kick_drawer',      'true',          strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    ('theme.brand',              'emerald',       strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    ('app.locale',               'en',            strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));
