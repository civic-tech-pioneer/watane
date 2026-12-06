//! P21 followed read grant format and import checks (TECHNICAL 4.5, 5.1, 7.3).
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use std::fs;
use std::path::Path;
use watane_pkg::{Grant, Mod, ModError, Release, Rule};

fn put(root: &Path, name: &str, body: &str) {
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

#[test]
fn import_json_and_release_tag() {
    assert_eq!(
        serde_json::to_string(&Grant::FollowedRead).unwrap(),
        r#"{"kind":"followed-read"}"#
    );
    assert_eq!(
        serde_json::from_str::<Grant>(r#"{"kind":"followed-read"}"#).unwrap(),
        Grant::FollowedRead
    );
    assert_eq!(Grant::FollowedRead.to_string(), "followed-read");
    assert!(Grant::PickedFolder < Grant::FollowedRead);
    let golden = data_encoding::HEXLOWER
        .decode(
            concat!(
                "8c016568656c6c6f65302e312e306548656c6c6f6b536179732068656c6c6f2e5820",
                "0866e9df433265eaf0d959c589d82f1c2020d5b07faf7a530b012ec9f62ff87b",
                "189ff4808080f6"
            )
            .as_bytes(),
        )
        .unwrap();
    let mut release = Release::decode(&golden).unwrap();
    release.grants = vec![Grant::FollowedRead];
    let encoded = release.encode();
    assert!(encoded.windows(3).any(|s| s == [0x81, 0x81, 10]));
    assert_eq!(Release::decode(&encoded).unwrap().grants, release.grants);
}

#[test]
fn world_import_derives_only_followed_read() {
    let dir = tempfile::tempdir().unwrap();
    put(
        dir.path(),
        "mod.toml",
        "name = 'Hello'\nsummary = 'Reads follows.'\n",
    );
    put(dir.path(), "ui/index.html", "<p>hello</p>");
    put(dir.path(), "logic/Cargo.toml", "");
    put(
        dir.path(),
        "wit/world.wit",
        "package mods:hello@0.1.0; interface api { count: func() -> u32; } world hello { import watane:host/followed-read@0.1.0; export api; }",
    );
    put(
        dir.path(),
        "wit/deps/watane-host/host.wit",
        "package watane:host@0.1.0; interface followed-read { get: func(key: string, path: string) -> list<u8>; }",
    );
    assert_eq!(
        Mod::read(dir.path()).unwrap().grants(),
        vec![Grant::FollowedRead]
    );
}

#[test]
fn wasi_http_import_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    put(
        dir.path(),
        "mod.toml",
        "name = 'Hello'\nsummary = 'HTTP.'\n",
    );
    put(dir.path(), "ui/index.html", "<p>hello</p>");
    put(dir.path(), "logic/Cargo.toml", "");
    for (interface, declaration) in [
        (
            "outgoing-handler",
            "interface outgoing-handler { f: func(); }",
        ),
        ("types", "interface types { f: func(); }"),
    ] {
        put(
            dir.path(),
            "wit/world.wit",
            &format!(
                "package mods:hello@0.1.0; interface api {{ count: func() -> u32; }} world hello {{ import wasi:http/{interface}@0.2.0; export api; }}"
            ),
        );
        put(
            dir.path(),
            "wit/deps/http/http.wit",
            &format!("package wasi:http@0.2.0; {declaration}"),
        );
        let Err(ModError::Invalid(violations)) = Mod::read(dir.path()) else {
            panic!("expected import refusal")
        };
        assert!(violations.iter().any(|v| v.rule == Rule::Import));
        assert!(!violations.iter().any(|v| v.rule == Rule::Http));
    }
}
