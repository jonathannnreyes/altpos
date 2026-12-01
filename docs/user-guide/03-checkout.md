# 3. Checkout

**Who:** everyone. Some actions need a manager's approval when a cashier is
signed in.

Checkout is where you sell. A shift must be open first; if none is, the screen
asks for the opening cash. See [Shifts and cash](06-shifts-and-cash.md).

## Adding items

- **Scan** the barcode. The item is added with quantity 1; scanning it again
  adds one more.
- **Search:** type part of the name, SKU or barcode in the scan box (F2), then
  pick the item. You can also browse by **category chips**.
- **Items sold by weight or volume** (kg, g, L, mL) ask for the quantity, e.g.
  `0.5` for half a kilo. Other items need whole numbers.

Prices come from the product list and already include VAT. The cart shows the
subtotal, any discount, the amount due and "VAT included".

### Stock warnings

- **Only N in stock:** you can still sell; stock goes below zero until the next
  delivery is received. Tell a manager so the count can be checked.
- **N expired in stock; verify batch before sale:** that product has lots past
  their expiry date. Check the item in the customer's hand before selling it.

## Changing quantities and removing items

1. Select a line by clicking it, or with the arrow keys.
2. Use **+ / −**, or **F4** to type a quantity.
3. To remove a line, press **Del** or click **Remove**.
4. To clear the whole cart, use **Cancel sale**.

Removing or reducing an item that was already scanned is recorded in the audit
log. A cashier needs a manager to approve it:

1. A **Manager approval needed** window opens.
2. The manager picks their name and enters their PIN.

## Discounts (F6)

Each sale can have **one** discount. Senior/PWD discounts can't be combined
with promos.

| Type        | What to enter                                                                           | What AltPOS does                                                                                                                                              |
| ----------- | --------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Senior**  | Customer's full name, OSCA ID no., TIN (optional), "Purchase booklet checked" if needed | Applies only to eligible products. "20% + VAT-exempt" items: VAT is removed, then 20% off. "Basic necessity" items: the special rate, up to the cap per sale. |
| **PWD**     | Customer's full name, PWD ID no., TIN (optional)                                        | Same rules as Senior                                                                                                                                          |
| **Percent** | e.g. `10` or `12.5`                                                                     | Takes that percentage off every line                                                                                                                          |
| **Amount**  | e.g. `50`                                                                               | Takes that amount off the whole sale. Items keep their prices; the discount shows once in the totals. It can't be more than the sale.                         |

- **Check the ID** before applying a Senior or PWD discount.
- Which products qualify, and how, is set on each product. See
  [Products](04-products.md#senior--pwd-discount).
- The basic-necessities cap applies **per sale**. AltPOS doesn't yet track the
  weekly limit per customer, so check and update the purchase booklet by hand.
- **Cashiers** need a manager's approval for every discount. The approval
  covers exactly that discount on exactly those items. If the cart changes, ask
  again.
- A discount can't bring the amount due to ₱0.00. AltPOS refuses a sale with
  nothing to pay.
- Discount rates and caps are set by the owner in Settings and are **still to be
  confirmed** with the accountant/BIR.

## Taking payment (F12)

1. Press **Charge (F12)** and choose the method: **Cash**, **GCash** or
   **Maya**. Each sale is paid with one method.
2. Enter the payment details:
   - **Cash:** type the amount received, or use a quick button (₱100, ₱200,
     ₱500, ₱1,000). Leave it blank if the customer paid the exact amount.
     AltPOS shows the change before you confirm.
   - **GCash / Maya:** type the **reference number** from the customer's
     confirmation screen (6–40 letters or digits).
3. Press **Complete sale**. The screen shows **Payment complete** and the
   **change due** in large numbers.
4. If the owner turned it on, the cash drawer opens by itself after a cash
   sale.

## Receipts

On the payment-complete screen:

- **Print receipt** prints it straight away.
- **Preview receipt** shows exactly what will print, at the paper width set up
  for your printer. Press **Print** from there.
- Press **Enter** or **New sale** for the next customer.

If printing fails (printer off, out of paper), the sale is **still saved**.
Fix the printer, then reprint from Recent sales. A copy printed after an
earlier successful print is marked **REPRINT**.

## Holding and recalling sales

- **Hold (F8):** parks the current cart so you can serve the next customer. You
  can add a label such as "Ate in blue shirt".
- **Recall (F9):** shows held carts. Pick one to load it back. Prices are
  checked again when you charge.

Held carts aren't sales: they don't affect stock or totals until paid. Clear
them before closing the shift.

## Recent sales (F7)

F7 lists recent sales, voids and refunds from all shifts, newest first. Each
row shows the document number, the first items, time, cashier, payment method
and total.

**View** (or click the row) opens the sale's full details:

- **Items** with quantity × price, line discounts and net amounts.
- **Totals:** gross, discount, SC/PWD VAT exemption, VATable sales, VAT,
  VAT-exempt and zero-rated sales, and **Total due**.
- **Payment:** method and reference number, **Amount paid**, **Amount
  tendered** and **Change**.
- **Discount:** type, rate, customer name, ID no., TIN and who approved it.
- **History:** when it was posted, discounted, printed or reprinted, and voided
  or refunded, with who did it and who approved.
- Links between a sale and its void or refund.

From the list or the detail view you can also:

- **Preview / print** the receipt again.
- **Void** a sale from the **current shift**: give a reason. Stock comes back,
  and a **VD-** record is created. Return the money to the customer.
- **Refund** a sale from an **earlier shift**: give a reason. Stock comes back,
  and an **RF-** record is created on today's shift. Refund the customer using
  the original payment method.

Cashiers need a manager's approval to void or refund. A sale can be voided or
refunded only once, and only as a whole. The original sale is never changed.

## Tips

- If the scan box lost focus, press **F2**.
- If an item won't scan, search by name, then ask a manager to add the
  barcode to the product.
- If a total looks wrong, check the discount and the quantities before
  charging. After payment, the only fix is a void or refund.
