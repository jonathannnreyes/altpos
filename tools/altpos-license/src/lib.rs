//! AltPOS license issuing, shared by the command-line tool (`main.rs`) and the
//! window app (`bin/altpos-license-gui.rs`).
//!
//! Where the signing key is found, in order:
//! 1. the folder in the ALTPOS_LICENSE_DIR environment variable;
//! 2. a `keys` folder next to the program, if it holds a signing key (the
//!    portable USB set-up, so nothing is read from or left on the PC);
//! 3. `%USERPROFILE%\.altpos-license\`.
//!
//! The key is stored either plain (`signing.key`) or locked with the admin
//! password (`signing.key.locked`: Argon2id + ChaCha20-Poly1305). Back the
//! folder up: without the signing key, no new key will work in the released app.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

pub use altpos_license_core as lic;
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use chrono::{Local, NaiveDate};
use rand_core::{OsRng, RngCore};

const LOG_HEADER: &str = "license_no,issued,customer,machine_id,expires,key";
pub const PLAIN_FILE: &str = "signing.key";
pub const LOCKED_FILE: &str = "signing.key.locked";
pub const LOG_FILE: &str = "issued.csv";
/// Folder name beside the program on a USB stick.
pub const PORTABLE_KEYS: &str = "keys";
pub const USB_FOLDER: &str = "AltPOS License Generator";
pub const MIN_PASSWORD: usize = 10;
const LOCKED_HEADER: &str = "ALTPOS-SIGNING-KEY-LOCKED v1";

/// How long a new license lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Term {
    Lifetime,
    Days(u64),
    Until(NaiveDate),
}

/// A key that was just issued and logged.
#[derive(Debug, Clone)]
pub struct Issued {
    pub license: lic::License,
    pub key: String,
    pub log: PathBuf,
}

/// One row of issued.csv.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogRow {
    pub license_no: u32,
    pub issued: String,
    pub customer: String,
    pub machine_id: String,
    pub expires: String,
    pub key: String,
}

/// What kind of signing key the keys folder holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyFile {
    Missing,
    /// Not password-protected.
    Plain(PathBuf),
    /// Needs the admin password.
    Locked(PathBuf),
}

fn has_key(dir: &Path) -> bool {
    dir.join(LOCKED_FILE).exists() || dir.join(PLAIN_FILE).exists()
}

/// The `keys` folder beside the running program, if it holds a key.
pub fn portable_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?.join(PORTABLE_KEYS);
    has_key(&dir).then_some(dir)
}

pub fn keys_dir() -> Result<PathBuf, String> {
    if let Some(dir) = std::env::var_os("ALTPOS_LICENSE_DIR") {
        return Ok(PathBuf::from(dir));
    }
    if let Some(dir) = portable_dir() {
        return Ok(dir);
    }
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .ok_or("can't find your user folder; set ALTPOS_LICENSE_DIR")?;
    Ok(PathBuf::from(home).join(".altpos-license"))
}

/// True when running from a USB set-up (keys beside the program).
pub fn is_portable() -> bool {
    std::env::var_os("ALTPOS_LICENSE_DIR").is_none() && portable_dir().is_some()
}

pub fn key_file() -> Result<KeyFile, String> {
    let dir = keys_dir()?;
    Ok(if dir.join(LOCKED_FILE).exists() {
        KeyFile::Locked(dir.join(LOCKED_FILE))
    } else if dir.join(PLAIN_FILE).exists() {
        KeyFile::Plain(dir.join(PLAIN_FILE))
    } else {
        KeyFile::Missing
    })
}

pub fn log_path() -> Result<PathBuf, String> {
    Ok(keys_dir()?.join(LOG_FILE))
}

pub fn load_plain(path: &Path) -> Result<lic::Secret, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("can't read {} ({e})", path.display()))?;
    let bytes: [u8; lic::SECRET_KEY_LENGTH] = hex::decode(text.trim())
        .ok()
        .and_then(|b| b.try_into().ok())
        .ok_or_else(|| format!("{} is damaged", path.display()))?;
    Ok(lic::signing_key(&bytes))
}

