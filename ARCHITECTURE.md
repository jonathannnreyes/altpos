# AltPOS — Architecture

Offline-first point of sale for a single-counter Philippine mini mart (Windows).

```
React (UI only)  ──invoke()──▶  Rust commands  ──▶  domain modules  ──▶  SQLite (WAL)
     ▲                                                     │
     └──────── DTOs (camelCase JSON, centavos as i64) ◀────┘
```

## Non-negotiable rules

| Rule                                                                             | Where it is enforced                                                                                                                                                              |
| -------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Only Rust touches SQLite                                                         | No SQL plugin is exposed to the webview; the capability set is `core:default` only                                                                                                |
| Money = integer centavos (`i64`), quantities = milli-units, rates = basis points | `money.rs`, plus `INTEGER` columns and `CHECK`s                                                                                                                                   |
| All money/VAT/discount/receipt math happens in Rust                              | React only formats numbers it receives (`src/lib/format.ts`)                                                                                                                      |
| Posted records are immutable                                                     | SQLite `BEFORE UPDATE/DELETE` triggers on sales, items, discounts, payments, stock and cash movements, readings, and the audit log                                                |
| Receipt numbers are gap-free                                                     | `receipt_counters` may only advance by exactly 1 (trigger), and `sales.seq` must equal the counter (trigger). Counter bump and sale insert share one transaction                  |
| Grand total never decreases                                                      | `accumulators` monotonic trigger                                                                                                                                                  |
| Every sensitive action is audited                                                | `audit::write()` inside the same transaction, SHA-256 hash-chained (`audit::verify_chain`)                                                                                        |
| PINs hashed with argon2id; roles enforced in Rust                                | `auth.rs` (hash, lockout, override grants), `users.rs` (who may manage whom), `settings.rs` (minimum role per key). The UI hides what a role cannot do, but Rust is the authority |

## Folder layout

```
altpos/
├─ src/                         React + TypeScript (strict)
│  ├─ app/                      shell, router, providers (settings, page meta), nav
│  ├─ components/ui/            design-system primitives (Button, Card, Badge, Kbd,
│  │                            Skeleton, EmptyState, ConfirmDialog, Tooltip, Toaster)
│  ├─ hooks/                    useHotkeys, useScannerFocus
│  ├─ i18n/                     i18next setup + locales/en.json, tl.json
│  ├─ lib/                      api.ts (typed invoke wrappers), format.ts (display only), utils.ts
│  ├─ pages/                    one file per screen
│  ├─ styles/globals.css        design tokens (Tailwind v4 @theme), light/dark
│  └─ theme/                    palettes.json (brand presets), brands.ts, ThemeProvider
├─ src-tauri/
│  ├─ migrations/NNNN_*.sql     forward-only migrations (embedded with include_str!)
│  └─ src/
│     ├─ lib.rs                 builder, setup (open DB in app-data dir), command registry
│     ├─ state.rs               AppState { Mutex<Connection>, db_path }
│     ├─ error.rs               AppError → { code, message }
│     ├─ db/                    open + pragmas (WAL, FK, busy_timeout), migration runner
│     ├─ money.rs               format/parse ₱, mul_div_round (half away from zero), apply_bp
│     ├─ audit.rs               append-only, hash-chained audit log
│     ├─ settings.rs            whitelisted, validated, audited key/value settings
│     ├─ license.rs             trial, license status, read-only gate (require_license)
│     ├─ purchasing.rs          suppliers, purchase orders, goods receipts, supplier returns
│     ├─ data_io.rs             Excel/CSV import (preview = rolled-back run) and export
│     └─ commands/              thin #[tauri::command] handlers per domain
├─ src-tauri/license-core/      license key format: Ed25519 sign/verify, Machine ID (shared)
├─ tools/altpos-license/        issuer: window app (npm run license:app) and CLI (npm run license)
├─ scripts/check-contrast.mjs   WCAG AA check for every brand preset and semantic token
├─ docs/BIR_VERIFICATION.md     items to confirm with BIR / accountant
└─ docs/user-guide/            staff user guide (modules, daily workflow, reports); bundled
                               into the Help screen (F1) via src/lib/guide, and printed to
                               AltPOS-User-Guide.pdf by npm run guide:pdf
```

