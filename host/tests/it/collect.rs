#![allow(clippy::unwrap_used, reason = "tests may panic")]

use redb::ReadableDatabase;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use watane_host::watane_pkg::Grant;
use watane_host::{Caller, EventRecord, Fakes, Harness, Host, Limits, LocalName, Mode, Source};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mods")
        .join(name)
}
fn local(name: &str) -> LocalName {
    LocalName::parse(name).unwrap()
}
fn install(home: &Path, limits: Limits, names: &[&str]) -> Arc<Host> {
    let host = Host::open(home, Mode::Preview, limits).unwrap();
    let folders: Vec<_> = names.iter().map(|n| fixture(n)).collect();
    host.install_folders(&folders, 0).unwrap();
    host
}
fn call(host: &Arc<Host>, name: &str, function: &str, args: Value) -> Result<Value, String> {
    let host = Arc::clone(host);
    let (name, function) = (local(name), function.to_owned());
    std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(move || {
            host.call(&Caller::Page, &name, &function, args)
                .map_err(|e| format!("{:?}: {}", e.code, e.message))
        })
        .unwrap()
        .join()
        .unwrap()
}
fn withhold_subscribe(host: &Host, name: &str) {
    let grant = host
        .get(&local(name))
        .unwrap()
        .grants
        .into_iter()
        .find(|g| matches!(g.grant, Grant::Subscribe { .. }))
        .unwrap()
        .grant;
    host.revoke(&local(name), &grant).unwrap();
}
/// Whether the state of `local/<slug>` holds `key`. Closes the host first. A background thread
/// of the async runtime may still hold the last host reference for a moment after the test's
/// drop, so the state database can be open briefly; it waits up to 10 s for it to close.
fn has_key(home: &Path, slug: &str, key: &str) -> bool {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    let db = loop {
        match redb::Database::open(home.join("state/state.redb")) {
            Err(redb::DatabaseError::DatabaseAlreadyOpen)
                if std::time::Instant::now() < deadline =>
            {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            other => break other.unwrap(),
        }
    };
    let id = blake3::hash(format!("local/{slug}").as_bytes()).to_hex()[..32].to_owned();
    let name = format!("s/{id}");
    let txn = db.begin_read().unwrap();
    match txn.open_table(redb::TableDefinition::<&str, &[u8]>::new(&name)) {
        Ok(table) => table.get(key).unwrap().is_some(),
        Err(_) => false,
    }
}

#[test]
// HOST-F-46 (part): checks only subscribers that hold the grant answer, in local-name order, joined in the returned list; not a disabled subscriber, that each answer runs inside the collector's call chain, or that the collector cannot learn who answered (siblings check each).
fn ac1_s36_collect_joins_granted_subscribers_in_name_order_host_f_46() {
    let home = tempfile::tempdir().unwrap();
    let host = install(
        home.path(),
        Limits::default(),
        &["menu", "item-c", "item-b", "item-a"],
    );
    withhold_subscribe(&host, "item-c");
    assert_eq!(
        call(&host, "menu", "api.items", json!(null)).unwrap(),
        json!(["a", "b"])
    );
    drop(host);
    assert!(has_key(home.path(), "item-a", "asked"));
    assert!(has_key(home.path(), "item-b", "asked"));
    assert!(!has_key(home.path(), "item-c", "asked"));
}

#[test]
// HOST-F-46 (part): checks a disabled subscriber is not asked (no call, so no logged failed answer) and the others still answer in name order; not the grant check, that answers run inside the collector's call chain, or that the collector cannot learn who answered (siblings check each).
fn ac1_s36_a_disabled_subscriber_is_not_asked_host_f_46() {
    // A disabled subscriber that was called would fail and be left out too, so the result
    // alone cannot tell: the child run must also log no failed answer.
    if std::env::var_os("WATANE_COLLECT_DISABLED_CHILD").is_some() {
        let home = tempfile::tempdir().unwrap();
        let host = install(
            home.path(),
            Limits::default(),
            &["menu", "item-c", "item-b", "item-a"],
        );
        host.disable(&local("item-b")).unwrap();
        assert_eq!(
            call(&host, "menu", "api.items", json!(null)).unwrap(),
            json!(["a", "c"])
        );
        // Re-enable b to query its persisted state without racing Host
        // teardown. If b was called despite disable, its write is visible.
        host.enable(&local("item-b")).unwrap();
        assert_eq!(
            call(&host, "item-b", "api.asked", json!(null)).unwrap(),
            json!(false)
        );
        return;
    }
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "collect::ac1_s36_a_disabled_subscriber_is_not_asked_host_f_46",
            "--nocapture",
        ])
        .env("WATANE_COLLECT_DISABLED_CHILD", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert!(!stderr.contains("from item-b"), "{stderr}");
}

