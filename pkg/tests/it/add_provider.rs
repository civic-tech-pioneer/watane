#![allow(clippy::unwrap_used, reason = "tests may panic")]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use watane_pkg::{Mod, ModError, PublisherKey, Rule, add_provider};
fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut result = BTreeMap::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            result.insert(path.file_name().unwrap().into(), Vec::new());
            for (p, b) in snapshot(&path) {
                result.insert(PathBuf::from(path.file_name().unwrap()).join(p), b);
            }
        } else {
            result.insert(path.file_name().unwrap().into(), fs::read(&path).unwrap());
        }
    }
    result
}
fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap() {
        let p = e.unwrap().path();
        let dest = to.join(p.file_name().unwrap());
        if p.is_dir() {
            copy(&p, &dest);
        } else {
            fs::copy(p, dest).unwrap();
        }
    }
}
fn setup() -> (tempfile::TempDir, tempfile::TempDir, Mod) {
    let p = tempfile::tempdir().unwrap();
    copy(&fixture("reading-list"), p.path());
    let provider = Mod::read(p.path()).unwrap();
    let c = tempfile::tempdir().unwrap();
    copy(&fixture("hello"), c.path());
    (p, c, provider)
}
fn setup_mod() -> (tempfile::TempDir, tempfile::TempDir, Mod) {
    let p = tempfile::tempdir().unwrap();
    copy(&fixture("recommendations"), p.path());
    let provider = Mod::read(p.path()).unwrap();
    let c = tempfile::tempdir().unwrap();
    copy(&fixture("hello"), c.path());
    (p, c, provider)
}
#[test]
fn ac1_copies_provider_and_host_pkg_f_18() {
    let (p, c, m) = setup();
    add_provider(c.path(), &m, None).unwrap();
    let expected: BTreeMap<_, _> = fs::read_dir(p.path().join("wit"))
        .unwrap()
        .map(Result::unwrap)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "wit"))
        .map(|p| (PathBuf::from(p.file_name().unwrap()), fs::read(p).unwrap()))
        .collect();
    assert_eq!(snapshot(&c.path().join("wit/deps/reading-list")), expected);
    assert_eq!(
        snapshot(&c.path().join("wit/deps/watane-host")),
        snapshot(&p.path().join("wit/deps/watane-host"))
    );
    assert_eq!(
        fs::read_to_string(c.path().join("deps.json")).unwrap(),
        "{\n  \"mods:reading-list\": null\n}\n"
    );
}
#[test]
fn ac2_idempotent() {
    let (_p, c, m) = setup();
    add_provider(c.path(), &m, None).unwrap();
    let before = snapshot(c.path());
    add_provider(c.path(), &m, None).unwrap();
    assert_eq!(snapshot(c.path()), before);
}
#[test]
fn ac3_conflict_writes_nothing() {
    let (_p, c, m) = setup();
    fs::create_dir_all(c.path().join("wit/deps/watane-host")).unwrap();
    fs::write(c.path().join("wit/deps/watane-host/host.wit"), "different").unwrap();
    let before = snapshot(c.path());
    let Err(ModError::Invalid(v)) = add_provider(c.path(), &m, None) else {
        panic!("expected conflict")
    };
    assert_eq!(v.len(), 1);
    assert_eq!(v[0].rule, Rule::Provider);
    assert_eq!(v[0].file, "wit/deps/watane-host");
    assert_eq!(snapshot(c.path()), before);
    assert!(!c.path().join("deps.json").exists());
}
#[test]
fn s446_legacy_provider_coexists_with_async_host_wit() {
    let (_p, c, m) = setup();
    fs::create_dir_all(c.path().join("wit/deps/watane-host")).unwrap();
    fs::write(
        c.path().join("wit/deps/watane-host/host.wit"),
        include_str!("../../../host/wit/v0.2.0/host.wit"),
    )
    .unwrap();
    fs::write(
        c.path().join("wit/world.wit"),
        "package mods:hello@0.1.0;\ninterface api { get: async func() -> u32; }\nworld hello { import watane:host/state@0.2.0; export api; }\n",
    )
    .unwrap();
    fs::create_dir_all(c.path().join("logic")).unwrap();
    fs::write(c.path().join("logic/Cargo.toml"), "").unwrap();
    add_provider(c.path(), &m, None).unwrap();
    assert_eq!(
        snapshot(&c.path().join("wit/deps/watane-host")),
        BTreeMap::from([(
            PathBuf::from("host.wit"),
            include_bytes!("../../../host/wit/v0.2.0/host.wit").to_vec()
        )])
    );
    assert!(!c.path().join("wit/deps/watane-host-v0-1").exists());
    assert!(!c.path().join("wit/deps/reading-list").exists());
    assert_eq!(
        fs::read_to_string(c.path().join("deps.json")).unwrap(),
        "{\n  \"mods:reading-list\": null\n}\n"
    );
    let consumer = Mod::read(c.path()).unwrap();
    assert!(consumer.world().calls.is_empty());
}
#[test]
fn regress_s446_p1_2_release_is_not_a_preview_sidecar() {
    let (_p, c, m) = setup();
    fs::create_dir_all(c.path().join("wit/deps/watane-host")).unwrap();
    fs::write(
        c.path().join("wit/deps/watane-host/host.wit"),
        include_str!("../../../host/wit/v0.2.0/host.wit"),
    )
    .unwrap();
    fs::write(c.path().join("wit/world.wit"),
        "package mods:hello@0.1.0; interface api { get: async func() -> u32; } world hello { import watane:host/state@0.2.0; export api; }").unwrap();
    fs::create_dir_all(c.path().join("logic")).unwrap();
    fs::write(c.path().join("logic/Cargo.toml"), "").unwrap();
    let Err(ModError::Invalid(violations)) =
        add_provider(c.path(), &m, Some(PublisherKey::from_bytes([1; 32])))
    else {
        panic!("a released provider must not become a sidecar");
    };
    assert_eq!(
        (violations[0].rule, violations[0].file.as_str()),
        (Rule::Provider, "wit/deps/watane-host")
    );
    assert!(!c.path().join("deps.json").exists());
}

