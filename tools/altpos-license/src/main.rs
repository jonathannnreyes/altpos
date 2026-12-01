//! AltPOS license issuer (command line). Run from the repo root with
//! `npm run license -- <command>`. The window app is `npm run license:app`.

use std::process::ExitCode;

use altpos_license::{
    KeyFile, Term, expiry_text, inspect, issue, key_file, keygen, lic, load_plain, protect_here,
    public_key_rust, unlock,
};
use chrono::NaiveDate;

const USAGE: &str = "\
AltPOS license issuer

  keygen
      Create the signing key (once). Prints the public key for src-tauri/src/license.rs.
  pubkey
      Print the public key again.
  issue --machine <MACHINE-ID> --customer <NAME> (--lifetime | --days <N> | --until <YYYY-MM-DD>)
      Make a license key for one PC. Logged to issued.csv.
  inspect <KEY>
      Check a key and show what it licenses.
  protect
      Lock the signing key with an admin password (asked twice).

Keys folder: %USERPROFILE%\\.altpos-license (override with ALTPOS_LICENSE_DIR).
For a window instead: npm run license:app";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("keygen") => cmd_keygen(),
        Some("pubkey") => open_secret().map(|s| println!("{}", public_key_rust(&s))),
        Some("protect") => cmd_protect(),
        Some("issue") => cmd_issue(&args[1..]),
        Some("inspect") => cmd_inspect(&args[1..].join(" ")),
        _ => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("error: {msg}");
            ExitCode::FAILURE
        }
    }
}

/// The signing key, asking for the admin password if it is locked.
fn open_secret() -> Result<lic::Secret, String> {
    match key_file()? {
        KeyFile::Missing => Err("no signing key found. Run keygen first.".into()),
        KeyFile::Plain(path) => load_plain(&path),
        KeyFile::Locked(path) => {
            let password = rpassword::prompt_password("Admin password: ")
                .map_err(|e| format!("can't read the password: {e}"))?;
            unlock(&path, &password)
        }
    }
}

fn cmd_protect() -> Result<(), String> {
    let KeyFile::Plain(path) = key_file()? else {
        return Err("there is no unprotected signing.key here to lock.".into());
    };
    let secret = load_plain(&path)?;
    let first = rpassword::prompt_password("New admin password: ").map_err(|e| e.to_string())?;
    let second = rpassword::prompt_password("Same password again: ").map_err(|e| e.to_string())?;
    if first != second {
        return Err("the passwords don't match.".into());
    }
    let locked = protect_here(&secret, &first)?;
    println!("Locked: {}", locked.display());
    println!(
        "The plain signing.key was removed. Don't forget the password: it can't be recovered."
    );
    Ok(())
}

fn cmd_keygen() -> Result<(), String> {
    let (path, secret) = keygen()?;
    println!("Created {}", path.display());
    println!("BACK UP THIS FOLDER somewhere safe and private. Never share signing.key.\n");
    println!("Public key for src-tauri/src/license.rs:");
    println!("{}", public_key_rust(&secret));
    Ok(())
}

fn flag<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .map(String::as_str)
}

fn cmd_issue(args: &[String]) -> Result<(), String> {
    let machine = flag(args, "--machine").ok_or("--machine is required")?;
    let customer = flag(args, "--customer").ok_or("--customer is required")?;
    let term = if args.iter().any(|a| a == "--lifetime") {
        Term::Lifetime
    } else if let Some(days) = flag(args, "--days") {
        Term::Days(days.parse().map_err(|_| "--days needs a number")?)
    } else if let Some(until) = flag(args, "--until") {
        Term::Until(
            NaiveDate::parse_from_str(until, "%Y-%m-%d").map_err(|_| "--until needs YYYY-MM-DD")?,
        )
    } else {
        return Err("choose --lifetime, --days <N> or --until <YYYY-MM-DD>".into());
    };

    let done = issue(&open_secret()?, machine, customer, term)?;
    let l = &done.license;
    println!("License #{} for {}", l.license_no, l.customer);
    println!("Machine ID: {}", lic::format_machine_id(&l.machine));
    println!("Expires: {}", expiry_text(l.expires));
    println!("\n{}\n", done.key);
    println!("Logged in {}", done.log.display());
    Ok(())
}

fn cmd_inspect(key: &str) -> Result<(), String> {
    let l = inspect(&open_secret()?, key)?;
    println!("Valid AltPOS license");
    println!("  License #:  {}", l.license_no);
    println!("  Customer:   {}", l.customer);
    println!("  Machine ID: {}", lic::format_machine_id(&l.machine));
    println!("  Issued:     {}", l.issued);
    println!("  Expires:    {}", expiry_text(l.expires));
    Ok(())
}
