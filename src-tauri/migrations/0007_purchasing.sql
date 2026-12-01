-- Purchasing: suppliers, purchase orders, goods receipts and supplier returns.
-- Receipts and returns are append-only documents, like sales.

CREATE TABLE suppliers (
    id              INTEGER PRIMARY KEY,
    name            TEXT NOT NULL UNIQUE COLLATE NOCASE,
    contact_person  TEXT,
    phone           TEXT,
    email           TEXT,
    address         TEXT,
    tin             TEXT,
    terms           TEXT,
    notes           TEXT,
    is_active       INTEGER NOT NULL DEFAULT 1 CHECK (is_active IN (0, 1)),
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL
);

CREATE TABLE purchase_orders (
    id              INTEGER PRIMARY KEY,
    po_no           TEXT NOT NULL UNIQUE,
    supplier_id     INTEGER NOT NULL REFERENCES suppliers(id),
    status          TEXT NOT NULL DEFAULT 'DRAFT'
                    CHECK (status IN ('DRAFT', 'ORDERED', 'PARTIAL', 'RECEIVED', 'CANCELLED')),
    order_date      TEXT,                    -- YYYY-MM-DD
    expected_date   TEXT,                    -- YYYY-MM-DD
    notes           TEXT,
    created_by      INTEGER NOT NULL REFERENCES users(id),
    created_at      TEXT NOT NULL,
    ordered_by      INTEGER REFERENCES users(id),
    ordered_at      TEXT,
    closed_at       TEXT,
    cancelled_by    INTEGER REFERENCES users(id),
    cancel_reason   TEXT,
    updated_at      TEXT NOT NULL
);
CREATE INDEX idx_po_supplier ON purchase_orders(supplier_id);
CREATE INDEX idx_po_status ON purchase_orders(status);

CREATE TABLE purchase_order_lines (
    id                   INTEGER PRIMARY KEY,
    po_id                INTEGER NOT NULL REFERENCES purchase_orders(id),
    line_no              INTEGER NOT NULL,
    product_id           INTEGER NOT NULL REFERENCES products(id),
    qty_ordered_milli    INTEGER NOT NULL CHECK (qty_ordered_milli > 0),
    unit_cost_centavos   INTEGER NOT NULL CHECK (unit_cost_centavos >= 0),
    qty_received_milli   INTEGER NOT NULL DEFAULT 0 CHECK (qty_received_milli >= 0),
    qty_cancelled_milli  INTEGER NOT NULL DEFAULT 0 CHECK (qty_cancelled_milli >= 0),
    qty_returned_milli   INTEGER NOT NULL DEFAULT 0 CHECK (qty_returned_milli >= 0),
    CHECK (qty_received_milli + qty_cancelled_milli <= qty_ordered_milli),
    CHECK (qty_returned_milli <= qty_received_milli),
    UNIQUE (po_id, line_no)
);
CREATE INDEX idx_po_lines_po ON purchase_order_lines(po_id);

CREATE TABLE goods_receipts (
    id               INTEGER PRIMARY KEY,
    gr_no            TEXT NOT NULL UNIQUE,
    po_id            INTEGER NOT NULL REFERENCES purchase_orders(id),
    supplier_id      INTEGER NOT NULL REFERENCES suppliers(id),
    supplier_doc_no  TEXT,                   -- supplier's DR / invoice number
    notes            TEXT,
    user_id          INTEGER NOT NULL REFERENCES users(id),
    received_at      TEXT NOT NULL
);
CREATE INDEX idx_gr_po ON goods_receipts(po_id);

CREATE TABLE goods_receipt_lines (
    id                  INTEGER PRIMARY KEY,
    gr_id               INTEGER NOT NULL REFERENCES goods_receipts(id),
    po_line_id          INTEGER NOT NULL REFERENCES purchase_order_lines(id),
    product_id          INTEGER NOT NULL REFERENCES products(id),
    qty_milli           INTEGER NOT NULL CHECK (qty_milli > 0),
    unit_cost_centavos  INTEGER NOT NULL CHECK (unit_cost_centavos >= 0),
    batch_id            INTEGER REFERENCES product_batches(id),
    lot_no              TEXT,
    expiry_date         TEXT
);
CREATE INDEX idx_gr_lines_gr ON goods_receipt_lines(gr_id);

CREATE TABLE supplier_returns (
    id           INTEGER PRIMARY KEY,
    rs_no        TEXT NOT NULL UNIQUE,
    po_id        INTEGER NOT NULL REFERENCES purchase_orders(id),
    supplier_id  INTEGER NOT NULL REFERENCES suppliers(id),
    reason       TEXT NOT NULL,
    user_id      INTEGER NOT NULL REFERENCES users(id),
    created_at   TEXT NOT NULL
);
CREATE INDEX idx_rs_po ON supplier_returns(po_id);

