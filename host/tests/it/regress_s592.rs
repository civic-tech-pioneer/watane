//! S592 user-sim regressions: page reloads with calls in flight must not exhaust a callee's inbound allowance (#810).
#![allow(clippy::unwrap_used, reason = "tests may panic")]
use crate::streams::{Channel, Env, Served};
use reqwest::Client;
use serde_json::json;
use std::time::{Duration, Instant};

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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
// spec/TECHNICAL 6 (inbound allowance) and host 6.6 step 7: a page that reloads while its
// calls to a cooperative provider are in flight closes its /channel; each cancelled provider
// task ends, so the page -> provider allowance (100 tasks) comes back.
async fn regress_s592_page_reloads_with_calls_in_flight_keep_provider_allowance() {
    let w = serve_async_page().await;
    for reload in 0..1000_u64 {
        let mut page = Channel::open(&w).await;
        for _ in 0..4 {
            page.send_call("api.future-hold", json!(null)).await;
        }
        tokio::time::sleep(Duration::from_millis(reload % 16 * 6)).await;
        drop(page); // location.reload(): the socket closes with calls in flight
    }
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let mut page = Channel::open(&w).await;
        let reply = page.call("api.future-ready", json!(null)).await;
        if reply["value"]["future"].is_string() {
            return;
        }
        let cancelled = w
            ._env
            .host
            .call_async(
                watane_host::Caller::Page,
                watane_host::LocalName::parse("async-provider").unwrap(),
                "api.cancelled-count".into(),
                json!(null),
            )
            .await;
        assert!(
            Instant::now() < deadline,
            "20 s after the last reload, a fresh call still fails: {reply}; \
             provider tasks that saw on-cancel: {cancelled:?}"
        );
        drop(page);
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}
