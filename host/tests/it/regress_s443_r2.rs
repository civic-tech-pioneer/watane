//! S443 r2 user-sim regressions: page stream ends, a large state put, and commits.
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::streams::{Channel, Env, Served};
use reqwest::Client;
use serde_json::{Value, json};
use std::time::Duration;
use watane_host::watane_pkg::Grant;
use watane_host::{Caller, LocalName};

async fn serve_async_page() -> Served {
    let env = Env::new(&["async-provider", "async-page"]);
    let served = env.host.serve(0, axum::Router::new()).await.unwrap();
    let client = Client::builder()
        .no_proxy()
        .resolve("async-page.localhost", ([127, 0, 0, 1], served.port).into())
        .build()
        .unwrap();
    let origin = format!("http://async-page.localhost:{}", served.port);
    Served {
        _env: env,
        served,
        client,
        origin,
    }
}

fn page_call_grant(w: &Served) -> Grant {
    w.host()
        .get(&LocalName::parse("async-page").unwrap())
        .unwrap()
        .grants
        .into_iter()
        .find(|g| matches!(g.grant, Grant::Call { .. }))
        .unwrap()
        .grant
}

async fn until_end(page: &mut Channel, stream: &Value) {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let m = page.next().await;
            if m["stream"] == *stream && m["type"] == "stream-end" {
                return;
            }
        }
    })
    .await
    .expect("the page never saw its provider stream end");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
// 6.6 steps 6 and 7, 6.7 rule 3: withdrawing a page mod's link ends the provider stream it
// holds; it is a cancellation, never a trap, so the page mod's other waiting call lives on.
#[ignore = "slow: S457 full nested WASM regression lifecycle"]
async fn regress_s443_link_withdrawal_does_not_trap_the_page_instance() {
    let w = serve_async_page().await;
    let mut page = Channel::open(&w).await;
    let reply = page.call("api.hold", json!(null)).await;
    let stream = reply["value"]["stream"].clone();
    assert!(stream.is_string(), "{reply}");
    let mut waiter = Channel::open(&w).await;
    waiter.send_call("api.wait", json!(null)).await;
    tokio::time::timeout(Duration::from_secs(5), async {
        while w.call("api.active-count", json!(null), None).await["value"] != json!(1) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("api.wait never started");
    w.host()
        .revoke(
            &LocalName::parse("async-page").unwrap(),
            &page_call_grant(&w),
        )
        .unwrap();
    until_end(&mut page, &stream).await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    let early = tokio::time::timeout(Duration::from_millis(200), waiter.next()).await;
    assert!(
        early.is_err(),
        "the unrelated waiting api.wait ended at the withdrawal: {early:?}"
    );
    assert_eq!(
        w.call("api.active-count", json!(null), None).await["value"],
        json!(1),
        "the page mod's instance did not survive the link withdrawal"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
// 6.2, 6.7 rule 3: a provider stream item past the caller's inbound allowance fails with
// `limit`/`inbound` and never traps the caller's instance.
#[ignore = "slow: S457 full nested WASM regression lifecycle"]
async fn regress_s443_stream_item_past_inbound_does_not_trap_the_page_instance() {
    let dir = tempfile::tempdir().unwrap();
    let limits = watane_host::Limits {
        inbound_pair_bytes: 3,
        inbound_total_bytes: 3,
        ..watane_host::Limits::default()
    };
    let host = watane_host::Host::open(dir.path(), watane_host::Mode::Preview, limits).unwrap();
    crate::streams::install(&host, &["async-provider", "async-page"]);
    let served = host.serve(0, axum::Router::new()).await.unwrap();
    let client = Client::builder()
        .no_proxy()
        .resolve("async-page.localhost", ([127, 0, 0, 1], served.port).into())
        .build()
        .unwrap();
    let origin = format!("http://async-page.localhost:{}", served.port);
    let w = Served {
        _env: Env { dir, host },
        served,
        client,
        origin,
    };
    let mut waiter = Channel::open(&w).await;
    waiter.send_call("api.wait", json!(null)).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let mut page = Channel::open(&w).await;
    let reply = page.call("api.read", json!(null)).await;
    eprintln!("read reply {reply}");
    for _ in 0..3 {
        if let Ok(m) = tokio::time::timeout(Duration::from_millis(500), page.next()).await {
            eprintln!("page saw {m}");
        }
    }
    let early = tokio::time::timeout(Duration::from_millis(300), waiter.next()).await;
    assert!(
        early.is_err(),
        "api.wait ended when a stream item crossed the inbound allowance: {early:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
// 6.6 step 7, 6.7 rule 3: closing one page window that holds a provider stream is a call end
// for that page only; another page's waiting call on the same mod lives on.
#[ignore = "slow: S457 full nested WASM regression lifecycle"]
async fn regress_s443_closing_one_page_keeps_another_pages_call() {
    let w = serve_async_page().await;
    let mut second = Channel::open(&w).await;
    second.send_call("api.wait", json!(null)).await;
    let mut first = Channel::open(&w).await;
    let reply = first.call("api.hold", json!(null)).await;
    assert!(reply["value"]["stream"].is_string(), "{reply}");
    tokio::time::sleep(Duration::from_millis(300)).await;
    drop(first); // the person closes the first page window
    tokio::time::sleep(Duration::from_millis(800)).await;
    let early = tokio::time::timeout(Duration::from_millis(200), second.next()).await;
    assert!(
        early.is_err(),
        "the second page's api.wait ended when the first page closed: {early:?}"
    );
}

#[tokio::test]
// 6.2, 6.7 rules 1 and 3: any state value past `value_bytes` that fits in the instance's
// memory is the `limit-state-size` refusal, never a trap (8 MB here; 4 MiB + 1 passes today).
async fn regress_s443_async_state_put_of_8_mb_is_refused_not_trapped() {
    let env = Env::new(&["async-limits"]);
    let error = tokio::time::timeout(
        Duration::from_secs(30),
        env.host.call_async(
            Caller::Page,
            LocalName::parse("async-limits").unwrap(),
            "api.put-n".into(),
            json!({"n": 8_000_000}),
        ),
    )
    .await
    .expect("call did not complete")
    .unwrap_err();
    assert_eq!(
        error.code,
        watane_host::CallCode::Limit(watane_host::Limit::StateSize),
        "{error:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
// HOST-F-8, HOST-F-31, 6.6: each call has its own transaction. A call that ran `state.commit`
// and then waits must not hold up the reply of the same mod's next writing call (here
// `arm-timer`: a put and a timer; `probe-recover`, a put and a commit, hangs the same way).
async fn regress_s443_a_waiting_committed_call_does_not_hold_the_next_write() {
    let env = Env::new(&["async-provider", "async-page"]);
    let page = LocalName::parse("async-page").unwrap();
    let waiting = {
        let host = std::sync::Arc::clone(&env.host);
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
    let armed = tokio::time::timeout(
        Duration::from_secs(5),
        env.host.call_async(
            Caller::Page,
            page.clone(),
            "api.arm-timer".into(),
            json!({"id": "t1"}),
        ),
    )
    .await;
    waiting.abort();
    assert_eq!(
        armed
            .expect("api.arm-timer never answered while commit-then-wait waits")
            .unwrap(),
        json!(1)
    );
}
