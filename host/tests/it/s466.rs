//! S466 async subscription admission and delivery (TECHNICAL 9.2).
#![allow(clippy::unwrap_used, reason = "test fixtures may panic")]

use serde_json::json;
use std::path::{Path, PathBuf};
use watane_host::{Caller, Harness, Host, Limits, LocalName, Mode};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mods")
        .join(name)
}

#[test]
fn s466_subscription_async_abi_must_match_provider_outlet() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    let error = host
        .install_folders(&[fixture("s466-sync-source"), fixture("s466-listener")], 0)
        .unwrap_err();
    let message = format!("{error:?}");
    assert!(
        message.contains("mods:s466-source/changes@0.1.0"),
        "{message}"
    );
    assert!(
        message.contains("subscription async vs outlet sync ABI"),
        "{message}"
    );
}

#[tokio::test]
async fn s466_async_subscriber_calls_provider_and_hears_commits() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(&[fixture("s466-source"), fixture("s466-listener")], 0)
        .unwrap();
    let listener = LocalName::parse("s466-listener").unwrap();
    for n in 1..=2 {
        assert_eq!(
            host.call_async(
                Caller::Page,
                listener.clone(),
                "api.trigger".into(),
                json!(null)
            )
            .await
            .unwrap(),
            json!(n)
        );
    }
    assert_eq!(
        host.call_async(Caller::Page, listener, "api.heard".into(), json!(null))
            .await
            .unwrap(),
        json!([1, 2])
    );
}

#[test]
fn s466_harness_delivers_async_subscription_with_fake_nested_call() {
    let fakes = serde_json::from_value(json!({"mods:s466-source/api": {"count": 7}})).unwrap();
    let harness = Harness::open(&fixture("s466-listener"), fakes).unwrap();
    harness
        .deliver("changes.counted", json!({"value": 7}))
        .unwrap();
    assert_eq!(
        harness.call("api.heard", json!(null)).unwrap().value,
        json!([7])
    );
    assert_eq!(
        harness
            .call("changes.counted", json!({"value": 8}))
            .unwrap_err()
            .code,
        watane_host::CallCode::NoFunction
    );
}
