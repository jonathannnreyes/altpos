# 10. Troubleshooting and FAQ

## Signing in

**"Locked" next to my name.** Too many wrong PINs. Wait a few minutes (5 by
default), or ask a manager to **Unlock** your account or reset your PIN.

**The owner forgot their PIN.** On the sign-in screen, choose **Forgot your
PIN?**, enter the recovery code, and set a new PIN. Save the new recovery code
AltPOS shows. If the code is lost too, another owner can reset the PIN. If
there's no other owner, the account can't be recovered. Keep the code safe.

**The screen locked by itself.** That's auto-lock. Sign in again; nothing is
lost, and the shift stays open.

## Checkout

**"Open a shift before selling."** Count the change fund and open a shift. See
[Shifts and cash](06-shifts-and-cash.md#opening-a-shift).

**An item won't scan.** The barcode isn't on any product. Search by name and
sell it; a manager can add the barcode under **Products**.

**"Only N in stock" or stock below zero.** You can still sell. A delivery
probably wasn't recorded, or the count is off. A manager should receive the
stock or do a stock count.

**"This discount needs a manager's approval."** Cashiers need a manager's PIN
for every discount. If you changed the cart after approval, ask again.

**"The amount due must be more than ₱0.00."** The discount covers the whole
sale. Reduce it. Giveaways should be recorded as a stock count adjustment,
not as a sale.

**"Enter the GCash reference number."** Type the 6–40 letters or digits from
the customer's confirmation screen.

**I charged the wrong amount.** You can't edit a finished sale.

- Same shift: **void** it (F7) and ring it up again.
- Earlier shift: **refund** it.

**"Only sales from the current shift can be voided."** Use **Refund** for
sales from an earlier shift.

**"… was already voided or refunded."** Each sale can be reversed once. Open
it with F7 → **View** to see what happened, and when.

## Printing

**Nothing prints.**

1. Check that the printer is on, has paper, and is connected.
2. In **Settings → Receipt printer**, press **Refresh printers**, select it
   again and press **Print test**.
3. If Windows doesn't list the printer, reinstall its driver.

The sale is saved either way; reprint it from F7.

**Receipt text is cut off or wraps strangely.** The paper width setting doesn't
match the roll. Set **58 mm** or **80 mm** correctly. Compare with **Preview
receipt**.

**The drawer doesn't open.** It opens only after **cash** sales, only if
**Automatically kick drawer** is on, and only if the drawer is plugged into the
printer. Try **Test drawer**.

**The receipt says REPRINT.** That copy was printed after an earlier successful
print. This is expected.

## Shifts

**The drawer is short or over at closing.** Check for:

- cash taken out or added without **Cash out** / **Cash in**;
- wrong change;
- a cash sale that should have been GCash, or the other way round (F7 →
  View shows each sale's method).

The **Shift and cash count summary** and **Cash in and cash out** reports help.

**There's no Cash out button.** Only managers and owners see it. Ask one to
sign in and record it.

## Reports

**A report is empty.** Check the dates. Sales reports use the Manila business
date. Try **This month**.

**The CSV opens with odd characters.** Open it with Excel: double-click the
file, or use **Data → From Text/CSV** and choose UTF-8.

**Totals differ from my notebook.** Remember that voids and refunds count on
the day they were made, and that net sales are after discounts and SC/PWD VAT
exemption.

## License

**A red strip says AltPOS is read-only.** The trial ended, the license ended,
or the key is for another PC. Reports and backups still work, and an open shift
can still be closed. The owner sends the **Machine ID** from **Settings →
License** to the AltPOS supplier and enters the new key. See
[License](09-settings-printing-backups.md#license).

**"This key is for another PC."** The key was made for a different Machine ID.
Check you sent the Machine ID from this PC, or ask for a new key.

**"This key expired on …"** Ask your supplier for a renewal key.

**"… isn't a valid AltPOS license key."** Part of the key is missing. Copy the
whole key again, from `ALTPOS1-` to the end.

## Purchasing and importing

**"Only N still to receive on this order."** The supplier sent more than
ordered. Receive what was ordered, then record the extra with **Receive a
delivery**.

**I can't change a purchase order.** Only drafts can be changed. Cancel the
order (or the rest of it) and make a new one.

**I can't return an item.** Only stock still on hand from that delivery can go
back. If some was already sold, return the rest.

**The import preview shows problems.** Fix those rows in Excel (the row numbers
match), save and choose the file again. Nothing is imported until every row is
fine.

**Barcodes look like 4.80001E+12 after editing in Excel.** Excel turned them
into numbers. Format the column as **Text** and type them again, or start from
an AltPOS export, where those columns are already text.

## Data and backups

**Health check says "Problem detected".** Stop selling if you can, make a
backup, and contact whoever supports AltPOS. Don't restore anything until
someone has looked.

**We moved to a new PC.** Install AltPOS on the new PC. Copy the latest backup
into `%APPDATA%\AltPOS\backups\` on the new PC, then **Restore** it as owner.
Then send the new PC's Machine ID to your supplier for a license key.

**We used to run "BitPOS".** That's AltPOS's old name. The first time AltPOS
starts, it copies BitPOS's data and backups across by itself, after making a
safety backup. The old BitPOS folder is left untouched.
