//! AltPOS License Generator: a small window for issuing license keys.
//! Same logic and files as the command-line tool (`npm run license`).
//!
//! The signing key can be locked with an admin password, and the program can
//! put itself plus the locked key on a USB stick to run at a customer's site
//! without installing anything there.

#![cfg_attr(windows, windows_subsystem = "windows")]

use std::path::PathBuf;

use altpos_license::{
    Issued, KeyFile, LogRow, MIN_PASSWORD, Term, expiry_text, inspect, is_portable, issue,
    key_file, keygen, keys_dir, lic, load_plain, log_path, protect_here, public_key_rust, read_log,
    setup_usb, today, unlock,
};
use chrono::NaiveDate;
use eframe::egui::{self, Color32, RichText};

const GREEN: Color32 = Color32::from_rgb(0x1f, 0x8a, 0x4c);
const RED: Color32 = Color32::from_rgb(0xc0, 0x39, 0x2b);
const AMBER: Color32 = Color32::from_rgb(0xb0, 0x6a, 0x00);
/// Lock again after this long without input (locked keys only).
const IDLE_LOCK_SECS: f64 = 10.0 * 60.0;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("AltPOS License Generator")
            .with_inner_size([800.0, 620.0])
            .with_min_inner_size([640.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        "AltPOS License Generator",
        options,
        Box::new(|cc| {
            cc.egui_ctx.set_zoom_factor(1.15);
            Ok(Box::new(App::new()))
        }),
    )
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Tab {
    New,
    Issued,
    Check,
    Security,
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum TermKind {
    Lifetime,
    Days,
    Until,
}

struct App {
    secret: Option<lic::Secret>,
    key_file: KeyFile,
    tab: Tab,
    created_public_key: Option<String>,
    // Unlock
    password: String,
    unlock_error: Option<String>,
    last_active: f64,
    // New key
    machine: String,
    customer: String,
    term: TermKind,
    days: String,
    until: String,
    result: Option<Result<Issued, String>>,
    // Issued keys
    log: Vec<LogRow>,
    log_error: Option<String>,
    filter: String,
    // Check a key
    check_key: String,
    check_result: Option<Result<lic::License, String>>,
    // USB & password
    usb_target: String,
    usb_drives: Option<Vec<String>>,
    new_password: String,
    new_password2: String,
    security_result: Option<Result<String, String>>,
    // Brief "Copied" feedback
    notice: Option<(String, f64)>,
}

impl App {
    fn new() -> Self {
        let in_a_year = today()
            .checked_add_days(chrono::Days::new(365))
            .unwrap_or_else(today);
        let key_file = key_file().unwrap_or(KeyFile::Missing);
        let secret = match &key_file {
            KeyFile::Plain(path) => load_plain(path).ok(),
            KeyFile::Missing | KeyFile::Locked(_) => None,
        };
        let mut app = Self {
            secret,
            key_file,
            tab: Tab::New,
            created_public_key: None,
            password: String::new(),
            unlock_error: None,
            last_active: 0.0,
            machine: String::new(),
            customer: String::new(),
            term: TermKind::Lifetime,
            days: "365".into(),
            until: in_a_year.to_string(),
            result: None,
            log: Vec::new(),
            log_error: None,
            filter: String::new(),
            check_key: String::new(),
            check_result: None,
            usb_target: String::new(),
            usb_drives: None,
            new_password: String::new(),
            new_password2: String::new(),
            security_result: None,
            notice: None,
        };
        app.reload_log();
        app
    }

    fn reload_log(&mut self) {
        match log_path().and_then(|p| read_log(&p)) {
            Ok(rows) => {
                self.log = rows;
                self.log_error = None;
            }
            Err(e) => self.log_error = Some(e),
        }
    }

    fn copy(&mut self, ctx: &egui::Context, text: String, what: &str) {
        ctx.copy_text(text);
        self.notice = Some((format!("{what} copied"), ctx.input(|i| i.time)));
    }

    /// Forget the key and everything typed, back to the password screen.
    fn lock(&mut self) {
        self.secret = None;
        self.password.clear();
        self.machine.clear();
        self.customer.clear();
        self.result = None;
        self.check_key.clear();
        self.check_result = None;
        self.new_password.clear();
        self.new_password2.clear();
        self.security_result = None;
    }

    fn try_unlock(&mut self) {
        if let KeyFile::Locked(path) = &self.key_file {
            match unlock(path, &self.password) {
                Ok(secret) => {
                    self.secret = Some(secret);
                    self.unlock_error = None;
                    self.reload_log();
                }
                Err(e) => self.unlock_error = Some(e),
            }
        }
        self.password.clear();
    }

    fn generate(&mut self) {
        let Some(secret) = &self.secret else { return };
        let term = match self.term {
            TermKind::Lifetime => Ok(Term::Lifetime),
            TermKind::Days => self
                .days
                .trim()
                .parse::<u64>()
                .map(Term::Days)
                .map_err(|_| "Enter the number of days, e.g. 365.".to_string()),
            TermKind::Until => NaiveDate::parse_from_str(self.until.trim(), "%Y-%m-%d")
                .map(Term::Until)
                .map_err(|_| "Enter the end date as YYYY-MM-DD, e.g. 2027-12-31.".to_string()),
        };
        let result = if self.machine.trim().is_empty() {
            Err("Enter the customer's Machine ID (Settings → License in their AltPOS).".into())
        } else if self.customer.trim().is_empty() {
            Err("Enter the customer or store name.".into())
        } else {
            term.and_then(|t| issue(secret, &self.machine, &self.customer, t))
        };
        if result.is_ok() {
            self.reload_log();
        }
        self.result = Some(result);
    }

    fn passwords_ok(&self) -> Result<(), String> {
        if self.new_password.chars().count() < MIN_PASSWORD {
            return Err(format!(
                "Use a password of at least {MIN_PASSWORD} characters."
            ));
        }
        if self.new_password != self.new_password2 {
            return Err("The two passwords don't match.".into());
        }
        Ok(())
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        if ctx.input(|i| !i.events.is_empty() || i.pointer.is_moving()) {
            self.last_active = now;
        }
        let lockable = matches!(self.key_file, KeyFile::Locked(_));
        if lockable && self.secret.is_some() {
            if now - self.last_active > IDLE_LOCK_SECS {
                self.lock();
            }
            ctx.request_repaint_after(std::time::Duration::from_secs(20));
        }

        egui::CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("AltPOS License Generator");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if lockable && self.secret.is_some() && ui.button("Lock").clicked() {
                        self.lock();
                    }
                    if let Some((text, at)) = &self.notice
                        && now - at < 2.5
                    {
                        ui.label(RichText::new(text.as_str()).color(GREEN));
                        ctx.request_repaint_after(std::time::Duration::from_millis(500));
                    }
                });
            });
            ui.add_space(4.0);

            match (&self.key_file, &self.secret) {
                (KeyFile::Missing, _) => self.setup_ui(ui),
                (KeyFile::Locked(_), None) => self.unlock_ui(ui),
                (_, None) => {
                    ui.label(RichText::new("The signing key file is damaged.").color(RED));
                }
                (_, Some(_)) => self.main_ui(ui, &ctx),
            }

            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                ui.horizontal(|ui| {
                    let dir = keys_dir()
                        .map(|d| d.display().to_string())
                        .unwrap_or_default();
                    let place = if is_portable() {
                        "USB keys folder"
                    } else {
                        "Keys folder"
                    };
                    ui.label(RichText::new(format!("{place}: {dir}")).small().weak());
                    if ui.small_button("Open folder").clicked() {
                        let _ = std::process::Command::new("explorer").arg(&dir).spawn();
                    }
                });
            });
        });
    }
}

