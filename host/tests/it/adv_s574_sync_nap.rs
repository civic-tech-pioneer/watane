//! S574 F1.1: a synchronous guest's WASI poll must end on disable or remove.
#![allow(clippy::unwrap_used, reason = "adversary test assertions may panic")]

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use watane_host::{Caller, Host, Limits, LocalName, Mode};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn adv_s574_sync_pollable_block_ends_on_disable() {
    for fixture_name in ["adv-s574-sync-nap", "adv-s574-sync-poll"] {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/mods")
            .join(fixture_name);
        host.install_folders(&[fixture], 0).unwrap();
        let local = LocalName::parse(fixture_name).unwrap();
        let active = Arc::clone(&host);
        let nap_local = local.clone();
        let call = tokio::spawn(async move {
            active
                .call_async(
                    Caller::Page,
                    nap_local,
                    "api.nap".into(),
                    serde_json::Value::Null,
                )
                .await
        });
        tokio::time::sleep(Duration::from_millis(150)).await;
        if call.is_finished() {
            panic!("the long poll ended before disable: {:?}", call.await);
        }
        host.disable(&local).unwrap();
        let ended = tokio::time::timeout(Duration::from_secs(3), call)
            .await
            .expect("WASI poll did not wake on disable")
            .unwrap()
            .unwrap_err();
        assert_eq!(ended.code, watane_host::CallCode::Trap);
        host.enable(&local).unwrap();
        let quick = host
            .call_async(
                Caller::Page,
                local,
                "api.quick".into(),
                serde_json::Value::Null,
            )
            .await
            .unwrap();
        assert_eq!(quick, serde_json::json!(42));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn adv_s574_sync_pollable_block_does_not_stall_remove() {
    for fixture_name in ["adv-s574-sync-nap", "adv-s574-sync-poll"] {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/mods")
            .join(fixture_name);
        host.install_folders(&[fixture], 0).unwrap();
        let local = LocalName::parse(fixture_name).unwrap();
        let active = Arc::clone(&host);
        let nap_local = local.clone();
        let call = tokio::spawn(async move {
            active
                .call_async(
                    Caller::Page,
                    nap_local,
                    "api.nap".into(),
                    serde_json::Value::Null,
                )
                .await
        });
        tokio::time::sleep(Duration::from_millis(150)).await;
        if call.is_finished() {
            panic!("the long poll ended before remove: {:?}", call.await);
        }
        let removing = Arc::clone(&host);
        let (sent, received) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let result = removing.remove(&local, true);
            let _ = sent.send(result);
        });
        received
            .recv_timeout(Duration::from_secs(5))
            .expect("remove stalled behind a synchronous WASI poll")
            .unwrap();
        let ended = tokio::time::timeout(Duration::from_secs(3), call)
            .await
            .expect("WASI poll did not wake on remove")
            .unwrap()
            .unwrap_err();
        assert_eq!(ended.code, watane_host::CallCode::Trap);
    }
}
