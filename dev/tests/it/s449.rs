//! Contract coverage for the 0.2.0 HTTP Harness fake (TECHNICAL 8.1, 15.5).
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use serde_json::json;
use std::fs;
use std::path::Path;

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
fn ac3_wasi_http_fake_supplies_body_parts_and_a_later_read_error() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("accounts-v2");
    copy_tree(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../host/tests/fixtures/mods/accounts-v2"),
        &dir,
    );
    fs::write(
        dir.join("mod.toml"),
        "name = \"accounts-v2\"\nsummary = \"Fake HTTP contract fixture.\"\n\n[http]\nhosts = [\"api.example.test\"]\n",
    )
    .unwrap();
    fs::create_dir_all(dir.join("tests")).unwrap();
    let args = json!({
        "url":"https://api.example.test/file",
        "method":"GET",
        "body":""
    });
    fs::write(
        dir.join("tests/parts.json"),
        json!({
            "fakes":{"wasi:http/client":{"send":{
                "status":200,
                "headers":{"content-type":"text/plain"},
                "body":["ab","cd"]
            }}},
            "steps":[{"call":"api.direct","args":args,
                "returns":"{\"status\":200,\"body\":\"abcd\"}"}]
        })
        .to_string(),
    )
    .unwrap();
    fs::write(
        dir.join("tests/read-error.json"),
        json!({
            "fakes":{"wasi:http/client":{"send":{
                "status":200,
                "headers":{"content-type":"text/plain"},
                "body":["ab","cd"],
                "read-error":true
            }}},
            "steps":[{"call":"api.direct","args":args,"fails":true}]
        })
        .to_string(),
    )
    .unwrap();
    let slug = "accounts-v2".parse().unwrap();
    let (report, problems) = watane_dev::contract::contract_tests(&dir, &slug).unwrap();
    assert_eq!(
        (report.files, report.passed, report.failed),
        (2, 2, 0),
        "{report:?} {problems:?}"
    );
}
