//! For the person who publishes. The private key is a file with 64 hex digits, never an argument.
//!
//! `sign <key file>` prints the public key.
//! `sign <key file> <version> <system>=<file>...` prints `latest.json`.
use std::collections::BTreeMap;
use std::path::Path;
use zdm_update::{PUBLIC_KEY, Release, SignedList, describe, public_key, sign};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [key, rest @ ..] = &args[..] else {
        return Err("sign <key file> [<version> <system>=<file>...]".into());
    };
    let key = std::fs::read_to_string(key).map_err(|e| e.to_string())?;
    let public = public_key(&key).ok_or("the key file must hold 64 hex digits")?;
    let [version, files @ ..] = rest else {
        println!("{public}");
        return Ok(());
    };
    if public != PUBLIC_KEY {
        return Err("this isn't the key that is built into ZDM: no copy would accept the update".into());
    }
    let mut list = BTreeMap::new();
    for file in files {
        let (system, path) = file.split_once('=').ok_or("write <system>=<file>")?;
        list.insert(system.to_owned(), describe(Path::new(path)).map_err(|e| format!("{path}: {e}"))?);
    }
    let text = sign(&Release { version: version.clone(), files: list }, &key).ok_or("signing failed")?;
    SignedList::read(text.as_bytes(), PUBLIC_KEY).ok_or("the signature doesn't hold")?;
    println!("{text}");
    Ok(())
}
