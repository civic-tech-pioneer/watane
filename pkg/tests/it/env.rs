//! Env import and prefix contract (TECHNICAL 4.2, 5.1).
#![allow(clippy::unwrap_used, reason = "tests may panic")]
use std::fs;
use std::path::Path;
use watane_pkg::{Grant, Mod, ModError, Rule};

fn put(root: &Path, name: &str, body: &str) {
    let path = root.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}
fn folder(import: bool, table: Option<&str>) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    put(
        dir.path(),
        "mod.toml",
        &format!(
            "name = 'Hello'\nsummary = 'Reads env.'\n{}",
            table
                .map(|prefix| format!("[env]\nprefix = '{prefix}'\n"))
                .unwrap_or_default()
        ),
    );
    put(dir.path(), "ui/index.html", "<p>hello</p>");
    put(dir.path(), "logic/Cargo.toml", "");
    put(
        dir.path(),
        "wit/world.wit",
        &format!(
            "package mods:hello@0.1.0; interface api {{ count: func() -> u32; }} world hello {{ {} export api; }}",
            if import {
                "import watane:host/env@0.1.0;"
            } else {
                ""
            }
        ),
    );
    put(
        dir.path(),
        "wit/deps/watane-host/host.wit",
        "package watane:host@0.1.0; interface env { get: func(name: string) -> option<string>; names: func() -> list<string>; }",
    );
    dir
}
#[test]
fn env_prefix_grant() {
    let dir = folder(true, Some("WATANE_VAULT_"));
    let m = Mod::read(dir.path()).unwrap();
    assert_eq!(m.env_prefix(), Some("WATANE_VAULT_"));
    assert_eq!(
        m.grants(),
        vec![Grant::Env {
            prefix: "WATANE_VAULT_".into()
        }]
    );
    let ordinary = folder(true, Some("HOMEBREW_"));
    assert_eq!(
        Mod::read(ordinary.path()).unwrap().env_prefix(),
        Some("HOMEBREW_")
    );
    for prefix in [
        "WATANE_DRIVER_",
        "CLAUDE_CODE_",
        "HTTPS_",
        "GITHUB_",
        "GH_",
        "CARGO_",
    ] {
        let dir = folder(true, Some(prefix));
        assert!(
            matches!(Mod::read(dir.path()), Err(ModError::Invalid(v)) if v.iter().any(|e| e.rule == Rule::ModToml))
        );
    }
    for (import, table) in [(true, None), (false, Some("WATANE_VAULT_"))] {
        let dir = folder(import, table);
        assert!(
            matches!(Mod::read(dir.path()), Err(ModError::Invalid(v)) if v.iter().any(|e| e.rule == Rule::ModToml))
        );
    }
}
