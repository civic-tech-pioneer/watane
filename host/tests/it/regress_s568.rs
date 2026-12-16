//! S568 user-sim regression: page opens and plain calls to one async mod, at once, end no call.
#![allow(clippy::unwrap_used, reason = "tests may panic")]
use crate::streams::{Channel, Env, Served};
use reqwest::Client;
use serde_json::{Value, json};
use std::time::Duration;
use watane_host::{Caller, LocalName};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
// A busy page: channel opens returning streams and futures, while other tabs make plain calls.
async fn regress_s568_page_opens_beside_plain_calls_keep_the_instance() {
    let env = Env::new(&["async-provider", "async-page"]);
    let served = env.host.serve(0, axum::Router::new()).await.unwrap();
    let client = Client::builder()
        .no_proxy()
        .resolve("async-page.localhost", ([127, 0, 0, 1], served.port).into())
        .build()
        .unwrap();
    let origin = format!("http://async-page.localhost:{}", served.port);
    let w = std::sync::Arc::new(Served {
        _env: env,
        served,
        client,
        origin,
    });
    let page = LocalName::parse("async-page").unwrap();
    let mut calls = tokio::task::JoinSet::new();
    for function in ["api.quick", "api.commit-flags"] {
        for _ in 0..12 {
            let host = std::sync::Arc::clone(w.host());
            let page = page.clone();
            calls.spawn(async move {
                for _ in 0..200 {
                    let value = host
                        .call_async(Caller::Page, page.clone(), function.into(), Value::Null)
                        .await
                        .map_err(|error| format!("{function}: {error:?}"))?;
                    if value != json!(42) && value != json!(0) {
                        return Err(format!("{function}: {value}"));
                    }
                }
                Ok(())
            });
        }
    }
    for _ in 0..12 {
        let w = std::sync::Arc::clone(&w);
        calls.spawn(async move {
            for _ in 0..5 {
                let mut channel = Channel::open(&w).await;
                for function in ["api.read", "api.future-ready", "api.hold"] {
                    let reply = channel.call(function, json!(null)).await;
                    if reply.get("error").is_some() {
                        return Err(format!("{function}: {reply}"));
                    }
                }
            }
            Ok(())
        });
    }
    let mut failures = Vec::new();
    tokio::time::timeout(Duration::from_secs(120), async {
        while let Some(call) = calls.join_next().await {
            if let Err(failure) = call.unwrap() {
                failures.push(failure);
            }
        }
    })
    .await
    .expect("calls stopped making progress");
    assert!(failures.is_empty(), "calls failed: {failures:#?}");
}
