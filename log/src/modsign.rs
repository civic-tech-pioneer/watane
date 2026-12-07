//! P17 and configuration fixed-domain messages: building and field grammar (TECHNICAL 4.4).

use crate::{Error, PublicKey};
use ed25519_dalek::{Signer, SigningKey};

const PREFIX: &[u8] = b"watane/mod-sign/1\0";
const CONFIG_PREFIX: &[u8] = b"watane/config/1\0";
const MAX_CONFIG: usize = 1_048_576;
pub(crate) const MAX_PURPOSE: usize = 64;
pub(crate) const MAX_PAYLOAD: usize = 65_536;
// The keyword list of pkg 3.1: a slug is never one of these.
const KEYWORDS: &str = "use type func u8 u16 u32 u64 s8 s16 s32 s64 f32 f64 char resource own borrow record flags variant enum bool string option result future stream error-context list map as from static interface tuple world import export package constructor include with async";

fn word_ok(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty()
        && b[0].is_ascii_lowercase()
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}
fn slug_ok(s: &str) -> bool {
    s.len() <= 40 && s.split('-').all(word_ok) && !KEYWORDS.split_whitespace().any(|w| w == s)
}
fn asker_ok(asker: &str) -> bool {
    match asker.split_once('/') {
        Some((publisher, slug)) => {
            (publisher == "local" || publisher.parse::<PublicKey>().is_ok()) && slug_ok(slug)
        }
        None => false,
    }
}
fn purpose_ok(purpose: &str) -> bool {
    !purpose.is_empty()
        && purpose.len() <= MAX_PURPOSE
        && purpose
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'/'))
        && purpose.split('/').all(|part| !part.is_empty())
}

/// The message of 4.4, or `InvalidModSign` when a field breaks its grammar.
pub(crate) fn message(asker: &str, purpose: &str, bytes: &[u8]) -> Result<Vec<u8>, Error> {
    if !asker_ok(asker) || !purpose_ok(purpose) || bytes.len() > MAX_PAYLOAD {
        return Err(Error::InvalidModSign);
    }
    let mut out = Vec::with_capacity(PREFIX.len() + 8 + asker.len() + purpose.len() + bytes.len());
    out.extend_from_slice(PREFIX);
    out.extend_from_slice(&(asker.len() as u16).to_be_bytes());
    out.extend_from_slice(asker.as_bytes());
    out.extend_from_slice(&(purpose.len() as u16).to_be_bytes());
    out.extend_from_slice(purpose.as_bytes());
    out.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    out.extend_from_slice(bytes);
    Ok(out)
}
/// The configuration message of 4.4: `watane/config/1\0` and the opaque body, 1..=1 MiB.
pub(crate) fn config_message(body: &[u8]) -> Result<Vec<u8>, Error> {
    if body.is_empty() || body.len() > MAX_CONFIG {
        return Err(Error::BadConfigurationBody);
    }
    let mut out = Vec::with_capacity(CONFIG_PREFIX.len() + body.len());
    out.extend_from_slice(CONFIG_PREFIX);
    out.extend_from_slice(body);
    Ok(out)
}
pub(crate) fn sign(key: &SigningKey, message: &[u8]) -> [u8; 64] {
    key.sign(message).to_bytes()
}
