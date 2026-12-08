//! P22 preview environment fixture isolation (TECHNICAL 6.15).
#![allow(clippy::unwrap_used, reason = "tests may panic")]
use serde_json::json;
use std::io::Write;
use watane_host::watane_pkg::Grant;
use watane_host::{Caller, Host, Limits, LocalName, Mode};

#[test]
fn preview_env_fixture_only() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    assert!(host.env_names("WATANE_VAULT_").is_empty());
    let mut fixture = tempfile::NamedTempFile::new().unwrap();
    fixture.write_all(br#"{"WATANE_VAULT_JEV_KEY":"secret","WATANE_DRIVER_TOKEN":"hidden","HTTPS_PROXY":"hidden"}"#).unwrap();
    host.set_env_fixture(fixture.path()).unwrap();
    assert_eq!(host.env_names("WATANE_VAULT_"), ["WATANE_VAULT_JEV_KEY"]);
    assert!(host.env_names("HTTPS_").is_empty());
    let mut duplicate = tempfile::NamedTempFile::new().unwrap();
    duplicate
        .write_all(br#"{"WATANE_VAULT_A":"a","WATANE_VAULT_A":"b"}"#)
        .unwrap();
    assert!(host.set_env_fixture(duplicate.path()).is_err());
    assert_eq!(host.env_names("WATANE_VAULT_"), ["WATANE_VAULT_JEV_KEY"]);
    drop(host);
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Home { app: None }, Limits::default()).unwrap();
    assert!(host.set_env_fixture(fixture.path()).is_err());
}

#[test]
fn env_prefix_exact_and_host_owned() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    let mut fixture = tempfile::NamedTempFile::new().unwrap();
    fixture.write_all(br#"{"WATANE_VAULT_JEV_KEY":"secret","WATANE_VAULT_OTHER":"other","WATANE_DRIVER_TOKEN":"host","CLAUDE_CODE_OAUTH_TOKEN":"host","HTTPS_PROXY":"host","LC_SECRET":"host"}"#).unwrap();
    host.set_env_fixture(fixture.path()).unwrap();
    let mod_dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods/env-shelf");
    host.install_folders(&[mod_dir], 0).unwrap();
    let local = LocalName::parse("shelf").unwrap();
    let read = |name| {
        host.call(&Caller::Page, &local, "items.env-get", json!({"name":name}))
            .unwrap()
    };
    assert_eq!(read("WATANE_VAULT_JEV_KEY"), json!("secret"));
    assert_eq!(read("WATANE_DRIVER_TOKEN"), json!(null));
    assert_eq!(read("CLAUDE_CODE_OAUTH_TOKEN"), json!(null));
    assert_eq!(read("HTTPS_PROXY"), json!(null));
    assert_eq!(read("LC_SECRET"), json!(null));
    assert_eq!(
        host.call(&Caller::Page, &local, "items.env-names", json!(null))
            .unwrap(),
        json!(["WATANE_VAULT_JEV_KEY", "WATANE_VAULT_OTHER"])
    );
    host.revoke(
        &local,
        &Grant::Env {
            prefix: "WATANE_VAULT_".into(),
        },
    )
    .unwrap();
    assert_eq!(
        host.call(
            &Caller::Page,
            &local,
            "items.env-get",
            json!({"name":"WATANE_VAULT_JEV_KEY"})
        )
        .unwrap_err()
        .code,
        watane_host::CallCode::NotGranted
    );
}
