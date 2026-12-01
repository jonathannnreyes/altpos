# 6. Shifts and cash

**Who:** everyone can open a shift, record cash in and close their own shift.
Only managers and owners can record **cash out** or close someone else's shift.

A **shift** is one session of the cash drawer, from counting the opening
change fund to counting the drawer at the end. Only one shift can be open at a
time. Every sale, void, refund and cash movement belongs to the open shift.

## Opening a shift

1. Count the change fund in the drawer.
2. On Checkout or **Shifts**, enter it as **Opening cash (₱)**.
3. Press **Open shift**.

## During the shift

Go to **Shifts** to see the running totals:

- Opening float, cash sales, cash voids and refunds, cash in and out, and the
  **Expected drawer**.
- Gross sales, discounts (Senior, PWD, other), net sales, VATable / VAT /
  VAT-exempt / zero-rated sales.
- Totals for each payment method.
- Number and amount of sales, voids and refunds.
- The first and last document numbers of the shift.

### Cash in and cash out

Every time cash goes into or out of the drawer without a sale, record it with
a reason. Otherwise the closing count won't match.

Enter the **Amount** and a **Reason** (at least 3 characters), then press:

- **Record cash in:** e.g. extra change fund added.
- **Cash out (manager):** e.g. paying a delivery, or moving cash to the safe.
  This button only appears for managers and owners.

A message confirms each one, and the amounts above update.

## X reading

**Save X reading** stores a snapshot of the shift's totals at that moment. You
can save as many as you need, e.g. at a cashier change or before closing. It
doesn't close anything.

> AltPOS doesn't make **Z readings** yet. The BIR rules for Z readings at this
> store still have to be confirmed. Don't present an X reading as an official
> BIR reading.

## Closing a shift

1. Finish or cancel any held sales.
2. Save an X reading if you keep one.
3. Count all the cash in the drawer.
4. Enter it as **Counted cash (₱)** and press **Close shift**.

AltPOS compares the count with the **Expected cash**:

```
Expected cash = opening cash + cash sales − cash voids/refunds + cash in − cash out
Variance      = counted cash − expected cash
```

- **Variance 0:** the drawer balances.
- **Negative variance:** the drawer is **short**. Check for unrecorded cash-outs
  or wrong change.
- **Positive variance:** the drawer is **over**. Check for unrecorded cash-ins.

A closed shift can't be reopened or edited. The next shift starts with a new
opening count.

## Related reports

Reports → Cash and shifts has:

- **Shift and cash count summary:** every shift's opening, sales, expected
  and counted cash, and variance.
- **Cash in and cash out:** every movement, with its reason and approver.

See also **Payment methods** under Sales.
