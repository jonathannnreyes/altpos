-- Keep physical drawer actuation opt-in. The previous setting was unused by
-- code; printing support now sends a hardware pulse when explicitly enabled.
UPDATE settings SET value = 'false',
    updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
WHERE key = 'printer.kick_drawer';
