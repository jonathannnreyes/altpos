//! AltPOS license keys.
//!
//! A key is a small binary payload signed with Ed25519, written as
//! `ALTPOS1-` followed by Crockford base32 in groups of five. The private key
//! stays with the seller (tools/altpos-license); the app holds only the public
//! key, so it can check keys offline but can't make them.
//!
//! Payload (version 1, big-endian):
//! `version u8 | license_no u32 | machine [u8; 10] | issued u16 | expires u16 |
//! customer_len u8 | customer utf-8`. Dates are days since 2024-01-01;
//! `expires == 0` means the license never expires.

use chrono::NaiveDate;
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use sha2::{Digest, Sha256};

pub use ed25519_dalek::{
    PUBLIC_KEY_LENGTH, SECRET_KEY_LENGTH, SigningKey as Secret, VerifyingKey as Public,
};

const VERSION: u8 = 1;
const PREFIX: &str = "ALTPOS1";
const DOMAIN: &[u8] = b"altpos-license-v1";
const MACHINE_DOMAIN: &str = "altpos-machine-v1:";
pub const MACHINE_LEN: usize = 10;
pub const MAX_CUSTOMER_BYTES: usize = 60;
const FIXED_LEN: usize = 1 + 4 + MACHINE_LEN + 2 + 2 + 1;
const SIG_LEN: usize = 64;

