//! Concurrent async calls keep their own frame through the return commit (TECHNICAL 6.6).

use serde_json::Value;
use std::path::Path;
use std::time::Duration;
use watane_host::{Caller, Host, Limits, LocalName, Mode};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_returns_keep_provider_instance_healthy() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods/async-provider");
    host.install_folders(&[fixture], 0).unwrap();
    let provider = LocalName::parse("async-provider").unwrap();

    let mut calls = tokio::task::JoinSet::new();
    for _ in 0..12 {
        let host = std::sync::Arc::clone(&host);
        let provider = provider.clone();
        calls.spawn(async move {
            for _ in 0..12 {
                let value = host
                    .call_async(
                        Caller::Page,
                        provider.clone(),
                        "api.probe-flags".into(),
                        Value::Null,
                    )
                    .await?;
                assert_eq!(value, Value::from(0));
            }
            Ok::<_, watane_host::CallError>(())
        });
    }
    tokio::time::timeout(Duration::from_secs(30), async {
        while let Some(call) = calls.join_next().await {
            call.unwrap().unwrap();
        }
    })
    .await
    .expect("concurrent calls stopped making progress");

    // The same instance still accepts writes after the burst.
    assert_eq!(
        host.call_async(
            Caller::Page,
            provider.clone(),
            "api.probe-recover".into(),
            Value::Null
        )
        .await
        .unwrap(),
        Value::from(74)
    );
    assert_eq!(
        host.call_async(
            Caller::Page,
            provider,
            "api.probe-flags".into(),
            Value::Null
        )
        .await
        .unwrap(),
        Value::from(8)
    );
}