CREATE TABLE supplier_return_lines (
    id                  INTEGER PRIMARY KEY,
    return_id           INTEGER NOT NULL REFERENCES supplier_returns(id),
    gr_line_id          INTEGER NOT NULL REFERENCES goods_receipt_lines(id),
    product_id          INTEGER NOT NULL REFERENCES products(id),
    batch_id            INTEGER REFERENCES product_batches(id),
    qty_milli           INTEGER NOT NULL CHECK (qty_milli > 0),
    unit_cost_centavos  INTEGER NOT NULL CHECK (unit_cost_centavos >= 0)
);
CREATE INDEX idx_rs_lines_return ON supplier_return_lines(return_id);

CREATE TRIGGER trg_goods_receipts_no_update BEFORE UPDATE ON goods_receipts
BEGIN SELECT RAISE(ABORT, 'goods_receipts are immutable'); END;
CREATE TRIGGER trg_goods_receipts_no_delete BEFORE DELETE ON goods_receipts
BEGIN SELECT RAISE(ABORT, 'goods_receipts are immutable'); END;
CREATE TRIGGER trg_goods_receipt_lines_no_update BEFORE UPDATE ON goods_receipt_lines
BEGIN SELECT RAISE(ABORT, 'goods_receipt_lines are immutable'); END;
CREATE TRIGGER trg_goods_receipt_lines_no_delete BEFORE DELETE ON goods_receipt_lines
BEGIN SELECT RAISE(ABORT, 'goods_receipt_lines are immutable'); END;
CREATE TRIGGER trg_supplier_returns_no_update BEFORE UPDATE ON supplier_returns
BEGIN SELECT RAISE(ABORT, 'supplier_returns are immutable'); END;
CREATE TRIGGER trg_supplier_returns_no_delete BEFORE DELETE ON supplier_returns
BEGIN SELECT RAISE(ABORT, 'supplier_returns are immutable'); END;
CREATE TRIGGER trg_supplier_return_lines_no_update BEFORE UPDATE ON supplier_return_lines
BEGIN SELECT RAISE(ABORT, 'supplier_return_lines are immutable'); END;
CREATE TRIGGER trg_supplier_return_lines_no_delete BEFORE DELETE ON supplier_return_lines
BEGIN SELECT RAISE(ABORT, 'supplier_return_lines are immutable'); END;

-- Only draft POs (never ordered, nothing received) can be deleted.
CREATE TRIGGER trg_purchase_orders_delete_draft_only BEFORE DELETE ON purchase_orders
WHEN OLD.status <> 'DRAFT'
BEGIN SELECT RAISE(ABORT, 'only draft purchase orders can be deleted'); END;

-- Add SUPPLIER_RETURN to stock_movements.kind. SQLite can't change a CHECK
-- constraint in place, so rebuild the table, keeping every row and id.
CREATE TABLE stock_movements_new (
    id                  INTEGER PRIMARY KEY,
    product_id          INTEGER NOT NULL REFERENCES products(id),
    batch_id            INTEGER REFERENCES product_batches(id),
    kind                TEXT NOT NULL CHECK (kind IN ('OPENING', 'IN', 'SALE', 'VOID', 'REFUND', 'ADJUST', 'SUPPLIER_RETURN')),
    qty_delta_milli     INTEGER NOT NULL,
    unit_cost_centavos  INTEGER NOT NULL DEFAULT 0,
    ref_type            TEXT,                    -- sale | adjustment | receiving | purchase_receipt | supplier_return | import
    ref_id              INTEGER,
    reason              TEXT,
    user_id             INTEGER REFERENCES users(id),
    created_at          TEXT NOT NULL
);
INSERT INTO stock_movements_new
    (id, product_id, batch_id, kind, qty_delta_milli, unit_cost_centavos, ref_type, ref_id, reason, user_id, created_at)
SELECT id, product_id, batch_id, kind, qty_delta_milli, unit_cost_centavos, ref_type, ref_id, reason, user_id, created_at
FROM stock_movements;
DROP TABLE stock_movements;
ALTER TABLE stock_movements_new RENAME TO stock_movements;
CREATE INDEX idx_stock_mov_product ON stock_movements(product_id, created_at);
CREATE INDEX idx_stock_mov_ref ON stock_movements(ref_type, ref_id);
CREATE TRIGGER trg_stock_movements_no_update BEFORE UPDATE ON stock_movements
BEGIN SELECT RAISE(ABORT, 'stock_movements are append-only'); END;
CREATE TRIGGER trg_stock_movements_no_delete BEFORE DELETE ON stock_movements
BEGIN SELECT RAISE(ABORT, 'stock_movements are append-only'); END;
