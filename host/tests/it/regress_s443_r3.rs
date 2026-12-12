//! S443 r3 user-sim regressions: a linked interface with a record type, a large nested argument.
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::streams::{Channel, Env, Served};
use reqwest::Client;
use serde_json::json;
use std::time::Duration;
use watane_host::{Caller, LocalName};

#[tokio::test]
// pkg 4.5, host 5.3: an ordinary provider and caller whose linked interface declares a record
// type (`record info`) link and work; the link check must not read the type as a function.
#[ignore = "slow: S457 full nested WASM regression lifecycle"]
async fn regress_s443_linked_interface_with_a_record_type_installs_and_works() {
    let env = Env::new(&[]);
    let mods = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
    env.host
        .install_folders(&[mods.join("rec-prov"), mods.join("rec-page")], 0)
        .expect("a linked interface with a record type was refused");
    let info = env
        .host
        .call_async(
            Caller::Page,
            LocalName::parse("rec-page").unwrap(),
            "api.describe".into(),
            json!({"n": 7}),
        )
        .await
        .unwrap();
    assert_eq!(info, json!(7));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
// HOST-F-6, 6.2, 6.7 rule 3: a 3 MB byte list (a photo) handed to a linked provider is within
// the 16 MiB inbound allowance; it reaches the provider, and never traps the caller's instance.
async fn regress_s443_nested_call_with_a_3_mb_byte_list_works() {
    let env = Env::new(&["bytes-prov", "bytes-page"]);
    let page = LocalName::parse("bytes-page").unwrap();
    let waiting = {
        let host = std::sync::Arc::clone(&env.host);
        let page = page.clone();
        tokio::spawn(async move {
            host.call_async(Caller::Page, page, "api.wait".into(), json!(null))
                .await
        })
    };
    tokio::time::sleep(Duration::from_millis(300)).await;
    let uploaded = env
        .host
        .call_async(
            Caller::Page,
            page.clone(),
            "api.upload".into(),
            json!({"n": 3_000_000}),
        )
        .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let other_ended = waiting.is_finished();
    waiting.abort();
    assert_eq!(
        uploaded.map_err(|e| e.code),
        Ok(json!(3_000_000)),
        "the 3 MB upload failed"
    );
    assert!(
        !other_ended,
        "the mod's other waiting call ended with the upload"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
// HOST-F-6, 6.2: an 8 MiB nested byte list stays within the 16 MiB pair allowance.
async fn regress_s443_nested_call_with_an_8_mib_byte_list_works() {
    let env = Env::new(&["bytes-prov", "bytes-page"]);
    let page = LocalName::parse("bytes-page").unwrap();
    let uploaded = env
        .host
        .call_async(
            Caller::Page,
            page.clone(),
            "api.upload".into(),
            json!({"n": 8 << 20}),
        )
        .await;
    assert_eq!(
        uploaded.map_err(|e| e.code),
        Ok(json!(8 << 20)),
        "the 8 MiB upload failed"
    );
    assert_eq!(
        env.host
            .call_async(Caller::Page, page, "api.quick".into(), json!(null))
            .await
            .unwrap(),
        json!(42)
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
// HOST-F-6, 6.2: the allowance counts nested calls in flight. A finished 9 MiB upload no longer
// counts, so a second 9 MiB upload (two photos, one after the other) reaches the provider.
async fn regress_s443_sequential_nested_byte_lists_do_not_accumulate() {
    let env = Env::new(&["bytes-prov", "bytes-page"]);
    let page = LocalName::parse("bytes-page").unwrap();
    for _ in 0..2 {
        let uploaded = env
            .host
            .call_async(
                Caller::Page,
                page.clone(),
                "api.upload".into(),
                json!({"n": 9 << 20}),
            )
            .await;
        assert_eq!(uploaded.map_err(|e| e.code), Ok(json!(9 << 20)));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
// HOST-F-6, 6.2: a nested byte list past the lifted-copy fuel budget traps its caller's instance.
async fn regress_s443_nested_17_mib_byte_list_exhausts_hostcall_fuel() {
    let env = Env::new(&["bytes-prov", "bytes-page"]);
    let page = LocalName::parse("bytes-page").unwrap();
    let uploaded = env
        .host
        .call_async(
            Caller::Page,
            page,
            "api.upload".into(),
            json!({"n": 17 << 20}),
        )
        .await;
    assert_eq!(
        uploaded.map_err(|e| e.code),
        Err(watane_host::CallCode::Trap)
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
// HOST-F-13, 6.6: a later completed write publishes `changed` even while an earlier
// mid-call commit of this mod belongs to a still-waiting task.
async fn regress_s443_later_changed_reaches_page_before_earlier_wait_ends() {
    let env = Env::new(&["async-provider", "async-page"]);
    let served = env.host.serve(0, axum::Router::new()).await.unwrap();
    let client = Client::builder()
        .no_proxy()
        .resolve("async-page.localhost", ([127, 0, 0, 1], served.port).into())
        .build()
        .unwrap();
    let origin = format!("http://async-page.localhost:{}", served.port);
    let w = Served {
        _env: env,
        served,
        client,
        origin,
    };
    let mut events = Channel::open(&w).await;
    let page = LocalName::parse("async-page").unwrap();
    let waiting = {
        let host = std::sync::Arc::clone(w.host());
        let page = page.clone();
        tokio::spawn(async move {
            host.call_async(
                Caller::Page,
                page,
                "api.commit-then-wait".into(),
                json!(null),
            )
            .await
        })
    };
    tokio::time::sleep(Duration::from_millis(300)).await;
    let armed = w
        .host()
        .call_async(
            Caller::Page,
            page,
            "api.arm-timer".into(),
            json!({"id": "r3"}),
        )
        .await;
    assert_eq!(armed.unwrap(), json!(1));
    let changed = tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            if events.next_any().await["type"] == "changed" {
                break;
            }
        }
    })
    .await;
    waiting.abort();
    assert!(
        changed.is_ok(),
        "a completed later call's changed stayed behind the waiting call"
    );
}
