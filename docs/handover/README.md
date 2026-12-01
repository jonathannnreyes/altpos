# AltPOS go-live handover pack

AltPOS is built, and its automated checks pass. Before the store relies on it,
a few things must be checked by people and hardware outside the software:

| Document                                           | Who uses it                      | What it closes                                            |
| -------------------------------------------------- | -------------------------------- | --------------------------------------------------------- |
| [ACCOUNTANT_QUESTIONS.md](ACCOUNTANT_QUESTIONS.md) | Owner, with accountant / BIR RDO | Invoice, VAT, discount, reading, export and records rules |
| [SITE_TEST_CHECKLIST.md](SITE_TEST_CHECKLIST.md)   | Owner or manager, at the counter | Printer, cash drawer, inventory and shift tests           |
| [BACKUP_RESTORE_DRILL.md](BACKUP_RESTORE_DRILL.md) | Owner                            | Proving a backup can be restored; off-device copies       |
| [INSTALLER_BUILD.md](INSTALLER_BUILD.md)           | Whoever builds and installs it   | Building the Windows installer and installing it          |
| [LICENSING.md](LICENSING.md)                       | Whoever sells AltPOS             | Issuing license keys; backing up the signing key          |

AltPOS is **not BIR-accredited**, and its printouts are not yet approved tax
invoices. Nothing in this pack is tax or legal advice.

## Sending results back

- **Accountant / BIR answers:** fill in the Answer, Source and Date lines and send
  the sheet back. Each answer is then recorded in `docs/BIR_VERIFICATION.md`
  with its source and date, and the matching setting or code change is made.
  Answers without a named source and date can't be treated as confirmed.
- **Test results:** send the filled-in tables, with a photo of any wrong printout
  or screen. Every **Fail** row becomes an issue to fix before go-live.
- Until an item is confirmed or passed, the related phase stays "In progress"
  in `docs/IMPLEMENTATION_PLAN.md`.
