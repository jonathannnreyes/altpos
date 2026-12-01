# 7. Reports

**Who:** managers and owners. Go to **Reports**.

## Using a report

1. **Today** at the top shows net sales, number of sales, average sale,
   low-stock items and expiring lots.
2. Pick a report from the list on the left. It's grouped into **Sales**,
   **Profit**, **Tax**, **Inventory** and **Cash and shifts**.
3. Choose the dates with **From** and **To**, or use a button: **Today**,
   **Yesterday**, **Last 7 days**, **This month**, **Last month** or **This
   year**. Reports marked **As of now** show the current state and ignore the
   dates.
4. Press **View report** to see it on screen. A **TOTAL** row is shown where
   totals make sense. Notes under the table explain how figures are worked out.
5. Download or print it:
   - **Download CSV** saves a file such as
     `altpos-sales-daily-2026-11-01_to_2026-11-30.csv`. It opens in Excel or
     Google Sheets.
     - Amounts are in pesos (e.g. `1234.50`) and quantities in units (e.g.
       `1.500`).
     - Times are in Manila time.
     - Each download is recorded in the audit log.
   - **Print / Save as PDF** opens the Windows print dialog. To get a PDF file,
     choose **Microsoft Print to PDF**.

Dates are **business dates in Manila time**. Voids and refunds count on the day
they were made, not on the day of the original sale.

> Reports are operational figures. Margin, inventory value and tax figures use
> the costs and settings entered in AltPOS. Confirm definitions with your
> accountant before using them for filing or for your books.

## Sales

| Report                                  | Answers                                                           | Main columns                                                                                                                      |
| --------------------------------------- | ----------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------- |
| **Daily sales summary**                 | How much did we sell each day?                                    | Sales count, gross sales, discounts, SC/PWD VAT exemption, voids and refunds (count and amount), **net sales**, VAT, average sale |
| **Sales by hour**                       | When are we busiest? When do we need two cashiers?                | Hour, sales count, net sales, share of the day, average sale                                                                      |
| **Sales by product**                    | What sells best, and how much of each?                            | SKU, product, category, quantity sold, gross, discounts, net sales, share                                                         |
| **Sales by category**                   | Which departments bring in the money and the margin?              | Products sold, net sales, estimated cost, margin, margin %, share                                                                 |
| **Sales by cashier**                    | How is each cashier doing? Who gives the most discounts or voids? | Sales count and amount, discounts given, voids, refunds, net sales, average sale                                                  |
| **Payment methods**                     | How much came in as cash vs GCash vs Maya?                        | Per day: cash, GCash, Maya, other, total collected                                                                                |
| **Discounts given (SC/PWD and promos)** | Which sales were discounted, for whom, and who approved?          | Time, document, type, customer, ID no., TIN, gross, discount, VAT exemption, amount paid, approver, cashier, voided/refunded by   |
| **Voids and refunds**                   | What was cancelled or returned, and why?                          | Time, document, type, original document and date, amount, reason, processed by, approved by                                       |
| **Slow-moving and non-moving items**    | What is tying up money on the shelf?                              | Products with stock but **no sales in the period**: on hand, unit cost, value at cost, last sold                                  |

**Net sales** always means after discounts, SC/PWD VAT exemption, voids and
refunds. The net-sales totals of the daily, product, category, cashier, hourly,
payment and VAT reports all agree with each other for the same dates.

## Profit

| Report                          | Answers                                | Main columns                                                         |
| ------------------------------- | -------------------------------------- | -------------------------------------------------------------------- |
| **Estimated margin by product** | Which products make us the most money? | Quantity sold, net sales, estimated cost, estimated margin, margin % |

Cost comes from the **unit cost recorded at the time of each sale**. Keep unit
costs up to date on the product to get useful margins. Net sales include VAT;
ask your accountant how to treat VAT in margins.

## Tax

| Report          | Answers                                    | Main columns                                                                                     |
| --------------- | ------------------------------------------ | ------------------------------------------------------------------------------------------------ |
| **VAT summary** | What VAT and VAT-exempt sales did we make? | Per day: VATable sales, VAT, VAT-exempt sales, zero-rated sales, SC/PWD VAT exemption, net sales |

## Inventory

| Report                                    | Answers                                           | Main columns                                                                                              |
| ----------------------------------------- | ------------------------------------------------- | --------------------------------------------------------------------------------------------------------- |
| **Inventory valuation** (as of now)       | How much stock do we hold, at cost and at retail? | Category, product, on hand, unit cost, value at cost, shelf price, value at shelf price, potential margin |
| **Reorder list**                          | What do we need to order?                         | On hand, reorder level, below level by, sold in the period                                                |
| **Expired and expiring lots** (as of now) | What must come off the shelf, or be sold first?   | Expiry date, days left (negative = expired), product, lot, remaining, value at cost                       |
| **Stock movement summary**                | Where did the stock go?                           | Per product: opening, received, sold, returned, adjusted, closing                                         |
| **Stock adjustments (shrinkage)**         | How much stock was lost or found in counts?       | Time, product, lot, quantity change, unit cost, value change, reason, by                                  |
| **Stock received**                        | What deliveries came in, and what did they cost?  | Time, product, quantity, unit cost, total cost, lot, expiry, received by                                  |

In the stock movement summary, **closing = opening + received − sold +
returned + adjusted**. That matches the stock on hand, and the health check.

## Purchasing

| Report                               | Answers                                 | Main columns                                                                                |
| ------------------------------------ | --------------------------------------- | ------------------------------------------------------------------------------------------- |
| **Purchases by supplier**            | How much did we buy from each supplier? | Deliveries, received value, returned value, net purchases, open orders                      |
| **Open purchase orders** (as of now) | What's still coming, and what's late?   | PO no., supplier, status, order date, expected, days overdue, items and value still to come |
| **Returns to supplier**              | What did we send back, and why?         | Time, return no., PO no., supplier, product, quantity, unit cost, value, reason, by         |

**Stock received** (Inventory) also shows the supplier, PO no., receipt no. and
the supplier's DR/invoice no. for each delivery made through Purchases.

## Cash and shifts

| Report                           | Answers                                    | Main columns                                                                                                               |
| -------------------------------- | ------------------------------------------ | -------------------------------------------------------------------------------------------------------------------------- |
| **Shift and cash count summary** | Did each drawer balance?                   | Shift, opened/closed (time and by whom), opening cash, sales, net sales, expected cash, counted cash, **variance**, status |
| **Cash in and cash out**         | What cash was added or taken out, and why? | Time, shift, cash in, cash out, reason, by, approved by                                                                    |

## Journal and audit exports

Below the report list are two more exports. Both use the same dates as above.

- **Journal export:** one row per sale, void and refund, with document numbers,
  cashier, VAT breakdown and payments, amounts in **centavos**. This is the
  file your accountant may ask for.
- **Audit trail (owner):**
  - **Verify audit chain** checks that no audit entry was changed or removed.
  - **Export audit CSV** downloads every audit entry for the dates.

## Suggested routine

- **Daily:** Daily sales summary, Shift and cash count summary.
- **Weekly:** Reorder list, Expired and expiring lots, Voids and refunds,
  Discounts given, Sales by cashier.
- **Monthly** (use **Last month**): Sales by product, Sales by category,
  Estimated margin by product, Payment methods, VAT summary, Stock movement
  summary, Stock adjustments, Inventory valuation, Slow-moving items. Send the
  CSVs and the journal export to your accountant.
