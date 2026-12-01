# Claude handoff: AltPOS

Updated 2026-11-29. Workspace: `D:\JONATHAN\Projects\bitpos` (the folder kept its old name when
the app was renamed).

## Objective and current state

Continue the project against `docs/IMPLEMENTATION_PLAN.md` and
`ARCHITECTURE.md`. Phases 1–3 are complete. Phases 4–10 have implementations,
but remain open pending operational validation and store-specific BIR/accountant
decisions. Do not describe AltPOS as BIR-accredited or its printouts as compliant
tax invoices.

## Work completed in this session

- Completed the Phase 4 checkout invariant review (plan item 2). Fixed one gap:
  `sales::settle` now rejects a ₱0.00 amount due, so a 100%/full-amount
  discount can no longer post a SALE with no payment row (such a sale could be
  voided but not refunded). Added `full_discount_cannot_post_a_zero_sale` and
  zero-total cases in `payment_rules`. `npm run check` passes with 76 Rust
  tests.
- Wrote the go-live handover pack in `docs/handover/`: an accountant/RDO question
  sheet, an on-site printer/drawer/inventory/shift checklist, a backup-restore
  drill, and an installer build guide (including offline NSIS cache notes).
  When results come back, record answers in `BIR_VERIFICATION.md` with source
  and date, and turn failed checklist rows into fixes.

- Added receipt print preview: `printing::render_text` is now the single
  renderer for print and preview; new `receipt_preview` command and
  `ReceiptPreviewDialog` (payment success screen and Recent sales). 3 new Rust
  tests; `npm run check` passes with 79 tests.
- **Renamed the app from BitPOS to AltPOS** (identifier `com.altpos.app`,
  crates `altpos`/`altpos_lib`/`altpos-printer-win`, UI, docs, print job names,
  CSV export names, localStorage keys). Data now lives in
  `%APPDATA%\AltPOS\altpos.db`; backups are `altpos-backup-<time>.sqlite`.
  `legacy::migrate_from_bitpos` runs at startup: if there's no `altpos.db` and
  `%APPDATA%\ph.bitpos.app\bitpos.db` exists, it integrity-checks the old DB,
  writes a `-pre-rename` safety backup, copies the DB through a temp file and a
  rename, copies old `bitpos-*.sqlite` backups (still listed/restorable), and
  audits `app.migrated_from_bitpos`. The old folder is never modified. Remaining
  "bitpos" strings in code are intentional legacy references (`legacy.rs`,
  `backups::LEGACY_BACKUP_PREFIX`, the migration tests). 3 new tests (82 total).
- Added sale details to Recent sales (F7): rows show the first items, and View
  opens `SaleDetailView` (items, totals, payments, tendered/change, discount,
  links to the void/refund, and one audit timeline for the sale family) via the
  read-only `sales::sale_detail` command. 3 new tests (85 total).
- Replaced the five fixed report tables with a 19-report catalog
  (`report_catalog.rs`: typed columns/rows/totals; `report_run`,
  `report_export_csv` audited as `report.export`) and a new Reports page
  (category list, date presets, table, Download CSV, Print / Save as PDF via a
  hidden iframe). CSV decimals like `-123.45` are no longer formula-guarded.
  5 new tests (90 total). Wrote the staff user guide in `docs/user-guide/`
  (10 chapters). Fixed the site checklist: the payment screen takes one method
  per sale (split tender exists only in the backend).
- 2026-11-30: the guide is bundled into the app as a **Help** screen (menu item
  for all roles, **F1**): `src/lib/guide/` renders the Markdown with `marked`,
  with search and print-chapter / print-whole-guide. `npm run guide:pdf`
  writes `docs/user-guide/AltPOS-User-Guide.pdf` with headless Edge and fails
  on broken internal links. The two mermaid diagrams became SVGs in
  `docs/user-guide/images/`. Print from the Tauri webview is still untested.
- 2026-11-30: fixed the Shifts page: its submit buttons lacked `type="submit"`
  (`Button` defaults to `type="button"`), so Open shift, Record cash in and
  Close shift did nothing. Cash out now runs form validation, shows only for
  managers, and errors also toast.