## Database

- File: `%APPDATA%\AltPOS\altpos.db` (+ `-wal`, `-shm`), chosen in `lib.rs` from the roaming data directory, not the bundle identifier.
- Backups: `%APPDATA%\AltPOS\backups\altpos-backup-<UTC time>.sqlite`. Files named `bitpos-*.sqlite` from before the rename are still listed and restorable.
- Rename from BitPOS: on first start, if `altpos.db` is missing and `%APPDATA%\ph.bitpos.app\bitpos.db` exists, `legacy::migrate_from_bitpos` integrity-checks it, writes a `-pre-rename` safety backup, copies it via a temp file and rename, copies the old backups, and audits `app.migrated_from_bitpos`. The old folder is left untouched. A failed move stops startup instead of opening an empty database.
- Pragmas: `journal_mode=WAL`, `synchronous=NORMAL`, `foreign_keys=ON`, `busy_timeout=5000`.
- Versioning: `PRAGMA user_version`. Each migration runs in its own transaction on startup. If the DB is newer than the app, startup is refused.

### Base schema (`0001_core.sql`)

The base schema defines the core domain; forward-only migrations extend it as
new requirements arrive.

| Table                      | Purpose                                                                                                                                                              | Mutability                                |
| -------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------- |
| `settings`                 | Business identity, BIR details, tax rates, printer, theme                                                                                                            | Whitelisted keys only, audited            |
| `roles`, `users`           | cashier / manager / owner; argon2 PIN hash, lockout fields                                                                                                           | Updatable (audited)                       |
| `audit_log`                | who, when, action, entity, before/after JSON, approver, hash chain                                                                                                   | **Append-only**                           |
| `categories`, `products`   | SKU, barcode, VAT-inclusive price, cost, unit, VAT type (`VAT`/`EXEMPT`/`ZERO`), reorder level                                                                       | Updatable (price changes audited)         |
| `product_batches`          | Lot and expiry tracking                                                                                                                                              | Remaining qty updated                     |
| `stock_movements`          | Stock ledger (`OPENING`/`IN`/`SALE`/`VOID`/`REFUND`/`ADJUST`)                                                                                                        | **Append-only**                           |
| `shifts`, `cash_movements` | Opening cash, cash in/out, count, variance; one open shift max                                                                                                       | Frozen when closed; movements append-only |
| `receipt_counters`         | Gap-free series: `SALE` (SI), `VOID` (VD), `REFUND` (RF), `Z`                                                                                                        | +1 steps only                             |
| `sales`                    | Header with VAT breakdown and invoice-profile snapshot. `kind` = SALE/VOID/REFUND; voids and refunds inherit the original profile and reference it via `ref_sale_id` | **Immutable**                             |
| `sale_items`               | Line snapshot (name, SKU, price, cost, VAT type) and per-line tax split                                                                                              | **Immutable**                             |
| `sale_discounts`           | SENIOR/PWD (with customer name, ID no., TIN), PERCENT, AMOUNT; approver                                                                                              | **Immutable**                             |
| `payments`                 | CASH/GCASH/MAYA/CARD/OTHER, tendered, change, reference no.                                                                                                          | **Immutable**                             |
| `held_carts`               | Parked carts (not posted)                                                                                                                                            | Mutable / deletable                       |
| `accumulators`             | Singleton: grand total, accumulated gross/void/refund, reset counter                                                                                                 | Monotonic                                 |
| `x_readings`, `z_readings` | Reading snapshots (`payload_json` + key totals)                                                                                                                      | **Immutable**                             |

### Purchasing (`0007_purchasing.sql`)

- `suppliers` (deactivated, never deleted).
- `purchase_orders` (`PO-`; DRAFT → ORDERED → PARTIAL → RECEIVED, or CANCELLED) and `purchase_order_lines` (ordered / received / cancelled / returned quantities; lines editable only as DRAFT; only drafts can be deleted, enforced by trigger).
- Append-only `goods_receipts` / `goods_receipt_lines` (`GR-`; each line creates a lot via `inventory::add_stock_in_tx`, movement `IN` with `ref_type='purchase_receipt'`) and `supplier_returns` / `supplier_return_lines` (`RS-`; movement `SUPPLIER_RETURN` out of the received lot).
- The migration rebuilds `stock_movements` to add the `SUPPLIER_RETURN` kind, keeping every row, id, index and append-only trigger.

