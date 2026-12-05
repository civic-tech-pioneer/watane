//! P17 in a preview (TECHNICAL 9, F-MAKE-4): a mod that imports `identity-sign` never reaches a
//! real identity. The contract host is the preview host (host 2.6), so with no fake both
//! functions say `no-identity`, and only an explicit fake of the file gives a signature.
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::in_process;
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
/// `watane-dev test --json` in `dir` with `contract` as its one contract file, and `WATANE_HOME`
/// and the build cache set as a person's shell would set them.
fn run(dir: &Path, home: &Path, contract: &serde_json::Value) -> serde_json::Value {
    fs::write(dir.join("tests/holder.json"), contract.to_string()).unwrap();
    let cache = home.with_file_name("cache");
    let (code, v) = in_process::dev(
        dir,
        &["test", "--json"],
        &[
            ("WATANE_HOME", Some(home.as_os_str())),
            ("WATANE_DEV_CACHE", Some(cache.as_os_str())),
        ],
    );
    assert_eq!(code, 0, "{v}");
    v["result"]["contract"].clone()
}

#[test]
fn p17_preview_no_real_identity() {
    let temp = tempfile::tempdir().unwrap();
    // A real identity in the `WATANE_HOME` the command sees. The preview never opens it.
    let real = temp.path().join("watane-home");
    let key = watane_host::watane_log::Log::open(&real.join("log"))
        .unwrap()
        .identity()
        .unwrap();
    let dir = holder(temp.path());
    let sign = json!({"purpose": "attitudes/vote", "bytes": [121, 101, 115]});
    // No fake: `no-identity` for both functions.
    let report = run(
        &dir,
        &real,
        &json!({"steps": [
            {"call": "api.key", "returns": "{\"err\":\"no-identity\"}"},
            {"call": "api.sign", "args": sign, "returns": "{\"err\":\"no-identity\"}"},
        ]}),
    );
    assert_eq!(
        (&report["passed"], &report["failed"]),
        (&json!(2), &json!(0)),
        "{report}"
    );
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
    let report = run(
        &dir,
        &real,
        &json!({"fakes": fake, "steps": [
            {"call": "api.key", "returns": "{\"ok\":\"fake-key\"}"},
            {"call": "api.sign", "args": sign, "returns": shown},
        ]}),
    );
    assert_eq!(
        (&report["passed"], &report["failed"]),
        (&json!(2), &json!(0)),
        "{report}"
    );
    let reopened = watane_host::watane_log::Log::open(&real.join("log")).unwrap();
    assert_eq!(reopened.identity(), Some(key));
}
