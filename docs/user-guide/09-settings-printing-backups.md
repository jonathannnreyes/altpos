# 9. Settings, printing and backups

**Who:** managers see License, Appearance, Receipt printer, Database backups and
About & system. Owners also see Business, BIR and tax, and Security. Go to
**Settings**. Every change is recorded in the audit log.

## License

Each AltPOS installation needs a **license key** for that PC, from your AltPOS
supplier.

- **Free trial:** a new installation works fully for **14 days**. A blue strip
  at the top shows the days left.
- **Getting a key:** open **Settings → License**, press **Copy** next to the
  **Machine ID** (e.g. `2XMG-HRVA-312S-HD0T`), and send it to your supplier.
  The key you get back works only on this PC.
- **Entering the key (owner):** paste the whole key, starting with `ALTPOS1-`,
  into **License key** and press **Activate license**. Line breaks and spaces
  don't matter.
- **Before it ends:** a key with an end date shows a yellow strip 14 days
  before. Ask your supplier for a renewal key and enter it the same way.

### Read-only mode

When the trial is over, the license has ended, or the key is for a different
PC, AltPOS becomes **read-only** and shows a red strip:

- **Blocked:** selling, opening a shift, cash in/out, voids and refunds,
  receiving stock, stock counts, and product or category changes.
- **Still works:** signing in, reports and exports, backups and restore,
  settings, reprinting receipts, and **closing an open shift**, so the drawer
  can always be counted.

No data is lost. Everything works again as soon as a valid key is entered.

### Moving to a new PC

A key belongs to one PC. Reinstalling Windows or replacing the PC changes the
Machine ID. After restoring your backup on the new PC, send its new Machine ID
to your supplier for a new key.

## Appearance

- **Theme:** Light, Dark or System.
- **Brand color:** the colour of buttons and highlights. Every option is
  readable in both light and dark mode.

## Business, BIR and tax (owner)

| Section                      | Fields                                                                                                                                         |
| ---------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------- |
| **Business identity**        | Registered business name, owner name, business address, business TIN, **VAT registered**                                                       |
| **BIR and software details** | MIN, machine serial number, PTU / acknowledgment number and issue date, accreditation number and date, software supplier name, address and TIN |
| **Tax calculation settings** | VAT rate, SC/PWD discount rate, basic-necessities discount rate and cap per sale, basic necessities VAT exempt                                 |

Things to know:

- Rates use **basis points**: `1200` = 12%, `2000` = 20%, `500` = 5%.
- The cap is in **centavos**: `250000` = ₱2,500.00.
- Business and BIR details print on receipts. Each sale keeps a copy of the
  details that applied when it was made, so later changes don't alter old
  receipts.
- **VAT registered** decides whether receipts say "VAT REGISTERED" / "SALES
  INVOICE" or "NON-VAT".
- **Fill these in only with values confirmed by your accountant or BIR
  office.** Use the
  [accountant question sheet](../handover/ACCOUNTANT_QUESTIONS.md).

## Receipt printer and cash drawer

AltPOS prints to Windows printers that understand **ESC/POS** (most thermal
receipt printers).

1. Install the printer in Windows first, with its driver.
2. In **Settings → Receipt printer**, press **Refresh printers** and choose
   it. If you choose nothing, the Windows default printer is used.
3. Set the **Paper width** to the actual roll: **58 mm** (32 characters per
   line) or **80 mm** (48 characters).
4. Press **Print test**. The page should fit the paper and cut at the end.
5. Optional: type a **Receipt footer** (up to 200 characters), e.g. "Thank you!
   Come again."
6. **Cash drawer:** if the drawer plugs into the printer, turn on
   **Automatically kick drawer after cash sales** and press **Test drawer**.
   Leave it off if there's no drawer.

If printing fails, the sale is still saved: fix the printer and reprint from
Recent sales (F7). Full counter tests are in the
[site test checklist](../handover/SITE_TEST_CHECKLIST.md).

## Security (owner)

Auto-lock, wrong-PIN limit, lockout time and the owner recovery code. See
[Users and security](08-users-and-security.md#security-settings-owner).

## Backups

AltPOS keeps all data in one database on this PC: `%APPDATA%\AltPOS\altpos.db`.
**If the PC breaks or is stolen, only backups can bring the data back.**

### Making a backup (manager or owner)

1. In **Settings → Database backups**, press **Create backup**.
2. The backup is saved in `%APPDATA%\AltPOS\backups\` as
   `altpos-backup-<date-time>.sqlite`. Type that folder path into the Windows
   Explorer address bar to open it.
3. **Copy the newest backup off the PC** to a USB drive kept away from the
   store, a second computer, or a cloud folder.

Make a backup **every day after closing**, and keep several days, weeks and
months of copies. Ask your accountant how long records must be kept.

### Restoring a backup (owner only)

Restore only when the current data is lost or damaged, ideally with someone
who knows the steps.

1. If the backup is on a USB drive, copy it into `%APPDATA%\AltPOS\backups\`
   first. AltPOS only lists backups from that folder.
2. In **Settings → Database backups**, choose the backup and press
   **Restore**, then confirm.
3. AltPOS first saves a **safety backup** of the current data, checks that the
   chosen backup is complete and untampered, then restores it. You're signed
   out; sign in again.
4. Run the **health check** (below).

**Restoring replaces everything** with the backup's contents. Sales made after
that backup are no longer in AltPOS. Tell your accountant if that happens with
real sales. Practise with the
[backup and restore drill](../handover/BACKUP_RESTORE_DRILL.md).

Backups named `bitpos-…` come from before the program was renamed. They still
work.

## About & system, and the health check

**About & system** shows the version and where the database is.

**Run health check** checks three things:

- **Integrity check:** the database file is not damaged.
- **Audit log chain:** no audit entry was changed or removed.
- **Inventory ledger:** every product's and lot's stock matches its movement
  history.

All three should say **OK** or **Balances match**. If any says **Problem
detected**, stop, make a backup, and contact whoever supports AltPOS.
