//! S443 user-sim regressions: a page connection that closes mid-call signals the task.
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
    Served { _env: env, served, client, origin }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
// 6.6 step 7: a closed page connection is a caller's call end; the callee's task gets
// the cooperative cancellation signal (`caller.on-cancel()` resolves).
async fn regress_s443_closed_page_connection_signals_its_in_flight_call() {
    let w = serve_async_page().await;
    let mut page = Channel::open(&w).await;
    page.send_call("api.wait", json!(null)).await;
    let deadline = Instant::now() + Duration::from_secs(5);
    while w.call("api.active-count", json!(null), None).await["value"] != json!(1) {
        assert!(Instant::now() < deadline, "api.wait never started");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    drop(page); // the person closes the page window
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let active = w.call("api.active-count", json!(null), None).await;
        if active["value"] == json!(0) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "api.wait of a closed page connection was never signalled: active-count {active}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}
