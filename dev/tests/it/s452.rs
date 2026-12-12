//! DEV-F-48: kernel-shaped async offers contract through Harness fakes (TECHNICAL 8.1).
#![allow(clippy::unwrap_used, reason = "test fixtures may panic")]

use crate::{in_process, support};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

fn copy_folder(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let destination = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_folder(&entry.path(), &destination);
        } else {
            fs::copy(entry.path(), destination).unwrap();
        }
    }
}

fn run(dir: &Path, contract: Value) -> (i32, Value) {
    fs::create_dir_all(dir.join("tests")).unwrap();
    fs::write(dir.join("tests/c.json"), contract.to_string()).unwrap();
    in_process::dev(
        dir,
        &["test", "--json"],
        &[
            ("WATANE_DEV_CACHE", Some(support::cache().as_os_str())),
            ("WATANE_DEV_UNIT_SECONDS", None),
        ],
    )
}

#[test]
fn dev_f_48_async_agent_collects_offered_profiles_from_contract_fake() {
    // DEV-F-48 (part): the fake is a bare list and no fake gives an empty list.
    let temp = tempfile::tempdir().unwrap();
    let source =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../host/tests/fixtures/mods/s452-kernel");
    let kernel = temp.path().join("s452-kernel");
    copy_folder(&source, &kernel);
    let offer = json!({"name":"p","description":"Profile","profile":"# p"});
    for contract in [
        json!({"steps":[{"call":"api.profiles","returns":[]}]}),
        json!({"fakes":{"mods:agent/offers":{"profiles":[offer.clone()]}},
               "steps":[{"call":"api.profiles","returns":[offer.clone()]}]}),
    ] {
        let (code, result) = run(&kernel, contract);
        assert_eq!(code, 0, "{result}");
        assert_eq!(result["result"]["contract"]["passed"], 1, "{result}");
    }
    let (code, result) = run(
        &kernel,
        json!({"fakes":{"mods:agent/offers":{"profiles":{"ok":[offer]}}},
               "steps":[{"call":"api.profiles","fails":"$.ok: expected list"}]}),
    );
    assert_eq!(code, 0, "{result}");
    assert_eq!(result["result"]["contract"]["passed"], 1, "{result}");
}
