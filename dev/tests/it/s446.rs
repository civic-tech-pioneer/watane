//! S446 template and allowlist contract checks (TECHNICAL 4.1, 6.2).
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use std::fs;
use std::process::Command;

// DEV-F-6 (part): new writes an async 0.2.0 world and the matching guest.
#[test]
fn dev_f_6_s446_new_writes_async_host_world() {
    let temp = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_watane-dev"))
        .current_dir(temp.path())
        .args(["new", "counter", "--json"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    let dir = temp.path().join("counter");
    let world = fs::read_to_string(dir.join("wit/world.wit")).unwrap();
    assert!(world.contains("add: async func() -> u32"));
    assert!(world.contains("watane:host/state@0.2.0"));
    assert_eq!(
        fs::read_to_string(dir.join("wit/deps/watane-host/host.wit")).unwrap(),
        include_str!("../../../host/wit/v0.2.0/host.wit")
    );
    assert!(
        fs::read_to_string(dir.join("logic/src/lib.rs"))
            .unwrap()
            .contains("async fn add()")
    );
}

// DEV-F-12 (part): the embedded allowlist includes the async guest's direct crates.
#[test]
fn dev_f_12_s446_allowlist_has_async_guest_crates() {
    let manifest = watane_dev::allowlist::MANIFEST;
    assert!(manifest.contains("features = [\"async-spawn\"]"));
    assert!(manifest.contains("futures = \"=0.3.31\""));
}