/// Crockford base32: no I, L, O or U, so keys survive being read aloud or retyped.
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct License {
    pub license_no: u32,
    pub machine: [u8; MACHINE_LEN],
    pub issued: NaiveDate,
    /// `None` = lifetime.
    pub expires: Option<NaiveDate>,
    pub customer: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LicenseError {
    /// Not a license key at all, or damaged in copying.
    Malformed,
    /// Made by a newer AltPOS issuer than this app understands.
    UnsupportedVersion,
    /// Well formed, but not signed by the AltPOS seller (or edited).
    BadSignature,
    /// Values that can't be encoded (issuer side).
    Invalid(String),
}

impl std::fmt::Display for LicenseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Malformed => write!(
                f,
                "this isn't a valid AltPOS license key (check it was copied in full)"
            ),
            Self::UnsupportedVersion => {
                write!(f, "this license key needs a newer version of AltPOS")
            }
            Self::BadSignature => write!(
                f,
                "this license key wasn't issued by the AltPOS supplier, or was changed"
            ),
            Self::Invalid(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for LicenseError {}

fn epoch() -> NaiveDate {
    // 2024-01-01 is always a valid date.
    NaiveDate::from_ymd_opt(2024, 1, 1).unwrap_or(NaiveDate::MIN)
}

fn to_days(date: NaiveDate) -> Result<u16, LicenseError> {
    let days = (date - epoch()).num_days();
    u16::try_from(days)
        .ok()
        .filter(|d| *d > 0)
        .ok_or_else(|| LicenseError::Invalid(format!("date {date} is out of range")))
}

fn from_days(days: u16) -> NaiveDate {
    epoch() + chrono::Days::new(u64::from(days))
}

/// The 10-byte machine fingerprint for a raw OS machine identifier.
pub fn machine_hash(raw_machine_id: &str) -> [u8; MACHINE_LEN] {
    let digest = Sha256::digest(format!("{MACHINE_DOMAIN}{}", raw_machine_id.trim()).as_bytes());
    let mut out = [0u8; MACHINE_LEN];
    out.copy_from_slice(&digest[..MACHINE_LEN]);
    out
}

/// "K7Q2-M9XH-4DPA-31VZ": the Machine ID a store reads out to the seller.
pub fn format_machine_id(machine: &[u8; MACHINE_LEN]) -> String {
    group(&encode(machine), 4)
}

pub fn parse_machine_id(text: &str) -> Result<[u8; MACHINE_LEN], LicenseError> {
    let bytes = decode(&clean(text)).ok_or(LicenseError::Malformed)?;
    bytes.try_into().map_err(|_| LicenseError::Malformed)
}

/// Signs a license and returns the key text to send to the customer.
pub fn issue(secret: &SigningKey, license: &License) -> Result<String, LicenseError> {
    let customer = license.customer.trim();
    if customer.is_empty() {
        return Err(LicenseError::Invalid("customer name is required".into()));
    }
    if customer.len() > MAX_CUSTOMER_BYTES {
        return Err(LicenseError::Invalid(format!(
            "customer name is too long (max {MAX_CUSTOMER_BYTES} bytes)"
        )));
    }
    let issued = to_days(license.issued)?;
    let expires = match license.expires {
        Some(date) if date < license.issued => {
            return Err(LicenseError::Invalid(
                "expiry is before the issue date".into(),
            ));
        }
        Some(date) => to_days(date)?,
        None => 0,
    };

    let mut payload = Vec::with_capacity(FIXED_LEN + customer.len());
    payload.push(VERSION);
    payload.extend_from_slice(&license.license_no.to_be_bytes());
    payload.extend_from_slice(&license.machine);
    payload.extend_from_slice(&issued.to_be_bytes());
    payload.extend_from_slice(&expires.to_be_bytes());
    // Checked above: at most MAX_CUSTOMER_BYTES (< 256).
    payload.push(u8::try_from(customer.len()).unwrap_or(u8::MAX));
    payload.extend_from_slice(customer.as_bytes());

    let signature = secret.sign(&signed_message(&payload));
    payload.extend_from_slice(&signature.to_bytes());
    Ok(format!("{PREFIX}-{}", group(&encode(&payload), 5)))
}

/// Checks a key's signature and returns what it licenses. It does not check
/// the machine or the dates; the app decides what those mean.
pub fn verify(public: &VerifyingKey, text: &str) -> Result<License, LicenseError> {
    let cleaned = clean(text);
    // "ALTPOS" then the version digit, which may have been retyped as I or L.
    let body = cleaned
        .strip_prefix(&PREFIX[..PREFIX.len() - 1])
        .and_then(|rest| rest.strip_prefix(['1', 'I', 'L']))
        .ok_or(LicenseError::Malformed)?;
    let bytes = decode(body).ok_or(LicenseError::Malformed)?;
    if bytes.len() < FIXED_LEN + SIG_LEN {
        return Err(LicenseError::Malformed);
    }
    if bytes[0] != VERSION {
        return Err(LicenseError::UnsupportedVersion);
    }
    let customer_len = usize::from(bytes[FIXED_LEN - 1]);
    let payload_len = FIXED_LEN + customer_len;
    if bytes.len() != payload_len + SIG_LEN {
        return Err(LicenseError::Malformed);
    }
    let (payload, sig) = bytes.split_at(payload_len);
    let sig: [u8; SIG_LEN] = sig.try_into().map_err(|_| LicenseError::Malformed)?;
    public
        .verify(&signed_message(payload), &Signature::from_bytes(&sig))
        .map_err(|_| LicenseError::BadSignature)?;

    let u16_at = |i: usize| u16::from_be_bytes([payload[i], payload[i + 1]]);
    let mut machine = [0u8; MACHINE_LEN];
    machine.copy_from_slice(&payload[5..5 + MACHINE_LEN]);
    let expires = u16_at(5 + MACHINE_LEN + 2);
    Ok(License {
        license_no: u32::from_be_bytes([payload[1], payload[2], payload[3], payload[4]]),
        machine,
        issued: from_days(u16_at(5 + MACHINE_LEN)),
        expires: (expires != 0).then(|| from_days(expires)),
        customer: String::from_utf8(payload[FIXED_LEN..].to_vec())
            .map_err(|_| LicenseError::Malformed)?,
    })
}

/// Public key from its 32 raw bytes.
pub fn public_key(bytes: &[u8; PUBLIC_KEY_LENGTH]) -> Result<VerifyingKey, LicenseError> {
    VerifyingKey::from_bytes(bytes).map_err(|_| LicenseError::Invalid("bad public key".into()))
}

fn signed_message(payload: &[u8]) -> Vec<u8> {
    [DOMAIN, payload].concat()
}

/// Upper-case, without spaces, dashes or line breaks.
fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

fn group(text: &str, size: usize) -> String {
    text.as_bytes()
        .chunks(size)
        .map(|c| String::from_utf8_lossy(c).into_owned())
        .collect::<Vec<_>>()
        .join("-")
}

fn encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 8 / 5 + 1);
    let (mut buffer, mut bits) = (0u32, 0u32);
    for &b in bytes {
        buffer = (buffer << 8) | u32::from(b);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(char::from(ALPHABET[((buffer >> bits) & 31) as usize]));
        }
    }
    if bits > 0 {
        out.push(char::from(ALPHABET[((buffer << (5 - bits)) & 31) as usize]));
    }
    out
}

