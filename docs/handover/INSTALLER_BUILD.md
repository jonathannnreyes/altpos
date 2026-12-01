# Building and installing the Windows installer

Written for whoever builds AltPOS and installs it on the store PC. The release
`.exe` already compiles. The missing piece is the **NSIS installer**, which Tauri
builds from tools it downloads from GitHub the first time. On the development
machine that download was blocked.

## 1. Prerequisites (build machine)

- Windows 10/11 x64
- Node.js LTS and npm
- Rust (stable, `x86_64-pc-windows-msvc`) with the Visual Studio C++ Build Tools
- Microsoft Edge WebView2 Runtime (already on current Windows 11)
- Internet access to `github.com` for the first build, **or** the offline cache
  described in section 3

## 2. Build

From the repository root:

```powershell
npm ci
npm run check          # must pass: types, lint, format, contrast, clippy, Rust tests
npm run tauri build
```

The installer target is `nsis` (`src-tauri/tauri.conf.json`). The output is
`src-tauri/target/release/bundle/nsis/AltPOS_<version>_x64-setup.exe`. Record its
file name, size and SHA-256 (`Get-FileHash <file>`) in the release notes.

## 3. When the NSIS download is blocked

Tauri keeps its bundler tools in `%LOCALAPPDATA%\tauri` by default. That folder
holds an `NSIS-<version>` folder and an `NSIS-plugins` folder with
`nsis_tauri_utils`. If those files are present and pass Tauri's checksum checks,
nothing is downloaded.

**Recommended:** build once on any machine where GitHub is reachable, using the
**same `@tauri-apps/cli` version** as `package-lock.json`. Then copy the whole
`%LOCALAPPDATA%\tauri` folder to the same path on the blocked machine and run
`npm run tauri build` again. This avoids guessing version numbers, which change
between Tauri releases.

**Alternative:** install NSIS system-wide and either put `makensis.exe` on `PATH`
or set `NSIS_PATH` to its folder. Tauri then skips the NSIS download. However, it
still needs the `nsis_tauri_utils` plugin, so the `NSIS-plugins` folder must also
be copied or allowed through. Check the exact NSIS version and plugin version
that your Tauri CLI expects in `crates/tauri-bundler/src/bundle/windows/nsis/mod.rs`
at the matching release tag of `tauri-apps/tauri`. Don't use the development
branch, whose values may differ.

## 4. Install and smoke test on the store PC

| #   | Step                                                                | Expected                                                          | Result |
| --- | ------------------------------------------------------------------- | ----------------------------------------------------------------- | ------ |
| 4.1 | Check the installer's SHA-256 matches the release notes             | Same hash                                                         |        |
| 4.2 | Run the installer                                                   | Installs without errors; AltPOS appears in the Start menu         |        |
| 4.3 | Launch AltPOS                                                       | First-run setup screen (new PC) or sign-in screen (existing data) |        |
| 4.4 | Complete setup; keep the owner recovery code somewhere safe         | Checkout opens after sign-in                                      |        |
| 4.5 | **Settings → About & system → Run health check**                    | Every line OK                                                     |        |
| 4.6 | Uninstall (leave "delete app data" **unticked**), reinstall, launch | Sign-in screen; data still there (`%APPDATA%\AltPOS`)             |        |
| 4.7 | Restart Windows, launch AltPOS                                      | Opens normally                                                    |        |

Then run [SITE_TEST_CHECKLIST.md](SITE_TEST_CHECKLIST.md) and
[BACKUP_RESTORE_DRILL.md](BACKUP_RESTORE_DRILL.md) on this PC.

> Upgrading later: make a backup first (Settings → Database backups). AltPOS
> refuses to open a database created by a newer version.

## 5. PCs that already have BitPOS installed

AltPOS is the new name of BitPOS. It installs as a separate app, so BitPOS is
not replaced automatically.

1. In BitPOS, make a backup (Settings → Database backups) and close BitPOS.
2. Install and launch AltPOS **as the same Windows user**. On first start it
   backs up and copies the BitPOS data from `%APPDATA%\ph.bitpos.app`
   automatically, including old backups.
3. Sign in with the usual PINs. Check that recent sales, stock and users are
   all there, and run the health check.
4. Only then uninstall BitPOS, leaving "delete app data" **unticked**, so the
   old folder stays as a fallback.

If AltPOS doesn't open after step 2, leave BitPOS installed and report it. The
move never changes the old BitPOS data.
