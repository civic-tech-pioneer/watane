//! Offline reader detach and bounded-write contract fakes (TECHNICAL 8.1).
#![allow(clippy::unwrap_used, reason = "test fixtures may panic")]

use serde_json::json;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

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
                {"call": "api.reader-ended", "returns": "Ok(End::ReaderGone)"},
                {"call": "api.reader-write", "returns": "Err(Error::TimedOut)"}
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
            "steps": [{"call": "api.reader-write", "fails": "not-the-real-error"}]
        })
        .to_string(),
    )
    .unwrap();
    let slug = "async-page".parse().unwrap();
    let (report, problems) = watane_dev::contract::contract_tests(&dir, &slug).unwrap();
    assert_eq!((report.files, report.passed, report.failed), (1, 0, 1));
    let got = report.failures[0]
        .got
        .as_ref()
        .and_then(|v| v.as_str())
        .unwrap();
    assert!(got.contains("expected variant"), "{got}");
    for case in [
        "bad-key",
        "unknown",
        "not-page",
        "too-large",
        "timed-out",
        "reader-gone",
        "replaced",
        "refused",
    ] {
        assert!(got.contains(case), "missing {case}: {got}");
    }
    assert!(
        problems
            .iter()
            .any(|problem| problem.code == watane_dev::outcome::Code::TestContract)
    );
}

// DEV-F-60 (part): the Harness gives an attachment a finite, deterministic body.
#[test]
fn dev_f_60_synthetic_attach_has_finite_stream_and_later_reader_gone() {
    // A red Harness regression must not leave the whole test binary stuck on
    // an open component stream. Run the contract in a killable child process.
    if std::env::var_os("WATANE_S460_ATTACH_CHILD").is_none() {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "s460::dev_f_60_synthetic_attach_has_finite_stream_and_later_reader_gone",
                "--nocapture",
            ])
            .env("WATANE_S460_ATTACH_CHILD", "1")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let started = Instant::now();
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                let output = child.wait_with_output().unwrap();
                assert!(
                    status.success(),
                    "{}\n{}",
                    String::from_utf8_lossy(&output.stdout),
                    String::from_utf8_lossy(&output.stderr)
                );
                return;
            }
            if started.elapsed() >= Duration::from_secs(30) {
                child.kill().unwrap();
                let output = child.wait_with_output().unwrap();
                panic!(
                    "reader attachment did not finish in 30 s: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }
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
            "fakes": {"watane:host/reader-stream": {}},
            "steps": [
                {"call":"api.reader-open","returns":true},
                {"call":"api.reader-attach","returns":{"reader":1,"body":{"stream":[]}}},
                {"call":"api.reader-ended","returns":"Ok(End::ReaderGone)"},
                {"call":"api.reader-write","returns":"Err(Error::ReaderGone)"}
            ]
        })
        .to_string(),
    )
    .unwrap();
    let slug = "async-page".parse().unwrap();
    let (report, problems) = watane_dev::contract::contract_tests(&dir, &slug).unwrap();
    assert_eq!(
        (report.files, report.passed, report.failed),
        (1, 4, 0),
        "{report:?} {problems:?}"
    );
}

// DEV-F-60 (part): without the fake key, a contract page cannot invent attachment.
#[test]
fn dev_f_60_no_fake_cannot_attach_without_a_page() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("async-page");
    copy_tree(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../host/tests/fixtures/mods/async-page"),
        &dir,
    );
    fs::create_dir_all(dir.join("tests")).unwrap();
    fs::write(
        dir.join("tests/reader.json"),
        json!({"steps":[
            {"call":"api.reader-open","returns":true},
            {"call":"api.reader-attach-without-page","returns":true}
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

// DEV-F-60 (part): host-owned attach/open/close cannot be faked in a contract file.
#[test]
fn dev_f_60_reader_stream_rejects_non_fakeable_functions_at_file_read() {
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
            "fakes":{"watane:host/reader-stream":{"attach":{"reader":999}}},
            "steps":[{"call":"api.reader-open","returns":true}]
        })
        .to_string(),
    )
    .unwrap();
    let slug = "async-page".parse().unwrap();
    let (report, problems) = watane_dev::contract::contract_tests(&dir, &slug).unwrap();
    assert_eq!(
        (report.files, report.passed, report.failed),
        (1, 0, 0),
        "{report:?} {problems:?}"
    );
    let problem = problems
        .iter()
        .find(|problem| problem.code == watane_dev::outcome::Code::TestContractFile)
        .expect("non-fakeable function is a file error");
    assert!(problem.message.contains("attach"), "{problem:?}");
    assert!(
        problem.message.contains("reader-ended, write"),
        "{problem:?}"
    );
}