fn decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 5 / 8);
    let (mut buffer, mut bits) = (0u32, 0u32);
    for c in text.chars() {
        // Crockford: read I/L as 1 and O as 0.
        let c = match c {
            'I' | 'L' => '1',
            'O' => '0',
            other => other,
        };
        let value = ALPHABET.iter().position(|&a| char::from(a) == c)?;
        buffer = (buffer << 5) | u32::try_from(value).ok()?;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push(((buffer >> bits) & 0xFF) as u8);
        }
        buffer &= (1 << bits) - 1;
    }
    Some(out)
}

/// Builds a signing key from its 32 secret bytes (issuer side).
pub fn signing_key(bytes: &[u8; SECRET_KEY_LENGTH]) -> SigningKey {
    SigningKey::from_bytes(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand_core::OsRng;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap_or(NaiveDate::MIN)
    }

    fn sample() -> License {
        License {
            license_no: 42,
            machine: machine_hash("1234-abcd"),
            issued: date(2026, 11, 30),
            expires: Some(date(2027, 11, 30)),
            customer: "Sari-Sari ni Aling Nena".into(),
        }
    }

    #[test]
    fn round_trip() -> Result<(), LicenseError> {
        let secret = SigningKey::generate(&mut OsRng);
        let key = issue(&secret, &sample())?;
        assert!(key.starts_with("ALTPOS1-"));
        assert_eq!(verify(&secret.verifying_key(), &key)?, sample());

        let lifetime = License {
            expires: None,
            ..sample()
        };
        let key = issue(&secret, &lifetime)?;
        assert_eq!(verify(&secret.verifying_key(), &key)?.expires, None);
        Ok(())
    }

    #[test]
    fn tolerant_of_copying() -> Result<(), LicenseError> {
        let secret = SigningKey::generate(&mut OsRng);
        let key = issue(&secret, &sample())?;
        let messy = format!(
            "  {}\n",
            key.to_lowercase().replace('-', " - ").replace('1', "l")
        );
        assert_eq!(verify(&secret.verifying_key(), &messy)?, sample());
        Ok(())
    }

    #[test]
    fn tampering_and_wrong_key_fail() -> Result<(), LicenseError> {
        let secret = SigningKey::generate(&mut OsRng);
        let key = issue(&secret, &sample())?;

        // Change one character inside the payload.
        let mut chars: Vec<char> = key.chars().collect();
        let i = 12;
        chars[i] = if chars[i] == 'A' { 'B' } else { 'A' };
        let tampered: String = chars.into_iter().collect();
        assert_eq!(
            verify(&secret.verifying_key(), &tampered),
            Err(LicenseError::BadSignature)
        );

        let other = SigningKey::generate(&mut OsRng);
        assert_eq!(
            verify(&other.verifying_key(), &key),
            Err(LicenseError::BadSignature)
        );

        assert_eq!(
            verify(&secret.verifying_key(), "hello"),
            Err(LicenseError::Malformed)
        );
        assert_eq!(
            verify(&secret.verifying_key(), &key[..key.len() - 10]),
            Err(LicenseError::Malformed)
        );
        Ok(())
    }

    #[test]
    fn issuer_rejects_bad_input() {
        let secret = SigningKey::generate(&mut OsRng);
        let long = License {
            customer: "x".repeat(61),
            ..sample()
        };
        assert!(matches!(
            issue(&secret, &long),
            Err(LicenseError::Invalid(_))
        ));
        let blank = License {
            customer: "  ".into(),
            ..sample()
        };
        assert!(matches!(
            issue(&secret, &blank),
            Err(LicenseError::Invalid(_))
        ));
        let backwards = License {
            expires: Some(date(2025, 1, 1)),
            ..sample()
        };
        assert!(matches!(
            issue(&secret, &backwards),
            Err(LicenseError::Invalid(_))
        ));
    }

    #[test]
    fn machine_id_round_trip() -> Result<(), LicenseError> {
        let m = machine_hash("{0F3C-guid}");
        let text = format_machine_id(&m);
        assert_eq!(text.len(), 19);
        assert_eq!(parse_machine_id(&text)?, m);
        assert_eq!(parse_machine_id(&text.to_lowercase().replace('-', ""))?, m);
        assert!(parse_machine_id("ABCD").is_err());
        Ok(())
    }
}
