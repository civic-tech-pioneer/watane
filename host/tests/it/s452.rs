//! S452 async outlet integration across the pkg and host ABI (TECHNICAL 9.4).
#![allow(clippy::unwrap_used, reason = "test fixtures may panic")]

use serde_json::json;
use std::fs;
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

async fn listener_call(
    host: &Arc<Host>,
    function: &str,
    args: serde_json::Value,
) -> serde_json::Value {
    host.call_async(
        Caller::Page,
        LocalName::parse("s452-listener").unwrap(),
        function.into(),
        args,
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn s452_a_subscriber_refusal_keeps_its_instance() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(&[fixture("s452-offers"), fixture("s452-listener")], 0)
        .unwrap();
    assert_eq!(
        listener_call(&host, "api.bump", json!(null)).await,
        json!(1)
    );
    assert_eq!(
        call(&host, "api.offer", json!({"id":"no"})).await.unwrap(),
        json!(true)
    );
    assert_eq!(
        listener_call(&host, "api.received", json!(null)).await,
        json!(null)
    );
    assert_eq!(
        call(&host, "api.offer", json!({"id":"x"})).await.unwrap(),
        json!(true)
    );
    assert_eq!(
        listener_call(&host, "api.bump", json!(null)).await,
        json!(2)
    );
}

#[tokio::test]
async fn s452_a_collect_subscriber_refusal_keeps_its_instance() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(&[fixture("s452-offers"), fixture("s452-listener")], 0)
        .unwrap();
    assert_eq!(
        listener_call(&host, "api.bump", json!(null)).await,
        json!(1)
    );
    listener_call(&host, "api.refuse-collect", json!({"value":true})).await;
    assert_eq!(
        call(&host, "api.list", json!(null)).await.unwrap(),
        json!([])
    );
    assert_eq!(
        listener_call(&host, "api.bump", json!(null)).await,
        json!(2)
    );
}

#[tokio::test]
async fn adv_s452_collect_mismatched_answer_is_refused_at_link() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    let error = host
        .install_folders(
            &[
                fixture("s452-offers"),
                fixture("s452-listener"),
                fixture("s452-evil"),
            ],
            0,
        )
        .unwrap_err();
    assert!(
        error.to_string().contains("mods:s452-offers/offers@0.1.0"),
        "{error}"
    );
}

#[tokio::test]
async fn adv_s452_rejected_collect_link_keeps_collector_instance() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(&[fixture("s452-offers")], 0).unwrap();
    assert_eq!(
        call(&host, "api.bump", json!(null)).await.unwrap(),
        json!(1)
    );
    let error = host
        .install_folders(&[fixture("s452-evil")], 0)
        .unwrap_err();
    assert!(
        error.to_string().contains("mods:s452-offers/offers@0.1.0"),
        "{error}"
    );
    assert_eq!(
        call(&host, "api.bump", json!(null)).await.unwrap(),
        json!(2)
    );
}

#[tokio::test]
async fn adv_s452_oversized_answer_keeps_collector_usable() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(&[fixture("s452-offers"), fixture("adv-s452-big")], 0)
        .unwrap();
    assert_eq!(
        call(&host, "api.bump", json!(null)).await.unwrap(),
        json!(1)
    );
    let error = match call(&host, "api.list", json!(null)).await {
        Err(error) => error,
        Ok(_) => panic!("oversized collect was not refused"),
    };
    assert_eq!(error.code, CallCode::Limit(Limit::Inbound), "{error:?}");
    assert!(
        error
            .message
            .contains("collect mods:s452-offers/offers@0.1.0.collect"),
        "{error:?}"
    );
    assert_eq!(
        call(&host, "api.bump", json!(null)).await.unwrap(),
        json!(2)
    );
}

#[tokio::test]
async fn adv_s452_empty_strings_keep_collector_usable() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(
        &[
            fixture("s452-offers"),
            fixture("adv-s452-empty"),
            fixture("adv-s452-emptb"),
        ],
        0,
    )
    .unwrap();
    assert_eq!(
        call(&host, "api.bump", json!(null)).await.unwrap(),
        json!(1)
    );
    let _ = call(&host, "api.list", json!(null)).await;
    assert_eq!(
        call(&host, "api.bump", json!(null)).await.unwrap(),
        json!(2)
    );
}

#[tokio::test]
async fn adv_s452_collect_answers_hold_collector_total_until_joined() {
    // The first answer is 20 MiB plus 328 flat-size bytes. It fits alone,
    // while the following two short strings take C past this total allowance.
    let big = 20 << 20;
    let limits = Limits {
        inbound_pair_bytes: 64 << 20,
        inbound_total_bytes: big + 350,
        ..Limits::default()
    };
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, limits).unwrap();
    host.install_folders(
        &[
            fixture("s452-offers"),
            fixture("adv-s452-big"),
            fixture("s452-listener"),
        ],
        0,
    )
    .unwrap();
    let error = match call(&host, "api.list", json!(null)).await {
        Err(error) => error,
        Ok(_) => panic!("joined answers past C's inbound total were lowered"),
    };
    assert_eq!(error.code, CallCode::Limit(Limit::Inbound), "{error:?}");
}

#[tokio::test]
async fn adv_s452_none_elements_of_a_wide_type_keep_collector_usable() {
    // Three 110,000-element answers of option<big> (32 u64s) occupy over
    // 87 MiB when lowered into the collector's 64 MiB store.
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(
        &[
            fixture("adv-s452-tvic"),
            fixture("adv-s452-tsua"),
            fixture("adv-s452-tsub"),
            fixture("adv-s452-tsuc"),
        ],
        0,
    )
    .unwrap();
    let vic = || LocalName::parse("adv-s452-tvic").unwrap();
    assert_eq!(
        host.call_async(Caller::Page, vic(), "api.bump".into(), json!(null))
            .await
            .unwrap(),
        json!(1)
    );
    if let Err(error) = host
        .call_async(Caller::Page, vic(), "api.count".into(), json!(null))
        .await
    {
        assert_eq!(error.code, CallCode::Limit(Limit::Inbound), "{error:?}");
    }
    assert_eq!(
        host.call_async(Caller::Page, vic(), "api.bump".into(), json!(null))
            .await
            .unwrap(),
        json!(2)
    );
}

#[test]
fn s452_host_rechecks_compiled_outlet_error_type_at_load() {
    let folder = tempfile::tempdir().unwrap();
    let source = fixture("s452-offers");
    fs::create_dir_all(folder.path().join("wit/deps/watane-host")).unwrap();
    for file in ["mod.toml", "wit/world.wit", "wit/deps/watane-host/host.wit"] {
        fs::copy(source.join(file), folder.path().join(file)).unwrap();
    }
    fs::copy(
        fixture("s452-bad-type").join("logic.wasm"),
        folder.path().join("logic.wasm"),
    )
    .unwrap();
    let mod_folder = watane_pkg::Mod::read(folder.path()).unwrap();
    mod_folder.check_component().unwrap(); // pkg compares only the async flag.

    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    let error = host
        .install_folders(&[folder.path().to_path_buf()], 0)
        .unwrap_err();
    assert!(
        error
            .to_string()
            .contains("outlet mods:s452-offers/offers@0.1.0.collect must return"),
        "{error}"
    );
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
