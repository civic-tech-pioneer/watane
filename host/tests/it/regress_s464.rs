//! S464 regressions: page workflow futures and Harness timer fakes (TECHNICAL 6.4, 19.6).

use crate::streams::{Channel, Env, Served};
use reqwest::Client;
use serde_json::json;
use std::time::Duration;
use watane_host::{CallCode, Caller, Handle, Harness, LocalName};

async fn start_and_result(
    page: &mut Channel,
    args: serde_json::Value,
) -> (serde_json::Value, serde_json::Value) {
    page.send_call("workflow.start", args).await;
    tokio::time::timeout(Duration::from_secs(5), async {
        let mut reply = None;
        let mut future = None;
        loop {
            let message = page.next().await;
            if message["id"] == "1" {
                reply = Some(message);
            } else if message["type"] == "future" {
                future = Some(message);
            }
            if let (Some(reply), Some(future)) = (&reply, &future) {
                return (reply.clone(), future.clone());
            }
        }
    })
    .await
    .expect("workflow.start reply or future did not arrive")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn page_start_on_channel_returns_a_workflow_future_handle() {
    let env = Env::new(&["wf-provider"]);
    let served = env.host.serve(0, axum::Router::new()).await.unwrap();
    let client = Client::builder()
        .no_proxy()
        .resolve(
            "wf-provider.localhost",
            ([127, 0, 0, 1], served.port).into(),
        )
        .build()
        .unwrap();
    let origin = format!("http://wf-provider.localhost:{}", served.port);
    let w = Served {
        _env: env,
        served,
        client,
        origin,
    };
    let mut page = Channel::open(&w).await;
    let args = json!({"workflow":"review", "id":"page-run", "input":[49]});
    let (reply, message) = start_and_result(&mut page, args.clone()).await;
    let handle = reply["value"]["future"]
        .as_str()
        .unwrap_or_else(|| panic!("start did not return a future handle: {reply}"));
    assert_eq!(message["type"], "future", "{message}");
    assert_eq!(message["future"], handle, "{message}");
    assert_eq!(message["value"], json!({"ok":[51]}), "{message}");

    let (rejoin, result) = start_and_result(&mut page, args).await;
    assert!(rejoin["value"]["future"].is_string(), "{rejoin}");
    assert_eq!(result["future"], rejoin["value"]["future"]);
    assert_eq!(result["value"], json!({"ok":[51]}), "{result}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn r2_rejoin_reply_names_the_handle_before_its_future_message() {
    let env = Env::new(&["wf-provider"]);
    let served = env.host.serve(0, axum::Router::new()).await.unwrap();
    let client = Client::builder()
        .no_proxy()
        .resolve(
            "wf-provider.localhost",
            ([127, 0, 0, 1], served.port).into(),
        )
        .build()
        .unwrap();
    let origin = format!("http://wf-provider.localhost:{}", served.port);
    let w = Served {
        _env: env,
        served,
        client,
        origin,
    };
    let mut page = Channel::open(&w).await;
    let args = json!({"workflow":"review", "id":"order", "input":[49]});
    start_and_result(&mut page, args.clone()).await;
    let mut early = 0;
    for _ in 0..20 {
        page.send_call("workflow.start", args.clone()).await;
        let first = tokio::time::timeout(Duration::from_secs(5), page.next())
            .await
            .unwrap();
        if first["type"] == "future" {
            early += 1;
        }
        let _ = tokio::time::timeout(Duration::from_secs(5), page.next()).await;
    }
    assert_eq!(
        early, 0,
        "future message came before the reply naming its handle in {early} of 20 rejoins"
    );
}

#[test]
fn harness_without_firing_origin_fake_reports_the_requirement() {
    let fixture =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods/wf-provider");
    for (function, args) in [
        (
            "workflow.start",
            json!({"workflow":"review", "id":"direct", "input":[49]}),
        ),
        ("api.kick", json!({"id":"wrapped", "input":1})),
    ] {
        let harness = Harness::open(&fixture, Default::default()).unwrap();
        let error = harness.call(function, args).unwrap_err();
        assert_eq!(error.code, CallCode::Trap, "{error:?}");
        assert!(error.message.contains("firing-origin fake"), "{error:?}");
    }
}

#[tokio::test]
async fn agent_tool_reads_the_workflow_result_type() {
    let env = Env::new(&["wf-provider"]);
    let answer = tokio::time::timeout(
        Duration::from_secs(5),
        env.host.call_async(
            Caller::Agent(Handle::parse("h1").unwrap()),
            LocalName::parse("wf-provider").unwrap(),
            "workflow.start".into(),
            json!({"workflow":"review", "id":"tool-run", "input":[49]}),
        ),
    )
    .await
    .expect("tool workflow future did not resolve")
    .unwrap();
    assert_eq!(answer, json!({"err":{"failed":"origin ambiguous"}}));
}
