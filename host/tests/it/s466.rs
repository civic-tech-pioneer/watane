//! S466 async subscription admission and delivery (TECHNICAL 9.2).
#![allow(clippy::unwrap_used, reason = "test fixtures may panic")]

use serde_json::json;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use watane_host::{Caller, Harness, Host, Limits, LocalName, Mode};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mods")
        .join(name)
}

#[test]
fn s466_subscription_async_abi_must_match_provider_outlet() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    let error = host
        .install_folders(&[fixture("s466-sync-source"), fixture("s466-listener")], 0)
        .unwrap_err();
    let message = format!("{error:?}");
    assert!(
        message.contains("mods:s466-source/changes@0.1.0"),
        "{message}"
    );
    assert!(
        message.contains("subscription async vs outlet sync ABI"),
        "{message}"
    );
}

#[tokio::test]
async fn s466_async_subscriber_calls_provider_and_hears_commits() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(&[fixture("s466-source"), fixture("s466-listener")], 0)
        .unwrap();
    let listener = LocalName::parse("s466-listener").unwrap();
    for n in 1..=2 {
        assert_eq!(
            host.call_async(
                Caller::Page,
                listener.clone(),
                "api.trigger".into(),
                json!(null)
            )
            .await
            .unwrap(),
            json!(n)
        );
    }
    assert_eq!(
        host.call_async(Caller::Page, listener, "api.heard".into(), json!(null))
            .await
            .unwrap(),
        json!([1, 2])
    );
}

#[tokio::test]
async fn s502_detached_nested_write_does_not_stall_later_delivery() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(&[fixture("s466-source"), fixture("s466-listener")], 0)
        .unwrap();
    let source = LocalName::parse("s466-source").unwrap();
    let listener = LocalName::parse("s466-listener").unwrap();
    let call = |local: LocalName, function: &'static str, args| {
        let host = std::sync::Arc::clone(&host);
        async move {
            tokio::time::timeout(
                Duration::from_secs(5),
                host.call_async(Caller::Page, local, function.into(), args),
            )
            .await
            .expect("call stalled")
            .unwrap()
        }
    };
    assert_eq!(
        call(source.clone(), "api.emit", json!({"value": 99})).await,
        json!(99)
    );
    assert_eq!(
        call(listener.clone(), "api.trigger", json!(null)).await,
        json!(0)
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if call(source.clone(), "api.count", json!(null)).await == json!(1) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "detached nested write never committed"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    while call(listener.clone(), "api.heard", json!(null)).await != json!([99, 1]) {
        assert!(
            Instant::now() < deadline,
            "detached commit's delivery waited for a later call"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(
        call(source, "api.emit", json!({"value": 3})).await,
        json!(3)
    );
    assert_eq!(
        call(listener, "api.heard", json!(null)).await,
        json!([99, 1, 3])
    );
}

#[tokio::test]
async fn s502_detached_event_only_commit_delivers_without_later_emission() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(&[fixture("s466-source"), fixture("s466-listener")], 0)
        .unwrap();
    let source = LocalName::parse("s466-source").unwrap();
    let listener = LocalName::parse("s466-listener").unwrap();
    host.call_async(
        Caller::Page,
        source,
        "api.emit".into(),
        json!({"value": 98}),
    )
    .await
    .unwrap();
    assert_eq!(
        host.call_async(
            Caller::Page,
            listener.clone(),
            "api.trigger".into(),
            json!(null),
        )
        .await
        .unwrap(),
        json!(0)
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let heard = host
            .call_async(
                Caller::Page,
                listener.clone(),
                "api.heard".into(),
                json!(null),
            )
            .await
            .unwrap();
        if heard == json!([98, 7]) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "detached event was not delivered: {heard}"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn adv_s502_detached_commits_spawn_unbounded_threads() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(
        &[
            fixture("adv-sink"),
            fixture("adv-s502-src"),
            fixture("adv-s502-sub"),
        ],
        0,
    )
    .unwrap();
    let src = LocalName::parse("adv-s502-src").unwrap();
    assert_eq!(
        host.call_async(Caller::Page, src, "api.spray".into(), json!({"n": 64}))
            .await
            .unwrap(),
        json!(64)
    );
    let threads = || {
        std::fs::read_dir("/proc/self/task")
            .unwrap()
            .filter_map(|task| std::fs::read_to_string(task.unwrap().path().join("comm")).ok())
            .filter(|name| name.trim() == "watane-detached")
            .count()
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut most = 0;
    while Instant::now() < deadline {
        most = most.max(threads());
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(
        most <= 2,
        "{most} detached delivery threads at once, {} still parked",
        threads()
    );
}

#[test]
fn s466_harness_delivers_async_subscription_with_fake_nested_call() {
    let fakes = serde_json::from_value(json!({"mods:s466-source/api": {"count": 7}})).unwrap();
    let harness = Harness::open(&fixture("s466-listener"), fakes).unwrap();
    harness
        .deliver("changes.counted", json!({"value": 7}))
        .unwrap();
    assert_eq!(
        harness.call("api.heard", json!(null)).unwrap().value,
        json!([7])
    );
    assert_eq!(
        harness
            .call("changes.counted", json!({"value": 8}))
            .unwrap_err()
            .code,
        watane_host::CallCode::NoFunction
    );
}