#[test]
fn regress_s446_legacy_provider_at_0_3_0_is_a_preview_sidecar() {
    let (p, c, _) = setup();
    let world = p.path().join("wit/world.wit");
    let text = fs::read_to_string(&world).unwrap();
    fs::write(
        &world,
        text.replace("mods:reading-list@0.1.0", "mods:reading-list@0.3.0"),
    )
    .unwrap();
    let m = Mod::read(p.path()).unwrap();
    fs::create_dir_all(c.path().join("wit/deps/watane-host")).unwrap();
    fs::write(
        c.path().join("wit/deps/watane-host/host.wit"),
        include_str!("../../../host/wit/v0.2.0/host.wit"),
    )
    .unwrap();
    fs::write(c.path().join("wit/world.wit"),
        "package mods:hello@0.1.0;\ninterface api { get: async func() -> u32; }\nworld hello { import watane:host/state@0.2.0; export api; }\n").unwrap();
    fs::create_dir_all(c.path().join("logic")).unwrap();
    fs::write(c.path().join("logic/Cargo.toml"), "").unwrap();
    assert!(add_provider(c.path(), &m, None).unwrap());
    assert!(!c.path().join("wit/deps/reading-list").exists());
    assert_eq!(
        fs::read_to_string(c.path().join("deps.json")).unwrap(),
        "{\n  \"mods:reading-list\": null\n}\n"
    );
}