- 2026-11-30: licensing (see docs/handover/LICENSING.md). Offline Ed25519 keys
  per Machine ID (`src-tauri/license-core`), issuer CLI `npm run license`
  (`tools/altpos-license`), signing key in `%USERPROFILE%\.altpos-license\`
  (outside the repo). 14-day trial from the first audit entry; read-only
  otherwise via `state.require_license` on 13 write commands. Dev PC has
  lifetime key #1 in issued.csv; it must be activated in Settings → License.
  Not yet tested in the running app.
- 2026-11-30: License Generator window app (egui/eframe 0.37, optional `gui`
  feature): `npm run license:app`, or `npm run license:build` →
  `tools/altpos-license/target/release/altpos-license-gui.exe`. Issuer logic
  moved to `tools/altpos-license/src/lib.rs`, shared with the CLI. Tested with
  simulated clicks against a scratch keys folder; GUI-made keys verify in the CLI.
- 2026-11-30: generator can lock the signing key with an admin password
  (`signing.key.locked`, Argon2id + ChaCha20-Poly1305; CLI `protect`) and set
  up a portable USB stick (`<drive>\AltPOS License Generator\` with the exe and
  `keys\`); a `keys\` folder beside the exe takes precedence. wgpu renderer,
  static CRT via `tools/altpos-license/.cargo/config.toml`, so npm scripts `cd`
  into the tool folder. Tested on a scratch "USB" folder: password screen,
  wrong password refused, key issued and logged on the stick. The user's real
  key is still unlocked (their choice of password). The redesigned USB tab
  layout hasn't been seen on screen.
- 2026-11-30: purchasing + import/export (plan approved by the user).
  Migration `0007_purchasing.sql` (suppliers, POs, append-only GR/RS documents,
  `stock_movements` rebuilt for `SUPPLIER_RETURN`). `src-tauri/src/purchasing.rs`
  (draft → ordered → partial → received / cancelled; quick receive; returns out
  of the received lot). `inventory::add_stock_in_tx` / `set_count_in_tx` /
  `return_from_batch_in_tx` and `catalog::save_product_in_tx` were extracted for
  reuse. `src-tauri/src/data_io.rs`: .xlsx/.csv import of products (with
  OPENING stock or a count) and suppliers; preview is the real import rolled
  back, one savepoint per row; commit all-or-nothing; templates and exports via
  rust_xlsxwriter, reading via calamine. UI: Purchases page
  (`src/pages/purchases/`), `ImportExportDialog` on Products and Suppliers;
  reports gained a Purchasing group (3 reports) and supplier columns. Guide
  chapters 11 and 12. 107 Rust tests pass. **Not yet clicked through in the
  running Tauri app**, including the file download of templates/exports and
  the file picker.

## Earlier sessions

- Added Rust regression coverage for inventory receiving when stock is negative
  and for count corrections consuming multiple lots in FEFO order. Both tests
  assert product and batch ledger reconciliation.
- Added backup tests for verified backup listing/restoration, path traversal
  rejection, and rollback when writing the restore audit event fails.
- Added a full cash-refund regression covering stock restoration, shift cash
  reversal and document bounds, and net daily/top-seller reports.
- Strengthened the manager override test to verify a grant cannot be reused with
  a changed sale/reason scope.
- Updated the plan and architecture to record the new regression coverage and
  the remaining external gates.
- Earlier work in this workspace also implemented checkout, inventory, shifts
  and X readings, exports/reports, backup/restore, printer integration, invoice
  profile snapshots, and context-bound manager approvals. Review the code and
  plan before relying on this summary.

## Validation evidence

- `npm run check` passed after the latest code changes: TypeScript, ESLint,
  Prettier, WCAG contrast checks, Clippy with warnings denied, and **76 Rust
  tests passed** (rerun 2026-11-29 after the zero-total fix).
- `npm run build` passed; Vite produced the production frontend.
- 2026-11-29: the NSIS download succeeded and `npm run tauri build` produced
  `src-tauri/target/release/bundle/nsis/AltPOS_0.1.0_x64-setup.exe`
  (rebuilt with purchasing and import/export: 3,815,798 bytes, SHA-256
  `3B5D1207DCF9FD0F4E3C279B51188BD249B35DBB22232FC933F6F5D5D1CD760E`). It has
  not yet been installed or tested on another PC (see
  `docs/handover/INSTALLER_BUILD.md` §4). The note below is from before this.
- Earlier, before the rename, only the release executable could be built
  because the NSIS download from GitHub was blocked.
- `git status --short` reports the project files as untracked (`??`); there is
  no tracked diff baseline in this workspace. Preserve the existing files and
  inspect status before making broad changes.

## Remaining gates

1. **BIR/accountant:** confirm invoice title/fields/numbering, VAT and SC/PWD
   rules, grocery discount rate and cap, booklet/weekly customer-ID tracking,
   withholding-tax handling, X/Z reading requirements, export fields, report
   definitions, valuation, and retention. Open questions and official source
   links are in `docs/BIR_VERIFICATION.md`. No store-specific confirmation is
   recorded. Do not guess policy-sensitive values. If confirmed, implement the
   required setting/schema/UI/receipt/report behavior and add migration/tests.
2. **Printer and counter:** validate discovery, actual paper width, cut, drawer
   pulse, and failure behavior on the store's printer and cash drawer.
3. **Inventory and shifts:** validate receiving/count/expiry procedures and
   real signed cash/non-cash void/refund scenarios against the physical drawer.
4. **Recovery:** restore a real app-managed backup on the target machine and
   confirm the store's approved off-device backup/retention procedure.
5. **Release:** build the NSIS installer where the bundler can be installed;
   then install and launch it on the target Windows setup.

The basic-necessities cap currently applies per sale; weekly accumulation by
customer ID is not implemented. Creditable withholding tax has no amount or
settlement workflow. Z-reading generation is intentionally not enabled while
its policy remains unconfirmed. Legacy sales without an invoice-profile snapshot
are marked for profile verification on reprint.

## Suggested pickup

Read `docs/IMPLEMENTATION_PLAN.md`, `ARCHITECTURE.md`, and
`docs/BIR_VERIFICATION.md`; then inspect the current files and rerun
`npm run check` before changing anything. Continue local code-side review where
the plan allows it, but keep phases open until their external and operational
checks have actually been completed.
