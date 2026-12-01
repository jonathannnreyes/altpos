-- Multi-counter support. Every existing row belongs to terminal 1 ("Counter 1"),
-- which keeps its series (SALE/VOID/REFUND = SI-/VD-/RF-), so single-counter
-- stores carry on unchanged. Other counters get their own series rows
-- (SALE-02 = SI-02-…) created by terminals::create.

CREATE TABLE terminals (
    id          INTEGER PRIMARY KEY,
    name        TEXT NOT NULL,
    token_hash  TEXT UNIQUE,      -- sha256 hex of the counter's bearer token; NULL = the main PC / not paired
    created_at  TEXT NOT NULL,
    paired_at   TEXT,
    revoked_at  TEXT
);
INSERT INTO terminals (id, name, created_at)
VALUES (1, 'Counter 1', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));

-- Plain columns: ALTER ... ADD COLUMN can't add a REFERENCES with a non-NULL
-- default while foreign keys are on. Ids only ever come from terminals.
ALTER TABLE shifts     ADD COLUMN terminal_id INTEGER NOT NULL DEFAULT 1;
ALTER TABLE held_carts ADD COLUMN terminal_id INTEGER NOT NULL DEFAULT 1;
ALTER TABLE audit_log  ADD COLUMN terminal_id INTEGER NOT NULL DEFAULT 1;

-- Idempotency key from the counter, so a retried checkout can't post twice.
ALTER TABLE sales ADD COLUMN client_ref TEXT;
CREATE UNIQUE INDEX idx_sales_client_ref ON sales(client_ref) WHERE client_ref IS NOT NULL;

-- One open shift per terminal (was: one per store).
DROP INDEX idx_one_open_shift;
CREATE UNIQUE INDEX idx_one_open_shift ON shifts(terminal_id) WHERE status = 'OPEN';

-- Accumulators: one row per terminal (BIR grand total is per machine); id = terminal id.
CREATE TABLE accumulators_new (
    id                            INTEGER PRIMARY KEY REFERENCES terminals(id),
    grand_total_centavos          INTEGER NOT NULL DEFAULT 0,
    accumulated_gross_centavos    INTEGER NOT NULL DEFAULT 0,
    accumulated_void_centavos     INTEGER NOT NULL DEFAULT 0,
    accumulated_refund_centavos   INTEGER NOT NULL DEFAULT 0,
    reset_counter                 INTEGER NOT NULL DEFAULT 0,
    updated_at                    TEXT NOT NULL
);
INSERT INTO accumulators_new
    SELECT id, grand_total_centavos, accumulated_gross_centavos, accumulated_void_centavos,
           accumulated_refund_centavos, reset_counter, updated_at
    FROM accumulators;
DROP TABLE accumulators;
ALTER TABLE accumulators_new RENAME TO accumulators;

-- Recreated with the same bodies as 0001 (they were dropped with the old table).
CREATE TRIGGER trg_accumulators_monotonic BEFORE UPDATE ON accumulators
WHEN NEW.grand_total_centavos < OLD.grand_total_centavos
  OR NEW.accumulated_gross_centavos < OLD.accumulated_gross_centavos
  OR NEW.accumulated_void_centavos < OLD.accumulated_void_centavos
  OR NEW.accumulated_refund_centavos < OLD.accumulated_refund_centavos
  OR NEW.reset_counter < OLD.reset_counter
BEGIN SELECT RAISE(ABORT, 'accumulators cannot decrease'); END;
CREATE TRIGGER trg_accumulators_no_delete BEFORE DELETE ON accumulators
BEGIN SELECT RAISE(ABORT, 'accumulators cannot be deleted'); END;
