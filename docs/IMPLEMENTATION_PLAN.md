# AltPOS implementation plan

This is the working delivery plan for the repository. `ARCHITECTURE.md` remains
the source for system design and the complete command/schema reference. Update
this tracker when a capability is implemented; do not mark a phase complete
until its backend, UI, authorization, audit trail, and operational behavior are
all usable together.

## Current status

| Phase | Scope                                                        | Status      |
| ----- | ------------------------------------------------------------ | ----------- |
| 1     | Foundation, settings, health check, database and audit chain | Complete    |
| 2     | PIN login, roles, user management, overrides and recovery    | Complete    |
| 3     | Products, categories, barcode lookup and demo catalog        | Complete    |
| 4     | Checkout, payments, voids and held carts                     | In progress |
| 5     | Receipt printing and cash drawer                             | In progress |
| 6     | Inventory receiving, adjustments, ledger and alerts          | In progress |
| 7     | Shift close, cash movements and X/Z readings                 | In progress |
| 8     | Journal and audit exports                                    | In progress |
| 9     | Dashboard and business reports                               | In progress |
| 10    | Database backup and restore                                  | In progress |

The external gates for Phases 4–10 (accountant/BIR answers, on-site hardware
and shift tests, a real restore, the installer build) are packaged for the store
in [`handover/`](handover/README.md). Phases stay open until those results come
back and are recorded.

## Phase 1: foundation and settings

- Business identity, BIR identifiers, VAT registration and tax assumptions are
  editable by the owner in Settings. Backend validation and audit logging remain
  authoritative; the UI marks unconfirmed settings and per-sale basic-goods cap
  behavior clearly.

## Phase 4: checkout

### Present in the repository

- Rust-side cart quote, price/tax calculation, validation and payment settlement.
- Atomic sale posting with a gap-free SI sequence, immutable sale snapshots,
  stock deduction, accumulator update and audit entry.
- Cash, GCash and Maya payments, including split tender and references.
- Cashier discount and void approvals, cart line void audit, current-shift sale
  voids with stock reversal, recent sales (F7) with an item summary per row and
  a read-only detail view (items, totals, payments, tendered/change, discount,
  linked void/refund and audit history), and held-cart save/recall.
- Cashier discount and cart-line void approvals are bound server-side to the
  exact action context shown to the manager. Discount approvals include the
  exact discount and product/quantity lines; sale void/refund approvals include
  the sale ID and reason. Changing the context invalidates the token.
- Full-sale refunds from recent prior sales, issued on the current open shift as
  immutable RF records with approval, payment/tax snapshots, stock restoration,
  accumulator updates and a same-transaction audit entry.
- Rust regression coverage verifies a full refund restores stock and nets the
  current shift's cash and daily/top-seller reports back to zero.
- Open-shift requirement and checkout UI with barcode/search, cart editing,
  discount, payment, void, hold, recall and recent-sale flows.

### Remaining work

1. Close the BIR/accountant questions that affect checkout before calling this
   phase production-ready: grocery SC/PWD discount rate and cap, eligible goods,
   VAT treatment, customer fields, promo interaction, and rounding. Record
   source and confirmation date in `BIR_VERIFICATION.md`; keep unresolved rates
   configurable and visibly unconfirmed. The basic-necessities cap currently
   applies per sale; weekly accumulation by customer ID is not implemented and
   must be resolved before relying on that discount.
2. ~~Review checkout against its invariants.~~ Code review completed
   2026-11-29: totals are recomputed in Rust from the database; post, void and
   refund each write in one transaction with their audit entry; SI/VD/RF
   numbers advance inside that transaction; void/refund restore stock from the
   original movements; approvals are bound to action and context, expire, and
   are cleared on session change. One gap was fixed: a 100% or full-amount
   discount could post a ₱0.00 sale with no payment row, which could then be
   voided but never refunded. Settlement now rejects a zero amount due
   (regression test `full_discount_cannot_post_a_zero_sale`). Phase 4 stays
   open only for item 1.

## Phase 6: inventory

### Present in the repository

- Manager-gated stock receiving with unit cost, optional lot and expiry data.
- Physical count adjustments with required reason and append-only ledger rows.
- FEFO batch depletion on tracked sales; voids and refunds restore the exact
  batch allocations from the original sale movements.
- Low-stock and 30-day expiry alerts, including expired lots that still have
  remaining quantity. Checkout quote now warns when a requested product has
  expired batches on hand so staff can inspect/quarantine them before sale.
- Inventory screen for receiving, count correction, alerts and searchable stock
  movement history.
- Health check now compares tracked product on-hand and each batch's remaining
  balance to its append-only movement ledger.
- Rust tests cover receiving after negative stock, lot balances after that
  receipt, and physical counts consuming multiple lots in FEFO order.

### Remaining work

- Review behavior for receiving while stock is negative and for counts that
  consume multiple lots; use the health-check comparison to reconcile product
  on-hand and batch remaining quantities after each operational scenario.
- Confirm expiry and inventory valuation/reporting policy with the store owner
  and accountant before using these figures for tax or financial reports.
- Validate these flows against the store's real receiving and count procedures
  before marking the phase complete.

## Phase 5: printing

### Present in the repository

