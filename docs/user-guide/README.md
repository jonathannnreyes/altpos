# AltPOS user guide

AltPOS is the point-of-sale program for the store counter. This guide explains
each part of the program and the daily routine, step by step.

**Reading this guide:** in AltPOS, press **F1** or choose **Help** in the menu.
The Help screen can search the guide and print one chapter or all of it. A
printable copy is also kept as `AltPOS-User-Guide.pdf` next to these files.

> AltPOS is **not BIR-accredited**, and its printouts are not yet approved tax
> invoices. Follow your accountant's and BIR office's instructions for official
> documents. See [the go-live handover pack](../handover/README.md).

## Where to start

| If you are…                     | Read first                                                                                                                                                |
| ------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Setting up AltPOS for the store | [Getting started](01-getting-started.md), then [Settings, printing and backups](09-settings-printing-backups.md)                                          |
| A cashier                       | [Getting started](01-getting-started.md), [Daily workflow](02-daily-workflow.md), [Checkout](03-checkout.md), [Shifts and cash](06-shifts-and-cash.md)    |
| A manager                       | Everything a cashier reads, plus [Products](04-products.md), [Inventory](05-inventory.md), [Reports](07-reports.md) and [Users](08-users-and-security.md) |
| The owner                       | All of it, especially [Users and security](08-users-and-security.md) and [Settings, printing and backups](09-settings-printing-backups.md)                |

## Contents

1. [Getting started](01-getting-started.md): installing, first-time setup,
   signing in, the screen layout and keyboard shortcuts.
2. [Daily workflow](02-daily-workflow.md): how a business day runs from opening
   to closing, plus weekly and monthly routines.
3. [Checkout](03-checkout.md): selling, discounts, payments, receipts, holding
   sales, recent sales, voids and refunds.
4. [Products and categories](04-products.md): adding and editing what you sell.
5. [Inventory](05-inventory.md): receiving deliveries, stock counts, low-stock
   and expiry alerts.
6. [Shifts and cash](06-shifts-and-cash.md): opening the drawer, cash in and
   out, X readings and closing with a cash count.
7. [Reports](07-reports.md): every management report, and how to download or
   print it.
8. [Users and security](08-users-and-security.md): roles, staff accounts, PINs,
   manager approvals and the owner recovery code.
9. [Settings, printing and backups](09-settings-printing-backups.md): license,
   store details, receipt printer, cash drawer, backups and the health check.
10. [Troubleshooting and FAQ](10-troubleshooting.md).
11. [Purchasing and suppliers](11-purchasing-and-suppliers.md): purchase
    orders, receiving deliveries, cancelling and returning to suppliers.
12. [Importing and exporting](12-importing-and-exporting.md): loading your
    products and stock from Excel when you start, and bulk updates.

## Who can do what

AltPOS has three roles. Each role can do everything the role above it in this
table can, plus more.

| Task                                                      |  Cashier  | Manager | Owner |
| --------------------------------------------------------- | :-------: | :-----: | :---: |
| Sell, take payment, print receipts, hold and recall sales |     ✓     |    ✓    |   ✓   |
| Open a shift, record cash in, close their own shift       |     ✓     |    ✓    |   ✓   |
| View recent sales and sale details (F7)                   |     ✓     |    ✓    |   ✓   |
| Discounts, voids, refunds, removing scanned items         | approval¹ |    ✓    |   ✓   |
| Cash out, close someone else's shift                      |           |    ✓    |   ✓   |
| Products, categories, inventory, reports                  |           |    ✓    |   ✓   |
| Suppliers, purchase orders, receiving, returns            |           |    ✓    |   ✓   |
| Import and export products and suppliers                  |           |    ✓    |   ✓   |
| Manage cashier accounts; printer, receipt and appearance  |           |    ✓    |   ✓   |
| Create backups                                            |           |    ✓    |   ✓   |
| Manage manager and owner accounts                         |           |         |   ✓   |
| Business, BIR, tax and security settings; restore backups |           |         |   ✓   |
| Enter the license key                                     |           |         |   ✓   |
| Export the audit log; recovery code                       |           |         |   ✓   |

¹ A manager or owner enters their PIN on the cashier's screen to approve. See
[Manager approvals](08-users-and-security.md#manager-approvals).

## Words used in this guide

- **SI / VD / RF**: document numbers. `SI-00000001` is a sale, `VD-…` a void
  and `RF-…` a refund. Each series counts up by one with no gaps.
- **Void**: cancels a sale from the **current shift**. **Refund**: returns a
  sale from an **earlier** shift. Both create a new record; the original sale is
  never changed or deleted.
- **Shift**: one cash drawer session, from opening cash to the closing count.
- **Lot**: a batch of a product from one delivery, with its own expiry date.
- **Audit log**: a tamper-evident record of every important action (who, when,
  and who approved).
