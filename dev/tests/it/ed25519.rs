#![allow(clippy::unwrap_used, reason = "tests may panic")]
//! A mod verifies an Ed25519 signature with the allowlisted `ed25519-compact` (S398, DEV-F-11,
//! DEV-F-12, DEV-F-16, TECHNICAL 6.2).

use crate::support;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const DEP: &str = "ed25519-compact = { version = \"=2.6.1\", default-features = false }";
const LOGIC: &str = r#"
pub fn verify(public_key: &[u8], message: &[u8], signature: &[u8]) -> bool {
    let (Ok(key), Ok(sig)) = (
        ed25519_compact::PublicKey::from_slice(public_key),
        ed25519_compact::Signature::from_slice(signature),
    ) else {
        return false;
    };
    key.verify(message, &sig).is_ok()
}

#[cfg(test)]
mod ed25519_tests {
    use super::verify;

    // RFC 8032 section 7.1, TEST 2.
    const PK: &str = "3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c";
    const SIG: &str = "92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00";

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn rfc8032_test2_good_signature_passes() {
        assert!(verify(&hex(PK), &[0x72], &hex(SIG)));
    }

    #[test]
    fn a_changed_message_key_or_signature_byte_fails() {
        assert!(!verify(&hex(PK), &[0x73], &hex(SIG)));
        let mut pk = hex(PK);
        pk[0] ^= 1;
        assert!(!verify(&pk, &[0x72], &hex(SIG)));
        let mut sig = hex(SIG);
        sig[10] ^= 1;
        assert!(!verify(&hex(PK), &[0x72], &sig));
    }
}
"#;

fn new_mod(temp: &Path, dependency: &str) -> PathBuf {
    let dir = temp.join("signer");
    let o = Command::new(env!("CARGO_BIN_EXE_watane-dev"))
        .current_dir(temp)
        .args(["new", "signer", "--json"])
        .output()
        .unwrap();
    assert!(o.status.success());
    let manifest = dir.join("logic/Cargo.toml");
    let text = fs::read_to_string(&manifest).unwrap();
    fs::write(
        &manifest,
        text.replace(
            "[dependencies]\n",
            &format!("[dependencies]\n{dependency}\n"),
        ),
    )
    .unwrap();
    let lib = dir.join("logic/src/lib.rs");
    let mut source = fs::read_to_string(&lib).unwrap();
    source.push_str(LOGIC);
    fs::write(&lib, source).unwrap();
    dir
}

fn test(dir: &Path, cache: &Path) -> (i32, Value) {
    let o = Command::new(env!("CARGO_BIN_EXE_watane-dev"))
        .current_dir(dir)
        .args(["test", "--json"])
        .env("WATANE_DEV_CACHE", cache)
        .output()
        .unwrap();
    (
        o.status.code().unwrap(),
        serde_json::from_slice(&o.stdout)
            .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&o.stderr))),
    )
}

#[test]
#[ignore = "slow: a real offline build and Wasmtime unit run with the allowlisted crate, then a second build in a fresh cache"]
fn ac1_and_ac5_mod_verifies_rfc8032_vector_and_builds_identical_wasm_dev_f_11_dev_f_12_dev_f_16() {
    let temp = tempfile::tempdir().unwrap();
    let dir = new_mod(temp.path(), DEP);
    let (status, v) = test(&dir, support::cache());
    assert_eq!(status, 0, "{v}");
    assert_eq!(v["result"]["unit"]["failed"], 0, "{v}");
    assert!(v["result"]["unit"]["passed"].as_u64().unwrap() >= 4, "{v}");
    let first = fs::read(dir.join("logic.wasm")).unwrap();
    fs::remove_file(dir.join("logic.wasm")).unwrap();
    let (status, v) = test(&dir, &temp.path().join("fresh-cache"));
    assert_eq!(status, 0, "{v}");
    assert_eq!(first, fs::read(dir.join("logic.wasm")).unwrap());
}

#[test]
#[ignore = "slow: the real cargo resolution refuses the crate's default and random features"]
fn ac4_default_and_random_features_are_refused_with_the_allowlist_fix_dev_f_11() {
    for dependency in [
        "ed25519-compact = \"=2.6.1\"",
        "ed25519-compact = { version = \"=2.6.1\", default-features = false, features = [\"random\"] }",
    ] {
        let temp = tempfile::tempdir().unwrap();
        let dir = new_mod(temp.path(), dependency);
        let (status, v) = test(&dir, support::cache());
        assert_eq!(status, 1, "{dependency}: {v}");
        assert_eq!(v["ok"], false, "{v}");
        assert_eq!(v["errors"][0]["code"], "build.resolve", "{v}");
        let fix = v["errors"][0]["fix"].as_str().unwrap();
        assert!(
            fix.starts_with("Use only the crates and features of the allowlist: ")
                && fix.contains("ed25519-compact 2.6.1"),
            "{fix}"
        );
        assert!(!dir.join("logic.wasm").exists());
    }
}
