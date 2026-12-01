-- Phase 2: authentication / session security settings.
INSERT INTO settings (key, value, updated_at) VALUES
    ('security.max_pin_attempts',  '5',  strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    ('security.lockout_minutes',   '5',  strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
    ('security.auto_lock_minutes', '15', strftime('%Y-%m-%dT%H:%M:%fZ', 'now'));

CREATE INDEX idx_users_active ON users(is_active, role);
