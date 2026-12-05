//! The workspace lock holds only what Wasmtime 48.0.11 needs over ef8eff66's lock (S388, #414).

use std::path::Path;

fn deps(lock: &toml::Value, name: &str, version: &str) -> Vec<String> {
    lock["package"]
        .as_array()
        .expect("package is an array")
        .iter()
        .find(|p| p["name"].as_str() == Some(name) && p["version"].as_str() == Some(version))
        .unwrap_or_else(|| panic!("{name} {version} is not in Cargo.lock"))
        .get("dependencies")
        .and_then(|d| d.as_array())
        .map(|d| {
            d.iter()
                .map(|v| v.as_str().expect("dependency is a string").to_string())
                .collect()
        })
        .unwrap_or_default()
}

/// S388 AC3 (#414): a minimal `cargo update -p wasmtime --precise 48.0.11` from ef8eff66's lock,
/// then `cargo hakari generate`, keeps ef8eff66's picks: tempfile on getrandom 0.4.3, errno and
/// rustix on windows-sys 0.61.2, and no getrandom 0.3 in workspace-hack. S374's re-lock moved them
/// (getrandom 0.3.4, windows-sys 0.52.0) and the S388 lock still carries those moves.
#[test]
fn regress_s388_lock_keeps_ef8eff66_picks_outside_wasmtime() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let lock: toml::Value =
        toml::from_str(&std::fs::read_to_string(root.join("Cargo.lock")).unwrap()).unwrap();
    let mut moved = Vec::new();
    for (name, version, want) in [
        ("tempfile", "3.27.0", "getrandom 0.4.3"),
        ("tempfile", "3.27.0", "windows-sys 0.61.2"),
        ("errno", "0.3.14", "windows-sys 0.61.2"),
        ("rustix", "1.1.6", "windows-sys 0.61.2"),
    ] {
        let got = deps(&lock, name, version);
        if !got.iter().any(|d| d == want) {
            moved.push(format!("{name} {version}: wants {want}, has {got:?}"));
        }
    }
    let hack = std::fs::read_to_string(root.join("workspace-hack/Cargo.toml")).unwrap();
    if hack.contains("package = \"getrandom\", version = \"0.3\"") {
        moved.push("workspace-hack names getrandom 0.3".into());
    }
    assert!(moved.is_empty(), "{moved:#?}");
}
