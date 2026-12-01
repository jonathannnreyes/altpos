# 2. Daily workflow

This is how a normal business day runs in AltPOS, and what to do each week and
month. Each step links to the detailed guide.

## The business day at a glance

![The business day at a glance: sign in, open a shift, sell, handle returns, deliveries and cash during the day, then save an X reading, close the shift, check reports and back up](images/daily-flow.svg)

## 1. Opening the store

1. **Sign in** with your PIN.
2. If no shift is open, Checkout asks you to **Open shift**.
3. **Count the change fund** in the drawer.
4. Enter that amount as **Opening cash** and press **Open shift**.
   → [Opening a shift](06-shifts-and-cash.md#opening-a-shift)

Only one shift can be open at a time. Sales can't start until a shift is open.

## 2. Selling

For each customer:

1. **Scan** the items, or search by name or SKU.
2. Change **quantities** if needed: F4, or + and −.
3. Apply a **discount** if the customer is a senior citizen, a PWD, or on a
   promo (F6). Cashiers need a manager's PIN for any discount.
4. Press **Charge (F12)**, choose **Cash**, **GCash** or **Maya**, and enter
   the cash received or the e-wallet reference number.
5. **Complete sale.** Give the change shown on screen.
6. **Print receipt**, or **Preview receipt** first. Press **Enter** for the
   next customer.
   → [Checkout](03-checkout.md)

If the customer steps away, **Hold (F8)** the sale and **Recall (F9)** it later.

## 3. During the day

| Situation                                         | What to do                                                                                  |
| ------------------------------------------------- | ------------------------------------------------------------------------------------------- |
| Wrong item rung up, customer cancels (same shift) | F7 → find the sale → **Void** (needs a reason; cashiers need approval)                      |
| Customer returns goods from an earlier day        | F7 → find the sale → **Refund** (whole sale, reason, approval)                              |
| Customer asks for a reprint                       | F7 → **Preview receipt** → **Print** (it prints marked **REPRINT**)                         |
| Delivery arrives                                  | Inventory → **Receive stock** (manager) → [Receiving](05-inventory.md#receiving-a-delivery) |
| Change fund topped up                             | Shifts → **Record cash in**                                                                 |
| Cash taken out (e.g. paying a supplier)           | Shifts → **Cash out (manager)**                                                             |
| Cashier changes                                   | **Ctrl+L** to lock; the next person signs in. The shift stays open.                         |
| Something looks wrong                             | Settings → About & system → **Run health check**                                            |

## 4. Closing the day

1. Finish or cancel any **held** sales (F9 shows them).
2. **Shifts → Save X reading**, a snapshot of the shift's totals.
3. **Count the cash** in the drawer.
4. Enter it as **Counted cash** and press **Close shift**. AltPOS shows the
   **variance**: counted minus expected. Investigate any shortage.
   → [Closing a shift](06-shifts-and-cash.md#closing-a-shift)
5. Manager: **Reports → Daily sales summary** and **Shift and cash count
   summary** for the day. Download or print them if you keep paper records.
6. Manager: **Settings → Database backups → Create backup**, then copy the
   backup off the PC (USB drive or cloud folder).
   → [Backups](09-settings-printing-backups.md#backups)

## Weekly routine (manager)

- **Reorder list** and **Expired and expiring lots** reports: order stock and
  pull expiring items from the shelf.
- **Voids and refunds** and **Discounts given** reports: check that every
  reason makes sense.
- Count a few fast-moving products and correct them with
  [Adjust stock count](05-inventory.md#stock-counts).
- Copy the latest backups off the PC.

## Monthly routine (manager and owner)

- Run **Sales by product**, **Sales by category**, **Estimated margin by
  product**, **Payment methods** and **VAT summary** for last month (use the
  **Last month** button) and send the CSVs to your accountant.
- **Stock movement summary**, **Stock adjustments** and **Inventory
  valuation** for stock control.
- A full stock count of every product.
- **Slow-moving and non-moving items**: decide what to stop ordering or put on
  promo.
- Owner: **Reports → Audit trail → Verify audit chain**, and practise a
  restore with the [backup drill](../handover/BACKUP_RESTORE_DRILL.md) every few
  months.

## How the records fit together

![How the records fit together: sales and voids change shift totals and stock, deliveries and counts change stock, and everything is audited and reported](images/records-flow.svg)

Posted sales, voids, refunds, payments, stock movements, cash movements and
readings can't be edited or deleted. Mistakes are corrected with a new record,
so the history always adds up.
