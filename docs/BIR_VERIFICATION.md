# BIR / legal items to verify

AltPOS is built to _support_ BIR requirements for a CRM/POS system, but it has **not** been accredited, and nothing here is tax or legal advice. The developer wrote the items below from general knowledge. Regulations change, so confirm each one with the BIR Revenue District Office and an accountant before go-live, and record the source and date of each confirmation.

A fill-in version of these questions for the accountant/RDO is in [handover/ACCOUNTANT_QUESTIONS.md](handover/ACCOUNTANT_QUESTIONS.md).

Status legend: ☐ to verify · ☑ confirmed (add source and date)

## 1. Registration and accreditation

- ☐ Which registration applies to a single-terminal POS today (CAS/CRM-POS accreditation, Permit to Use, or the current acknowledgment-certificate process), and which identifiers must be stored and printed: MIN, machine serial no., PTU/acknowledgment no. and date, and accreditation no. and validity. AltPOS stores these under `bir.*` settings.
- ☐ Whether the software supplier's name, address, TIN, and accreditation details must print on every invoice.
- ☐ Whether self-developed or unaccredited software can be used during the application period, and under what conditions.

## 2. Invoices and receipts (EOPT Act)

- ☐ Under the Ease of Paying Taxes Act (RA 11976) and its implementing rules (e.g. RR 7-2024), confirm that the primary document for sales of goods is the **Sales Invoice**, and confirm the exact required title and wording.
- ☐ The mandatory invoice fields and their order: registered name, trade name, address, TIN plus branch code, VAT/NON-VAT status, serial number, date, buyer name/TIN/address (and when they are required), VAT breakdown, and the "THIS DOCUMENT IS NOT VALID FOR CLAIM OF INPUT TAX" type wording, if still applicable.
- ☐ The serial number format and length, whether series per terminal and per document type are allowed (AltPOS uses `SI-00000001`, `VD-…`, `RF-…`), and the rule when a series is exhausted.
- ☐ The threshold above which buyer details must be captured.
- ☐ The required void and refund documents, and whether they need their own series.
- ☐ Whether reprints must be marked "REPRINT" and logged.

## 3. VAT

- ☐ The VAT rate (12%) and that shelf prices are VAT-inclusive. VAT is computed as `price × 12/112` per line and rounded half away from zero to the centavo. **Confirm whether rounding should be per line or per invoice total.**
- ☐ Which grocery items are VAT-exempt (e.g. unprocessed agricultural and marine products) versus zero-rated. Product master data must be set correctly by the owner.
- ☐ For a non-VAT (percentage tax) registrant: required invoice wording, and that no VAT is shown.

## 4. Senior Citizen and PWD discounts

This item matters most for groceries and must be resolved before Phase 4 is finalized.

- ☐ General rule: 20% discount plus VAT exemption (RA 9994 for senior citizens, RA 10754 for PWDs) on qualified purchases for their exclusive use. Confirm the computation order: remove VAT first, then take 20% of the VAT-exclusive amount.
- ☐ **Groceries / basic necessities and prime commodities:** a separate, smaller special discount applies (historically 5% with a weekly purchase cap, and the cap was revised under a 2024 DTI–DA joint administrative order). Confirm the current percentage, the weekly cap, which items qualify, whether it is VAT-exempt, and how the weekly cap should be tracked per ID (purchase booklet).
- ☐ Required customer fields on the invoice: name, OSCA/PWD ID no., TIN (if any), and signature line.
- ☐ Whether SC/PWD discounts can combine with store promos (generally the customer gets the higher one, not both).
- ☐ How SC/PWD sales must appear in X/Z readings and in the separate sales book or report.

## 5. X-reading and Z-reading

- ☐ The required fields: beginning and ending invoice numbers; gross sales; VATable sales; VAT amount; VAT-exempt and zero-rated sales; SC/PWD/other discounts; voids and refunds (count and amount); returns; net sales; cash, GCash, Maya, and card totals; cash in/out; beginning and ending grand total (accumulated sales); Z counter; and reset counter.
- ☐ Whether a Z-reading is mandatory once per business day (even with zero sales), and the rule for a day with no Z (e.g. forced at next open).
- ☐ Grand-total behaviour: it must never reset. Confirm whether a "reset counter" is still required.

