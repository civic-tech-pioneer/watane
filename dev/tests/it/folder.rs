//! P16 preview folder and contract fake (TECHNICAL 9; F-MAKE-4).
#![allow(clippy::unwrap_used, reason = "tests may panic")]
use crate::in_process;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let dest = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &dest);
        } else {
            fs::copy(entry.path(), dest).unwrap();
        }
    }
}
#[test]
fn folder_preview_disposable() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("real-home");
    let dir = tmp.path().join("folder-holder");
    copy(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/folder-holder"),
        &dir,
    );
    fs::create_dir(dir.join("tests")).unwrap();
    fs::write(
        dir.join("tests/folder.json"),
        json!({"steps":[
            {"call":"api.write","args":{"path":"note","bytes":[1,2]},"returns":"{\"ok\":null}"},
            {"call":"api.read","args":{"path":"note"},"returns":"{\"ok\":[1,2]}"},
        ]})
        .to_string(),
    )
    .unwrap();
    let cache = tmp.path().join("cache");
    let (code, report) = in_process::dev(
        &dir,
        &["test", "--json"],
        &[
            ("WATANE_HOME", Some(home.as_os_str())),
            ("WATANE_DEV_CACHE", Some(cache.as_os_str())),
        ],
    );
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["result"]["contract"]["failed"], json!(0), "{report}");
}

#[test]
fn s494_folder_preview_v2_list_read_write() {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("real-home");
    let dir = tmp.path().join("folder-holder-v2");
    copy(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/folder-holder-v2"),
        &dir,
    );
    fs::create_dir(dir.join("tests")).unwrap();
    fs::write(
        dir.join("tests/folder.json"),
        json!({"steps":[
            {"call":"api.write","args":{"path":"note","bytes":[4,5,6]},"returns":"{\"ok\":null}"},
            {"call":"api.read","args":{"path":"note"},"returns":"{\"ok\":[4,5,6]}"},
            {"call":"api.list","args":{"path":""},"returns":"{\"ok\":[\"note\"]}"},
        ]})
        .to_string(),
    )
    .unwrap();
    let cache = tmp.path().join("cache");
    let (code, report) = in_process::dev(
        &dir,
        &["test", "--json"],
        &[
            ("WATANE_HOME", Some(home.as_os_str())),
            ("WATANE_DEV_CACHE", Some(cache.as_os_str())),
        ],
    );
    assert_eq!(code, 0, "{report}");
    assert_eq!(report["result"]["contract"]["passed"], 3, "{report}");
    assert_eq!(report["result"]["contract"]["failed"], 0, "{report}");
    assert!(!home.exists(), "preview must not create the real home");
}