- Windows printer discovery, saved printer selection, ESC/POS raw receipt and
  test printing, optional cash drawer pulse, and print audit events.
- Receipt preview (payment screen and Recent sales) shows the exact text the
  printer will receive, at the configured paper width and with the REPRINT
  marker when it applies; printing and preview share one Rust renderer.
- Reprints use immutable sale/item/payment snapshots. Cash tender can pulse the
  drawer when the manager opts in. Subsequent successful receipt prints are
  marked REPRINT and print requests/results are audited. VAT vs. Non-VAT sale
  headings and business/BIR identity follow the invoice-profile snapshot saved
  with the original sale; void/refund records inherit that profile. Sales made
  before migration 0006 have no snapshot and their printouts are marked for
  profile verification before use.

### Remaining work

- Validate printer discovery, paper width, cut, cash drawer pulse and failure
  behavior on the actual counter hardware.
- The NSIS installer `AltPOS_0.1.0_x64-setup.exe` was built on 2026-11-29.
  Install and smoke-test it on the target Windows PC
  (`handover/INSTALLER_BUILD.md` §4) before marking the release validated.
- Confirm invoice wording, required fields, numbering and printing workflow with
  the store's accountant and BIR office. Until then, the printout is not claimed
  to be a compliant tax invoice.
- AltPOS does not capture or settle creditable withholding tax. RR 6-2026
  requires separate presentation when applicable; do not use the invoice path
  for a transaction requiring withholding until this workflow is implemented
  and confirmed. See `BIR_VERIFICATION.md`.

## Phase 7: shifts

### Present in the repository

- Shift summary, cash-in and manager-only cash-out, expected drawer calculation,
  cash count and variance on close, and immutable X-reading snapshots with
  signed gross/net/tax/tender totals, discounts by category, reversal counts and
  amounts, and the first/last document issued in the shift.

### Remaining work

- Validate signed cash/non-cash refund and void payments against the drawer and
  payment-method totals in the store's real shift scenarios.
- A Rust regression test covers a same-shift cash refund across expected drawer
  cash, reversal totals, document bounds, and daily/top-seller net totals.
- Confirm Z-reading schedule, counters, reset/report fields, and BIR device
  requirements before adding or presenting a Z reading as official.
- Validate reconciliation on real operating scenarios before completion.

## Phases 8–10: exports, reports and backups

- Phase 8 currently provides a date-filtered journal CSV and Manila-date-filtered
  owner-only audit CSV, plus audit-chain verification. Confirm the accountant's
  preferred fields, date convention, and retention policy.
- Phase 9 provides today's KPIs plus a catalog of 19 management reports
  (`src-tauri/src/report_catalog.rs`): daily, hourly, product, category,
  cashier, payment-method, discount, void/refund and slow-mover sales reports;
  estimated margin; VAT summary; inventory valuation, reorder, expiring lots,
  stock movement, adjustments and receiving; shift and cash-movement reports.
  Each is viewable, downloadable as CSV (pesos, Manila time, audited
  `report.export`) and printable. Tests reconcile net sales across reports and
  stock movement closing balances with on-hand stock. Confirm financial
  definitions and inventory costing policy with the accountant before relying
  on them.
- Phase 10 currently creates consistent SQLite backups, lists them, and allows
  owners to restore only app-managed backups that pass integrity and audit-chain
  checks. Restore first creates a safety backup, rolls back automatically if
  copying/migration/audit fails, and clears the active session. Validate recovery
  on a real backup before completion. Rust tests cover list/restore, tampered
  path rejection, and rollback when the restore audit append fails.

## Later phases and dependencies

| Phase | Deliverable                                                        | Dependency / completion notes                                                               |
| ----- | ------------------------------------------------------------------ | ------------------------------------------------------------------------------------------- |
| 5     | Printer discovery, receipt/test print, drawer kick                 | Implemented; validate actual hardware and confirm invoice wording in `BIR_VERIFICATION.md`. |
| 6     | Receive stock, adjustments, ledger, low-stock and expiry alerts    | Implemented; verify lot/count invariants and confirm valuation/expiry policy.               |
| 7     | Cash in/out, shift close/count, X and Z readings                   | X implemented; settle void/refund reconciliation and confirm Z-reading rules before coding. |
| 8     | Sales journal and audit CSV exports, audit verification            | Core exports implemented; confirm fields and retention with accountant.                     |
| 9     | KPI dashboard and daily, seller, margin, VAT and inventory reports | Operational report screens implemented; validate definitions and valuation policy.          |
| 10    | Consistent backup, restore and backup listing                      | SQLite backup/list/validated restore implemented; recovery workflow still needs validation. |

## Working rules

- Keep SQLite access and all business calculations in Rust.
- Treat posted sales, refunds, voids, payments, stock movements, readings and
  audit entries as append-only; correct them with a compensating record.
- Keep money in integer centavos, quantities in milli-units and rates in basis
  points.
- Add forward-only migrations for schema changes and audit sensitive actions in
  the same transaction as their business writes.
- Maintain English and Tagalog UI strings together, and enforce role checks in
  Rust even when the UI hides an action.
- BIR requirements are open questions until the repository records a reliable
  source and a confirmation date. Do not present the software as accredited.
