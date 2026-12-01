# 11. Purchasing and suppliers

**Who:** managers and owners. Go to **Purchases**.

Purchases is where stock comes **in** from suppliers. You order with a
**purchase order (PO)**, receive deliveries against it (all at once or in
parts), cancel what never comes, and return what's wrong. **Only what you
receive goes into inventory.**

```
Draft ──Mark as ordered──▶ Ordered ──Receive──▶ Partly received ──Receive──▶ Received
  │                           │                        │
  └─ Delete draft             └─ Cancel order          └─ Cancel the rest ──▶ Received (closed short)
```

## Suppliers

Open the **Suppliers** tab.

1. Press **Add supplier**.
2. Enter the **Supplier name** (required). Contact person, phone, email,
   address, TIN, payment terms and notes are optional.
3. Press **Save changes**.

Suppliers can't be deleted. Untick **Active** to hide one from new orders; its
past orders stay. To load many suppliers at once, use **Import / export** (see
[Importing and exporting](12-importing-and-exporting.md)).

## Making a purchase order

1. On the **Purchase orders** tab, press **New purchase order**.
2. Choose the **Supplier**. **Order date** defaults to today; **Expected** is
   optional.
3. Add the items:
   - **Scan** each barcode, or type part of a name or SKU and press **Enter**.
     Scanning the same item again adds one more.
   - Or press **Add low-stock items** to add everything at or below its reorder
     level, with a suggested quantity.
4. Type the **Qty** and **Unit cost** for each line. **Enter** moves to the
   next box. The cost starts at the product's last cost.
5. Press **Save draft** to finish later, or **Mark as ordered** when you send
   the order to the supplier.

A draft can still be changed or deleted. Once ordered, the items are fixed. If
the order is wrong, cancel it and make a new one.

**Print / PDF** on an order prints it to give or send to the supplier.

## Receiving a delivery

When the goods arrive:

1. Open the order and press **Receive delivery**.
2. Type the supplier's **DR / invoice no.**
3. Each line starts at the quantity still to come. Change it to what
   **actually** arrived. Leave a line blank if that item didn't come.
4. Check the **Unit cost** against the invoice; change it if the price changed.
5. For perishables, enter the **Lot no.** and **Expiry**.
6. Press **Receive into stock**.

Stock goes up at once, each line becomes a lot (oldest expiry is sold first),
and the product's cost is updated. The order becomes **Partly received** until
everything has come, then **Received**. You can't receive more than was
ordered; if the supplier sends extra, record it as a separate delivery (below).

### A delivery without a purchase order

For goods that simply arrive (a walk-in supplier, a top-up from the market),
press **Receive a delivery** on the Purchase orders tab. Pick the supplier,
scan the items, enter quantities, costs, lots and expiries, and press **Receive
into stock**. AltPOS keeps it as a received purchase order, so every delivery
is in one place.

## Cancelling

- **Nothing received yet:** open the order, press **Cancel order** and give a
  reason. The order becomes **Cancelled**.
- **Part received, the rest won't come:** press **Cancel the rest**. What
  arrived stays in stock; the order is closed as **Received**, and the lines
  show what was cancelled.

## Returning to the supplier

For damaged, expired or wrong items from a delivery:

1. Open the order and press **Return to supplier**.
2. Enter a **Reason**.
3. Type the quantity to return next to each item. You can only return what is
   still in stock from that delivery.
4. Press **Return items**.

The quantity leaves inventory at once, at the cost it was received at, and the
order shows the return (**RS-…**) in its history. Get a credit memo or
replacement from the supplier; if they replace the goods, receive them as a new
delivery.

## Document numbers

| Number      | Means                                |
| ----------- | ------------------------------------ |
| `PO-000001` | Purchase order                       |
| `GR-000001` | Goods receipt: one delivery received |
| `RS-000001` | Return to supplier                   |

Receipts and returns can't be edited or deleted, and every step is in the audit
log with who did it.

## Related reports

Under **Reports → Purchasing**: **Purchases by supplier**, **Open purchase
orders** (what's still coming, and how late) and **Returns to supplier**. The
**Stock received** report shows the PO, receipt number and supplier for each
delivery. See [Reports](07-reports.md#purchasing).