fn derive(password: &str, salt: &[u8]) -> Result<[u8; 32], String> {
    // ~64 MiB and a few passes: slow enough to make guessing expensive.
    let params = Params::new(64 * 1024, 3, 1, Some(32)).map_err(|e| e.to_string())?;
    let mut out = [0u8; 32];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(password.as_bytes(), salt, &mut out)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

/// The locked-file text for a signing key and password.
pub fn lock(secret: &lic::Secret, password: &str) -> Result<String, String> {
    check_password(password)?;
    let mut salt = [0u8; 16];
    let mut nonce = [0u8; 12];
    OsRng.fill_bytes(&mut salt);
    OsRng.fill_bytes(&mut nonce);
    let key = derive(password, &salt)?;
    let data = ChaCha20Poly1305::new(Key::from_slice(&key))
        .encrypt(Nonce::from_slice(&nonce), secret.to_bytes().as_slice())
        .map_err(|_| "couldn't encrypt the signing key".to_string())?;
    Ok(format!(
        "{LOCKED_HEADER}\nsalt={}\nnonce={}\ndata={}\n",
        hex::encode(salt),
        hex::encode(nonce),
        hex::encode(data)
    ))
}

/// Opens a locked signing key with the admin password.
pub fn unlock(path: &Path, password: &str) -> Result<lic::Secret, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("can't read {} ({e})", path.display()))?;
    unlock_text(&text, password)
}

fn unlock_text(text: &str, password: &str) -> Result<lic::Secret, String> {
    let damaged = || "the locked signing key file is damaged".to_string();
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some(LOCKED_HEADER) {
        return Err(damaged());
    }
    let mut field = |name: &str| -> Result<Vec<u8>, String> {
        let line = lines.next().ok_or_else(damaged)?;
        let value = line.trim().strip_prefix(name).ok_or_else(damaged)?;
        hex::decode(value).map_err(|_| damaged())
    };
    let (salt, nonce, data) = (field("salt=")?, field("nonce=")?, field("data=")?);
    if nonce.len() != 12 {
        return Err(damaged());
    }
    let key = derive(password, &salt)?;
    let plain = ChaCha20Poly1305::new(Key::from_slice(&key))
        .decrypt(Nonce::from_slice(&nonce), data.as_slice())
        .map_err(|_| "Wrong password.".to_string())?;
    let bytes: [u8; lic::SECRET_KEY_LENGTH] = plain.try_into().map_err(|_| damaged())?;
    Ok(lic::signing_key(&bytes))
}

pub fn check_password(password: &str) -> Result<(), String> {
    if password.chars().count() < MIN_PASSWORD {
        return Err(format!(
            "Use a password of at least {MIN_PASSWORD} characters."
        ));
    }
    Ok(())
}

/// Replaces this folder's plain `signing.key` with a password-locked copy.
pub fn protect_here(secret: &lic::Secret, password: &str) -> Result<PathBuf, String> {
    let dir = keys_dir()?;
    let locked = dir.join(LOCKED_FILE);
    fs::write(&locked, lock(secret, password)?)
        .map_err(|e| format!("can't write {}: {e}", locked.display()))?;
    // Only remove the plain key once the locked copy opens with the password.
    unlock(&locked, password)?;
    let plain = dir.join(PLAIN_FILE);
    if plain.exists() {
        fs::remove_file(&plain).map_err(|e| format!("can't remove {}: {e}", plain.display()))?;
    }
    Ok(locked)
}

/// What setting up a USB stick did.
#[derive(Debug, Clone)]
pub struct UsbSetup {
    pub folder: PathBuf,
    /// False when the stick was already set up: only the program was updated.
    pub new_keys: bool,
}