impl App {
    fn unlock_ui(&mut self, ui: &mut egui::Ui) {
        ui.add_space(40.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new("Enter the admin password")
                    .size(20.0)
                    .strong(),
            );
            ui.add_space(4.0);
            ui.label(RichText::new("The signing key is locked.").weak());
            ui.add_space(12.0);
            let field = ui.add(
                egui::TextEdit::singleline(&mut self.password)
                    .password(true)
                    .hint_text("Admin password")
                    .desired_width(280.0),
            );
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            // Keep the cursor in the password box, also after a wrong password.
            if !field.has_focus() {
                field.request_focus();
            }
            ui.add_space(8.0);
            if ui
                .add_sized([140.0, 32.0], egui::Button::new("Unlock"))
                .clicked()
                || enter
            {
                self.try_unlock();
            }
            if let Some(e) = &self.unlock_error {
                ui.add_space(8.0);
                ui.label(RichText::new(e).color(RED));
            }
        });
    }

    fn main_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if matches!(self.key_file, KeyFile::Plain(_)) {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("! This signing key isn't password-protected.").color(AMBER),
                );
                if ui.small_button("Protect it…").clicked() {
                    self.tab = Tab::Security;
                }
            });
        }
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.tab, Tab::New, "New key");
            let issued = format!("Issued keys ({})", self.log.len());
            ui.selectable_value(&mut self.tab, Tab::Issued, issued);
            ui.selectable_value(&mut self.tab, Tab::Check, "Check a key");
            ui.selectable_value(&mut self.tab, Tab::Security, "USB & password");
        });
        ui.separator();
        match self.tab {
            Tab::New => self.new_key_ui(ui, ctx),
            Tab::Issued => self.issued_ui(ui, ctx),
            Tab::Check => self.check_ui(ui),
            Tab::Security => self.security_ui(ui),
        }
    }

    fn setup_ui(&mut self, ui: &mut egui::Ui) {
        let dir = keys_dir()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        ui.label(RichText::new("No signing key found").strong().color(RED));
        ui.label(format!("Looked in: {dir}"));
        ui.add_space(8.0);
        ui.label(
            "If you already have a signing key, copy it into that folder and restart.\n\
             Creating a NEW key means the released AltPOS won't accept its keys until its \
             PUBLIC_KEY is updated in src-tauri/src/license.rs and a new version is built.",
        );
        ui.add_space(8.0);
        if ui.button("Create a new signing key").clicked() {
            match keygen() {
                Ok((path, secret)) => {
                    self.created_public_key = Some(public_key_rust(&secret));
                    self.secret = Some(secret);
                    self.key_file = KeyFile::Plain(path);
                }
                Err(e) => self.created_public_key = Some(format!("Error: {e}")),
            }
        }
        if let Some(text) = &self.created_public_key {
            ui.add_space(8.0);
            ui.label(text);
        }
    }

    fn new_key_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if let Some(pk) = self.created_public_key.clone() {
            ui.label(
                RichText::new(
                    "New signing key created. Back up the keys folder, and put this in src-tauri/src/license.rs:",
                )
                .color(RED),
            );
            ui.add(
                egui::TextEdit::multiline(&mut pk.as_str())
                    .code_editor()
                    .desired_rows(5),
            );
            ui.separator();
        }

        egui::Grid::new("new-key")
            .num_columns(2)
            .spacing([12.0, 10.0])
            .show(ui, |ui| {
                ui.label("Machine ID");
                ui.add(
                    egui::TextEdit::singleline(&mut self.machine)
                        .hint_text("e.g. 2XMG-HRVA-312S-HD0T")
                        .font(egui::TextStyle::Monospace)
                        .desired_width(260.0),
                );
                ui.end_row();

                ui.label("Customer / store");
                ui.add(
                    egui::TextEdit::singleline(&mut self.customer)
                        .hint_text("e.g. Aling Nena Store")
                        .desired_width(360.0),
                );
                ui.end_row();

                ui.label("License");
                ui.vertical(|ui| {
                    ui.radio_value(
                        &mut self.term,
                        TermKind::Lifetime,
                        "Lifetime (never expires)",
                    );
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut self.term, TermKind::Days, "Number of days:");
                        ui.add_enabled(
                            self.term == TermKind::Days,
                            egui::TextEdit::singleline(&mut self.days).desired_width(60.0),
                        );
                        ui.label(RichText::new("365 = one year, 30 = trial month").weak());
                    });
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut self.term, TermKind::Until, "Until date:");
                        ui.add_enabled(
                            self.term == TermKind::Until,
                            egui::TextEdit::singleline(&mut self.until)
                                .hint_text("YYYY-MM-DD")
                                .desired_width(110.0),
                        );
                    });
                });
                ui.end_row();
            });

        ui.add_space(10.0);
        if ui
            .add_sized(
                [200.0, 34.0],
                egui::Button::new(RichText::new("Generate key").strong()),
            )
            .clicked()
        {
            self.generate();
        }
        ui.add_space(10.0);

        let mut copy: Option<(String, &str)> = None;
        let mut clear = false;
        match &self.result {
            None => {}
            Some(Err(e)) => {
                ui.label(RichText::new(e).color(RED));
            }
            Some(Ok(done)) => {
                let l = &done.license;
                ui.label(
                    RichText::new(format!(
                        "License #{} for {} · Machine ID {} · Expires: {}",
                        l.license_no,
                        l.customer,
                        lic::format_machine_id(&l.machine),
                        expiry_text(l.expires)
                    ))
                    .color(GREEN),
                );
                ui.add(
                    egui::TextEdit::multiline(&mut done.key.as_str())
                        .code_editor()
                        .desired_width(f32::INFINITY)
                        .desired_rows(4),
                );
                ui.horizontal(|ui| {
                    if ui.button("Copy key").clicked() {
                        copy = Some((done.key.clone(), "Key"));
                    }
                    if ui.button("Copy message for customer").clicked() {
                        copy = Some((customer_message(l, &done.key), "Message"));
                    }
                    if ui.button("New customer").clicked() {
                        clear = true;
                    }
                });
                ui.label(RichText::new("Saved to issued.csv.").small().weak());
            }
        }
        if let Some((text, what)) = copy {
            self.copy(ctx, text, what);
        }
        if clear {
            self.machine.clear();
            self.customer.clear();
            self.result = None;
        }
    }

    fn issued_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal(|ui| {
            ui.label("Search");
            ui.add(
                egui::TextEdit::singleline(&mut self.filter)
                    .hint_text("customer, Machine ID or #")
                    .desired_width(260.0),
            );
            if ui.button("Refresh").clicked() {
                self.reload_log();
            }
        });
        if let Some(e) = &self.log_error {
            ui.label(RichText::new(e).color(RED));
        }
        ui.add_space(6.0);

        let needle = self.filter.trim().to_lowercase();
        let rows: Vec<LogRow> = self
            .log
            .iter()
            .rev()
            .filter(|r| {
                needle.is_empty()
                    || r.customer.to_lowercase().contains(&needle)
                    || r.machine_id.to_lowercase().contains(&needle)
                    || r.license_no.to_string() == needle
            })
            .cloned()
            .collect();
        if rows.is_empty() {
            ui.label(RichText::new("No keys yet.").weak());
            return;
        }

        let mut copy: Option<String> = None;
        egui::ScrollArea::vertical()
            .max_height(ui.available_height() - 30.0)
            .show(ui, |ui| {
                egui::Grid::new("issued")
                    .num_columns(6)
                    .striped(true)
                    .spacing([14.0, 6.0])
                    .show(ui, |ui| {
                        for h in ["#", "Issued", "Customer", "Machine ID", "Expires", ""] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in &rows {
                            ui.label(r.license_no.to_string());
                            ui.label(&r.issued);
                            ui.label(&r.customer);
                            ui.label(RichText::new(&r.machine_id).monospace());
                            ui.label(&r.expires);
                            if ui.small_button("Copy key").clicked() {
                                copy = Some(r.key.clone());
                            }
                            ui.end_row();
                        }
                    });
            });
        if let Some(key) = copy {
            self.copy(ctx, key, "Key");
        }
    }

    fn check_ui(&mut self, ui: &mut egui::Ui) {
        ui.label("Paste a key to see who it's for and whether it's genuine:");
        ui.add(
            egui::TextEdit::multiline(&mut self.check_key)
                .code_editor()
                .hint_text("ALTPOS1-…")
                .desired_width(f32::INFINITY)
                .desired_rows(4),
        );
        if ui.button("Check key").clicked()
            && let Some(secret) = &self.secret
        {
            self.check_result = Some(inspect(secret, &self.check_key));
        }
        ui.add_space(8.0);
        match &self.check_result {
            None => {}
            Some(Err(e)) => {
                ui.label(RichText::new(e).color(RED));
            }
            Some(Ok(l)) => {
                ui.label(RichText::new("Valid AltPOS license").color(GREEN).strong());
                egui::Grid::new("check")
                    .num_columns(2)
                    .spacing([12.0, 4.0])
                    .show(ui, |ui| {
                        for (k, v) in [
                            ("License #", l.license_no.to_string()),
                            ("Customer", l.customer.clone()),
                            ("Machine ID", lic::format_machine_id(&l.machine)),
                            ("Issued", l.issued.to_string()),
                            ("Expires", expiry_text(l.expires)),
                        ] {
                            ui.label(RichText::new(k).weak());
                            ui.label(v);
                            ui.end_row();
                        }
                    });
            }
        }
    }

    fn security_ui(&mut self, ui: &mut egui::Ui) {
        let plain = matches!(self.key_file, KeyFile::Plain(_));
        let portable = is_portable();

        if portable {
            ui.label(RichText::new("Running from a USB stick").strong());
            ui.label(
                "Keys and the issued-keys log are read from the USB, and nothing is saved on \
                 this PC. Close the program before unplugging the stick.",
            );
            ui.add_space(10.0);
        }

        // One admin password, used for whichever action below is pressed.
        if !portable || plain {
            ui.label(RichText::new("Admin password").strong());
            ui.label(
                RichText::new(
                    "Locks the signing key. It can't be recovered: write it down and keep it \
                     somewhere safe, away from the USB stick.",
                )
                .weak(),
            );
            egui::Grid::new("passwords")
                .num_columns(2)
                .spacing([12.0, 8.0])
                .show(ui, |ui| {
                    ui.label("Password");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_password)
                            .password(true)
                            .hint_text(format!("at least {MIN_PASSWORD} characters"))
                            .desired_width(260.0),
                    );
                    ui.end_row();
                    ui.label("Same password again");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_password2)
                            .password(true)
                            .desired_width(260.0),
                    );
                    ui.end_row();
                });
            ui.add_space(10.0);
            ui.separator();
        }

        if !portable {
            ui.label(RichText::new("Set up a USB stick").strong());
            ui.label(
                "Copies this program, your signing key locked with the admin password, and your \
                 issued-keys log to the stick. At a customer's PC, run it from the stick and \
                 enter the password. Nothing is installed or left on their PC.",
            );
            ui.add_space(6.0);
            if self.usb_drives.is_none() {
                self.usb_drives = Some(removable_drives());
            }
            ui.horizontal(|ui| {
                ui.label("USB drive");
                ui.add(
                    egui::TextEdit::singleline(&mut self.usb_target)
                        .hint_text(r"e.g. E:\")
                        .desired_width(120.0),
                );
                let drives = self.usb_drives.clone().unwrap_or_default();
                if drives.is_empty() {
                    ui.label(RichText::new("No USB stick found").weak());
                }
                for drive in drives {
                    if ui.small_button(&drive).clicked() {
                        self.usb_target = drive;
                    }
                }
                if ui.small_button("Refresh").clicked() {
                    self.usb_drives = Some(removable_drives());
                }
            });
            ui.add_space(6.0);
            if ui.button("Set up USB stick").clicked()
                && let Some(secret) = &self.secret
            {
                let target = PathBuf::from(self.usb_target.trim());
                let already = target
                    .join(altpos_license::USB_FOLDER)
                    .join(altpos_license::PORTABLE_KEYS)
                    .join(altpos_license::LOCKED_FILE)
                    .exists();
                self.security_result = Some(if self.usb_target.trim().is_empty() {
                    Err("Choose the USB drive first.".into())
                } else if already {
                    setup_usb(&target, secret, "").map(|s| {
                        format!(
                            "This stick was already set up. Updated the program in {}; its keys, password and log were kept.",
                            s.folder.display()
                        )
                    })
                } else {
                    self.passwords_ok().and_then(|()| {
                        setup_usb(&target, secret, &self.new_password).map(|s| {
                            format!(
                                "Done. Run {}\\altpos-license-gui.exe from the stick. Keep a backup copy of that folder somewhere safe.",
                                s.folder.display()
                            )
                        })
                    })
                });
                if matches!(self.security_result, Some(Ok(_))) {
                    self.new_password.clear();
                    self.new_password2.clear();
                }
            }
            ui.add_space(10.0);
            ui.separator();
        }

        if plain {
            ui.label(RichText::new("Protect the key in this folder").strong());
            ui.label(
                "Locks signing.key with the admin password above, so nobody can make keys from \
                 this folder without it. Keep a backup of the folder first.",
            );
            ui.add_space(6.0);
            if ui.button("Lock this folder's key").clicked()
                && let Some(secret) = &self.secret
            {
                self.security_result = Some(self.passwords_ok().and_then(|()| {
                    protect_here(secret, &self.new_password).map(|path| {
                        self.key_file = KeyFile::Locked(path);
                        "Locked. You'll be asked for the password each time the program starts."
                            .to_string()
                    })
                }));
                if matches!(self.security_result, Some(Ok(_))) {
                    self.new_password.clear();
                    self.new_password2.clear();
                }
            }
        } else {
            ui.label(
                RichText::new("The signing key here is locked with the admin password.")
                    .color(GREEN),
            );
        }

        if let Some(result) = &self.security_result {
            ui.add_space(8.0);
            match result {
                Ok(msg) => ui.label(RichText::new(msg).color(GREEN)),
                Err(e) => ui.label(RichText::new(e).color(RED)),
            };
        }
    }
}

