-- Owner PIN recovery codes. Only argon2id hashes are stored; the plaintext is
-- shown exactly once. At most one code is active (used_at and revoked_at NULL).
CREATE TABLE recovery_codes (
    id          INTEGER PRIMARY KEY,
    code_hash   TEXT NOT NULL,
    created_at  TEXT NOT NULL,
    created_by  INTEGER REFERENCES users(id),
    used_at     TEXT,
    used_by     INTEGER REFERENCES users(id),
    revoked_at  TEXT
);
-- "One active code" is enforced by recovery::generate (revoke, then insert,
-- in one transaction).

-- Brute-force throttle for recovery attempts (singleton row).
CREATE TABLE recovery_state (
    id               INTEGER PRIMARY KEY CHECK (id = 1),
    failed_attempts  INTEGER NOT NULL DEFAULT 0,
    locked_until     TEXT
);
INSERT INTO recovery_state (id) VALUES (1);