/// Puts the generator, a password-locked signing key and the keys log in
/// `<target>\AltPOS License Generator\`. If the stick already has keys, only
/// the program is updated.
pub fn setup_usb(target: &Path, secret: &lic::Secret, password: &str) -> Result<UsbSetup, String> {
    if !target.is_dir() {
        return Err(format!(
            "{} isn't a folder or drive that exists. Plug in the USB stick and check the drive letter.",
            target.display()
        ));
    }
    let folder = target.join(USB_FOLDER);
    let keys = folder.join(PORTABLE_KEYS);
    let exists = has_key(&keys);
    if !exists {
        check_password(password)?;
    }
    fs::create_dir_all(&keys).map_err(|e| format!("can't create {}: {e}", keys.display()))?;

    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let name = exe
        .file_name()
        .ok_or("can't find this program's file name")?;
    let dest = folder.join(name);
    if dest != exe {
        fs::copy(&exe, &dest).map_err(|e| format!("can't copy the program: {e}"))?;
    }
    if !exists {
        fs::write(keys.join(LOCKED_FILE), lock(secret, password)?)
            .map_err(|e| format!("can't write the locked key: {e}"))?;
        let log = log_path()?;
        if log.exists() {
            fs::copy(&log, keys.join(LOG_FILE))
                .map_err(|e| format!("can't copy {LOG_FILE}: {e}"))?;
        }
        fs::write(
            folder.join("README.txt"),
            "AltPOS License Generator (portable)\r\n\r\n\
             Run the program in this folder and enter the admin password.\r\n\
             keys\\signing.key.locked is your password-locked signing key.\r\n\
             keys\\issued.csv lists every license key made from this stick.\r\n\r\n\
             Nothing is installed on the PC. Keep a backup of this folder.\r\n",
        )
        .map_err(|e| format!("can't write README.txt: {e}"))?;
    }
    Ok(UsbSetup {
        folder,
        new_keys: !exists,
    })
}

/// The public key as the `PUBLIC_KEY` line for src-tauri/src/license.rs.
pub fn public_key_rust(secret: &lic::Secret) -> String {
    let bytes = secret.verifying_key().to_bytes();
    let list = bytes
        .iter()
        .map(|b| format!("0x{b:02x}"))
        .collect::<Vec<_>>();
    let mut out = String::from("pub const PUBLIC_KEY: [u8; 32] = [\n");
    for chunk in list.chunks(8) {
        out.push_str(&format!("    {},\n", chunk.join(", ")));
    }
    out.push_str("];");
    out
}

/// Creates the signing key (plain). Refuses to replace an existing one.
pub fn keygen() -> Result<(PathBuf, lic::Secret), String> {
    let dir = keys_dir()?;
    if has_key(&dir) {
        return Err(format!(
            "{} already has a signing key. Keys issued with it would stop working if it were replaced, so it won't be overwritten.",
            dir.display()
        ));
    }
    let path = dir.join(PLAIN_FILE);
    fs::create_dir_all(&dir).map_err(|e| format!("can't create {}: {e}", dir.display()))?;
    let mut bytes = [0u8; lic::SECRET_KEY_LENGTH];
    OsRng.fill_bytes(&mut bytes);
    fs::write(&path, hex::encode(bytes)).map_err(|e| format!("can't write key: {e}"))?;
    Ok((path, lic::signing_key(&bytes)))
}

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

/// Signs a key for one PC and appends it to issued.csv.
pub fn issue(
    secret: &lic::Secret,
    machine_text: &str,
    customer: &str,
    term: Term,
) -> Result<Issued, String> {
    let machine = lic::parse_machine_id(machine_text).map_err(|_| {
        format!(
            "\"{}\" isn't a Machine ID (expected 16 letters/digits like K7Q2-M9XH-4DPA-31VZ)",
            machine_text.trim()
        )
    })?;
    let customer = customer.trim().to_string();
    let issued = today();
    let expires = match term {
        Term::Lifetime => None,
        Term::Days(0) => return Err("the number of days must be at least 1".into()),
        Term::Days(days) => Some(issued + chrono::Days::new(days)),
        Term::Until(date) if date < issued => {
            return Err(format!("the end date {date} is in the past"));
        }
        Term::Until(date) => Some(date),
    };

    let log = log_path()?;
    let license_no = read_log(&log)?
        .iter()
        .map(|r| r.license_no)
        .max()
        .unwrap_or(0)
        + 1;
    let license = lic::License {
        license_no,
        machine,
        issued,
        expires,
        customer,
    };
    let key = lic::issue(secret, &license).map_err(|e| capitalize(&e.to_string()))?;
    append_log(&log, &license, &key)?;
    Ok(Issued { license, key, log })
}

