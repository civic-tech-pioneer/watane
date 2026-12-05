//! P17 in a preview (TECHNICAL 9, F-MAKE-4): a mod that imports `identity-sign` never reaches a
//! real identity. The contract host is the preview host (host 2.6), so with no fake both
//! functions say `no-identity`, and only an explicit fake of the file gives a signature.
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let destination = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &destination);
        } else {
            fs::copy(entry.path(), destination).unwrap();
        }
    }
}
fn holder(temp: &Path) -> PathBuf {
    let dir = temp.join("signer-holder");
    copy(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/signer-holder"),
        &dir,
    );
    fs::create_dir(dir.join("tests")).unwrap();
    dir
}
fn run(
    dir: &Path,
    contract: &serde_json::Value,
) -> (watane_dev::contract::ContractReport, Vec<String>) {
    fs::write(dir.join("tests/holder.json"), contract.to_string()).unwrap();
    let slug = "signer-holder".parse().unwrap();
    let (report, problems) = watane_dev::contract::contract_tests(dir, &slug).unwrap();
    (report, problems.iter().map(|p| p.message.clone()).collect())
}

#[test]
fn p17_preview_no_real_identity() {
    let temp = tempfile::tempdir().unwrap();
    // A real identity: a home whose own key exists. The preview never opens it.
    let real = temp.path().join("watane-home");
    fs::create_dir_all(real.join("log")).unwrap();
    let seed = real.join("log/identity.key");
    fs::write(&seed, [7u8; 32]).unwrap();
    let dir = holder(temp.path());
    let sign = json!({"purpose": "attitudes/vote", "bytes": [121, 101, 115]});
    // No fake: `no-identity` for both functions.
    let (report, problems) = run(
        &dir,
        &json!({"steps": [
            {"call": "api.key", "returns": "{\"err\":\"no-identity\"}"},
            {"call": "api.sign", "args": sign, "returns": "{\"err\":\"no-identity\"}"},
        ]}),
    );
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!((report.passed, report.failed), (2, 0));
    // An explicit fake of the file: its contract test sees the faked signature.
    let signature: Vec<u8> = (0..64).collect();
    let fake = json!({"watane:host/identity-sign": {
        "own-public-key": {"ok": "fake-key"},
        "sign": {"ok": {"asker": "local/signer-holder", "signature": signature}},
    }});
    let shown = format!(
        "{{\"ok\":{{\"asker\":\"local/signer-holder\",\"signature\":[{}]}}}}",
        signature
            .iter()
            .map(u8::to_string)
            .collect::<Vec<_>>()
            .join(",")
    );
    let (report, problems) = run(
        &dir,
        &json!({"fakes": fake, "steps": [
            {"call": "api.key", "returns": "{\"ok\":\"fake-key\"}"},
            {"call": "api.sign", "args": sign, "returns": shown},
        ]}),
    );
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!((report.passed, report.failed), (2, 0));
    assert_eq!(fs::read(&seed).unwrap(), [7u8; 32]);
}
