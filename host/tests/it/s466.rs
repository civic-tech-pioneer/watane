//! S466 async subscription admission and delivery (TECHNICAL 9.2).
#![allow(clippy::unwrap_used, reason = "test fixtures may panic")]

use serde_json::json;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use watane_host::{Caller, Harness, Host, Limits, LocalName, Mode};

static DETACHED_TEST: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

// S521 r3: concurrent page emits on a healthy subscriber. On main every emit
// returned after its subscriber heard it and no event was lost.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn regress_s521_concurrent_page_emits_are_heard_and_not_dropped() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(&[fixture("s466-source"), fixture("s466-listener")], 0)
        .unwrap();
    let source = LocalName::parse("s466-source").unwrap();
    let listener = LocalName::parse("s466-listener").unwrap();
    let mut tasks = Vec::new();
    // Keep repeated concurrent delivery in the default guard, but bound the
    // guest-call count: each event also makes a second page call to observe it.
    for worker in 0..8u32 {
        let host = std::sync::Arc::clone(&host);
        let (source, listener) = (source.clone(), listener.clone());
        tasks.push(tokio::spawn(async move {
            let mut early = 0;
            for i in 0..20u32 {
                let value = 1000 + worker * 100 + i;
                host.call_async(
                    Caller::Page,
                    source.clone(),
                    "api.emit".into(),
                    json!({"value": value}),
                )
                .await
                .unwrap();
                let heard = host
                    .call_async(
                        Caller::Page,
                        listener.clone(),
                        "api.heard".into(),
                        json!(null),
                    )
                    .await
                    .unwrap();
                if !heard.as_array().unwrap().contains(&json!(value)) {
                    early += 1;
                }
            }
            early
        }));
    }
    let mut early = 0;
    for task in tasks {
        early += task.await.unwrap();
    }
    let heard = host
        .call_async(Caller::Page, listener, "api.heard".into(), json!(null))
        .await
        .unwrap();
    let heard = heard.as_array().unwrap().len();
    assert_eq!(
        (early, heard),
        (0, 160),
        "(emits that returned before the subscriber heard them, events the subscriber ever heard)"
    );
}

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
    let _isolation = DETACHED_TEST.lock().await;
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
    call(listener.clone(), "api.release", json!(null)).await;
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
    let _isolation = DETACHED_TEST.lock().await;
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
    host.call_async(
        Caller::Page,
        listener.clone(),
        "api.release".into(),
        json!(null),
    )
    .await
    .unwrap();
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
    let _isolation = DETACHED_TEST.lock().await;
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
        host.call_async(
            Caller::Page,
            src.clone(),
            "api.spray".into(),
            json!({"n": 64})
        )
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
    while Instant::now() < deadline {
        let progress = host
            .call_async(
                Caller::Page,
                src.clone(),
                "api.progress".into(),
                json!(null),
            )
            .await
            .unwrap();
        if progress == json!(64) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(
        host.call_async(Caller::Page, src, "api.progress".into(), json!(null))
            .await
            .unwrap(),
        json!(64),
        "detached bump loop stalled"
    );
    let most = threads();
    assert!(
        most <= 2,
        "{most} detached delivery threads at once, {} still parked",
        threads()
    );
}

#[tokio::test]
async fn regress_s502_two_detached_loops_of_one_emitter_deliver_every_event() {
    let _isolation = DETACHED_TEST.lock().await;
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(
        &[
            fixture("adv-sink"),
            fixture("adv-s502-src"),
            fixture("regress-s502-ear"),
        ],
        0,
    )
    .unwrap();
    let src = LocalName::parse("adv-s502-src").unwrap();
    let ear = LocalName::parse("regress-s502-ear").unwrap();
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
    let (a, b) = tokio::join!(
        call(src.clone(), "api.spray", json!({"n": 100})),
        call(src.clone(), "api.spray", json!({"n": 100})),
    );
    assert_eq!((a, b), (json!(100), json!(100)));
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let heard = call(ear.clone(), "api.heard", json!(null)).await;
        if heard == json!(200) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the ordinary subscriber heard {heard} of 200 detached events"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(
        call(src, "api.emit", json!({"value": 201})).await,
        json!(201)
    );
    assert_eq!(call(ear, "api.heard", json!(null)).await, json!(201));
}

#[tokio::test]
async fn regress_s502_relayed_detached_events_of_two_jobs_drain() {
    let _isolation = DETACHED_TEST.lock().await;
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(
        &[
            fixture("adv-sink"),
            fixture("adv-s502-src"),
            fixture("regress-s502-relay"),
        ],
        0,
    )
    .unwrap();
    let src = LocalName::parse("adv-s502-src").unwrap();
    let relay = LocalName::parse("regress-s502-relay").unwrap();
    let call = |local: LocalName, function: &'static str, args| {
        let host = std::sync::Arc::clone(&host);
        async move {
            tokio::time::timeout(
                Duration::from_secs(5),
                host.call_async(Caller::Page, local, function.into(), args),
            )
            .await
            .unwrap_or_else(|_| panic!("call stalled: {function}"))
            .unwrap()
        }
    };
    let (a, b) = tokio::join!(
        call(src.clone(), "api.spray", json!({"n": 50})),
        call(src.clone(), "api.spray", json!({"n": 50})),
    );
    assert_eq!((a, b), (json!(50), json!(50)));
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let heard = call(relay.clone(), "api.heard", json!(null)).await;
        if heard == json!(100) {
            break;
        }
        assert!(Instant::now() < deadline, "relay heard {heard} of 100");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(
        call(src, "api.emit", json!({"value": 101})).await,
        json!(101)
    );
    assert_eq!(call(relay, "api.heard", json!(null)).await, json!(101));
}

#[tokio::test]
async fn adv_s502_two_detached_jobs_on_one_emitter_both_drain() {
    let _isolation = DETACHED_TEST.lock().await;
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(
        &[
            fixture("adv-sink"),
            fixture("adv-s502-src"),
            fixture("adv-s502-slow"),
        ],
        0,
    )
    .unwrap();
    let src = LocalName::parse("adv-s502-src").unwrap();
    let ear = LocalName::parse("adv-s502-slow").unwrap();
    let (a, b) = tokio::join!(
        host.call_async(
            Caller::Page,
            src.clone(),
            "api.spray".into(),
            json!({"n": 8})
        ),
        host.call_async(Caller::Page, src, "api.spray".into(), json!({"n": 8})),
    );
    assert_eq!((a.unwrap(), b.unwrap()), (json!(8), json!(8)));
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let heard = tokio::time::timeout(
            Duration::from_secs(5),
            host.call_async(Caller::Page, ear.clone(), "api.heard".into(), json!(null)),
        )
        .await
        .expect("subscriber count stalled")
        .unwrap();
        if heard == json!(16) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "slow subscriber heard {heard} of 16"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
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
