//! `materialize_inputs` (TECHNICAL 4.8.1): a staging folder and verified providers become a mod folder.
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;
use watane_pkg::{Mod, ModError, PublisherKey, Rule, materialize_inputs};

const HOST: &str = "package watane:host@0.1.0;\ninterface state {}\n";

fn key() -> PublisherKey {
    PublisherKey::from_bytes([1; 32])
}
fn put(dir: &Path, rel: &str, text: &str) {
    let path = dir.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}
fn wit(slug: &str) -> String {
    wit_importing(slug, &[])
}
fn wit_importing(slug: &str, names: &[&str]) -> String {
    let imports: String = names
        .iter()
        .map(|n| format!("import mods:{n}/i@0.1.0;"))
        .collect();
    format!(
        "package mods:{slug}@0.1.0;\ninterface i {{}}\nworld {slug} {{ {imports} export i; }}\n"
    )
}
// A provider folder: its own WIT, `snapshots` as (slot, text) and the slugs its deps.json names.
fn provider(slug: &str, snapshots: &[(&str, &str)], names: &[&str]) -> (TempDir, Mod) {
    let t = tempfile::tempdir().unwrap();
    put(t.path(), "mod.toml", "name = \"P\"\nsummary = \"p\"\n");
    put(t.path(), "wit/world.wit", &wit_importing(slug, names));
    put(t.path(), "logic.wasm", "wasm");
    for (slot, text) in snapshots {
        let file = match *slot {
            "watane-host" => "host",
            _ if text.starts_with("package mods:") => "world",
            _ => slot,
        };
        put(t.path(), &format!("wit/deps/{slot}/{file}.wit"), text);
    }
    if !names.is_empty() {
        let body: Vec<String> = names
            .iter()
            .map(|n| format!("\"mods:{n}\": null"))
            .collect();
        put(t.path(), "deps.json", &format!("{{{}}}", body.join(",")));
    }
    let m = Mod::read(t.path()).unwrap();
    (t, m)
}
fn host_snapshot() -> (&'static str, &'static str) {
    ("watane-host", HOST)
}
fn stage() -> TempDir {
    let t = tempfile::tempdir().unwrap();
    put(t.path(), "mod.toml", "name = \"S\"\nsummary = \"s\"\n");
    put(
        t.path(),
        "wit/world.wit",
        "package mods:s@0.1.0;\ninterface i {}\nworld s { import mods:a/i@0.1.0; export i; }\n",
    );
    put(t.path(), "logic.wasm", "wasm");
    t
}
fn tree(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for e in fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            let rel = p.strip_prefix(root).unwrap().to_path_buf();
            if p.is_dir() {
                out.insert(rel, Vec::new());
                walk(root, &p, out);
            } else {
                out.insert(rel, fs::read(&p).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
    out
}
fn refused(result: Result<(), ModError>, rule: Rule, file: &str) -> String {
    let Err(ModError::Invalid(v)) = result else {
        panic!("expected invalid, got {result:?}")
    };
    assert_eq!((v[0].rule, v[0].file.as_str()), (rule, file), "{v:?}");
    v[0].message.clone()
}
// a snapshots b (at b's bytes) and the host; b snapshots only the host.
fn pair() -> ((TempDir, Mod), (TempDir, Mod)) {
    let b = provider("b", &[host_snapshot()], &[]);
    let a = provider("a", &[("b", &wit("b")), host_snapshot()], &["b"]);
    (a, b)
}

#[test]
fn ac1_materializes_closure_host_and_deps_json() {
    let ((_ta, a), (_tb, b)) = pair();
    let s = stage();
    materialize_inputs(s.path(), &[(&a, key())], &[&a, &b], HOST).unwrap();
    for (slug, m) in [("a", &a), ("b", &b)] {
        let want = fs::read(m.dir().join("wit/world.wit")).unwrap();
        assert_eq!(
            fs::read(s.path().join(format!("wit/deps/{slug}/world.wit"))).unwrap(),
            want
        );
    }
    assert_eq!(
        fs::read_to_string(s.path().join("wit/deps/watane-host/host.wit")).unwrap(),
        HOST
    );
    let deps = fs::read_to_string(s.path().join("deps.json")).unwrap();
    assert_eq!(deps, format!("{{\n  \"mods:a\": \"{}\"\n}}\n", key()));
    Mod::read(s.path()).unwrap();
}

#[test]
fn ac2_snapshot_differing_from_selected_is_refused() {
    let b = provider("b", &[host_snapshot()], &[]);
    let other = wit("b").replace("interface i {}", "interface i {}\ninterface j {}");
    let a = provider("a", &[("b", &other), host_snapshot()], &["b"]);
    let s = stage();
    let before = tree(s.path());
    refused(
        materialize_inputs(s.path(), &[(&a.1, key())], &[&a.1, &b.1], HOST),
        Rule::Provider,
        "wit/deps/b",
    );
    assert_eq!(tree(s.path()), before);
}

#[test]
fn ac3_snapshot_of_unselected_mod_is_refused() {
    let a = provider("a", &[("c", &wit("c")), host_snapshot()], &["c"]);
    let s = stage();
    let before = tree(s.path());
    let message = refused(
        materialize_inputs(s.path(), &[(&a.1, key())], &[&a.1], HOST),
        Rule::Provider,
        "wit/deps/c",
    );
    assert!(
        message.contains("`c`") && message.contains("missing"),
        "{message}"
    );
    assert_eq!(tree(s.path()), before);
}

#[test]
fn ac4_host_snapshot_differing_is_refused() {
    let a = provider(
        "a",
        &[(
            "watane-host",
            "package watane:host@0.1.0;\ninterface other {}\n",
        )],
        &[],
    );
    let s = stage();
    let before = tree(s.path());
    refused(
        materialize_inputs(s.path(), &[(&a.1, key())], &[&a.1], HOST),
        Rule::Provider,
        "wit/deps/watane-host",
    );
    assert_eq!(tree(s.path()), before);
}

#[test]
fn ac5_cycle_is_refused_and_named() {
    let a = provider("a", &[("b", &wit("b")), host_snapshot()], &["b"]);
    let b = provider("b", &[("a", &wit("a")), host_snapshot()], &["a"]);
    let s = stage();
    let before = tree(s.path());
    let message = refused(
        materialize_inputs(s.path(), &[(&a.1, key())], &[&a.1, &b.1], HOST),
        Rule::Provider,
        "deps.json",
    );
    assert!(message.contains("a -> b -> a"), "{message}");
    assert_eq!(tree(s.path()), before);
}

#[test]
fn ac6_non_mod_slot_in_the_stage() {
    let x = "package wasi:x@0.2.0;\ninterface x {}\n";
    let a = provider("a", &[("x", x), host_snapshot()], &[]);
    // A different x in the stage is refused.
    let s = stage();
    put(s.path(), "wit/deps/x/x.wit", "package wasi:x@0.2.1;\n");
    let before = tree(s.path());
    refused(
        materialize_inputs(s.path(), &[(&a.1, key())], &[&a.1], HOST),
        Rule::Provider,
        "wit/deps/x",
    );
    assert_eq!(tree(s.path()), before);
    // The same bytes are kept as they are.
    let s = stage();
    put(s.path(), "wit/deps/x/x.wit", x);
    materialize_inputs(s.path(), &[(&a.1, key())], &[&a.1], HOST).unwrap();
    assert_eq!(
        fs::read_to_string(s.path().join("wit/deps/x/x.wit")).unwrap(),
        x
    );
    // One not in the stage is copied.
    let s = stage();
    materialize_inputs(s.path(), &[(&a.1, key())], &[&a.1], HOST).unwrap();
    assert_eq!(
        fs::read_to_string(s.path().join("wit/deps/x/x.wit")).unwrap(),
        x
    );
}

#[test]
fn ac7_closure_over_32_is_a_limit() {
    let made: Vec<_> = (0..33)
        .map(|n| provider(&format!("p{n}"), &[], &[]))
        .collect();
    let closure: Vec<&Mod> = made.iter().map(|(_, m)| m).collect();
    // 32 is the bound and passes.
    materialize_inputs(stage().path(), &[], &closure[..32], HOST).unwrap();
    let s = stage();
    let before = tree(s.path());
    refused(
        materialize_inputs(s.path(), &[], &closure, HOST),
        Rule::Limit,
        "wit/deps",
    );
    assert_eq!(tree(s.path()), before);
}

#[cfg(unix)]
#[test]
fn ac7_stage_links_are_never_followed() {
    let a = provider("a", &[host_snapshot()], &[]);
    let outside = tempfile::tempdir().unwrap();
    let s = stage();
    std::os::unix::fs::symlink(outside.path(), s.path().join("wit/deps")).unwrap();
    refused(
        materialize_inputs(s.path(), &[(&a.1, key())], &[&a.1], HOST),
        Rule::Path,
        "wit/deps",
    );
    assert!(tree(outside.path()).is_empty());
}

#[test]
fn stage_slot_of_a_provider_differing_is_refused() {
    let ((_ta, a), (_tb, b)) = pair();
    let s = stage();
    put(
        s.path(),
        "wit/deps/b/world.wit",
        &wit("b").replace("i {}", "i { }"),
    );
    let before = tree(s.path());
    refused(
        materialize_inputs(s.path(), &[(&a, key())], &[&a, &b], HOST),
        Rule::Provider,
        "wit/deps/b",
    );
    assert_eq!(tree(s.path()), before);
}

#[test]
fn two_providers_with_different_non_mod_slots_are_refused() {
    let a = provider("a", &[("x", "package wasi:x@0.2.0;\n")], &[]);
    let b = provider("b", &[("x", "package wasi:x@0.2.1;\n")], &[]);
    let s = stage();
    let before = tree(s.path());
    refused(
        materialize_inputs(s.path(), &[(&a.1, key())], &[&a.1, &b.1], HOST),
        Rule::Provider,
        "wit/deps/x",
    );
    assert_eq!(tree(s.path()), before);
    // Equal bytes from two providers are one slot.
    let c = provider("c", &[("x", "package wasi:x@0.2.0;\n")], &[]);
    materialize_inputs(s.path(), &[(&a.1, key())], &[&a.1, &c.1], HOST).unwrap();
}

#[test]
fn direct_provider_outside_the_closure_is_refused() {
    let ((_ta, a), (_tb, b)) = pair();
    let s = stage();
    let before = tree(s.path());
    let message = refused(
        materialize_inputs(s.path(), &[(&a, key())], &[&b], HOST),
        Rule::Provider,
        "deps.json",
    );
    assert!(message.contains("`a`"), "{message}");
    assert_eq!(tree(s.path()), before);
}
