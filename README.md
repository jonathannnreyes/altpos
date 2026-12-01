# AltPOS

Offline-first point of sale for a small Philippine grocery or mini mart, with a single counter on Windows.
Built with Tauri 2 (Rust), React 19, TypeScript, Tailwind CSS v4, and SQLite.

> **Status:** Phases 1-3 are complete. Phases 4-10 have working implementations and remain open for operational validation and store-specific BIR/accountant confirmation. No BIR accreditation or invoice compliance is claimed. See the [implementation plan](docs/IMPLEMENTATION_PLAN.md), [architecture](ARCHITECTURE.md), [BIR verification list](docs/BIR_VERIFICATION.md), the [go-live handover pack](docs/handover/README.md) (accountant questions, on-site tests, backup drill, installer build), and the [user guide](docs/user-guide/README.md) for store staff.

## Prerequisites (Windows)

| Tool                 | Install                                                                                                                                                |
| -------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Node.js 20+ and npm  | <https://nodejs.org>                                                                                                                                   |
| Rust (stable, MSVC)  | `winget install Rustlang.Rustup`, then `rustup default stable`                                                                                         |
| MSVC C++ Build Tools | `winget install Microsoft.VisualStudio.2022.BuildTools --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"` |
| WebView2 runtime     | Preinstalled on Windows 10/11                                                                                                                          |

Open a new terminal after installing Rust so `cargo` is on `PATH`.

## Develop

```bash
npm install
npm run tauri dev      # launches the desktop app with hot reload
```

`npm run dev` alone serves the UI in a browser in "preview" mode with no backend, which is handy for styling work.

## Quality checks

```bash
npm run check          # everything below
npm run typecheck      # TypeScript strict
npm run lint           # ESLint (typescript-eslint strict, react-hooks)
npm run format         # Prettier (+ Tailwind class sorting)
npm run check:contrast # WCAG AA check for all brand presets / tokens
npm run rust:test      # Rust unit tests
npm run rust:lint      # clippy -D warnings
npm run rust:fmt       # rustfmt
```

## User guide

The staff guide lives in [docs/user-guide/](docs/user-guide/README.md). It is bundled into the app, so staff open it with **F1** or **Help** in the menu, where they can search it and print a chapter or the whole guide. After editing the guide, rebuild the printable copy:

```bash
npm run guide:pdf      # writes docs/user-guide/AltPOS-User-Guide.pdf (needs Edge or Chrome)
```

The script fails if a link inside the guide points at a section that doesn't exist.

## License keys

Each installation needs a license key for its PC (14-day trial, then read-only without one). Keys are offline and Ed25519-signed. Issue them with the License Generator window (`npm run license:app`), which can lock the signing key with an admin password and set up a portable USB stick for on-site use, or with `npm run license -- issue ...`. See [docs/handover/LICENSING.md](docs/handover/LICENSING.md), and back up `%USERPROFILE%\.altpos-license\`, which holds the private signing key.

## Build the Windows installer

```bash
npm run tauri build
```

Output: `src-tauri/target/release/bundle/nsis/AltPOS_<version>_x64-setup.exe`. The installer is per-user and needs no admin rights.

The first build downloads Tauri's NSIS bundler from GitHub. If that download is blocked, see [docs/handover/INSTALLER_BUILD.md](docs/handover/INSTALLER_BUILD.md). The installer is not code-signed, so Windows SmartScreen may warn on first run. Install it on a test PC and work through [docs/handover/SITE_TEST_CHECKLIST.md](docs/handover/SITE_TEST_CHECKLIST.md) before using it in the store. `docs/IMPLEMENTATION_PLAN.md` lists the remaining release and operational validation gates.

To run the app in development, see [Develop](#develop).

## Build the macOS disk image

On a Mac with Node.js, Rust, and Xcode Command Line Tools installed, run:

```bash
npm ci
npm run tauri:build:mac
```

The `.dmg` is written under `src-tauri/target/release/bundle/dmg/`. This is an unsigned build; Gatekeeper may require the user to approve opening it. AltPOS receipt printing is currently Windows-only.

## Data and backups

- Database: `%APPDATA%\AltPOS\altpos.db`. The app shows the exact path under **Settings → About & system**.
- **Upgrading from BitPOS** (the app's former name): the first time AltPOS starts, it backs up and copies the old data from `%APPDATA%\ph.bitpos.app` automatically, including old backups. The old folder is left as it was; delete it only after confirming everything is in AltPOS.
- SQLite runs in WAL mode, so the data lives in **three files**: `altpos.db`, `altpos.db-wal`, and `altpos.db-shm`.
- **In-app backup:** managers can create/list consistent SQLite snapshots under the app data `backups` folder. Owners can restore a snapshot after SQLite integrity and audit-chain checks. Copy backups to a separate USB/cloud location for off-device protection. Keep a manual closed-app copy of `altpos.db`, `altpos.db-wal`, and `altpos.db-shm` as an additional recovery option.
- **In-app restore:** an owner can restore an app-managed backup from Settings. AltPOS creates a safety snapshot first, validates SQLite integrity and the audit chain, runs required migrations, records the restore, and clears the current session.
- Posted sales, payments, stock movements, readings, and the audit log are append-only and protected by database triggers. The audit log is hash-chained. **Settings → Run health check** verifies SQLite integrity, the audit chain, and stock/batch ledger balances.

## First run

On first launch AltPOS asks you to create the **owner** account (name, username, PIN) and name the store. Then add cashiers and managers under **Users**. Setup also shows a one-time **owner recovery code**: print it and keep it away from the counter. If the owner forgets their PIN, choose **Forgot your PIN?** on the login screen and enter the code. Another owner can also reset it.

## Demo data

Signed in as owner with an empty catalog, go to **Products** and choose **Load demo products** to load 76 sample grocery items with opening stock. Demo barcodes start with `200` and won’t match real packaging, so scan your real items into each product’s Barcode field.

## Keyboard shortcuts (so far)

| Key           | Action                                                      |
| ------------- | ----------------------------------------------------------- |
| Alt+1 … Alt+N | Switch between the screens your role can see (in nav order) |
| Ctrl+L        | Lock the screen (sign out)                                  |
| F2            | Focus scan/search box (Checkout)                            |
| Esc           | Clear search (Checkout)                                     |

Checkout shortcuts (F4 qty, F6 discount, F8 hold, F9 recall, Del void line, F12 charge) are shown in the status bar.
