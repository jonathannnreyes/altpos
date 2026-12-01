# 8. Users and security

**Who:** managers manage cashier accounts; owners manage everyone. Go to
**Users**.

## Roles

- **Cashier:** sells, handles their shift and records cash in. Discounts,
  voids, refunds and removing scanned items need a manager's approval.
- **Manager:** everything a cashier does, plus products, inventory, reports,
  cash out, cashier accounts, printer and appearance settings, and creating
  backups.
- **Owner:** everything, including manager/owner accounts, business, BIR, tax
  and security settings, restoring backups and the audit export.

See the full table in the [guide index](README.md#who-can-do-what).

## Adding staff

1. Press **Add staff**.
2. Enter the **Name**, a **Username** (3–32 letters, numbers, dot, dash or
   underscore; it can't be changed later) and the **Role**.
3. Set a starting PIN: 4–6 digits, not easy to guess.
4. Give the PIN to the person **face to face**.

Every person needs their **own** account. Never share PINs: every sale,
discount and approval is recorded under the name that signed in.

## Managing accounts

From each person's actions menu:

- **Edit:** change the name or role. You can't change your own role.
- **Reset PIN:** set a new PIN and give it to them in person. This also
  unlocks the account.
- **Unlock:** let someone sign in again after too many wrong PINs.
- **Disable / Enable:** a disabled account can't sign in. Its past sales and
  history stay. Disable accounts of staff who leave; don't reuse them.

Managers can manage cashiers only. AltPOS always keeps at least one active
owner, and nobody can disable themselves.

## Manager approvals

When a cashier tries something that needs approval, a **Manager approval
needed** window opens:

1. The manager or owner picks their name under **Approving manager**.
2. They enter their PIN and press **Approve**.

Things to know:

- The approval covers **exactly** what was shown, e.g. this discount on these
  items, or this void with this reason. If anything changes, AltPOS asks again.
- An approval must be used within 60 seconds, and works only once. A discount
  approval then stays with the current sale for up to 30 minutes.
- Wrong approval PINs count toward the manager's own lockout.
- The approver's name is stored with the sale and appears in the sale's
  history and in reports.

## The owner recovery code

The recovery code lets an owner reset a forgotten PIN at the sign-in screen
with **Forgot your PIN?**.

- It's shown **once**, at setup and whenever a new one is generated.
- Using it, or generating a new one, makes the old code stop working.
- Owners can **Generate new code** under **Settings → Security** after
  re-entering their PIN. Do this if the paper may have been seen by someone
  else.
- After 5 wrong codes, recovery is locked for 15 minutes.

## Security settings (owner)

Under **Settings → Security**:

| Setting                 | Default | Meaning                                          |
| ----------------------- | ------- | ------------------------------------------------ |
| **Auto-lock (minutes)** | 15      | Lock after this much inactivity. 0 turns it off. |
| **Wrong PIN limit**     | 5       | Wrong PINs before the account locks (3–10).      |
| **Lockout (minutes)**   | 5       | How long a locked account must wait (1–60).      |

## Good habits

- Lock the screen (**Ctrl+L**) every time you step away.
- Change your PIN (account menu → **Change PIN**) if you think someone saw it.
- Review the **Voids and refunds**, **Discounts given** and **Sales by
  cashier** reports every week.
