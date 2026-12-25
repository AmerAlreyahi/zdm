//! `latest.json`: what a release holds, and our signature under it.
//!
//! The format is fixed since 0.1.0: old copies must be able to read every later list. New facts may be added
//! inside `signed`; older copies ignore what they don't know.
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// So that a signature made for something else never counts here.
const PURPOSE: &[u8] = b"zdm-update-1\n";

/// The file as it lies on the releases page. The signature covers the exact text of `signed`.
#[derive(Serialize, Deserialize)]
pub struct SignedList {
    signed: String,
    signature: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    pub version: String,
    /// By system, such as `windows-x86_64`.
    pub files: BTreeMap<String, File>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct File {
    pub name: String,
    pub size: u64,
    /// 64 hex digits, small letters.
    pub sha256: String,
}

impl File {
    /// Only a name, no way into another folder or address.
    pub(crate) fn has_plain_name(&self) -> bool {
        let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_');
        !self.name.is_empty() && !self.name.starts_with('.') && self.name.chars().all(plain)
    }
}

/// `1.2.3`. Early versions like `1.2.3-rc1` are not offered.
fn number(version: &str) -> Option<[u64; 3]> {
    let mut parts = version.split('.');
    let mut next = || parts.next().filter(|p| p.bytes().all(|b| b.is_ascii_digit()))?.parse().ok();
    let out = [next()?, next()?, next()?];
    parts.next().is_none().then_some(out)
}

impl Release {
    pub(crate) fn number(&self) -> Option<[u64; 3]> {
        number(&self.version)
    }

    /// Only ever forwards: an old signed list can't bring back an old version.
    pub fn is_newer_than(&self, version: &str) -> bool {
        matches!((self.number(), number(version)), (Some(new), Some(old)) if new > old)
    }

    /// The page that says what is new.
    pub fn notes(&self) -> String {
        format!("{}tag/v{}", crate::RELEASES, self.version)
    }
}

impl SignedList {
    /// The release in `text`, if `public_key` signed it.
    pub fn read(text: &[u8], public_key: &str) -> Option<Release> {
        let list: Self = serde_json::from_slice(text).ok()?;
        let key = VerifyingKey::from_bytes(&unhex(public_key)?).ok()?;
        let signature = Signature::from_bytes(&unhex(&list.signature)?);
        key.verify_strict(&[PURPOSE, list.signed.as_bytes()].concat(), &signature).ok()?;
        serde_json::from_str(&list.signed).ok()
    }
}

/// `latest.json` for a release. For the person who publishes.
pub fn sign(release: &Release, private_key: &str) -> Option<String> {
    let signed = serde_json::to_string(release).ok()?;
    let signature = SigningKey::from_bytes(&unhex(private_key)?).sign(&[PURPOSE, signed.as_bytes()].concat());
    serde_json::to_string_pretty(&SignedList { signed, signature: hex(&signature.to_bytes()) }).ok()
}

/// The public half of a private key.
pub fn public_key(private_key: &str) -> Option<String> {
    Some(hex(SigningKey::from_bytes(&unhex(private_key)?).verifying_key().as_bytes()))
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex<const N: usize>(text: &str) -> Option<[u8; N]> {
    let text = text.trim().as_bytes();
    let digit = |c: u8| char::from(c).to_digit(16).map(|d| d as u8);
    let mut out = [0; N];
    if text.len() != N * 2 {
        return None;
    }
    for (byte, pair) in out.iter_mut().zip(text.chunks(2)) {
        *byte = digit(pair[0])? * 16 + digit(pair[1])?;
    }
    Some(out)
}
