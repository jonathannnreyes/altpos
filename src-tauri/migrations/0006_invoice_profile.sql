-- Preserve invoice identity settings with each posted transaction so later
-- business-setting changes cannot rewrite printed copies of historical sales.
ALTER TABLE sales ADD COLUMN invoice_profile_json TEXT NOT NULL DEFAULT '{}';
