#![allow(clippy::unwrap_used, reason = "tests may panic")]

use std::fs;
use std::path::Path;
use std::process::Command;

#[test]
#[ignore = "slow: S457 runs offline cargo vendor and verifies the complete allowlist output"]
fn ac3_vendor_script_writes_only_to_callers_output() {
    let root = tempfile::tempdir().unwrap();
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    // Probe the registry cache without permitting a download.
    for file in ["Cargo.toml", "Cargo.lock", "lib.rs"] {
        fs::copy(
            manifest.join("allowlist").join(file),
            root.path().join(file),
        )
        .unwrap();
    }
    let available = Command::new("cargo")
        .args([
            "metadata",
            "--offline",
            "--locked",
            "--format-version",
            "1",
            "--manifest-path",
        ])
        .arg(root.path().join("Cargo.toml"))
        .output()
        .unwrap();
    if !available.status.success() {
        eprintln!(
            "registry cache unavailable; run ignored ac3_vendor_script_with_registry_downloads"
        );
        return;
    }
    let listing = |dir: &Path| {
        let mut names: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        names.sort();
        names
    };
    let (dev, allowlist) = (listing(manifest), listing(&manifest.join("allowlist")));
    run_script(root.path(), true);
    // Nothing new in the checkout: no vendor/, target/ or lock beside the allowlist.
    assert_eq!(listing(manifest), dev);
    assert_eq!(listing(&manifest.join("allowlist")), allowlist);
}

#[test]
#[ignore = "slow: vendor bootstrap may download crates when the registry cache is absent"]
fn ac3_vendor_script_with_registry_downloads() {
    let root = tempfile::tempdir().unwrap();
    run_script(root.path(), false);
}

fn run_script(root: &Path, offline: bool) {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let script = manifest.join("scripts/vendor.sh");
    #[cfg(windows)]
    let script = script.to_string_lossy().replace('\\', "/");
    let bash = std::env::var_os("WATANE_TEST_BASH").unwrap_or_else(|| "bash".into());
    let output = Command::new(bash)
        .arg(script)
        .current_dir(root)
        .env("CARGO_NET_OFFLINE", if offline { "true" } else { "false" })
        .arg("own vendor")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    // #569: cargo's progress lines and config hint stay off the terminal.
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(
        !said.contains("To use vendored sources") && !said.contains("Vendoring"),
        "{said}"
    );
    // Independent oracle: registry packages and checksums from the committed lock.
    let lock: toml::Table =
        toml::from_str(&fs::read_to_string(manifest.join("allowlist/Cargo.lock")).unwrap())
            .unwrap();
    let vendor = root.join("own vendor");
    let mut expected = vec![];
    for package in lock["package"].as_array().unwrap() {
        let Some(checksum) = package.get("checksum") else {
            continue;
        };
        let name = format!(
            "{}-{}",
            package["name"].as_str().unwrap(),
            package["version"].as_str().unwrap()
        );
        let value: serde_json::Value = serde_json::from_slice(
            &fs::read(vendor.join(&name).join(".cargo-checksum.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(value["package"].as_str(), checksum.as_str());
        expected.push(name);
    }
    expected.sort();
    let mut actual: Vec<_> = fs::read_dir(vendor)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    actual.sort();
    assert_eq!(actual, expected);
}

/// #570: an interrupt during the offline `cargo vendor` fails the script, never starts the
/// online call, and leaves no temporary folder. Once the signal reaches the script itself (Ctrl-C),
/// once only cargo (status 130).
#[cfg(unix)]
#[test]
fn s442_interrupt_during_the_offline_vendor_never_goes_online() {
    use std::os::unix::fs::PermissionsExt;
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/vendor.sh");
    for interrupt in ["kill -INT $PPID", ":"] {
        let root = tempfile::tempdir().unwrap();
        let (bin, tmp, calls) = (
            root.path().join("bin"),
            root.path().join("tmp"),
            root.path().join("calls"),
        );
        fs::create_dir(&bin).unwrap();
        fs::create_dir(&tmp).unwrap();
        let cargo = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\n{interrupt}\nexit 130\n",
            calls.display()
        );
        fs::write(bin.join("cargo"), cargo).unwrap();
        fs::set_permissions(bin.join("cargo"), fs::Permissions::from_mode(0o755)).unwrap();
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
        let output = Command::new("sh")
            .arg(&script)
            .arg("out/vendor")
            .current_dir(root.path())
            .env("PATH", path)
            .env("TMPDIR", &tmp)
            .output()
            .unwrap();
        assert!(!output.status.success(), "{interrupt}");
        let calls = fs::read_to_string(&calls).unwrap();
        assert_eq!(calls.lines().count(), 1, "{interrupt}: {calls}");
        assert!(calls.contains("--offline"), "{calls}");
        assert_eq!(
            fs::read_dir(&tmp).unwrap().count(),
            0,
            "{interrupt}: work left"
        );
        let out = root.path().join("out");
        assert_eq!(
            fs::read_dir(&out).unwrap().count(),
            0,
            "{interrupt}: staged left"
        );
    }
}
