//! The P17 grant: import-derived, JSON, text, order, release tag `[8]`, limit 88, manage refusal.
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use std::fs;
use std::path::Path;
use watane_pkg::*;

const HOST: &str = "package watane:host@0.1.0;
interface state { get: func(key: string) -> option<list<u8>>; }
interface manage { names: func() -> list<string>; }
interface identity-sign { own-public-key: func() -> string; }";
const GOLDEN: &str = concat!(
    "8c016568656c6c6f65302e312e306548656c6c6f6b536179732068656c6c6f2e5820",
    "0866e9df433265eaf0d959c589d82f1c2020d5b07faf7a530b012ec9f62ff87b",
    "189ff4808080f6"
);

fn hex(s: &str) -> Vec<u8> {
    data_encoding::HEXLOWER.decode(s.as_bytes()).unwrap()
}
fn with_grants(body: &[u8]) -> Vec<u8> {
    let mut b = hex(GOLDEN);
    b.splice(71..72, body.iter().copied());
    b
}
fn put(dir: &Path, file: &str, bytes: &str) {
    let path = dir.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}
fn world(imports: &[&str]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    put(
        dir.path(),
        "mod.toml",
        "name = 'Hello'\nsummary = 'Signs.'\n",
    );
    put(dir.path(), "ui/index.html", "<p>hi</p>\n");
    put(dir.path(), "logic/Cargo.toml", "");
    let imports: String = imports
        .iter()
        .map(|i| format!("import watane:host/{i}@0.1.0; "))
        .collect();
    put(
        dir.path(),
        "wit/world.wit",
        &format!(
            "package mods:hello@0.1.0;\ninterface api {{ count: func() -> u32; }}\nworld hello {{ {imports}export api; }}"
        ),
    );
    put(dir.path(), "wit/deps/watane-host/host.wit", HOST);
    dir
}

#[test]
fn ac1_import_derives_identity_sign() {
    let d = world(&["state", "identity-sign"]);
    assert_eq!(
        Mod::read(d.path()).unwrap().grants(),
        vec![Grant::Storage, Grant::IdentitySign]
    );
    let d = world(&["state"]);
    assert_eq!(Mod::read(d.path()).unwrap().grants(), vec![Grant::Storage]);
}

#[test]
fn ac2_json_text_order() {
    let grant = Grant::IdentitySign;
    assert_eq!(
        serde_json::to_string(&grant).unwrap(),
        r#"{"kind":"identity-sign"}"#
    );
    assert_eq!(
        serde_json::from_str::<Grant>(r#"{"kind":"identity-sign"}"#).unwrap(),
        grant
    );
    assert_eq!(grant.to_string(), "identity-sign");
    assert!(Grant::FollowedKeys < grant);
    assert!(grant.same_authority(&grant));
}

#[test]
fn ac3_release_tag_eight_and_limit() {
    let mut r = Release::decode(&hex(GOLDEN)).unwrap();
    r.grants = vec![Grant::Storage, Grant::IdentitySign];
    let want = with_grants(&hex("828100 8108".replace(' ', "").as_str()));
    assert_eq!(r.encode(), want);
    assert_eq!(Release::decode(&want).unwrap().grants, r.grants);
    let e = Release::decode(&with_grants(&hex("8281088107"))).unwrap_err();
    assert!(e.to_string().contains("ascending"), "{e}");
    let list = |n: usize| {
        let mut body = vec![0x98, n as u8];
        for i in 0..n {
            let host = format!("h{i:02}.example");
            body.extend([0x82, 0x01, 0x60 + host.len() as u8]);
            body.extend(host.as_bytes());
        }
        with_grants(&body)
    };
    assert_eq!(Release::decode(&list(88)).unwrap().grants.len(), 88);
    let _ = Release::decode(&list(89)).unwrap_err();
    assert_eq!(Release::decode(&hex(GOLDEN)).unwrap().encode(), hex(GOLDEN));
}

#[test]
fn ac4_manage_and_identity_sign_are_refused_together() {
    for ok in [&["state", "manage"][..], &["state", "identity-sign"][..]] {
        let _ = Mod::read(world(ok).path()).unwrap();
    }
    let d = world(&["state", "manage", "identity-sign"]);
    let Err(ModError::Invalid(v)) = Mod::read(d.path()) else {
        panic!("expected refusal");
    };
    assert_eq!(v.len(), 1, "{v:?}");
    assert_eq!(v[0].rule, Rule::Import);
    assert!(v[0].message.contains("identity-sign"), "{:?}", v[0]);
}
