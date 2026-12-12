//! adversary S443 r2: a linked provider whose export type differs from its caller's WIT copy.
use std::path::Path;
use std::time::Duration;
use watane_host::{Caller, Host, Limits, LocalName, Mode};

async fn call(
    host: &std::sync::Arc<Host>,
    local: &LocalName,
    name: &str,
) -> Result<serde_json::Value, watane_host::CallError> {
    tokio::time::timeout(
        Duration::from_secs(10),
        host.call_async(
            Caller::Page,
            local.clone(),
            format!("api.{name}"),
            serde_json::Value::Null,
        ),
    )
    .await
    .expect("timeout")
}
fn mods() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods")
}

// Person control: disabling a 0.2.0 mod ends a task that sleeps in a WASI 0.2 poll.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn adv_s443_r2_disable_ends_wasi_sleep() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(&[mods().join("adv-nap")], 0)
        .expect("install");
    let nap = LocalName::parse("adv-nap").unwrap();
    assert_eq!(call(&host, &nap, "quick").await.unwrap(), 42);
    let (h, n) = (std::sync::Arc::clone(&host), nap.clone());
    let pending = tokio::spawn(async move {
        h.call_async(Caller::Page, n, "api.nap".into(), serde_json::Value::Null)
            .await
    });
    tokio::time::sleep(Duration::from_millis(500)).await;
    let (h, n) = (std::sync::Arc::clone(&host), nap.clone());
    tokio::task::spawn_blocking(move || h.disable(&n))
        .await
        .unwrap()
        .unwrap();
    let ended = tokio::time::timeout(Duration::from_secs(5), pending).await;
    assert!(
        ended.is_ok(),
        "the sleeping task outlived its mod's disable"
    );
}

// HOST-F-6, 5.3: an incompatible provider export fails at link computation.
#[tokio::test]
async fn adv_s443_r2_provider_type_differs_from_caller_copy() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    let error = host
        .install_folders(
            &[mods().join("adv-lie-sink"), mods().join("adv-src-big")],
            0,
        )
        .expect_err("incompatible provider must fail link computation");
    assert_eq!(error.code(), "no_function");
    assert_eq!(error.status(), 404);
    assert!(
        error.to_string().contains("provider export type mismatch"),
        "{error}"
    );
}