#[test]
// HOST-F-46 (part): checks each answer runs nested inside the collector's call chain (one level deeper, so a depth limit of 0 leaves it out); not the selection or order (siblings), nor that its writes stay when the collector fails later (TECHNICAL 6.6, Q3: they do, and no test checks it).
#[ignore = "slow: S457 nested subscriber runtime and host lifecycle"]
fn ac1_s36_an_answer_runs_nested_in_the_collectors_call_host_f_46() {
    // With the default depth the answer is asked; with depth 0 the collector's own call
    // still runs, but its answer would be a call at depth 1 and so is left out.
    let home = tempfile::tempdir().unwrap();
    let host = install(home.path(), Limits::default(), &["menu", "item-a"]);
    assert_eq!(
        call(&host, "menu", "api.items", json!(null)).unwrap(),
        json!(["a"])
    );
    let home = tempfile::tempdir().unwrap();
    let limits = Limits {
        depth: 0,
        ..Limits::default()
    };
    let host = install(home.path(), limits, &["menu", "item-a"]);
    assert_eq!(
        call(&host, "menu", "api.items", json!(null)).unwrap(),
        json!([])
    );
    drop(host);
    assert!(!has_key(home.path(), "item-a", "asked"));
}

#[test]
// HOST-F-46 (part): checks the collector cannot learn who answered: the list is the answers alone, with no subscriber's name, and is the same whether failed answers were asked or not; not the selection or order (siblings).
fn ac1_s36_the_collector_cannot_learn_who_answered_host_f_46() {
    let home = tempfile::tempdir().unwrap();
    let host = install(
        home.path(),
        Limits::default(),
        &["menu", "item-a", "item-b"],
    );
    let quiet = call(&host, "menu", "api.items", json!(null)).unwrap();
    let home = tempfile::tempdir().unwrap();
    let host = install(
        home.path(),
        Limits::default(),
        &["menu", "item-a", "item-b", "item-bad", "item-loud"],
    );
    let noisy = call(&host, "menu", "api.items", json!(null)).unwrap();
    assert_eq!(quiet, json!(["a", "b"]));
    assert_eq!(noisy, json!(["a", "b"]));
    let text = noisy.to_string();
    for name in ["item-", "local/"] {
        assert!(!text.contains(name), "{text}");
    }
}