## 6. Electronic journal and audit trail

- ☐ The required e-journal content and format, retention period (commonly 10 years for books and records — confirm), and export format (CSV vs. a specific layout).
- ☐ Whether the audit log must be exportable on demand during audit, and in which format.
- ☐ The backup obligations, and whether the backup location must be reported.

## 7. Operational

- ☐ Training mode: whether it is required or allowed, and how its receipts must be marked.
- ☐ Whether e-wallet payments (GCash/Maya) need the reference number printed on the invoice.
- ☐ Whether Electronic Invoicing System (EIS) / e-receipt transmission applies to this taxpayer class now or later.

---

_When an item is confirmed, update the relevant setting or validation in code and note the commit here._

## 8. AltPOS features awaiting external sign-off

- Confirm the Windows ESC/POS printout's complete field set and approved invoice title before enabling it for customer tax invoices. Printer output is currently a configurable operational document and is not represented as BIR-accredited.
- Confirm whether Z readings are required per business day or terminal, how no-sale days and missed closes are handled, what counters/reset fields must show, and which event resets any reporting period. AltPOS currently supports shift close and X snapshots; Z-reading generation is intentionally not enabled pending this decision.
- Confirm e-journal export columns, date convention, retention, and treatment of void/refund transactions. Current journal CSV is an operational export.
- Confirm SC/PWD rules, VAT classification, void/refund treatment and valuation policy before relying on AltPOS totals for filing or inventory valuation.
- Confirm the basic-necessities discount workflow before enabling it: AltPOS currently applies the editable cap per sale and asks the cashier to confirm the purchase booklet, but it does not accumulate purchases weekly by customer ID. Implement weekly tracking if the accountant/BIR confirms it is required.
- Confirm the store's required backup frequency, off-device location, retention and recovery procedure. In-app backups are database snapshots and do not replace an approved records-retention process.

## 9. Source review recorded 2026-11-29 (not store approval)

The following is a desk review of published BIR material only. It does not
confirm that AltPOS, this store's taxpayer category, or its configuration is
approved for tax invoicing. The owner must obtain store-specific direction from
the RDO/accountant and record the person's name, date, and written source here.

- **RR 7-2024:** the BIR's published regulation distinguishes VAT invoices
  from Non-VAT invoices and sets invoice content and treatment. The print path
  now chooses a VAT or Non-VAT heading from the invoice-profile snapshot saved
  with the sale. Confirm exact
  title, field set, terminology and the store's invoice series before use.
  Source: [BIR RR 7-2024](https://bir-cdn.bir.gov.ph/BIR/pdf/RR%20No.%207-%202024.pdf).
- **RR 6-2026 / RMC 112-2026:** the BIR says creditable withholding tax, when
  applicable, is shown separately; its release says newly printed invoices
  must contain the phrase "Less: Withholding Tax". The current printout includes
  that phrase, but AltPOS has no withholding-tax amount/workflow. Do not use it
  for a transaction requiring withholding until the amount, calculation,
  payment settlement, journal and invoice presentation are implemented and
  verified for this store. Sources: [BIR RR 6-2026 media release](https://bir-cdn.bir.gov.ph/BIR/pdf/PR114OCT1026.pdf),
  [BIR 2026 RMC index (RMC 112-2026)](https://www.bir.gov.ph/2026-Revenue-Memorandum-Circulars?label=2026&to=2026-Revenue-Memorandum-Circulars&type=PAGE).
- **Reprint marking:** the source list above does not establish the store's
  approved reprint workflow. AltPOS marks subsequent successful prints
  "REPRINT" and audits print requests/results; verify applicable BIR rules,
  paper handling and the approved invoice copy process with the RDO.
- **No store-specific confirmation is recorded yet.** Open questions in this
  document remain open even where a regulation or official summary is linked.