#[test]
fn regress_s446_p1_2_released_unused_member_is_invalid() {
    let (_p, c, _m) = setup();
    fs::create_dir_all(c.path().join("wit/deps/watane-host")).unwrap();
    fs::write(
        c.path().join("wit/deps/watane-host/host.wit"),
        include_str!("../../../host/wit/v0.2.0/host.wit"),
    )
    .unwrap();
    fs::write(c.path().join("wit/world.wit"),
        "package mods:hello@0.1.0; interface api { get: async func() -> u32; } world hello { import watane:host/state@0.2.0; export api; }").unwrap();
    fs::create_dir_all(c.path().join("logic")).unwrap();
    fs::write(c.path().join("logic/Cargo.toml"), "").unwrap();
    fs::write(
        c.path().join("deps.json"),
        "{\"mods:reading-list\":\"yryonyebyryonyebyryonyebyryonyebyryonyebyryonyebyryo\"}",
    )
    .unwrap();
    let error = Mod::read(c.path()).unwrap_err().to_string();
    assert!(error.contains("imports none of its interfaces"), "{error}");
}
#[test]
fn ac2_s402_fix2_unnamed_differing_copy_is_replaced() {
    let (p, c, m) = setup_mod();
    fs::create_dir_all(c.path().join("wit/deps/reading-list")).unwrap();
    fs::write(c.path().join("wit/deps/reading-list/host.wit"), "different").unwrap();
    fs::write(c.path().join("wit/deps/reading-list/stale.wit"), "stale").unwrap();
    fs::write(c.path().join("deps.json"), r#"{"mods:other":null}"#).unwrap();
    add_provider(c.path(), &m, None).unwrap();
    assert_eq!(
        snapshot(&c.path().join("wit/deps/reading-list")),
        snapshot(&p.path().join("wit/deps/reading-list"))
    );
    assert_eq!(
        fs::read_to_string(c.path().join("deps.json")).unwrap(),
        "{\n  \"mods:other\": null,\n  \"mods:recommendations\": null\n}\n"
    );
}
#[cfg(unix)]
#[test]
fn ac4_s402_fix2_link_at_unnamed_copy_is_unlinked_not_followed() {
    let (p, c, m) = setup_mod();
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("keep.wit"), "keep").unwrap();
    fs::create_dir_all(c.path().join("wit/deps")).unwrap();
    std::os::unix::fs::symlink(outside.path(), c.path().join("wit/deps/reading-list")).unwrap();
    add_provider(c.path(), &m, None).unwrap();
    assert_eq!(
        snapshot(&c.path().join("wit/deps/reading-list")),
        snapshot(&p.path().join("wit/deps/reading-list"))
    );
    assert_eq!(snapshot(outside.path()).len(), 1);
    assert_eq!(fs::read(outside.path().join("keep.wit")).unwrap(), b"keep");
}
#[test]
fn ac4_preserves_members_canonically() {
    let (_p, c, m) = setup();
    fs::write(
        c.path().join("deps.json"),
        r#"{"mods:tags":null,"mods:aaa":null}"#,
    )
    .unwrap();
    add_provider(c.path(), &m, None).unwrap();
    assert_eq!(
        fs::read_to_string(c.path().join("deps.json")).unwrap(),
        "{\n  \"mods:aaa\": null,\n  \"mods:reading-list\": null,\n  \"mods:tags\": null\n}\n"
    );
}
#[test]
fn ac5_publisher_text() {
    let (_p, c, m) = setup();
    add_provider(c.path(), &m, Some(PublisherKey::from_bytes([1; 32]))).unwrap();
    assert_eq!(
        fs::read_to_string(c.path().join("deps.json")).unwrap(),
        "{\n  \"mods:reading-list\": \"yryonyebyryonyebyryonyebyryonyebyryonyebyryonyebyryo\"\n}\n"
    );
}
#[test]
fn ac6_consumer_can_call_and_subscribe_pkg_f_1() {
    let (_p, c, m) = setup();
    add_provider(c.path(), &m, None).unwrap();
    fs::copy(
        fixture("recommendations").join("wit/world.wit"),
        c.path().join("wit/world.wit"),
    )
    .unwrap();
    fs::create_dir_all(c.path().join("logic")).unwrap();
    fs::write(c.path().join("logic/Cargo.toml"), "").unwrap();
    let consumer = Mod::read(c.path()).unwrap();
    assert_eq!(
        consumer.world().calls[0].to_string(),
        "mods:reading-list/books@0.1.0"
    );
    assert_eq!(
        consumer.world().subscriptions[0].to_string(),
        "mods:reading-list/events@0.1.0"
    );
}
#[cfg(unix)]
#[test]
fn linked_destination_is_refused() {
    let (_p, c, m) = setup();
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("keep.wit"), "keep").unwrap();
    fs::create_dir_all(c.path().join("wit/deps")).unwrap();
    std::os::unix::fs::symlink(outside.path(), c.path().join("wit/deps/reading-list")).unwrap();
    let Err(ModError::Invalid(v)) = add_provider(c.path(), &m, None) else {
        panic!("expected path violation")
    };
    assert_eq!(v[0].rule, Rule::Path);
    assert_eq!(v[0].file, "wit/deps/reading-list");
    assert_eq!(fs::read(outside.path().join("keep.wit")).unwrap(), b"keep");
    assert!(!c.path().join("deps.json").exists());
}
#[cfg(unix)]
#[test]
fn ac4_s402_fix2_link_inside_unnamed_copy_is_unlinked_not_followed() {
    let (p, c, m) = setup_mod();
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("keep.wit"), "keep").unwrap();
    fs::create_dir_all(c.path().join("wit/deps/reading-list")).unwrap();
    std::os::unix::fs::symlink(
        outside.path().join("keep.wit"),
        c.path().join("wit/deps/reading-list/host.wit"),
    )
    .unwrap();
    add_provider(c.path(), &m, None).unwrap();
    assert_eq!(
        snapshot(&c.path().join("wit/deps/reading-list")),
        snapshot(&p.path().join("wit/deps/reading-list"))
    );
    assert_eq!(snapshot(outside.path()).len(), 1);
    assert_eq!(fs::read(outside.path().join("keep.wit")).unwrap(), b"keep");
}
#[test]
fn ac2_s402_fix2_unnamed_file_at_copy_is_replaced() {
    let (p, c, m) = setup_mod();
    fs::create_dir_all(c.path().join("wit/deps")).unwrap();
    fs::write(c.path().join("wit/deps/reading-list"), "file").unwrap();
    add_provider(c.path(), &m, None).unwrap();
    assert_eq!(
        snapshot(&c.path().join("wit/deps/reading-list")),
        snapshot(&p.path().join("wit/deps/reading-list"))
    );
}
#[test]
fn ac3_s402_fix2_named_equal_copy_is_kept() {
    let (p, c, m) = setup_mod();
    copy(
        &p.path().join("wit/deps/reading-list"),
        &c.path().join("wit/deps/reading-list"),
    );
    fs::write(c.path().join("deps.json"), r#"{"mods:reading-list":null}"#).unwrap();
    add_provider(c.path(), &m, None).unwrap();
    assert_eq!(
        snapshot(&c.path().join("wit/deps/reading-list")),
        snapshot(&p.path().join("wit/deps/reading-list"))
    );
}
#[cfg(unix)]
#[test]
fn ac3_s402_fix2_named_link_at_copy_is_refused() {
    let (_p, c, m) = setup_mod();
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("keep.wit"), "keep").unwrap();
    fs::create_dir_all(c.path().join("wit/deps")).unwrap();
    std::os::unix::fs::symlink(outside.path(), c.path().join("wit/deps/reading-list")).unwrap();
    fs::write(c.path().join("deps.json"), r#"{"mods:reading-list":null}"#).unwrap();
    let before = snapshot(outside.path());
    let Err(ModError::Invalid(v)) = add_provider(c.path(), &m, None) else {
        panic!("expected refusal")
    };
    assert_eq!(v[0].rule, Rule::Path);
    assert_eq!(v[0].file, "wit/deps/reading-list");
    assert!(
        fs::symlink_metadata(c.path().join("wit/deps/reading-list"))
            .unwrap()
            .is_symlink()
    );
    assert!(!c.path().join("wit/deps/recommendations").exists());
    assert_eq!(snapshot(outside.path()), before);
}
#[test]
fn ac2_s402_fix4_host_copy_with_mod_line_in_comment_or_nested_package_is_refused() {
    let host = fs::read_to_string(fixture("reading-list/wit/deps/watane-host/host.wit")).unwrap();
    let texts = [
        host.clone() + "\n/*\npackage mods:watane-host@1.0.0;\n*/\n",
        host + "\npackage mods:watane-host@1.0.0 {\n  interface x {}\n}\n",
        "package mods:other@1.0.0;\ninterface x {}\n".to_owned(),
    ];
    for text in texts {
        let (p, c, m) = setup();
        fs::write(p.path().join("wit/deps/watane-host/host.wit"), &text).unwrap();
        fs::create_dir_all(c.path().join("wit/deps/watane-host")).unwrap();
        fs::write(c.path().join("wit/deps/watane-host/host.wit"), "different").unwrap();
        let before = snapshot(c.path());
        let Err(ModError::Invalid(v)) = add_provider(c.path(), &m, None) else {
            panic!("expected conflict for {text:?}")
        };
        assert_eq!(
            (v[0].rule, v[0].file.as_str()),
            (Rule::Provider, "wit/deps/watane-host")
        );
        assert_eq!(snapshot(c.path()), before);
    }
}
// S402 r1 F1.1: the copy's version is its parsed declaration; comments and other packages give none.
#[test]
fn s402_r1_provider_copy_version_reads_the_parsed_declaration() {
    let dir = tempfile::tempdir().unwrap();
    let copy = dir.path().join("wit/deps/menu");
    fs::create_dir_all(&copy).unwrap();
    let slug = "menu".parse().unwrap();
    let version = |text: &str| {
        fs::write(copy.join("world.wit"), text).unwrap();
        watane_pkg::provider_copy_version(dir.path(), &slug).map(|v| v.to_string())
    };
    let real = "package mods:menu@0.0.9;\ninterface menu {}\n";
    assert_eq!(version(real).as_deref(), Some("0.0.9"));
    for faked in [
        format!("// package mods:menu@0.1.0;\n{real}"),
        format!("/*\npackage mods:menu@0.1.0;\n*/\n{real}"),
    ] {
        assert_eq!(version(&faked).as_deref(), Some("0.0.9"), "{faked}");
    }
    assert_eq!(version("package mods:other@0.1.0;\ninterface x {}\n"), None);
    assert_eq!(version("package mods:menu;\ninterface x {}\n"), None);
    assert_eq!(version("not wit"), None);
    fs::remove_dir_all(&copy).unwrap();
    assert_eq!(watane_pkg::provider_copy_version(dir.path(), &slug), None);
}
// S402 r1 P1.2: a differing mod copy that deps.json names is refused and nothing is written.
#[test]
fn ac3_s402_r1_named_differing_copy_is_refused() {
    let (_p, c, m) = setup_mod();
    fs::create_dir_all(c.path().join("wit/deps/reading-list")).unwrap();
    fs::write(c.path().join("wit/deps/reading-list/host.wit"), "different").unwrap();
    fs::write(c.path().join("deps.json"), r#"{"mods:reading-list":null}"#).unwrap();
    let before = snapshot(c.path());
    let Err(ModError::Invalid(v)) = add_provider(c.path(), &m, None) else {
        panic!("expected conflict")
    };
    assert_eq!(
        (v[0].rule, v[0].file.as_str()),
        (Rule::Provider, "wit/deps/reading-list")
    );
    assert_eq!(snapshot(c.path()), before);
}
