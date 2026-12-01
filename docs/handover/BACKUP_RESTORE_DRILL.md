# Backup and restore drill

This drill proves that a AltPOS backup can bring the store's data back on the
store's own PC. Do it outside business hours, with no shift in progress. It takes
about 20 minutes. You need the **owner** account: managers can create backups,
but only the owner can restore one.

**PC:** ____________________ **Done by:** ____________________ **Date:** __________

## 1. Before the backup: write down

- Last sales document number (from recent sales): ____________
- On-hand quantity of two products: ____________ / ____________
- Number of users: ____________

## 2. Create the backup

1. Go to **Settings → Database backups → Create backup**.
2. Write down the backup name shown: ______________________________
3. Find the file in Windows Explorer. Type this in the address bar:
   `%APPDATA%\AltPOS\backups`
4. Copy the file to the off-device location (see section 5).
   Copied to: ______________________________

## 3. Make a change after the backup

Make one small test sale, so you can see the restore undo it.
Its document number: ____________

## 4. Restore

1. Go to **Settings → Database backups**, choose the backup from step 2 and press
   **Restore**, then confirm.
2. AltPOS first saves a safety backup of the current data, then restores. You will
   be signed out. ☐ Done
3. Sign in again as owner.

Check:

| Check                                                                    | Pass / Fail |
| ------------------------------------------------------------------------ | ----------- |
| Last sales document number equals the one written in section 1           |             |
| The test sale from section 3 is gone                                     |             |
| The two products show the on-hand quantities written in section 1        |             |
| Users can sign in with their usual PINs                                  |             |
| **Settings → About & system → Run health check**: every line OK          |             |
| A new backup, timed just before the restore, appeared in the backup list |             |

If anything fails, stop. Don't sell on the restored data, and report the
problem. The safety backup from step 4.2 (the newest one in the list, named with
the date and time, e.g. `altpos-backup-20261129-183000-….sqlite`) holds the data as it
was just before the restore.

**Note:** the next sale after a restore continues from the restored numbering.
Any sales made after the backup and before the restore (like the test sale) are
gone from AltPOS. Tell the accountant if this ever happens with real sales.

**Optional, harder test:** restore the copied file on a second PC, or after
reinstalling AltPOS. This proves the off-device copy works if the store PC
fails. Ask whoever installed AltPOS to help.

## 5. Store's backup procedure (agree and fill in)

| Item                                                          | Decision |
| ------------------------------------------------------------- | -------- |
| How often a backup is made (e.g. at each shift close / daily) |          |
| Who makes it                                                  |          |
| Off-device location (USB drive, second PC, cloud folder)      |          |
| How many copies are kept, and for how long                    |          |
| Who checks that copies exist, and how often                   |          |
| How often this drill is repeated                              |          |

Confirm the retention period with the accountant (question G2 and G4 in
[ACCOUNTANT_QUESTIONS.md](ACCOUNTANT_QUESTIONS.md)). An in-app backup is a copy
of the database; on its own it isn't a records-retention process.
