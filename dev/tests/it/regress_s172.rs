//! Regressions found by the S172 acceptance run.
#![allow(clippy::unwrap_used, reason = "tests may panic")]
use serde_json::Value;
use std::path::Path;
use std::process::Command;

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

#[test]
#[ignore = "slow: needs WATANE_BIN; serve without answer flags after a run with them"]
fn regress_s172_serve_without_answers_does_not_inherit_fake_answers() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("agent");
    copy(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../host/tests/fixtures/mods/agent"),
        &dir,
    );
    std::fs::create_dir_all(dir.join("tests")).unwrap();
    std::fs::write(
        dir.join("tests/ask.json"),
        r#"{"fakes":{"watane:host/agent-access":{"ask":{"ok":"s1"}}},"steps":[{"call":"api.manage","returns":{"ok":"s1"}}]}"#,
    )
    .unwrap();
    let run = |args: &[&str]| -> Value {
        let out = Command::new(env!("CARGO_BIN_EXE_watane-dev"))
            .current_dir(&dir)
            .env("WATANE_DEV_CACHE", temp.path().join("cache"))
            .env(
                "WATANE_BIN",
                std::env::var_os("WATANE_BIN").expect("set WATANE_BIN"),
            )
            .args(args)
            .output()
            .unwrap();
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let first = run(&["serve", "--json", "--profile-manager-answer", "allow"]);
    assert_eq!(first["ok"], true, "{first}");
    let second = run(&["serve", "--json"]);
    let _ = run(&["serve", "--stop", "--json"]);
    assert_eq!(second["ok"], true, "{second}");
    assert_eq!(second["result"]["reused"], false, "{second}");
}
