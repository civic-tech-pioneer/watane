//! S237-1: a mod's page follows another mod's event through the importer's own re-emitted
//! event (TECHNICAL 9.2 steps 5 and 6, 8.4, 16), on the `beacon` and `follow` fixtures.
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::Duration;
use watane_host::{Caller, Host, Limits, LocalName};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mods")
        .join(name)
}

#[test]
fn ac1_fixtures_are_components() {
    for name in ["beacon", "follow"] {
        watane_pkg::Mod::read(&fixture(name))
            .unwrap()
            .check_component()
            .unwrap();
    }
    let page = std::fs::read_to_string(fixture("follow").join("ui/index.html")).unwrap();
    assert!(page.contains(r#"<script src="/watane.js"></script>"#));
    assert!(page.contains(r#"<script src="app.js"></script>"#));
    let script = std::fs::read_to_string(fixture("follow").join("ui/app.js")).unwrap();
    assert!(script.contains("watane.on((message) =>"));
    assert!(script.contains("mods:follow/events@0.1.0"));
    assert!(
        !page.contains("beacon") && !script.contains("beacon"),
        "the importer page must not subscribe to the provider"
    );
}

/// Reads `data:` messages of an `/events` stream until `done` accepts the list so far.
async fn read_until(stream: &mut reqwest::Response, done: impl Fn(&[Value]) -> bool) -> Vec<Value> {
    let mut text = String::new();
    let mut messages = Vec::new();
    tokio::time::timeout(Duration::from_secs(10), async {
        while !done(&messages) {
            text.push_str(&String::from_utf8_lossy(
                &stream.chunk().await.unwrap().unwrap(),
            ));
            while let Some(end) = text.find("\n\n") {
                let block: String = text.drain(..end + 2).collect();
                if let Some(data) = block.strip_prefix("data: ") {
                    messages.push(serde_json::from_str(data.trim_end()).unwrap());
                }
            }
        }
    })
    .await
    .expect("the stream must deliver the expected messages");
    messages
}

#[tokio::test]
async fn ac2_ac3_the_page_gets_the_importers_event_and_never_the_providers() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), watane_host::Mode::Preview, Limits::default()).unwrap();
    host.install_folders(&[fixture("beacon"), fixture("follow")], 0)
        .unwrap();
    let served = host.serve(0, axum::Router::new()).await.unwrap();
    let client = reqwest::Client::builder()
        .no_proxy()
        .resolve("follow.localhost", ([127, 0, 0, 1], served.port).into())
        .resolve("beacon.localhost", ([127, 0, 0, 1], served.port).into())
        .build()
        .unwrap();
    let mut follow = client
        .get(format!("http://follow.localhost:{}/events", served.port))
        .send()
        .await
        .unwrap();
    let mut beacon = client
        .get(format!("http://beacon.localhost:{}/events", served.port))
        .send()
        .await
        .unwrap();
    assert_eq!(follow.status(), 200);
    assert_eq!(beacon.status(), 200);
    host.call_async(
        Caller::Page,
        LocalName::parse("beacon").unwrap(),
        "api.ring".into(),
        json!(["hello"]),
    )
    .await
    .unwrap();

    // The delivery ends with `changed` for `follow`, whose export wrote state (9.2 step 6).
    let heard = read_until(&mut follow, |m| m.iter().any(|v| v["type"] == "changed")).await;
    let events: Vec<&Value> = heard.iter().filter(|v| v["type"] == "event").collect();
    assert_eq!(
        events,
        vec![
            &json!({"type":"event","from":"follow","interface":"mods:follow/events@0.1.0","function":"followed","args":{"note":"hello"}})
        ]
    );
    // Not vacuous: the provider did emit, and its own page heard it.
    let provided = read_until(&mut beacon, |m| m.iter().any(|v| v["type"] == "event")).await;
    assert!(provided.contains(&json!({"type":"event","from":"beacon","interface":"mods:beacon/events@0.1.0","function":"rang","args":{"note":"hello"}})));
    served.shutdown().await;
}
