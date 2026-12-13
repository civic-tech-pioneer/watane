//! `judge` in mod.toml (TECHNICAL 4.2, 11 `mod_toml_judge`).
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use std::fs;
use std::path::Path;
use watane_pkg::{Mod, ModError, Rule};

const HOST: &str = "package watane:host@0.1.0;
interface https-stream { start: func() -> u32; }";

fn put(dir: &Path, file: &str, bytes: &str) {
    let path = dir.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn build(extra: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    put(
        dir.path(),
        "mod.toml",
        &format!("name = 'Hello'\nsummary = 'Judge.'\n{extra}"),
    );
    put(dir.path(), "ui/index.html", "<p>hi</p>\n");
    put(dir.path(), "logic/Cargo.toml", "");
    put(
        dir.path(),
        "wit/world.wit",
        "package mods:hello@0.1.0;\ninterface api { count: func() -> u32; }\nworld hello { import watane:host/https-stream@0.1.0; export api; }",
    );
    put(dir.path(), "wit/deps/watane-host/host.wit", HOST);
    dir
}

fn violations(dir: &Path) -> Vec<(Rule, String, String)> {
    match Mod::read(dir) {
        Err(ModError::Invalid(v)) => v.into_iter().map(|v| (v.rule, v.file, v.message)).collect(),
        Ok(_) => vec![],
        Err(e) => panic!("{e}"),
    }
}

#[test]
fn ac1_judge_with_http_hosts_reads() {
    let dir = build("judge = true\n[http]\nhosts = ['judge.test']\n");
    let m = Mod::read(dir.path()).unwrap();
    assert!(m.judge());
}

#[test]
fn ac2_absent_and_false_are_false() {
    let absent = build("[http]\nhosts = ['judge.test']\n");
    assert!(!Mod::read(absent.path()).unwrap().judge());
    let off = build("judge = false\n[http]\nhosts = ['judge.test']\n");
    assert!(!Mod::read(off.path()).unwrap().judge());
    let off_no_http = build("judge = false\n");
    put(
        off_no_http.path(),
        "wit/world.wit",
        "package mods:hello@0.1.0;\ninterface api { count: func() -> u32; }\nworld hello { export api; }",
    );
    assert!(!Mod::read(off_no_http.path()).unwrap().judge());
}

#[test]
fn ac3_judge_must_be_boolean() {
    let dir = build("judge = 'yes'\n[http]\nhosts = ['judge.test']\n");
    assert_eq!(
        violations(dir.path()),
        [(
            Rule::ModToml,
            "mod.toml".to_string(),
            "`judge` must be true or false".to_string()
        )]
    );
}

#[test]
fn ac4_judge_needs_http() {
    for form in ["judge = true\n", "judge = true\n[http]\nany_host = true\n"] {
        let dir = build(form);
        assert_eq!(
            violations(dir.path()),
            [(
                Rule::ModToml,
                "mod.toml".to_string(),
                "`judge` needs [http] hosts".to_string()
            )]
        );
    }
}

#[test]
fn both_rules_apply_only_the_first_is_given() {
    let dir = build("judge = 'yes'\n");
    assert_eq!(
        violations(dir.path()),
        [(
            Rule::ModToml,
            "mod.toml".to_string(),
            "`judge` must be true or false".to_string()
        )]
    );
}