## Commands (`invoke`)

| Phase | Commands                                                                                                                                                                                                                                                                                                                        |
| ----- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1     | `app_info`, `health_check` (SQLite integrity, audit chain and inventory ledger reconciliation), `get_settings`, `update_setting`                                                                                                                                                                                                |
| 2     | `auth_status`, `auth_bootstrap`, `auth_login`, `auth_logout`, `auth_approvers`, `auth_override`, user and recovery commands                                                                                                                                                                                                     |
| 3     | Catalog, category, product, barcode lookup, demo seed and recovery commands                                                                                                                                                                                                                                                     |
| 4     | `cart_price`, `checkout_post`, `sales_recent`, `sale_detail` (items, payments, change, discount and audit history of a sale and its void/refund), `sale_void`, `sale_refund`, `held_*` (BIR/accountant-dependent pricing and document review remains)                                                                           |
| 5     | `printers_list`, `print_receipt`, `receipt_preview` (same Rust-rendered text the printer gets), `print_test`, `drawer_kick` (Windows ESC/POS; VAT/Non-VAT heading, subsequent-print REPRINT marker and print audit; hardware and invoice validation outstanding)                                                                |
| 6     | `stock_receive`, `stock_adjust`, `stock_ledger`, `alerts_low_stock`, `alerts_expiring` (inventory ledger review remains)                                                                                                                                                                                                        |
| 7     | `shift_open`, `shift_current`, `shift_summary`, `cash_move`, `shift_close`, `x_reading` (Z-reading awaits policy confirmation)                                                                                                                                                                                                  |
| 8     | `journal_export_csv`, `audit_export_csv` (both date-filtered; Manila business dates), `audit_verify` (fields/retention review remains)                                                                                                                                                                                          |
| 9     | `dashboard_kpis`, `reports_catalog`, `report_run`, `report_export_csv` (19 management reports from `report_catalog.rs`, shown and exported from the same typed table; definitions/valuation review remains)                                                                                                                     |
| 11    | `suppliers_list`, `supplier_save`, `po_list`, `po_get`, `po_suggest_low_stock`, `po_create`, `po_update`, `po_delete`, `po_mark_ordered`, `po_receive`, `po_quick_receive`, `po_cancel`, `po_return`; `import_preview`, `import_commit`, `import_template`, `data_export` (products with starting stock, suppliers; .xlsx/.csv) |
| 10    | `backup_create`, `backup_restore`, `backup_list` (validated SQLite snapshots; operational recovery review remains)                                                                                                                                                                                                              |

## Delivery status

Phases 1-3 are complete. Phases 4-10 have working implementation but remain
open for operational validation. BIR/accountant confirmation is still needed
for store-specific invoice and discount rules, shift/Z-reading policy, report
definitions, retention and recovery procedures. AltPOS is not represented as
BIR-accredited. The Rust verification suite currently passes 107 unit tests,
including negative-stock receiving, FEFO count reconciliation, backup restore
rollback, refund-to-shift/report reconciliation, and rejection of ₱0.00
sales. See
`docs/IMPLEMENTATION_PLAN.md` for remaining operational and external checks.

## Authentication & roles (Phase 2)

|                                                                    | Cashier | Manager | Owner |
| ------------------------------------------------------------------ | :-----: | :-----: | :---: |
| Checkout, own shift                                                |    ✓    |    ✓    |   ✓   |
| Products, inventory, reports                                       |         |    ✓    |   ✓   |
| Manage cashier accounts (create, edit, reset PIN, unlock, disable) |         |    ✓    |   ✓   |
| Manage manager/owner accounts                                      |         |         |   ✓   |
| Appearance, receipt, printer settings                              |         |    ✓    |   ✓   |
| Business, BIR, tax, security settings                              |         |         |   ✓   |
| Approve overrides (void, discount)                                 |         |    ✓    |   ✓   |

