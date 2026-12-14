//! S466 async subscription admission and delivery (TECHNICAL 9.2).
#![allow(clippy::unwrap_used, reason = "test fixtures may panic")]

use serde_json::json;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use watane_host::{Caller, Harness, Host, Limits, LocalName, Mode};

static DETACHED_TEST: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[tokio::test]
async fn regress_763_held_nested_chain_keeps_provider_events_live() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(
        &[
            fixture("s466-source"),
            fixture("s521-collect"),
            fixture("adv-s502-hold"),
            fixture("s466-listener"),
        ],
        0,
    )
    .unwrap();
    let source = LocalName::parse("s466-source").unwrap();
    let hold = LocalName::parse("adv-s502-hold").unwrap();
    let listener = LocalName::parse("s466-listener").unwrap();
    let first_host = std::sync::Arc::clone(&host);
    let first_source = source.clone();
    let first = tokio::spawn(async move {
        first_host
            .call_async(
                Caller::Page,
                first_source,
                "api.emit".into(),
                json!({"value": 11}),
            )
            .await
    });
    let entered = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if host
                .call_async(
                    Caller::Page,
                    hold.clone(),
                    "api.entered".into(),
                    json!(null),
                )
                .await
                .unwrap()
                == json!(true)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    assert!(
        entered.is_ok(),
        "held subscriber never entered its nested emit"
    );
    assert!(
        !first.is_finished(),
        "the held delivery unexpectedly returned"
    );
    let second = tokio::time::timeout(
        Duration::from_secs(5),
        host.call_async(
            Caller::Page,
            source,
            "api.emit".into(),
            json!({"value": 12}),
        ),
    )
    .await
    .expect("held subscriber stalled a later provider emit")
    .unwrap();
    assert_eq!(second, json!(12));
    let heard = tokio::time::timeout(Duration::from_secs(5), async {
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
            if heard.as_array().unwrap().len() >= 3 {
                break heard;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("other subscriber did not receive the three events");
    assert_eq!(heard, json!([11, 99, 12]), "subscriber lost commit order");
    tokio::time::timeout(
        Duration::from_secs(5),
        host.call_async(Caller::Page, hold, "api.release".into(), json!(null)),
    )
    .await
    .expect("held subscriber release stalled")
    .unwrap();
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(10), first)
            .await
            .expect("first emit did not finish after release")
            .unwrap()
            .unwrap(),
        json!(11)
    );
}

#[tokio::test]
async fn adv_s521_collect_responder_releases_events_before_held_subscriber() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(
        &[
            fixture("s466-source"),
            fixture("s466-listener"),
            fixture("s521-collect"),
            fixture("s521-response"),
            fixture("s521-response-listener"),
            fixture("adv-s502-hold"),
        ],
        0,
    )
    .unwrap();
    let source = LocalName::parse("s521-collect").unwrap();
    let hold = LocalName::parse("adv-s502-hold").unwrap();
    let first_host = std::sync::Arc::clone(&host);
    let first_source = source.clone();
    let first = tokio::spawn(async move {
        first_host
            .call_async(
                Caller::Page,
                first_source,
                "api.emit".into(),
                json!({"value": 11}),
            )
            .await
    });
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if host
                .call_async(
                    Caller::Page,
                    hold.clone(),
                    "api.entered".into(),
                    json!(null),
                )
                .await
                .unwrap()
                == json!(true)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("held subscriber did not enter after collect");
    assert!(!first.is_finished());
    let later = tokio::time::timeout(
        Duration::from_secs(3),
        host.call_async(
            Caller::Page,
            LocalName::parse("s466-source").unwrap(),
            "api.emit".into(),
            json!({"value": 12}),
        ),
    )
    .await;
    host.call_async(Caller::Page, hold, "api.release".into(), json!(null))
        .await
        .unwrap();
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(10), first)
            .await
            .unwrap()
            .unwrap()
            .unwrap(),
        json!(11)
    );
    assert_eq!(
        later
            .expect("collect responder event blocked another provider's emit")
            .unwrap(),
        json!(12)
    );
}

#[tokio::test]
async fn s521_full_held_lane_still_delivers_to_another_subscriber() {
    let _guard = DETACHED_TEST.lock().await;
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(
        &[
            fixture("s466-source"),
            fixture("s521-collect"),
            fixture("adv-s502-hold"),
            fixture("s466-listener"),
        ],
        0,
    )
    .unwrap();
    let source = LocalName::parse("s466-source").unwrap();
    let hold = LocalName::parse("adv-s502-hold").unwrap();
    let listener = LocalName::parse("s466-listener").unwrap();
    let first_host = std::sync::Arc::clone(&host);
    let first_source = source.clone();
    let first = tokio::spawn(async move {
        first_host
            .call_async(
                Caller::Page,
                first_source,
                "api.emit".into(),
                json!({"value": 11}),
            )
            .await
    });
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if host
                .call_async(
                    Caller::Page,
                    hold.clone(),
                    "api.entered".into(),
                    json!(null),
                )
                .await
                .unwrap()
                == json!(true)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("held subscriber did not enter");
    for value in 100..360 {
        tokio::time::timeout(
            Duration::from_secs(5),
            host.call_async(
                Caller::Page,
                source.clone(),
                "api.emit".into(),
                json!({"value": value}),
            ),
        )
        .await
        .expect("later provider emit stalled")
        .unwrap();
    }
    let heard = tokio::time::timeout(Duration::from_secs(10), async {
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
            if heard.as_array().unwrap().len() >= 262 {
                break heard;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("independent listener missed a full-lane event");
    assert_eq!(heard.as_array().unwrap().len(), 262);
    assert_eq!(heard.as_array().unwrap().last(), Some(&json!(359)));
    host.call_async(Caller::Page, hold, "api.release".into(), json!(null))
        .await
        .unwrap();
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(10), first)
            .await
            .unwrap()
            .unwrap()
            .unwrap(),
        json!(11)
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
