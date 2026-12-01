# Questions for the accountant and BIR office

| Store | TIN / branch | Answered by (name, role) | Date |
| ----- | ------------ | ------------------------ | ---- |
|       |              |                          |      |

AltPOS is a point-of-sale program for this store. It is **not BIR-accredited**,
and its printouts are not yet approved as tax invoices. We need your answers
before the store relies on it. For each question, write the answer, where it
comes from (a regulation, a BIR letter, or the name of the person at the RDO),
and the date.

The _In AltPOS_ line says what your answer will change in the program. You don't
need to fill it in.

---

## A. Registration

**A1.** What must this store register for before using this POS? For example: a
Permit to Use, an acknowledgment certificate, or CAS/CRM-POS accreditation. Can
the store use it while the application is pending?

- Answer: ______________________________________________
- Source / date: _______________________________________
- _In AltPOS:_ fills the BIR identity fields in Settings (MIN, serial no., PTU
  no. and date, accreditation no. and date).

**A2.** Must the software supplier's name, address, TIN and accreditation number
print on every invoice?

- Answer: ______________________________________________
- Source / date: _______________________________________
- _In AltPOS:_ supplier fields in Settings, and whether they print.

## B. Invoices

**B1.** What exact title must the printed document have? For example "SALES
INVOICE", and the wording for VAT vs. non-VAT stores.

- Answer: ______________________________________________
- Source / date: _______________________________________
- _In AltPOS:_ the receipt heading.

**B2.** Which fields must the invoice show, and in what order? (Registered name,
trade name, address, TIN with branch code, VAT status, serial no., date, buyer
details, VAT breakdown, and any required footer wording.)

- Answer: ______________________________________________
- Source / date: _______________________________________
- _In AltPOS:_ the receipt layout.

**B3.** AltPOS numbers sales `SI-00000001`, voids `VD-00000001` and refunds
`RF-00000001`, each as its own series with no gaps. Is that acceptable? What
happens when a series runs out?

- Answer: ______________________________________________
- Source / date: _______________________________________
- _In AltPOS:_ document numbering.

**B4.** Above what amount must the buyer's name, TIN and address be recorded?

- Answer: ______________________________________________
- Source / date: _______________________________________
- _In AltPOS:_ would make buyer details required above that amount.

**B5.** What document is needed for a void (same shift) and for a refund (later
date)? Must reprints say "REPRINT"? (AltPOS marks them now.)

- Answer: ______________________________________________
- Source / date: _______________________________________
- _In AltPOS:_ void, refund and reprint printouts.

**B6.** Must the GCash/Maya reference number print on the invoice?

- Answer: ______________________________________________
- Source / date: _______________________________________

## C. VAT

**C1.** Is the store VAT-registered? Is the VAT rate 12%, with shelf prices
including VAT?

- Answer: ______________________________________________
- Source / date: _______________________________________
- _In AltPOS:_ "VAT registered" setting and the VAT rate setting.

**C2.** AltPOS works out VAT on each line (price × 12/112) and rounds each line to
the centavo. Should rounding instead be done once on the invoice total?

- Answer: ______________________________________________
- Source / date: _______________________________________
- _In AltPOS:_ how VAT is rounded.

**C3.** Which of the store's products are VAT-exempt (e.g. fresh produce, fish) or
zero-rated? A list or a rule is fine.

- Answer: ______________________________________________
- Source / date: _______________________________________
- _In AltPOS:_ the VAT type on each product.

## D. Senior citizen and PWD discounts

**D1.** For ordinary qualifying items: is it 20% off plus VAT exemption? Is the
order "remove VAT first, then take 20% of the VAT-exclusive price"?

- Answer: ______________________________________________
- Source / date: _______________________________________
- _In AltPOS:_ the SC/PWD discount rate setting and the calculation order.

**D2.** For **basic necessities and prime commodities** (groceries): what is the
current special discount rate, and what is the purchase cap? Which items
qualify? Is that discount also VAT-exempt?

- Rate: ____________ Cap: ____________ Per (week / month / purchase): ________
- Which items: _________________________________________
- VAT-exempt? Yes / No
- Source / date: _______________________________________
- _In AltPOS:_ the basic-necessities rate, cap and VAT-exempt settings, plus
  which products are marked as basic necessities.

**D3.** Does the store have to track the cap **per customer ID across the week**
(not just per sale)? Is the purchase booklet enough, or must the POS keep its
own running total?

- Answer: ______________________________________________
- Source / date: _______________________________________
- _In AltPOS:_ today the cap applies per sale only, and the cashier ticks
  "booklet checked". Weekly tracking by ID would be a **new feature**.

**D4.** Which customer details must the invoice show? (Name, OSCA/PWD ID no., TIN,
signature line?)

- Answer: ______________________________________________
- Source / date: _______________________________________

**D5.** If a promo is running, does the senior/PWD customer get the better of the
two, or can they be combined? (AltPOS currently allows one discount per sale.)

- Answer: ______________________________________________
- Source / date: _______________________________________

## E. Withholding tax

**E1.** Will the store sell to customers who withhold tax (e.g. companies or
government buying with a Form 2307)? If so, how should the withheld amount be
recorded and shown? New invoices print "Less: Withholding Tax", but AltPOS can't
record an amount yet.

- Answer: ______________________________________________
- Source / date: _______________________________________
- _In AltPOS:_ a **new feature** if needed. Until then, don't use AltPOS for
  those sales.

## F. X and Z readings

**F1.** Which fields must the X reading (end of shift) and the Z reading (end of
day) show?

- Answer: ______________________________________________
- Source / date: _______________________________________

**F2.** Is a Z reading required every business day, even with no sales? What
happens if a day is missed? Is a "reset counter" still required? (The running
grand total in AltPOS never resets.)

- Answer: ______________________________________________
- Source / date: _______________________________________
- _In AltPOS:_ the Z reading is **switched off** until these answers arrive.

## G. Exports, reports and records

**G1.** Which columns and format do you need in the sales journal export? Should
dates be the Philippine business date?

- Answer: ______________________________________________
- Source / date: _______________________________________

**G2.** How long must sales records, the journal and the audit log be kept (e.g.
10 years)? Must they be producible on demand during an audit, and in which
format?

- Answer: ______________________________________________
- Source / date: _______________________________________

**G3.** How should the margin and inventory value reports be calculated (e.g.
cost method)? Can the store rely on them for its books?

- Answer: ______________________________________________
- Source / date: _______________________________________

**G4.** Is the store required to keep backups in a particular way or place, or to
report where they are kept?

- Answer: ______________________________________________
- Source / date: _______________________________________

## H. Other

**H1.** Is a "training mode" required or allowed, and how must its printouts be
marked?

- Answer: ______________________________________________

**H2.** Does the Electronic Invoicing System (EIS) apply to this store now, or
from a known date?

- Answer: ______________________________________________
- Source / date: _______________________________________