- **Session**: held in Rust memory (`AppState.session`), never on disk. It is cleared on lock, auto-lock, and app restart. Each sign-in opens on Checkout.
- **PINs**: 4–6 digits; repeated digits and straight runs are rejected. Stored as argon2id. Never logged.
- **Lockout**: after `security.max_pin_attempts` (default 5) wrong PINs, the account locks for `security.lockout_minutes` (default 5). Owner-configurable. A manager or owner can unlock early, or a PIN reset clears it.
- **Manager override**: `auth_override(approverId, pin, action, scope)` returns a token valid for 60 seconds and one use, bound to the action and exact JSON context. Protected commands call `OverrideStore::consume(token, action, scope)` to get the approver id, which is stored as `approved_by`. Failed override PINs count toward the approver’s lockout.
- **Guard rails**: nobody changes their own role or disables themselves, and there is always at least one active owner.
- **Audit actions**: `app.start`, `auth.bootstrap`, `auth.login`, `auth.login_failed`, `auth.logout` (manual / auto_lock), `auth.override_granted`, `auth.override_failed`, `auth.pin_change_failed`, `user.create`, `user.update` (before/after), `user.pin_reset`, `user.pin_change`, `user.unlock`, `settings.update`, `auth.recovery_generated`, `auth.recovery_used`, `auth.recovery_failed`, `category.create/update/delete`, `product.create`, `product.update` (before/after), `product.price_change` (price & cost before/after), `product.archive/restore`, `catalog.seed_demo`.

### Owner recovery code

- A 20-symbol code (about 98 bits, no look-alike characters) is shown once, when the owner account is created. Only its argon2id hash is stored, in `recovery_codes` (migration 0003), never in `settings`, which is readable before login.
- On the login screen, **Forgot your PIN?** (owners only) takes the code plus a new PIN, signs the owner in, and immediately issues a replacement code. The old code stops working.
- Owners can regenerate the code in **Settings → Security** after re-entering their PIN. Wrong codes are throttled: 5 attempts, then a 15-minute lock (`recovery_state`).

## Catalog (Phase 3)

- **Quantities** are integer milli-units (`qty.rs`); weighted items (kg/g/L/mL) allow decimals, while per-piece items need whole numbers.
- **Prices** are VAT-inclusive centavos, typed as text and parsed in Rust. Margin is computed in Rust as `marginBp`.
- **Barcodes:** EAN-8, UPC-A, EAN-13 and GTIN-14 must pass the GS1 check digit. Other alphanumeric codes (up to 32 characters) are allowed as internal codes. Barcodes and SKUs are unique; a blank SKU is auto-generated (`P00001`).
- **Products are archived, never deleted.** A category can only be deleted when no products reference it, archived ones included.
- **Stock is not editable here.** It moves only through `stock_movements` (Phase 4 sales, Phase 6 inventory). The demo seed writes `OPENING` movements so the ledger and `products.stock_qty_milli` agree.
- **Demo catalog:** `src-tauri/seed/demo_catalog.json` has 76 Philippine grocery items and 12 categories. Prices are illustrative. Barcodes are generated in the GS1 in-store range (prefix 200), so they can never collide with real products, and they will not match real packaging.

## Frontend conventions

- **Design tokens** live in `src/styles/globals.css`. Components use semantic utilities (`bg-surface`, `text-muted-foreground`, `bg-primary`) and never raw palette colors.
- **Brand color is admin-selectable.** Presets are in `src/theme/palettes.json`. `applyBrand()` writes `--brand-50…950` onto `:root`, and the semantic tokens derive from those. `npm run check:contrast` verifies every preset in light and dark against WCAG AA. Changing a preset or adding one without passing that check fails `npm run check`.
- **Touch targets:** `h-touch` (44px) minimum and `h-touch-lg` (56px) for primary actions.
- **Keyboard:** `useHotkeys` for page shortcuts. Pages publish hints to the status bar with `usePageHints`. Alt+1…N switches between the screens the role can see; Ctrl+L locks.
- **Scanner:** `useScannerFocus` returns focus to the barcode input after any click, unless another text field or a dialog owns focus.
- **i18n:** all UI strings go through `t()`. English is the source and Tagalog falls back per key.