#[test]
// HOST-F-47 (part): checks the event a failed answer emitted before it trapped reaches no recipient, while the same event from a call that succeeds does; not the omission, log or writes (siblings).
fn ac2_s37_a_failed_answers_events_are_dropped_host_f_47() {
    let mods = ["menu", "item-a", "item-loud", "item-ear"];
    let home = tempfile::tempdir().unwrap();
    let host = install(home.path(), Limits::default(), &mods);
    assert_eq!(
        call(&host, "menu", "api.items", json!(null)).unwrap(),
        json!(["a"])
    );
    // The successful event is a completion barrier for this emitter's queue:
    // if the failed answer's event leaked, its "failed" marker precedes the
    // control marker. Read the subscriber while its host is still alive.
    call(&host, "menu", "api.click", json!({"id": "x"})).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let heard = call(&host, "item-ear", "api.heard", json!(null)).unwrap();
        if heard
            .as_array()
            .is_some_and(|events| events.iter().any(|e| e == "control"))
        {
            assert_eq!(heard, json!(["control"]));
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "control event was not delivered: {heard}"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

fn failed_answer_scenario() {
    let home = tempfile::tempdir().unwrap();
    let host = install(
        home.path(),
        Limits::default(),
        &["menu", "item-a", "item-b", "item-bad", "item-c"],
    );
    // item-c comes after the failed item-bad in name order and is still asked.
    assert_eq!(
        call(&host, "menu", "api.items", json!(null)).unwrap(),
        json!(["a", "b", "c"])
    );
    drop(host);
    assert!(has_key(home.path(), "item-a", "asked"));
    assert!(has_key(home.path(), "item-c", "asked"));
    assert!(!has_key(home.path(), "item-bad", "key"));
}

#[test]
// HOST-F-47 (part): checks a failed answer is left out, its state write dropped, it is logged and the next subscriber is still asked; not dropped events or the whole-call limit (siblings check each).
fn ac2_s37_failed_answer_is_left_out_and_logged_host_f_47() {
    if std::env::var_os("WATANE_COLLECT_CHILD").is_some() {
        failed_answer_scenario();
        return;
    }
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "collect::ac2_s37_failed_answer_is_left_out_and_logged_host_f_47",
            "--nocapture",
        ])
        .env("WATANE_COLLECT_CHILD", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert!(
        stderr.contains(
            "watane: collect mods:menu/menu@0.1.0.ask of menu from item-bad failed: trap: "
        ),
        "{stderr}"
    );
    assert!(!stderr.contains("from item-a"), "{stderr}");
}

#[test]
// HOST-F-24 (part): checks a collect link between `menu` and `item-back` makes a cycle that the plan refuses with code `cycle` naming both mods; not a cycle of call links alone (siblings in program/catalog.rs).
fn ac3_s38_collect_edge_makes_a_cycle_host_f_24() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    let error = host
        .plan(vec![
            Source::Folder(fixture("menu")),
            Source::Folder(fixture("item-back")),
        ])
        .unwrap_err();
    assert_eq!(error.code(), "cycle");
    let message = error.to_string();
    assert!(
        message.contains("menu") && message.contains("item-back"),
        "{message}"
    );
}

#[test]
// HOST-F-48
fn ac4_s39_harness_collect_is_the_fake_or_empty_host_f_48() {
    let harness = Harness::open(&fixture("menu"), Fakes::new()).unwrap();
    assert_eq!(
        harness.call("api.items", json!({})).unwrap().value,
        json!([])
    );
    let fakes: Fakes = [(
        "mods:menu/menu".to_owned(),
        [("ask".to_owned(), json!(["x"]))].into(),
    )]
    .into();
    let harness = Harness::open(&fixture("menu"), fakes).unwrap();
    assert_eq!(
        harness.call("api.items", json!({})).unwrap().value,
        json!(["x"])
    );
    let harness = Harness::open(&fixture("item-a"), Fakes::new()).unwrap();
    assert_eq!(
        harness.deliver("menu.ask", json!({})).unwrap().value,
        json!({"ok":["a"]})
    );
}

#[test]
fn ac5_clicked_stays_an_event() {
    let harness = Harness::open(&fixture("menu"), Fakes::new()).unwrap();
    let outcome = harness.call("api.click", json!({"id": "x"})).unwrap();
    assert_eq!(
        outcome.events,
        vec![EventRecord {
            interface: "mods:menu/menu@0.1.0".parse().unwrap(),
            function: "clicked".into(),
            args: json!({"id": "x"}),
        }]
    );
    let home = tempfile::tempdir().unwrap();
    let host = install(home.path(), Limits::default(), &["menu", "item-a"]);
    call(&host, "menu", "api.click", json!({"id": "x"})).unwrap();
    drop(host);
    assert!(has_key(home.path(), "item-a", "clicked"));
    assert!(!has_key(home.path(), "item-a", "asked"));
}
