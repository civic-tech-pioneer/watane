#![allow(clippy::unwrap_used, reason = "tests may panic")]
//! R7 (TECHNICAL 19.2, Deferred batch; FUNCTIONAL S69): a host stream that its producer ends
//! while its consumer holds a deferred batch delivers the held and queued items after
//! `resume`, then `ended`; a consumer-side end still drops them (HOST-F-59).

use crate::streams::{Env, lines, relay, settle, test_stream, wait};
use serde_json::json;
use std::time::Duration;
use watane_host::TestClock;

fn set_mode(env: &Env, mode: &str) {
    relay(&env.host, "api.mode", json!({"m": mode}));
}
fn resume(env: &Env, s: &str) {
    assert_eq!(
        relay(&env.host, "api.resume", json!({"s": s})),
        json!({"ok":null})
    );
}

#[test]
// HOST-F-59 (part): checks a producer's `close` while a batch is deferred sends no `ended` until `resume`, then delivers the held and queued items before `ended`; not an end by `cancel` of the producer, `gone`, `lagging` or `consumer-failed` (siblings check the others).
fn ac15_a_producer_end_waits_for_the_deferred_consumer_then_delivers_everything_host_f_59() {
    let env = Env::relay();
    let s = test_stream(&env.host);
    set_mode(&env, "defer");
    s.push(b"a").unwrap();
    wait("the deferral", Duration::from_secs(10), || {
        s.deliveries().len() == 1
    });
    s.push(b"b").unwrap();
    s.close("closed");
    settle();
    // `ended` does not overtake the held items.
    assert_eq!(lines(&env.host, "api.ended"), Vec::<String>::new());
    assert_eq!(lines(&env.host, "api.received"), Vec::<String>::new());
    set_mode(&env, "taken");
    resume(&env, s.id());
    wait("ended", Duration::from_secs(10), || {
        !lines(&env.host, "api.ended").is_empty()
    });
    assert_eq!(lines(&env.host, "api.received"), ["a", "b"]);
    assert_eq!(
        lines(&env.host, "api.ended"),
        [format!("{} closed", s.id())]
    );
    assert_eq!(s.ended(), Some(json!("closed")));
}

#[test]
// HOST-F-59 (part): checks a producer's failed end while a batch is deferred waits for `resume`, delivers the held item, then ends `failed`; not a queued item behind the held one or the other ends (siblings).
fn ac15_a_failed_end_of_the_producer_delivers_the_held_items_too_host_f_59() {
    let env = Env::relay();
    let s = test_stream(&env.host);
    set_mode(&env, "defer");
    s.push(b"a").unwrap();
    wait("the deferral", Duration::from_secs(10), || {
        s.deliveries().len() == 1
    });
    s.close(r#"{"failed":"boom"}"#);
    settle();
    assert_eq!(lines(&env.host, "api.ended"), Vec::<String>::new());
    set_mode(&env, "taken");
    resume(&env, s.id());
    wait("ended", Duration::from_secs(10), || {
        !lines(&env.host, "api.ended").is_empty()
    });
    assert_eq!(lines(&env.host, "api.received"), ["a"]);
    assert_eq!(
        lines(&env.host, "api.ended"),
        [format!("{} failed", s.id())]
    );
}

#[test]
// HOST-F-59 (part): checks the consumer's own `cancel` drops the held and queued items and ends at once; not `gone`, `lagging` or `consumer-failed` (siblings).
fn ac15_the_consumers_cancel_still_drops_the_held_items_host_f_59() {
    let env = Env::relay();
    let s = test_stream(&env.host);
    set_mode(&env, "defer");
    s.push(b"a").unwrap();
    wait("the deferral", Duration::from_secs(10), || {
        s.deliveries().len() == 1
    });
    s.push(b"b").unwrap();
    relay(&env.host, "api.cancel", json!({"s": s.id()}));
    wait("ended", Duration::from_secs(10), || {
        !lines(&env.host, "api.ended").is_empty()
    });
    settle();
    assert_eq!(
        lines(&env.host, "api.ended"),
        [format!("{} cancelled", s.id())]
    );
    // The relay's mode stored what it was given while it deferred; nothing more arrived.
    assert_eq!(s.deliveries().len(), 1);
}

#[test]
// HOST-F-59 (part): checks a cancel after the producer ended drops the held item and ends `cancelled` at once; not `gone`, `lagging` or `consumer-failed` (siblings).
fn ac15_a_cancel_after_the_producer_ended_drops_the_held_items_host_f_59() {
    let env = Env::relay();
    let s = test_stream(&env.host);
    set_mode(&env, "defer");
    s.push(b"a").unwrap();
    wait("the deferral", Duration::from_secs(10), || {
        s.deliveries().len() == 1
    });
    s.close("closed");
    settle();
    relay(&env.host, "api.cancel", json!({"s": s.id()}));
    wait("ended", Duration::from_secs(10), || {
        !lines(&env.host, "api.ended").is_empty()
    });
    assert_eq!(
        lines(&env.host, "api.ended"),
        [format!("{} cancelled", s.id())]
    );
    assert_eq!(s.deliveries().len(), 1);
}

#[test]
// HOST-F-59 (part): checks a disable of the consumer while a batch is deferred ends the stream `gone` at once and drops the held and queued items; not `lagging`, a page connection or a real 5 minutes.
#[ignore = "slow: S457 held stream lifecycle in a real host"]
fn ac15_a_disabled_consumer_ends_gone_and_drops_the_held_items_host_f_59() {
    let env = Env::relay();
    let s = test_stream(&env.host);
    set_mode(&env, "defer");
    s.push(b"a").unwrap();
    wait("the deferral", Duration::from_secs(10), || {
        s.deliveries().len() == 1
    });
    s.push(b"b").unwrap();
    env.host.disable(&crate::streams::local("relay")).unwrap();
    wait("the end", Duration::from_secs(10), || s.ended().is_some());
    assert_eq!(s.ended(), Some(json!("gone")));
    env.host.enable(&crate::streams::local("relay")).unwrap();
    settle();
    assert_eq!(s.deliveries().len(), 1);
    assert_eq!(lines(&env.host, "api.received"), Vec::<String>::new());
}

#[test]
// HOST-F-59 (part): checks a consumer that never calls `resume` ends `consumer-failed` after 301 s on the test clock also when the producer's end is pending, and the held items are not delivered; not a real 5 minutes.
fn ac15_a_pending_producer_end_does_not_outlast_the_five_minute_backstop_host_f_59() {
    let env = Env::relay();
    let clock = TestClock::new();
    env.host.set_test_clock(clock.clone());
    let s = test_stream(&env.host);
    set_mode(&env, "defer");
    s.push(b"a").unwrap();
    wait("the deferral", Duration::from_secs(10), || {
        s.deliveries().len() == 1
    });
    s.push(b"b").unwrap();
    s.close("closed");
    settle();
    assert_eq!(lines(&env.host, "api.ended"), Vec::<String>::new());
    clock.advance(Duration::from_secs(301));
    wait("the line", Duration::from_secs(10), || {
        lines(&env.host, "api.ended") == [format!("{} consumer-failed", s.id())]
    });
    assert_eq!(lines(&env.host, "api.received"), Vec::<String>::new());
    assert_eq!(s.deliveries().len(), 1);
}
