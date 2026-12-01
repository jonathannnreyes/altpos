# 1. Getting started

## Installing

Whoever sets up the PC installs AltPOS with `AltPOS_<version>_x64-setup.exe`.
No administrator rights are needed. Full steps, including moving from the older
**BitPOS** name, are in
[INSTALLER_BUILD.md](../handover/INSTALLER_BUILD.md).

If Windows shows "Windows protected your PC", click **More info → Run anyway**.
The installer isn't code-signed yet.

## First-time setup (owner)

The first time AltPOS opens, it asks you to create the **owner** account. There
are three steps:

1. **Store name and your details:** the store name (shown on the sign-in
   screen and receipts), your full name and a username.
2. **Create your PIN:** 4–6 digits, entered twice. Easy PINs such as `1234` or
   `1111` are refused.
3. **Save your recovery code:** AltPOS shows a one-time code that can reset a
   forgotten owner PIN.
   - **Print it or write it down** and keep it away from the counter, for
     example at home or in a safe.
   - Don't save it on this computer or send it by chat.
   - Tick **I've stored this code somewhere safe**, then **Continue to AltPOS**.

Next steps for the owner:

- Fill in the business, BIR and tax details:
  [Settings](09-settings-printing-backups.md#business-bir-and-tax-owner).
- Add your staff: [Users](08-users-and-security.md#adding-staff).
- Add your products: [Products](04-products.md). To practise first, use
  **Products → Load demo products**.
- Set up the receipt printer:
  [Printing](09-settings-printing-backups.md#receipt-printer-and-cash-drawer).

## Signing in

1. On **Who's at the counter?**, tap your name.
2. Enter your PIN and press **Sign in**.

AltPOS always opens on **Checkout** after you sign in.

- **Wrong PIN too many times:** after 5 wrong tries (the owner can change this
  number) the account locks for a few minutes. A manager can **Unlock** it
  sooner, or reset your PIN.
- **Forgot your PIN:**
  - Cashiers and managers: ask a manager or the owner to reset it.
  - Owners: choose **Forgot your PIN?** and enter the recovery code. AltPOS
    then gives you a new recovery code; save that one too.

## Locking the screen

Lock the screen whenever you leave the counter. There are three ways it locks:

- Press **Ctrl+L**.
- Open the account menu (your name, top right) and choose **Lock screen**.
- **Auto-lock:** AltPOS locks itself after a period with no activity (15
  minutes unless the owner changes it).

Locking signs you out. The next person signs in with their own PIN, so every
sale is recorded under the right name. An open shift stays open while the
screen is locked.

## The screen

- **Left:** the menu. You only see the screens your role can use: Checkout,
  Products, Inventory, Purchases, Shifts, Reports, Users and Settings. **Help**, at the
  bottom, opens this guide for everyone.
- **Top right:** the account menu, with who is signed in, **Change PIN** and
  **Lock screen**, and the light/dark theme toggle.
- **Bottom:** the status bar with the keyboard shortcuts for the current
  screen.

## Keyboard shortcuts

| Key           | What it does                               |
| ------------- | ------------------------------------------ |
| Alt+1 … Alt+9 | Go to a screen, in menu order              |
| F1            | Open this guide (Help)                     |
| Ctrl+L        | Lock the screen                            |
| F2            | Go to the scan / search box (Checkout)     |
| F4            | Change the quantity of the selected line   |
| + / −         | Add or remove one of the selected line     |
| Del           | Remove the selected line                   |
| F6            | Discount                                   |
| F7            | Recent sales (view, reprint, void, refund) |
| F8            | Hold the current sale                      |
| F9            | Recall a held sale                         |
| F12           | Charge (take payment)                      |
| Esc           | Clear the search / close a window          |
| Enter         | After payment: start the next sale         |

The barcode scanner works like a keyboard. After any click, the cursor goes
back to the scan box by itself.
