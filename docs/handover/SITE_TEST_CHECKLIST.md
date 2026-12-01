# On-site test checklist

Run these at the counter on the store's own PC, printer and cash drawer. Do them
on a quiet day or before opening, and use real products and real cash. Write
**Pass** or **Fail** in each Result cell. If a step fails, write what happened
under "Problems found" at the end and keep the printout or a photo.

**PC / printer model / drawer model:** __________________________________

You need an **owner** or **manager** account for most steps, and a **cashier**
account for the approval tests.

## 1. Printer and cash drawer

Go to **Settings → Receipt printer**.

| #    | Step                                                                                | Expected                                                               | Result | Initials / date |
| ---- | ----------------------------------------------------------------------------------- | ---------------------------------------------------------------------- | ------ | --------------- |
| 1.1  | Press **Refresh printers**                                                          | The store's receipt printer appears in the list                        |        |                 |
| 1.2  | Select it, then set **Paper width** to the real roll (58 mm or 80 mm)               | Setting saves                                                          |        |                 |
| 1.3  | Press **Print test**                                                                | Test page prints; text fits the paper with no wrapped or cut-off lines |        |                 |
| 1.4  | Check the end of the test page                                                      | Paper is cut (or easy to tear off if the printer has no cutter)        |        |                 |
| 1.5  | Press **Test drawer**                                                               | Cash drawer opens                                                      |        |                 |
| 1.6  | Turn on **Automatically kick drawer after cash sales**; make a small cash sale      | Drawer opens when the sale completes                                   |        |                 |
| 1.7  | On the payment screen, press **Print receipt**                                      | Receipt prints                                                         |        |                 |
| 1.7a | Make another sale; press **Preview receipt**, then **Print** from the preview       | Printout matches the preview line for line; nothing cut off            |        |                 |
| 1.8  | Make a GCash or Maya sale and print it                                              | Receipt prints; drawer does **not** open                               |        |                 |
| 1.9  | Print the sale from 1.7 again from **Recent sales**                                 | Second printout is marked **REPRINT**                                  |        |                 |
| 1.10 | Check one printout: store name, TIN, address, VAT status, document no., totals, VAT | All are correct and readable                                           |        |                 |
| 1.11 | Turn the printer **off**, make a cash sale, then press **Print receipt**            | Sale still saves; error messages say the drawer and the receipt failed |        |                 |
| 1.12 | Turn the printer back on; print that sale from **Recent sales**                     | It prints, **without** REPRINT (the first attempt never printed)       |        |                 |
| 1.13 | Repeat 1.11 with the **paper out**, then with the **USB cable unplugged**           | Same as 1.11: the sale saves and an error is shown; nothing freezes    |        |                 |

## 2. Inventory

Go to **Inventory**. Pick one product you can physically count, and one
perishable product with lot and expiry dates.

| #   | Step                                                                                    | Expected                                                                        | Result | Initials / date |
| --- | --------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------- | ------ | --------------- |
| 2.1 | **Receive stock** for a real delivery, entering cost, lot number and expiry             | On-hand goes up by the quantity received; the delivery shows in stock movements |        |                 |
| 2.2 | Count the product on the shelf; **Adjust stock count** with the real count and a reason | On-hand now equals the shelf count; the difference shows in stock movements     |        |                 |
| 2.3 | Do a count on a product with **two or more lots**, lower than the system shows          | Oldest-expiring lots are reduced first                                          |        |                 |
| 2.4 | Sell a product until stock is below zero, then receive a delivery for it                | Selling below zero shows a warning; on-hand is correct after receiving          |        |                 |
| 2.5 | Receive a lot with an expiry date already past, then scan that product at checkout      | Expiring lots list shows it as **Expired**; checkout warns about expired stock  |        |                 |
| 2.6 | Go to **Settings → About & system → Run health check**                                  | Inventory ledger says **Balances match**                                        |        |                 |

Does AltPOS match how the store really receives deliveries and does counts
(who does it, how often, how expired goods are handled)? Notes:

---

## 3. Shifts, voids and refunds

Count the physical drawer at each step marked 💵 and compare it with
**Shifts → Expected drawer**. Write down both amounts.

| #    | Step                                                                    | Expected                                                                                        | Result | Initials / date |
| ---- | ----------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------- | ------ | --------------- |
| 3.1  | **Open shift** with the real opening float 💵                           | Expected drawer = opening float                                                                 |        |                 |
| 3.2  | Cash sale with change 💵                                                | Expected drawer goes up by the sale total (not the cash handed over)                            |        |                 |
| 3.3  | GCash sale with a reference no. 💵                                      | Drawer unchanged; GCash total goes up by the sale (one payment method per sale on screen)       |        |                 |
| 3.4  | As a **cashier**, void the sale from 3.2; a manager enters their PIN 💵 | Void is approved, a VD- number is issued, stock comes back, and the drawer drops by that amount |        |                 |
| 3.5  | Try the same void again                                                 | Refused: already voided                                                                         |        |                 |
| 3.6  | **Record cash in** 💵, then **Cash out (manager)** 💵                   | Expected drawer moves by each amount; a cashier can't do cash out                               |        |                 |
| 3.7  | Next shift or next day: refund a **cash** sale from an earlier shift 💵 | RF- number issued, stock comes back, drawer of the current shift drops by the refund            |        |                 |
| 3.8  | Refund an earlier **GCash/Maya** sale                                   | RF- number issued; drawer unchanged; e-wallet total for the shift goes down                     |        |                 |
| 3.9  | **Save X reading**                                                      | Totals, discounts, voids, refunds and first/last document numbers match what you did            |        |                 |
| 3.10 | **Close shift** with the counted cash 💵                                | Variance = counted − expected, and it matches the real difference                               |        |                 |
| 3.11 | Run the health check again                                              | All checks OK                                                                                   |        |                 |

Do the shift report and X reading show what the store's accountant needs? Notes:

---

## Problems found

| #   | Test step | What happened | Photo / printout kept? |
| --- | --------- | ------------- | ---------------------- |
|     |           |               |                        |
|     |           |               |                        |
|     |           |               |                        |