/// Removable drives (USB sticks), e.g. ["E:\"]. Asks Windows via fsutil,
/// which needs no admin rights; other drives are left out.
fn removable_drives() -> Vec<String> {
    (b'D'..=b'Z')
        .map(char::from)
        .filter(|c| PathBuf::from(format!("{c}:\\")).is_dir())
        .filter(|c| is_removable(*c))
        .map(|c| format!("{c}:\\"))
        .collect()
}

#[cfg(windows)]
fn is_removable(letter: char) -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new("fsutil")
        .args(["fsinfo", "drivetype", &format!("{letter}:")])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("Removable"))
}

#[cfg(not(windows))]
fn is_removable(_letter: char) -> bool {
    false
}

/// A ready-to-send message with the key and how to enter it.
fn customer_message(l: &lic::License, key: &str) -> String {
    format!(
        "Your AltPOS license key for {} (license #{}, {}):\n\n{key}\n\n\
         To activate: sign in to AltPOS as the owner, open Settings → License, \
         paste the whole key into \"License key\", and press \"Activate license\".\n\
         This key works only on the PC with Machine ID {}.",
        l.customer,
        l.license_no,
        match l.expires {
            None => "lifetime".to_string(),
            Some(d) => format!("valid until {d}"),
        },
        lic::format_machine_id(&l.machine)
    )
}
