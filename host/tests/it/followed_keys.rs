//! P16 preview fixture validation and isolation (TECHNICAL 6.11).
#![allow(clippy::unwrap_used, reason = "tests may panic")]
use serde_json::json;
use watane_host::watane_pkg::Grant;
use watane_host::{CallCode, Caller, Fakes, Harness, Host, Limits, LocalName, Mode};

fn fixture() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods/keys")
}

#[test]
fn followed_keys_scope_and_withdrawal() {
    let home = tempfile::tempdir().unwrap();
    let fixture_dir = tempfile::tempdir().unwrap();
    let file = fixture_dir.path().join("keys.json");
    std::fs::write(&file, r#"[{"key":"a","location":null,"compromised":false},{"key":"b","location":"https://b.example","compromised":true}]"#).unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.set_followed_keys_fixture(&file).unwrap();
    host.install_folders(&[fixture()], 0).unwrap();
    let local = LocalName::parse("keys").unwrap();
    let call = || host.call(&Caller::Page, &local, "api.read", json!({}));
    assert_eq!(call().unwrap(), json!("a||false,b|https://b.example|true"));
    host.revoke(&local, &Grant::FollowedKeys).unwrap();
    assert_eq!(call().unwrap_err().code, CallCode::NotGranted);
}

#[test]
fn harness_fake_uses_wit_result_shape() {
    let mut fakes = Fakes::new();
    fakes.insert(
        "watane:host/followed-keys".into(),
        std::collections::BTreeMap::from([(
            "list".into(),
            json!({"ok":[{"key":"fake","location":null,"compromised":false}]}),
        )]),
    );
    let harness = Harness::open(&fixture(), fakes).unwrap();
    assert_eq!(
        harness.call("api.read", json!({})).unwrap().value,
        json!("fake||false")
    );
}

#[test]
fn fixture_requires_preview_and_unique_keys() {
    let home = tempfile::tempdir().unwrap();
    let input = tempfile::tempdir().unwrap();
    let file = input.path().join("keys.json");
    std::fs::write(
        &file,
        r#"[{"key":"a","location":null,"compromised":false}]"#,
    )
    .unwrap();
    let preview = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    preview.set_followed_keys_fixture(&file).unwrap();
    drop(preview);
    let other_home = tempfile::tempdir().unwrap();
    let home_host = Host::open(
        other_home.path(),
        Mode::Home { app: None },
        Limits::default(),
    )
    .unwrap();
    assert!(home_host.set_followed_keys_fixture(&file).is_err());
    drop(home_host);
    std::fs::write(&file, r#"[{"key":"a","location":null,"compromised":false},{"key":"a","location":null,"compromised":true}]"#).unwrap();
    let preview = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    assert!(preview.set_followed_keys_fixture(&file).is_err());
}