fn append_log(log: &Path, license: &lic::License, key: &str) -> Result<(), String> {
    let new_log = !log.exists();
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
        .map_err(|e| format!("can't open {}: {e}", log.display()))?;
    if new_log {
        writeln!(file, "{LOG_HEADER}").map_err(|e| e.to_string())?;
    }
    writeln!(
        file,
        "{},{},\"{}\",{},{},{}",
        license.license_no,
        license.issued,
        license.customer.replace('"', "\"\""),
        lic::format_machine_id(&license.machine),
        license
            .expires
            .map_or("never".to_string(), |d| d.to_string()),
        key
    )
    .map_err(|e| format!("can't write {}: {e}", log.display()))
}

/// Every key issued so far, oldest first (empty if none yet).
pub fn read_log(log: &Path) -> Result<Vec<LogRow>, String> {
    let text = match fs::read_to_string(log) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("can't read {}: {e}", log.display())),
    };
    Ok(text
        .lines()
        .skip(1)
        .filter_map(|line| {
            let f = split_csv(line);
            Some(LogRow {
                license_no: f.first()?.trim().parse().ok()?,
                issued: f.get(1)?.clone(),
                customer: f.get(2)?.clone(),
                machine_id: f.get(3)?.clone(),
                expires: f.get(4)?.clone(),
                key: f.get(5)?.clone(),
            })
        })
        .collect())
}

/// Splits one CSV line, honouring "quoted, fields" and doubled quotes.
fn split_csv(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, quoted) {
            ('"', true) if chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            ('"', _) => quoted = !quoted,
            (',', false) => fields.push(std::mem::take(&mut field)),
            _ => field.push(c),
        }
    }
    fields.push(field);
    fields
}

/// Checks a key against this signing key and returns what it licenses.
pub fn inspect(secret: &lic::Secret, key: &str) -> Result<lic::License, String> {
    lic::verify(&secret.verifying_key(), key).map_err(|e| capitalize(&e.to_string()))
}

pub fn expiry_text(expires: Option<NaiveDate>) -> String {
    expires.map_or("never (lifetime)".to_string(), |d| d.to_string())
}

fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secret() -> lic::Secret {
        let mut bytes = [0u8; 32];
        OsRng.fill_bytes(&mut bytes);
        lic::signing_key(&bytes)
    }

    #[test]
    fn locked_key_opens_only_with_the_password() -> Result<(), String> {
        let s = secret();
        let text = lock(&s, "correct horse battery")?;
        assert!(!text.contains(&hex::encode(s.to_bytes())));
        let opened = unlock_text(&text, "correct horse battery")?;
        assert_eq!(opened.to_bytes(), s.to_bytes());
        assert_eq!(
            unlock_text(&text, "wrong password!").err().as_deref(),
            Some("Wrong password.")
        );
        // Tampering is detected, not silently accepted.
        let tampered = text.replace("data=", "data=00");
        assert!(unlock_text(&tampered, "correct horse battery").is_err());
        assert!(lock(&s, "short").is_err());
        Ok(())
    }

    #[test]
    fn csv_round_trip_with_quotes_and_commas() {
        let line = r#"3,2026-11-30,"Store, ""Main"" branch",AAAA-BBBB-CCCC-DDDD,never,ALTPOS1-X"#;
        assert_eq!(
            split_csv(line),
            vec![
                "3",
                "2026-11-30",
                "Store, \"Main\" branch",
                "AAAA-BBBB-CCCC-DDDD",
                "never",
                "ALTPOS1-X"
            ]
        );
    }
}
