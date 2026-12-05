#![allow(clippy::unwrap_used, reason = "tests may panic")]

use redb::ReadableDatabase;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use watane_host::watane_pkg::Grant;
use watane_host::{
    CallCode, Caller, EventRecord, Fakes, Harness, Host, Limit, Limits, LocalName, Mode, Source,
};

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
/// Whether the state of `local/<slug>` holds `key`. Closes the host first.
fn has_key(home: &Path, slug: &str, key: &str) -> bool {
    let db = redb::Database::open(home.join("state/state.redb")).unwrap();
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
        drop(host);
        assert!(has_key(home.path(), "item-a", "asked"));
        assert!(!has_key(home.path(), "item-b", "asked"));
        assert!(has_key(home.path(), "item-c", "asked"));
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
    drop(host);
    assert!(!has_key(home.path(), "item-ear", "heard"));
    // The control: item-loud's `clicked` emits the same event and succeeds.
    let home = tempfile::tempdir().unwrap();
    let host = install(home.path(), Limits::default(), &mods);
    call(&host, "menu", "api.click", json!({"id": "x"})).unwrap();
    drop(host);
    assert!(has_key(home.path(), "item-ear", "heard"));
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
            "watane: collect mods:menu/menu@0.1.0.ask of menu from item-bad failed: Trap: "
        ),
        "{stderr}"
    );
    assert!(!stderr.contains("from item-a"), "{stderr}");
}

#[test]
// HOST-F-47 (part): checks a spinning answer fails the collector with a time or fuel limit; not the omission of an answer that fails otherwise.
fn ac2_s37_spinning_answer_fails_the_collector_with_a_limit_host_f_47() {
    let home = tempfile::tempdir().unwrap();
    let host = install(
        home.path(),
        Limits::default(),
        &["menu", "item-a", "item-spin"],
    );
    let error = host
        .call(&Caller::Page, &local("menu"), "api.items", json!(null))
        .unwrap_err();
    assert!(
        matches!(
            error.code,
            CallCode::Limit(Limit::Time) | CallCode::Limit(Limit::Fuel)
        ),
        "{error:?}"
    );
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
        json!(["a"])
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

/// Copies the folder of `item-bad` as the mod `name`, so that two answers fail.
fn item_bad_copy(dir: &Path, name: &str) -> PathBuf {
    let to = dir.join(name);
    for entry in walkdir(&fixture("item-bad")) {
        let rel = entry.strip_prefix(fixture("item-bad")).unwrap();
        std::fs::create_dir_all(to.join(rel).parent().unwrap()).unwrap();
        let bytes = std::fs::read(&entry).unwrap();
        let bytes = if rel == Path::new("mod.toml") || rel == Path::new("wit/world.wit") {
            String::from_utf8(bytes)
                .unwrap()
                .replace("item-bad", name)
                .into_bytes()
        } else {
            bytes
        };
        std::fs::write(to.join(rel), bytes).unwrap();
    }
    to
}
fn walkdir(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(walkdir(&path));
        } else {
            files.push(path);
        }
    }
    files
}

#[test]
// HOST-F-47 (part): checks the fuel of a failed answer stays spent so a later answer fails the collector with a fuel limit; not the omission, log or dropped writes.
fn ac2_s37_failed_answer_keeps_its_fuel_spent_host_f_47() {
    // item-bad and its copy item-bad2 each burn about 19.5M fuel (B) and
    // then trap; item-c answers after them. The limit holds one burn with a
    // wide margin but not two: any B from 15M to 30M works. With the fuel
    // of a failed answer spent, item-bad2 runs out and the collector fails
    // with fuel. If a failed answer gave its fuel back, `["c"]` would return.
    let copies = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let limits = Limits {
        fuel: 30_000_000,
        ..Limits::default()
    };
    let host = Host::open(home.path(), Mode::Preview, limits).unwrap();
    host.install_folders(
        &[
            fixture("menu"),
            fixture("item-bad"),
            item_bad_copy(copies.path(), "item-bad2"),
            fixture("item-c"),
        ],
        0,
    )
    .unwrap();
    let error = host
        .call(&Caller::Page, &local("menu"), "api.items", json!(null))
        .unwrap_err();
    assert_eq!(error.code, CallCode::Limit(Limit::Fuel), "{error:?}");
}
