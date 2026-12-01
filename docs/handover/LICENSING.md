# Licensing: issuing AltPOS license keys

For whoever sells and supports AltPOS. Store staff don't need this. Their side
is in the user guide, [Settings → License](../user-guide/09-settings-printing-backups.md#license).

## How it works

- **Each key is signed.** It is signed with a **private signing key** that only
  you hold. AltPOS contains the matching public key, so it can check keys
  **offline** but can't create them.
- **Each key is for one PC.** It contains that PC's **Machine ID**. The ID is
  derived from the Windows installation, so it changes if Windows is
  reinstalled or the PC is replaced.
- **What a key contains:**
  - the customer name, shown in Settings;
  - a license number;
  - an end date, or none for lifetime.
- **New installations** run a **14-day trial**.
- **When unlicensed** (trial over, expired, or wrong PC), AltPOS is
  **read-only**. Selling, shifts and stock or product changes are blocked.
  Reports, backups, settings and closing an open shift keep working.
- **Clock tampering doesn't help.** The trial starts at the first audit-log
  entry, and AltPOS never treats "today" as earlier than its newest audit
  entry, so turning the PC clock back doesn't extend a trial or a license.

**Limits.** This is protection against casual copying, not unbreakable
copy-protection. Someone skilled could modify the program. There is no
internet check, so a key can't be cancelled remotely. Use end dates, such as
yearly keys, if you need renewals.

## Your signing key: back it up

It was created once, with `npm run license -- keygen`, in:

```
%USERPROFILE%\.altpos-license\
  signing.key   ← the private key (signing.key.locked once password-protected).
                  NEVER share it, never commit it.
  issued.csv    ← your record of every key issued
```

- **Back up this folder** (encrypted USB, password manager, or private cloud).
  If `signing.key` is lost, you can't issue keys that this version of AltPOS
  accepts. You would need a new key pair (`keygen` in an empty folder), a new
  `PUBLIC_KEY` in `src-tauri/src/license.rs`, and a new release for every
  customer.
- **If `signing.key` leaks**, anyone can make keys. Create a new pair and
  release a new version; old keys stop working with it.
- `keygen` refuses to overwrite an existing key.
- The repository's `.gitignore` excludes `*.key`, `signing.key` and
  `issued.csv` as a safety net.

To use a different folder, set the `ALTPOS_LICENSE_DIR` environment variable.

### Locking it with an admin password

In the License Generator, open **USB & password**, enter an admin password
(10+ characters) twice, and press **Lock this folder's key**. From the command
line, run `npm run license -- protect`.

- `signing.key` is replaced by `signing.key.locked`. It is encrypted with
  ChaCha20-Poly1305, under a key derived from the password with Argon2id.
- After that, the app and the command line ask for the password before making
  keys, and the app locks itself after 10 minutes without use.
- **The password can't be recovered.** If you forget it, the signing key is
  lost. Keep the password written down somewhere safe, separate from the
  stick.

## Using it at a customer's site (USB stick)

Never copy `signing.key` or the generator onto a customer's PC. Carry it on a
USB stick instead.

**Setting up a stick (once, at your PC):**

1. Plug in the stick and open the License Generator.
2. In **USB & password**, enter the admin password twice.
3. Choose the stick. Only removable drives are offered as buttons; you can also
   type the drive, e.g. `E:\`.
4. Press **Set up USB stick**. The stick then holds:

```
E:\AltPOS License Generator\
  altpos-license-gui.exe       ← the program (runs without installing anything)
  README.txt
  keys\signing.key.locked      ← your signing key, locked with the password
  keys\issued.csv              ← copy of your issued-keys log
```

**At the store:**

1. Plug in the stick.
2. Run `altpos-license-gui.exe` from it, and enter the password.
3. Make the key as usual, and activate it in their AltPOS.
4. Close the program, then unplug. Nothing is installed or saved on their PC.

**Things to know:**

- **Use the stick as your one place for issuing keys,** including at home: run
  the program from the stick there too. Keys made on the stick are logged in
  the stick's `issued.csv`. If you also issue keys from your PC folder, the
  two logs drift apart and license numbers repeat.
- **Back up the stick's folder** to another drive now and then. It's your
  record of every key, and a copy of your signing key.
- **If the stick is lost:** the key on it is useless without the password.
  Still, if the password was weak or may be known, treat the key as leaked.
- **Updating the program on the stick:** press **Set up USB stick** again for
  the same drive. Only the program is replaced; the stick's key, password and
  log are kept.
- **First run on a PC:** Windows may say "Windows protected your PC", because
  the program isn't code-signed. Choose **More info → Run anyway**.
- **It runs on any Windows 10/11 PC.** It needs no Visual C++ runtime, and it
  works on basic display drivers.

## Issuing a key

### With the License Generator app (easiest)

Start it from the project folder with `npm run license:app`. To get a
standalone program you can pin to the taskbar, run `npm run license:build`
once and use
`tools\altpos-license\target\release\altpos-license-gui.exe`. It reads your
signing key from the keys folder, so it only works on PCs that have that
folder.

1. The store owner opens **Settings → License**, presses **Copy** next to the
   **Machine ID** (e.g. `2XMG-HRVA-312S-HD0T`), and sends it to you.
2. In the **New key** tab:
   - Paste the **Machine ID** and type the **Customer / store** name.
   - Choose **Lifetime**, a **Number of days** (365 = one year), or an
     **Until date**.
   - Press **Generate key**.
3. Press **Copy message for customer**. It copies the key plus short
   activation instructions; paste that into email or chat. **Copy key** copies
   only the key.
4. **New customer** clears the form for the next one.

The **Issued keys** tab lists every key from `issued.csv`, with search and a
**Copy key** button to resend one. **Check a key** tells you whether a pasted
key is genuine and who it's for.

### With the command line

Run these from the project folder. They need Rust, as for building AltPOS.

1. Get the Machine ID as above.
2. Issue the key with one of these commands:

   ```bash
   # Lifetime license
   npm run license -- issue --machine 2XMG-HRVA-312S-HD0T --customer "Sari-Sari ni Aling Nena" --lifetime

   # One year from today
   npm run license -- issue --machine 2XMG-HRVA-312S-HD0T --customer "Sari-Sari ni Aling Nena" --days 365

   # Until a set date (e.g. a paid-up period, or an extended trial)
   npm run license -- issue --machine 2XMG-HRVA-312S-HD0T --customer "Sari-Sari ni Aling Nena" --until 2027-12-31
   ```

3. Send the printed key to the owner. It's about 170 characters starting with
   `ALTPOS1-`; email or chat is fine. The owner pastes it into **Settings →
   License → Activate license**.

**Things to know:**

- The customer name can be up to 60 bytes, and it shows in the store's
  Settings.
- License numbers count up automatically from `issued.csv`.
- **A key only works on the PC whose Machine ID it was made for.** AltPOS says
  so clearly if the wrong one is entered.
- **Renewals:** issue a new key for the same Machine ID with a later end date.
  Entering it replaces the old one.
- **New PC, or Windows reinstalled:** the store restores its backup and sends
  you the new Machine ID; issue a new key. Consider whether to charge for this.

## Checking a key

```bash
npm run license -- inspect ALTPOS1-04000-...
```

It prints the license number, customer, Machine ID, issue date and end date, or
says the key is damaged or not yours. Use it when a customer reports a problem.

`npm run license -- pubkey` prints the public key again, as the
`PUBLIC_KEY` line for `src-tauri/src/license.rs`.

## Where it lives in the code

| Part                                        | Location                                                       |
| ------------------------------------------- | -------------------------------------------------------------- |
| Key format, signing, checking               | `src-tauri/license-core/`                                      |
| Issuer: shared logic, CLI, window app       | `tools/altpos-license/src/` (`lib.rs`, `main.rs`, `bin/`)      |
| Trial, status, read-only checks, activation | `src-tauri/src/license.rs`                                     |
| Actions blocked when read-only              | `state.require_license(&conn)` in `src-tauri/src/commands/`    |
| Settings card, banner, Checkout block       | `src/components/license-card.tsx`, `src/app/LicenseBanner.tsx` |

The key is stored in the database (`settings`, key `license.key`), so it is
included in backups. A backup restored on another PC shows **Key is for
another PC** until that PC gets its own key. Activations are recorded in the
audit log as `license.activate`.
