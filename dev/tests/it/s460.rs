//! Offline reader detach and bounded-write contract fakes (TECHNICAL 8.1).
#![allow(clippy::unwrap_used, reason = "test fixtures may panic")]

use serde_json::json;
use std::fs;
use std::path::Path;
use std::time::Duration;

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

// DEV-F-60 (part): a malformed write fake is refused while the file is read.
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
                "write": {"err": "slow"}
            }},
            "steps": [{"call": "api.reader-write"}]
        })
        .to_string(),
    )
    .unwrap();
    let slug = "async-page".parse().unwrap();
    let (report, problems) = watane_dev::contract::contract_tests(&dir, &slug).unwrap();
    assert_eq!((report.files, report.passed, report.failed), (1, 0, 0));
    let problem = problems
        .iter()
        .find(|problem| problem.code == watane_dev::outcome::Code::TestContractFile)
        .expect("a malformed write fake is a contract-file error");
    let got = problem.message.as_str();
    assert!(got.contains("bad_request"), "{got}");
    assert!(got.contains("expected variant"), "{got}");
    assert!(!got.contains('\n'), "one-line error: {got}");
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
}

// DEV-F-60 (part): the Harness gives an attachment a finite, deterministic body.
#[test]
fn dev_f_60_synthetic_attach_has_finite_stream_and_later_reader_gone() {
    // The contract runner reads streams to their end. Keep the hang guard at
    // this boundary while exercising it in-process, without a child binary.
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
    let (done, wait) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        let _temp = temp;
        let slug = "async-page".parse().unwrap();
        let _ = done.send(watane_dev::contract::contract_tests(&dir, &slug));
    });
    let (report, problems) = wait
        .recv_timeout(Duration::from_secs(30))
        .expect("reader attachment contract did not finish in 30 s")
        .unwrap();
    worker.join().unwrap();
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
