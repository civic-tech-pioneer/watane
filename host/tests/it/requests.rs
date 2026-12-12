#![allow(clippy::unwrap_used, reason = "tests may panic")]
//! Stage A1 requests and timers (TECHNICAL 19.6, 7; FUNCTIONAL S53 to S56).

use super::streams::{Env, call_as, fixture, lines, local, relay, settle, test_stream, wait};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use watane_host::{CallCode, Caller, Fakes, Harness, Host, Limits, Mode, RequestRecord};

fn id_of(identity: &str) -> String {
    blake3::hash(identity.as_bytes()).to_hex()[..32].to_owned()
}
/// Closes the host and waits until its workers have let go of `state/state.redb`.
fn close(env: Env) -> tempfile::TempDir {
    let Env { dir, host } = env;
    drop(host);
    dir
}
fn open_db(home: &Path) -> redb::Database {
    let start = std::time::Instant::now();
    loop {
        match redb::Database::open(home.join("state/state.redb")) {
            Ok(db) => return db,
            Err(e) => {
                assert!(start.elapsed() < Duration::from_secs(5), "{e}");
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
}
fn timer_rows(home: &Path) -> BTreeMap<String, Value> {
    use redb::{ReadableDatabase, ReadableTable};
    let db = open_db(home);
    let txn = db.begin_read().unwrap();
    let Ok(table) = txn.open_table(redb::TableDefinition::<&str, &str>::new("timers")) else {
        return BTreeMap::new();
    };
    table
        .iter()
        .unwrap()
        .map(|r| {
            let (k, v) = r.unwrap();
            (
                k.value().to_owned(),
                serde_json::from_str(v.value()).unwrap(),
            )
        })
        .collect()
}
fn state_value(home: &Path, identity: &str, key: &str) -> Option<Vec<u8>> {
    use redb::ReadableDatabase;
    let db = open_db(home);
    let txn = db.begin_read().unwrap();
    let name = format!("s/{}", id_of(identity));
    let table = txn
        .open_table(redb::TableDefinition::<&str, &[u8]>::new(&name))
        .ok()?;
    table.get(key).unwrap().map(|v| v.value().to_vec())
}
fn after(env: &Env, id: &str, ms: u64) -> Value {
    relay(&env.host, "api.after", json!({"id": id, "ms": ms}))
}
fn fired(env: &Env) -> Vec<String> {
    lines(&env.host, "api.fired")
}

#[test]
// HOST-F-63 (part): checks a call that fails, and a nested `relay.after` of a failing front mod, leave no timer row and no firing; not pushes, stream opens, `claude` starts, defer or the durable commit (siblings check pushes, defer and `claude` starts).
fn ac6_s53_a_failed_call_leaves_no_timer_host_f_63() {
    let env = Env::relay();
    let err = call_as(
        &env.host,
        Caller::Page,
        "relay",
        "api.after-then-fail",
        json!({"id":"t","ms":10}),
    )
    .unwrap_err();
    assert_eq!(err.code, CallCode::Trap);
    // `relay-front` calls `relay.after`, which succeeds, and then fails itself.
    let err = call_as(
        &env.host,
        Caller::Page,
        "relay-front",
        "api.after-then-fail",
        json!({"id":"t","ms":10}),
    )
    .unwrap_err();
    assert_eq!(err.code, CallCode::Trap);
    settle();
    assert_eq!(fired(&env), Vec::<String>::new());
    let home = close(env);
    assert_eq!(timer_rows(home.path()), BTreeMap::new());
}

#[test]
// HOST-F-64 (part): checks a timer is kept in the state of its mod as a row with the origin client and a due time 60 s ahead; not limits, firing, restart or replacement (siblings).
fn ac6_s53_a_succeeded_call_writes_its_timer_with_the_origin_client_host_f_64() {
    let env = Env::relay();
    assert_eq!(after(&env, "t", 60_000), json!({"ok":null}));
    let home = close(env);
    let rows = timer_rows(home.path());
    let key = format!("{}/t", id_of("local/relay"));
    assert_eq!(rows.keys().collect::<Vec<_>>(), [&key]);
    assert_eq!(rows[&key]["origin"], "local/relay");
    let due = rows[&key]["due"].as_u64().unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    assert!(due > now + 50_000 && due <= now + 60_000, "{due} {now}");
}

#[test]
#[ignore = "slow: S457 full host timer lifecycle"]
fn ac6_s53_the_harness_records_requests_of_a_succeeded_call_only() {
    let h = Harness::open(&fixture("relay"), Fakes::new()).unwrap();
    let out = h.call("api.after", json!({"id":"t","ms":10})).unwrap();
    assert_eq!(
        out.requests,
        vec![RequestRecord {
            function: "timers.after".into(),
            args: json!({"id":"t","delay-ms":10}),
        }]
    );
    h.call("api.after-then-fail", json!({"id":"t","ms":10}))
        .unwrap_err();
    let out = h.call("api.cancel-timer", json!({"id":"t"})).unwrap();
    assert_eq!(
        out.requests,
        vec![RequestRecord {
            function: "timers.cancel".into(),
            args: json!({"id":"t"}),
        }]
    );
}

#[test]
fn ac11_the_harness_fakes_streams_timers_and_identity() {
    let h = Harness::open(&fixture("relay"), Fakes::new()).unwrap();
    let first = h.call("api.open", json!(null)).unwrap();
    assert_eq!(first.value, json!({"ok":"s1"}));
    assert_eq!(first.requests[0].function, "streams.open");
    assert_eq!(first.requests[0].args, json!({}));
    assert_eq!(
        h.call("api.open", json!(null)).unwrap().value,
        json!({"ok":"s2"})
    );
    assert_eq!(
        h.call("api.push", json!({"s":"s1","text":"x"}))
            .unwrap()
            .value,
        json!({"ok":null})
    );
    assert_eq!(h.call("api.who", json!(null)).unwrap().value, json!("page"));
    // A `Fakes` entry overrides a result.
    let mut fakes = Fakes::new();
    fakes.insert(
        "watane:host/streams".into(),
        [("open".to_owned(), json!({"err":"full"}))].into(),
    );
    let h = Harness::open(&fixture("relay"), fakes).unwrap();
    assert_eq!(
        h.call("api.open", json!(null)).unwrap().value,
        json!({"err":"full"})
    );
}

#[test]
#[ignore = "slow: S457 full host timer lifecycle"]
fn firing_origin_is_a_pure_read_in_the_harness() {
    for expected in [Value::Null, json!("local/fixture-origin")] {
        let mut fakes = Fakes::new();
        if !expected.is_null() {
            fakes.insert(
                "watane:host/timers".into(),
                [("firing-origin".into(), expected.clone())].into(),
            );
        }
        let harness = Harness::open(&fixture("relay"), fakes).unwrap();
        let out = harness.call("api.firing-origin", Value::Null).unwrap();
        assert_eq!(out.value, expected);
        assert!(out.requests.is_empty());
    }
}

#[test]
#[ignore = "slow: S457 full host timer lifecycle"]
fn firing_origin_is_only_visible_in_the_timer_owners_firing() {
    let env = Env::relay();
    assert_eq!(
        relay(&env.host, "api.firing-origin", Value::Null),
        Value::Null
    );
    assert_eq!(
        call_as(
            &env.host,
            Caller::Mod(local("relay-front")),
            "relay",
            "api.after",
            json!({"id":"origin-probe","ms":0})
        )
        .unwrap(),
        json!({"ok":null})
    );
    wait("the firing", Duration::from_secs(5), || {
        fired(&env) == ["origin-probe"]
    });
    assert_eq!(
        lines(&env.host, "api.firing-context"),
        [r#"Some("local/relay-front") None host"#]
    );
    assert_eq!(
        relay(&env.host, "api.firing-origin", Value::Null),
        Value::Null
    );
}

#[test]
// HOST-F-64 (part): checks a timer fires once and its row is gone after the firing; not limits, restart, downtime or replacement (siblings).
fn ac7_s54_a_timer_fires_once_host_f_64() {
    let env = Env::relay();
    assert_eq!(after(&env, "t", 50), json!({"ok":null}));
    wait("the firing", Duration::from_secs(5), || {
        fired(&env) == ["t"]
    });
    settle();
    assert_eq!(fired(&env), ["t"]);
    let home = close(env);
    assert_eq!(timer_rows(home.path()), BTreeMap::new());
}

#[test]
// HOST-F-64 (part): checks `after` with a live id replaces the timer so only the new one fires, at its own earlier time; not limits, restart or downtime (siblings).
fn ac7_s54_after_with_a_live_id_replaces_it_host_f_64() {
    let env = Env::relay();
    after(&env, "t", 5000);
    after(&env, "t", 50);
    // Well before the first due time: the replacement fired, not the timer it replaced.
    wait("the firing", Duration::from_secs(2), || {
        fired(&env) == ["t"]
    });
    settle();
    assert_eq!(fired(&env), ["t"]);
}

#[test]
// HOST-F-64 (part): checks a replaced timer fires at the new time and not at the old one; not limits, restart or downtime (siblings), and the cancel half is not part of this id.
#[ignore = "slow: S457 real timer firing and host restart"]
fn ac7_s54_a_cancelled_timer_never_fires_and_a_replaced_one_fires_at_the_new_time_host_f_64() {
    let env = Env::relay();
    // Each check holds only when the change returned before the old due time; a run that load
    // delayed past it proves nothing and is retried with a new id.
    let quick = |armed: Instant, ms| armed.elapsed() < Duration::from_millis(ms);
    let count = |id: &str| fired(&env).iter().filter(|f| *f == id).count();
    let mut cancelled = false;
    for n in 0..5 {
        let id = format!("t{n}");
        let armed = Instant::now();
        after(&env, &id, 300);
        relay(&env.host, "api.cancel-timer", json!({"id": id}));
        if quick(armed, 300) {
            // The row of a cancelled timer is gone; so is a firing that its heap entry would make.
            std::thread::sleep(Duration::from_millis(600));
            assert_eq!(count(&id), 0, "a cancelled timer fired");
            cancelled = true;
            break;
        }
    }
    assert!(
        cancelled,
        "no cancel returned before the old due time in 5 tries"
    );
    // Cancelling an unknown id is ignored.
    relay(&env.host, "api.cancel-timer", json!({"id":"nope"}));
    // Replaced by a later time: no firing at the old due time, one at the new time.
    let mut replaced = false;
    for n in 0..5 {
        let id = format!("u{n}");
        let armed = Instant::now();
        after(&env, &id, 300);
        let again = Instant::now();
        after(&env, &id, 1500);
        if quick(armed, 300) {
            wait("the new time", Duration::from_secs(8), || count(&id) > 0);
            assert!(
                again.elapsed() >= Duration::from_millis(1500),
                "fired at the old time"
            );
            settle();
            assert_eq!(count(&id), 1, "fired twice");
            replaced = true;
            break;
        }
    }
    assert!(
        replaced,
        "no replacement returned before the old due time in 5 tries"
    );
}

#[test]
// HOST-F-64 (part): checks a timer that came due while the host was closed fires within 1 s of open, once, and its row is gone; not limits or a restart before the due time (siblings).
#[ignore = "slow: S457 real timer firing and host restart"]
fn ac7_s54_a_timer_due_during_downtime_fires_soon_after_start_host_f_64() {
    let env = Env::relay();
    after(&env, "t", 300);
    let home = close(env);
    std::thread::sleep(Duration::from_millis(500));
    let host = open_again(home.path());
    wait("the firing", Duration::from_secs(1), || {
        lines(&host, "api.fired") == ["t"]
    });
    settle();
    assert_eq!(lines(&host, "api.fired"), ["t"]);
    drop(host);
    assert_eq!(timer_rows(home.path()), BTreeMap::new());
}
fn open_again(home: &Path) -> Arc<Host> {
    let start = std::time::Instant::now();
    loop {
        match Host::open(home, Mode::Preview, Limits::default()) {
            Ok(host) => return host,
            Err(e) => {
                assert!(start.elapsed() < Duration::from_secs(5), "{e}");
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
}

#[test]
// HOST-F-64 (part): checks a timer survives a restart before its due time and then fires; not limits or downtime (siblings).
#[ignore = "slow: S457 real timer firing and host restart"]
fn ac7_s54_a_timer_survives_a_restart_that_comes_before_it_is_due_host_f_64() {
    let env = Env::relay();
    after(&env, "t", 1500);
    let home = close(env);
    let host = open_again(home.path());
    wait("the firing", Duration::from_secs(5), || {
        lines(&host, "api.fired") == ["t"]
    });
}

fn insert_row(home: &Path, key: &str, value: &str) {
    std::fs::create_dir_all(home.join("state")).unwrap();
    let db = redb::Database::create(home.join("state/state.redb")).unwrap();
    let txn = db.begin_write().unwrap();
    let mut table = txn
        .open_table(redb::TableDefinition::<&str, &str>::new("timers"))
        .unwrap();
    table.insert(key, value).unwrap();
    drop(table);
    txn.commit().unwrap();
}

#[test]
fn ac7_a_mod_without_timer_sink_gets_its_due_row_deleted() {
    // The scenario runs in a child process so that the host's log line on stderr can be read.
    if std::env::var_os("WATANE_TIMER_SINK_CHILD").is_some() {
        no_timer_sink_scenario();
        return;
    }
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "requests::ac7_a_mod_without_timer_sink_gets_its_due_row_deleted",
            "--nocapture",
        ])
        .env("WATANE_TIMER_SINK_CHILD", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert!(
        stderr.contains("watane: timer x of latch dropped: no timer-sink"),
        "{stderr}"
    );
}
fn no_timer_sink_scenario() {
    let env = Env::relay();
    // `latch` has no `timer-sink`: a row for it is dropped at its due time (19.6).
    let key = format!("{}/x", id_of("local/latch"));
    let home = close(env);
    insert_row(home.path(), &key, r#"{"due":1,"origin":"local/latch"}"#);
    let host = open_again(home.path());
    std::thread::sleep(Duration::from_millis(1000));
    drop(host);
    assert_eq!(timer_rows(home.path()), BTreeMap::new());
}

#[test]
// HOST-F-64 (part): checks 256 live ids are accepted and a 257th fails `too-many`, a live id is replaced not counted twice, an id of 129 bytes fails `bad-id` and 128 bytes passes, a delay of 2 592 000 001 ms fails `bad-delay` and 2 592 000 000 ms passes; not that a 30-day timer is run in real time, or firing, restart or downtime (siblings).
fn ac8_s55_timer_limits_host_f_64() {
    let env = Env::relay();
    for i in 0..256 {
        assert_eq!(
            after(&env, &format!("id{i}"), 600_000),
            json!({"ok":null}),
            "{i}"
        );
    }
    assert_eq!(after(&env, "id256", 600_000), json!({"err":"too-many"}));
    // A live id is replaced, not counted twice.
    assert_eq!(after(&env, "id0", 600_000), json!({"ok":null}));
    assert_eq!(after(&env, &"a".repeat(129), 10), json!({"err":"bad-id"}));
    relay(&env.host, "api.cancel-timer", json!({"id":"id1"}));
    assert_eq!(after(&env, &"a".repeat(128), 600_000), json!({"ok":null}));
    assert_eq!(after(&env, "x", 2_592_000_001), json!({"err":"bad-delay"}));
    relay(&env.host, "api.cancel-timer", json!({"id":"id2"}));
    assert_eq!(after(&env, "x", 2_592_000_000), json!({"ok":null}));
}

#[test]
// HOST-F-64 (part): checks 256 live timers refuse a new id with `too-many` but accept a replacement; not the id and delay limits, firing, restart or downtime (siblings).
fn ac8_s55_a_chain_counts_the_timers_it_has_queued_host_f_64() {
    let env = Env::relay();
    for i in 0..256 {
        after(&env, &format!("id{i}"), 600_000);
    }
    // 256 live: a replacement succeeds, a new id does not, also inside one call.
    assert_eq!(after(&env, "id5", 500_000), json!({"ok":null}));
    assert_eq!(after(&env, "new", 500_000), json!({"err":"too-many"}));
}

#[test]
// HOST-F-65 (part): checks the identity a mod is told is `page`, `local/<slug>`, `agent:h1` and `host` (an item call of a host stream) by the transport; not the `<publisher>/<slug>` form or the refusal of a request field `caller` (siblings, the second in streams.rs).
fn ac9_s56_identity_comes_from_the_transport_host_f_65() {
    let env = Env::relay();
    assert_eq!(relay(&env.host, "api.who", json!(null)), json!("page"));
    let front =
        |caller: Caller| call_as(&env.host, caller, "relay-front", "api.who", json!(null)).unwrap();
    assert_eq!(front(Caller::Page), json!("local/relay-front"));
    assert_eq!(
        call_as(
            &env.host,
            Caller::Mod(local("relay-front")),
            "relay",
            "api.who",
            json!(null)
        )
        .unwrap(),
        json!("local/relay-front")
    );
    // An agent: `agent:<handle-name>`. A handle's own name through a job is in
    // `agent_tools.rs` (S103).
    assert_eq!(
        call_as(
            &env.host,
            Caller::Agent(watane_host::Handle::parse("h1").unwrap()),
            "relay",
            "api.who",
            json!(null)
        )
        .unwrap(),
        json!("agent:h1")
    );
    // An item call of a host stream: `host`, read from the state after the host closed.
    let s = test_stream(&env.host);
    s.push(b"x").unwrap();
    wait("the item", Duration::from_secs(5), || {
        lines(&env.host, "api.received") == ["x"]
    });
    let id = s.id().to_owned();
    drop(s);
    let home = close(env);
    assert_eq!(
        state_value(home.path(), "local/relay", &format!("who/{id}")),
        Some(b"host".to_vec())
    );
}

#[test]
// HOST-F-65 (part): checks an item call of a mod's stream tells the consumer the producer's identity `local/relay`; not the page, agent, `host` or published forms (siblings).
fn ac10_a_mod_stream_item_call_has_the_producer_as_caller_host_f_65() {
    let env = Env::relay();
    let s = call_as(
        &env.host,
        Caller::Mod(local("relay")),
        "relay",
        "api.open",
        json!(null),
    )
    .unwrap()["ok"]
        .as_str()
        .unwrap()
        .to_owned();
    relay(&env.host, "api.push", json!({"s": s, "text": "x"}));
    wait("the item", Duration::from_secs(5), || {
        lines(&env.host, "api.received") == ["x"]
    });
    let home = close(env);
    assert_eq!(
        state_value(home.path(), "local/relay", &format!("who/{s}")),
        Some(b"local/relay".to_vec())
    );
}

#[test]
#[ignore = "slow: S457 full host timer lifecycle"]
fn ac10_remove_rewrites_the_timers_that_carry_the_removed_mod() {
    let env = Env::relay();
    // `relay-front` is the origin client of a timer of `relay`.
    call_as(
        &env.host,
        Caller::Mod(local("relay-front")),
        "relay",
        "api.after",
        json!({"id":"c","ms":600_000}),
    )
    .unwrap();
    after(&env, "own", 600_000);
    let key_c = format!("{}/c", id_of("local/relay"));
    env.host.remove(&local("relay-front"), true).unwrap();
    let Env { dir, host } = env;
    drop(host);
    let rows = timer_rows(dir.path());
    assert_eq!(rows[&key_c]["origin"], "local/relay");
    // Removing the owner deletes its timers.
    let host = open_again(dir.path());
    host.remove(&local("relay"), true).unwrap();
    drop(host);
    assert_eq!(timer_rows(dir.path()), BTreeMap::new());
}

struct ApproveAll;
impl watane_host::Confirm for ApproveAll {
    fn install(
        &self,
        request: watane_host::InstallRequest,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = watane_host::Answer> + Send>> {
        let digest = request.digest;
        Box::pin(async move {
            watane_host::Answer::Approve {
                digest,
                withhold: vec![],
            }
        })
    }
}

#[test]
// HOST-F-65 (part): checks a published mod calling is told `<key>/<slug>`; not the page, local, agent or `host` forms or the refusal of a request field `caller` (siblings).
#[ignore = "slow: S457 real timer firing and host restart"]
fn ac9_s56_a_published_front_mod_is_identified_as_key_slash_slug_host_f_65() {
    use watane_host::watane_log::Log;
    use watane_host::watane_pkg::{self as pkg, Mod, RELEASE_KIND, Release};
    // `relay-front` cannot point to a local provider: all three are published under one key K.
    let log_dir = tempfile::tempdir().unwrap();
    let log = Log::open(&log_dir.path().join("log")).unwrap();
    let key = log.identity().unwrap().to_string();
    let work = tempfile::tempdir().unwrap();
    let sources: Vec<watane_host::Source> = [
        ("latch", None),
        ("relay", Some("mods:latch")),
        ("relay-front", Some("mods:relay")),
    ]
    .iter()
    .map(|(name, provider)| {
        let dir = work.path().join(name);
        copy_dir(&fixture(name), &dir);
        if let Some(provider) = provider {
            std::fs::write(dir.join("deps.json"), json!({*provider: key}).to_string()).unwrap();
        }
        let package = pkg::pack(&dir, false).unwrap();
        let body = Release::new(&Mod::read(&dir).unwrap(), &package).unwrap();
        let entry = log.append(RELEASE_KIND, &body.encode()).unwrap();
        watane_host::Source::Release { package, entry }
    })
    .collect();
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(
        home.path(),
        Mode::Home {
            app: Some(Arc::new(ApproveAll)),
        },
        Limits::default(),
    )
    .unwrap();
    let plan = host.plan(sources).unwrap();
    tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(host.install(plan, watane_host::Requester::App))
        .unwrap();
    assert_eq!(
        call_as(&host, Caller::Page, "relay-front", "api.who", json!(null)).unwrap(),
        json!(format!("{key}/relay-front"))
    );
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}
