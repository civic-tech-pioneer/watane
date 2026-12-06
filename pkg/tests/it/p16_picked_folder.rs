//! The P16 import-derived folder grant, release tag [9] and JSON spelling.
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use std::fs;
use std::path::Path;
use watane_pkg::{Grant, Mod, Release};

#[test]
fn grant_has_literal_json_and_text() {
    assert_eq!(
        serde_json::to_string(&Grant::PickedFolder).unwrap(),
        r#"{"kind":"picked-folder"}"#
    );
    assert_eq!(
        serde_json::from_str::<Grant>(r#"{"kind":"picked-folder"}"#).unwrap(),
        Grant::PickedFolder
    );
    assert_eq!(Grant::PickedFolder.to_string(), "picked-folder");
    assert!(Grant::IdentitySign < Grant::PickedFolder);
}

#[test]
fn release_tag_nine_round_trips() {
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
    release.grants = vec![Grant::IdentitySign, Grant::PickedFolder];
    let encoded = release.encode();
    assert!(encoded.windows(5).any(|s| s == [0x82, 0x81, 8, 0x81, 9]));
    assert_eq!(Release::decode(&encoded).unwrap().grants, release.grants);
    let tag = encoded
        .windows(5)
        .position(|s| s == [0x82, 0x81, 8, 0x81, 9])
        .unwrap()
        + 4;
    let mut duplicated = encoded.clone();
    duplicated[tag - 2] = 9;
    assert!(Release::decode(&duplicated).is_err(), "duplicate [9][9]");
    let mut unordered = encoded.clone();
    unordered[tag - 2] = 9;
    unordered[tag] = 8;
    assert!(Release::decode(&unordered).is_err(), "out of order [9][8]");
    let mut unknown = encoded.clone();
    unknown[tag] = 11;
    assert!(Release::decode(&unknown).is_err(), "unknown grant tag [11]");
}

fn put(root: &Path, name: &str, body: &str) {
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

#[test]
fn import_derives_grant_without_a_path_field() {
    let dir = tempfile::tempdir().unwrap();
    put(
        dir.path(),
        "mod.toml",
        "name = 'Hello'\nsummary = 'Has a folder.'\n",
    );
    put(dir.path(), "ui/index.html", "<p>hello</p>");
    put(dir.path(), "logic/Cargo.toml", "");
    put(
        dir.path(),
        "wit/world.wit",
        "package mods:hello@0.1.0; interface api { count: func() -> u32; } world hello { import watane:host/picked-folder@0.1.0; export api; }",
    );
    put(
        dir.path(),
        "wit/deps/watane-host/host.wit",
        "package watane:host@0.1.0; interface picked-folder { read: func(path: string) -> list<u8>; }",
    );
    assert_eq!(
        Mod::read(dir.path()).unwrap().grants(),
        vec![Grant::PickedFolder]
    );
    put(
        dir.path(),
        "mod.toml",
        "name = 'Hello'\nsummary = 'Has a folder.'\npicked_folder = '/tmp/supplied'\n",
    );
    assert!(
        Mod::read(dir.path()).is_err(),
        "mod.toml must not supply a folder path"
    );
}
