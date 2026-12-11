//! S452 async outlet integration across the pkg and host ABI (TECHNICAL 9.4).
#![allow(clippy::unwrap_used, reason = "test fixtures may panic")]

use serde_json::json;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use watane_host::{CallCode, Caller, Host, Limit, Limits, LocalName, Mode};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mods")
        .join(name)
}

async fn call(
    host: &Arc<Host>,
    function: &str,
    args: serde_json::Value,
) -> Result<serde_json::Value, watane_host::CallError> {
    host.call_async(
        Caller::Page,
        LocalName::parse("s452-offers").unwrap(),
        function.into(),
        args,
    )
    .await
}

#[tokio::test]
async fn s452_async_event_and_collect_one_call_each() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(&[fixture("s452-offers"), fixture("s452-listener")], 0)
        .unwrap();
    assert_eq!(
        call(&host, "api.list", json!(null)).await.unwrap(),
        json!(["a", "b"])
    );
    assert_eq!(
        call(&host, "api.offer", json!({"id":"x"})).await.unwrap(),
        json!(true)
    );
    let listener = LocalName::parse("s452-listener").unwrap();
    let received = tokio::time::timeout(std::time::Duration::from_secs(2), async {
        loop {
            let value = host
                .call_async(
                    Caller::Page,
                    listener.clone(),
                    "api.received".into(),
                    json!(null),
                )
                .await
                .unwrap();
            if value == json!("x") {
                break value;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("event was not delivered");
    assert_eq!(received, json!("x"));
}

#[tokio::test]
async fn s452_async_event_outbox_refusal_is_typed() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(
        home.path(),
        Mode::Preview,
        Limits {
            outbox_events: 0,
            ..Limits::default()
        },
    )
    .unwrap();
    host.install_folders(&[fixture("s452-offers")], 0).unwrap();
    let error = call(&host, "api.offer", json!({"id":"x"}))
        .await
        .unwrap_err();
    assert_eq!(error.code, CallCode::Limit(Limit::CallBuffer));
    assert_eq!(
        call(&host, "api.refusal-seen", json!(null)).await.unwrap(),
        json!(true)
    );
}
