//! Offline reader detach and bounded-write contract fakes (TECHNICAL 8.1).
#![allow(clippy::unwrap_used, reason = "test fixtures may panic")]

use serde_json::json;
use std::fs;
use std::path::Path;

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let destination = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &destination);
        } else {
            fs::copy(entry.path(), destination).unwrap();
        }
    }
}

// DEV-F-60: the guest observes the two typed reader outcomes from a contract fake.
#[test]
fn dev_f_60_reader_drop_and_write_timeout_are_offline_contract_fakes() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("async-page");
    copy_tree(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../host/tests/fixtures/mods/async-page"),
        &dir,
    );
    fs::create_dir_all(dir.join("tests")).unwrap();
    fs::write(
        dir.join("tests/reader.json"),
        json!({
            "fakes": {"watane:host/reader-stream": {
                "write": {"err": "timed-out"},
                "reader-ended": {"ok": "reader-gone"}
            }},
            "steps": [
                {"call": "api.reader-write", "returns": "Err(Error::TimedOut)"},
                {"call": "api.reader-ended", "returns": "Ok(End::ReaderGone)"}
            ]
        })
        .to_string(),
    )
    .unwrap();
    let slug = "async-page".parse().unwrap();
    let (report, problems) = watane_dev::contract::contract_tests(&dir, &slug).unwrap();
    assert_eq!(
        (report.files, report.passed, report.failed),
        (1, 2, 0),
        "{report:?} {problems:?}"
    );
}

// DEV-F-60 (part): absent fakes use a stable real error before a channel opens.
#[test]
fn dev_f_60_unfaked_reader_calls_are_deterministic() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("async-page");
    copy_tree(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../host/tests/fixtures/mods/async-page"),
        &dir,
    );
    fs::create_dir_all(dir.join("tests")).unwrap();
    fs::write(
        dir.join("tests/reader.json"),
        json!({"steps": [
            {"call": "api.reader-write", "returns": "Err(Error::Unknown)"},
            {"call": "api.reader-ended", "returns": "Err(Error::Unknown)"}
        ]})
        .to_string(),
    )
    .unwrap();
    let slug = "async-page".parse().unwrap();
    let (report, problems) = watane_dev::contract::contract_tests(&dir, &slug).unwrap();
    assert_eq!(
        (report.files, report.passed, report.failed),
        (1, 2, 0),
        "{report:?} {problems:?}"
    );
}

// DEV-F-60 (part): a malformed fake reports the WIT decoding problem.
#[test]
fn dev_f_60_malformed_reader_fake_names_the_wit_error() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("async-page");
    copy_tree(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../host/tests/fixtures/mods/async-page"),
        &dir,
    );
    fs::create_dir_all(dir.join("tests")).unwrap();
    fs::write(
        dir.join("tests/reader.json"),
        json!({
            "fakes": {"watane:host/reader-stream": {
                "write": {"err": "not-a-reader-error"}
            }},
            "steps": [{"call": "api.reader-write", "fails": "expected variant"}]
        })
        .to_string(),
    )
    .unwrap();
    let slug = "async-page".parse().unwrap();
    let (report, problems) = watane_dev::contract::contract_tests(&dir, &slug).unwrap();
    assert_eq!(
        (report.files, report.passed, report.failed),
        (1, 1, 0),
        "{report:?} {problems:?}"
    );
}
