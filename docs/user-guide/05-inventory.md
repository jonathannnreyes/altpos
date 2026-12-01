# 5. Inventory

**Who:** managers and owners. Go to **Inventory**.

Stock goes **down** with each sale and comes back with voids and refunds. It
goes **up** when you receive a delivery, and is **corrected** with stock counts.
Every change is a line in the stock ledger that can't be edited.

## Receiving a delivery

> For a delivery with **many items**, use **Purchases** instead: scan the
> items into one delivery and receive them together, with the supplier and
> DR/invoice number. See [Purchasing and suppliers](11-purchasing-and-suppliers.md).
> When you first start with AltPOS, load your whole stock from Excel: see
> [Importing and exporting](12-importing-and-exporting.md).

To receive a single item here:

1. Under **Receive stock**, pick the product.
2. Enter the **Quantity received** and the **Unit cost** from the supplier's
   invoice.
3. For perishable goods, enter the **Lot / batch number** and **Expiry date**
   from the packaging.
4. Press **Record receiving**.

The product's stock goes up, and the delivery appears in the ledger and the
**Stock received** report.

- **One line per product per delivery.** If one delivery has two expiry dates,
  record it twice, once for each lot.
- If stock was below zero (items sold before the delivery was recorded),
  receiving brings it back up correctly.

## Stock counts

When the shelf count and AltPOS disagree:

1. Count the product physically.
2. Under **Adjust stock count**, pick the product and enter the **Physical
   quantity counted** (the real count, not the difference).
3. Enter a **Reason**, e.g. "Damaged", "Monthly count" or "Missing".
4. Press **Save count**.

AltPOS records the difference. If stock was lower than expected, it takes the
missing quantity from the **oldest-expiring lots first**. Counts appear in the
**Stock adjustments (shrinkage)** report with their value at cost.

Count a few fast movers every week and everything once a month. Do it before
opening or after closing, so sales don't change the numbers while you count.

## Alerts

- **Low stock:** products at or below their reorder level. Set the level on
  each product.
- **Expiring lots:** lots with stock left that expire within 30 days, including
  ones already **Expired**.

Pull expired items from the shelf, then record them with a stock count. For
example, count 0 for that lot's quantity, with reason "Expired".

## How stock is used

- Sales take stock from the lot that **expires first** (first-expiry,
  first-out).
- Voids and refunds put back exactly the lots the sale took.
- **Settings → About & system → Run health check** confirms that every
  product's and lot's balance matches its ledger (**Inventory ledger: Balances
  match**).

## Stock ledger

The ledger lists every movement:

| Movement      | Meaning                  |
| ------------- | ------------------------ |
| Opening stock | Starting stock           |
| Received      | A delivery               |
| Sale          | Stock sold               |
| Void return   | Stock back from a void   |
| Refund return | Stock back from a refund |
| Adjustment    | A stock count correction |

Each line shows the date, quantity, unit cost and who recorded it. Search by
product, movement or staff name.

## Related reports

Reports → Inventory has:

- **Inventory valuation**
- **Reorder list**
- **Expired and expiring lots**
- **Stock movement summary**
- **Stock adjustments**
- **Stock received**

See [Reports](07-reports.md#inventory).
