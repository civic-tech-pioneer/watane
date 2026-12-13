//! Wasmtime 51.0.1 feasibility probe for an async mods:* import into an async export.
//! The caller and provider retain their instances after either refusal point.

use std::path::Path;
use std::time::Duration;
use watane_host::{CallCode, Caller, Host, Limit, Limits, LocalName, Mode};

async fn call(
    host: &std::sync::Arc<Host>,
    local: &LocalName,
    name: &str,
) -> Result<u32, watane_host::CallError> {
    let value = tokio::time::timeout(
        Duration::from_secs(10),
        host.call_async(
            Caller::Page,
            local.clone(),
            format!("api.{name}"),
            serde_json::Value::Null,
        ),
    )
    .await
    .expect("Wasmtime nested call did not complete");
    value.map(|value| value.as_u64().expect("u32 export result") as u32)
}

async fn flags(host: &std::sync::Arc<Host>, local: &LocalName, expected: u32) {
    for _ in 0..200 {
        let value = call(host, local, "probe-flags").await.expect("probe flags");
        if value & expected == expected {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!(
        "cancellation was not visible in {:?}; last flags: {}",
        local,
        call(host, local, "probe-flags")
            .await
            .expect("probe setup or call")
    );
}

async fn probe(limits: Limits, expected: CallCode, provider_entered: bool) {
    let home = tempfile::tempdir().expect("probe setup or call");
    let host = Host::open(home.path(), Mode::Preview, limits).expect("probe setup or call");
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
    host.install_folders(
        &[fixtures.join("async-provider"), fixtures.join("async-page")],
        0,
    )
    .expect("probe setup or call");
    let page = LocalName::parse("async-page").expect("probe setup or call");
    let provider = LocalName::parse("async-provider").expect("probe setup or call");

    let error = call(&host, &page, "probe-nested")
        .await
        .expect_err("nested refusal");
    assert_eq!(
        error.code, expected,
        "refusal code changed across nested call: {error:?}"
    );
    flags(&host, &page, 1).await; // spawned on-cancel callback ran in the same instance
    let page_flags = call(&host, &page, "probe-flags")
        .await
        .expect("probe setup or call");
    assert_eq!(
        page_flags & 0b110,
        0,
        "caller resumed after refusal or committed its pending write"
    );

    let provider_flags = call(&host, &provider, "probe-flags")
        .await
        .expect("probe setup or call");
    assert_eq!(
        provider_flags & 1 != 0,
        provider_entered,
        "provider entry changed"
    );
    if provider_entered {
        flags(&host, &provider, 0b11).await;
        assert_eq!(
            call(&host, &provider, "probe-flags")
                .await
                .expect("probe setup or call")
                & 0b1_0000,
            0b1_0000,
            "provider did not reach its return after state.put"
        );
        assert_eq!(
            call(&host, &provider, "probe-flags")
                .await
                .expect("probe setup or call")
                & 0b100,
            0,
            "refused provider transaction committed"
        );
    }

    // Both instances must accept a later call and an explicit state.commit.
    assert_eq!(
        call(&host, &page, "probe-recover")
            .await
            .expect("probe setup or call"),
        75
    );
    assert_eq!(
        call(&host, &provider, "probe-recover")
            .await
            .expect("probe setup or call"),
        74
    );
    assert_eq!(
        call(&host, &page, "probe-flags")
            .await
            .expect("probe setup or call")
            & 0b1000,
        0b1000
    );
    assert_eq!(
        call(&host, &provider, "probe-flags")
            .await
            .expect("probe setup or call")
            & 0b1000,
        0b1000
    );
}

#[tokio::test]
async fn s502_dropped_admitted_nested_call_signals_callee() {
    let home = tempfile::tempdir().expect("probe setup");
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).expect("probe setup");
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
    host.install_folders(
        &[fixtures.join("async-provider"), fixtures.join("async-page")],
        0,
    )
    .expect("probe setup");
    let page = LocalName::parse("async-page").expect("probe setup");
    let provider = LocalName::parse("async-provider").expect("probe setup");
    assert_eq!(call(&host, &page, "probe-recover").await.unwrap(), 75);
    assert_eq!(call(&host, &provider, "probe-recover").await.unwrap(), 74);
    assert_eq!(call(&host, &page, "probe-nested").await.unwrap(), 0);
    flags(&host, &provider, 0b11).await;
}

#[tokio::test]
async fn before_provider_entry_keeps_both_instances() {
    probe(
        Limits {
            depth: 0,
            ..Limits::default()
        },
        CallCode::Limit(Limit::Depth),
        false,
    )
    .await;
}

#[tokio::test]
async fn provider_result_commit_refusal_keeps_both_instances() {
    probe(
        Limits {
            quota_bytes: 2,
            ..Limits::default()
        },
        CallCode::Limit(Limit::StateQuota),
        true,
    )
    .await;
}
