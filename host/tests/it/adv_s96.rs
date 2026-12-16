#![allow(clippy::unwrap_used, reason = "tests may panic")]
//! S96 adversary tests: attacks on the agent layer's stage A1 boundaries (host TECHNICAL 19).

use super::streams::{Env, call_as, local, wait};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;
use watane_host::Caller;

fn id_of(identity: &str) -> String {
    blake3::hash(identity.as_bytes()).to_hex()[..32].to_owned()
}
fn timer_rows(home: &Path) -> BTreeMap<String, Value> {
    use redb::{ReadableDatabase, ReadableTable};
    let start = std::time::Instant::now();
    let db = loop {
        match redb::Database::open(home.join("state/state.redb")) {
            Ok(db) => break db,
            Err(e) => {
                assert!(start.elapsed() < Duration::from_secs(5), "{e}");
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    };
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

/// 19, Terms: `remove` rewrites every timer that carries the removed mod, so a later mod with the
/// same identity inherits none. The removal itself ends the removed mod's streams, and the
/// producer's `stream-producer.ended` runs after the removal with the removed mod still as its
/// origin client: a timer it sets there is written carrying the removed mod.
#[test]
#[ignore = "slow: S457 full WASM adversary lifecycle"]
fn adv_s96_timer_set_in_ended_after_remove_carries_the_removed_origin() {
    let env = Env::new(&["latch", "relay", "advo"]);
    // `relay` calls `advo.open`: relay is the consumer and the origin client of the stream.
    let s = call_as(
        &env.host,
        Caller::Mod(local("relay")),
        "advo",
        "api.open",
        Value::Null,
    )
    .unwrap();
    assert!(s.get("ok").is_some(), "{s}");
    std::thread::sleep(Duration::from_millis(200));
    env.host.remove(&local("relay"), true).unwrap();
    wait("advo's ended", Duration::from_secs(10), || {
        call_as(&env.host, Caller::Page, "advo", "api.done", Value::Null).unwrap() == json!(true)
    });
    let Env { dir, host } = env;
    drop(host);
    let rows = timer_rows(dir.path());
    let row = &rows[&format!("{}/leak", id_of("local/advo"))];
    assert_ne!(
        row["origin"], "local/relay",
        "a timer written after the removal carries the removed mod as origin client: {row}"
    );
}

/// 19, Terms: "at each firing of a timer, the host checks that the origin client is installed and
/// enabled", else the timer fires with its own mod as origin client. The host checks before it
/// waits for the mod's lock: when the origin client is removed while the mod is busy, the firing
/// still runs with the removed mod as origin client, and a timer it sets carries it.
#[test]
#[ignore = "slow: S457 full WASM adversary lifecycle"]
fn adv_s96_timer_firing_checks_its_origin_before_the_wait() {
    let env = Env::new(&["latch", "relay", "advo"]);
    call_as(
        &env.host,
        Caller::Mod(local("relay")),
        "advo",
        "api.after",
        json!({"id":"probe","ms":150}),
    )
    .unwrap();
    // `advo` is busy while its timer comes due.
    let host = std::sync::Arc::clone(&env.host);
    let busy = std::thread::spawn(move || {
        call_as(
            &host,
            Caller::Page,
            "advo",
            "api.cancel-slowly",
            json!({"id":"none"}),
        )
        .unwrap()
    });
    std::thread::sleep(Duration::from_millis(250));
    assert!(
        !busy.is_finished(),
        "advo must still be busy at the removal"
    );
    env.host.remove(&local("relay"), true).unwrap();
    busy.join().unwrap();
    wait("the firing", Duration::from_secs(10), || {
        call_as(&env.host, Caller::Page, "advo", "api.fired", Value::Null).unwrap()
            == json!(["probe"])
    });
    let Env { dir, host } = env;
    drop(host);
    let rows = timer_rows(dir.path());
    let row = &rows[&format!("{}/leak2", id_of("local/advo"))];
    assert_ne!(
        row["origin"], "local/relay",
        "the firing ran with the removed mod as origin client: {row}"
    );
}

// ---- the fix tests of S96-fix1 ---------------------------------------------------------

fn page(env: &Env, target: &str, function: &str, args: Value) -> Value {
    call_as(&env.host, Caller::Page, target, function, args).unwrap()
}
/// A call that runs on its own thread, for a chain that stays in flight.
fn in_flight(env: &Env, target: &'static str, function: &'static str, args: Value) -> JoinHandle {
    let host = std::sync::Arc::clone(&env.host);
    let thread =
        std::thread::spawn(move || call_as(&host, Caller::Page, target, function, args).unwrap());
    std::thread::sleep(Duration::from_millis(400));
    JoinHandle(thread)
}
struct JoinHandle(std::thread::JoinHandle<Value>);
impl JoinHandle {
    fn finish(self) -> Value {
        self.0.join().unwrap()
    }
}
// Kept for the timer origin scenarios until their 0.2.0 fixture migration.
fn open_for_relay(env: &Env) -> String {
    let s = call_as(
        &env.host,
        Caller::Mod(local("relay")),
        "advo",
        "api.open",
        Value::Null,
    )
    .unwrap();
    s["ok"].as_str().unwrap().to_owned()
}
/// 19.6: a firing in progress is never armed again, so `enable` during a waiting firing does
/// not fire the timer twice.
#[test]
#[ignore = "slow: S457 full WASM adversary lifecycle"]
fn ac3_enable_during_a_waiting_firing_fires_once() {
    let env = Env::new(&["latch", "relay", "advo"]);
    page(&env, "advo", "api.after", json!({"id":"x","ms":100}));
    let busy = in_flight(&env, "advo", "api.cancel-slowly", json!({"id":"none"}));
    // The firing is due and waits for advo's lock.
    env.host.enable(&local("advo")).unwrap();
    busy.finish();
    std::thread::sleep(Duration::from_millis(1200));
    assert_eq!(page(&env, "advo", "api.fired", Value::Null), json!(["x"]));
}

/// 19.6 (`too-many`): 256 live timers, counted across the chains in flight.
#[test]
#[ignore = "slow: S457 full WASM adversary lifecycle"]
fn ac4_two_chains_in_flight_cannot_pass_the_timer_limit() {
    let env = Env::new(&["latch", "relay", "advo", "advo-front"]);
    page(
        &env,
        "advo",
        "api.after-many",
        json!({"n":255,"ms":3_600_000}),
    );
    let args = json!({"id":"a","ms":3_600_000,"sleep":1000});
    let first = in_flight(&env, "advo-front", "api.try-after-then-sleep", args);
    let second = page(
        &env,
        "advo",
        "api.try-after",
        json!({"id":"b","ms":3_600_000}),
    );
    assert!(second.as_str().unwrap().contains("too-many"), "{second}");
    assert_eq!(first.finish(), json!("ok"));
}

/// 19.6: 256 due timers of one mod fire on one worker, each once.
#[test]
fn ac6_due_timers_of_one_mod_do_not_pile_up_threads() {
    let env = Env::new(&["latch", "relay", "advo"]);
    page(&env, "advo", "api.after-many", json!({"n":256,"ms":100}));
    let busy = in_flight(&env, "advo", "api.cancel-slowly", json!({"id":"none"}));
    let mut most = 0;
    let start = std::time::Instant::now();
    let fired = loop {
        most = most.max(timer_threads());
        let fired: Vec<String> =
            serde_json::from_value(page(&env, "advo", "api.fired", Value::Null)).unwrap();
        if fired.len() >= 256 {
            break fired;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "{}", fired.len());
        std::thread::sleep(Duration::from_millis(5));
    };
    busy.finish();
    let mut sorted = fired.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), 256, "a timer fired twice or not at all");
    assert_eq!(fired.len(), 256);
    // The threads of the firings of this process: Linux only.
    if cfg!(target_os = "linux") {
        assert!(most < 64, "{most} timer threads at once");
    }
}
/// Threads of this process named for a timer firing (`/proc/self/task`; other tests of the
/// binary run their own hosts, so only these are counted).
fn timer_threads() -> usize {
    std::fs::read_dir("/proc/self/task")
        .map(|dir| {
            dir.filter_map(Result::ok)
                .filter(|t| {
                    std::fs::read_to_string(t.path().join("comm"))
                        .is_ok_and(|n| n.trim() == "watane-timer")
                })
                .count()
        })
        .unwrap_or(0)
}

// ---- second adversary pass (fix range a87c5d5..6c2226f) ---------------------------------

/// 19.6: "A mod that is disabled gets no firing; its timers wait." `disable` does not take the
/// mod's call lock; a firing that waits for the lock while the mod is disabled finds it disabled
/// after the lock, fails `disabled`, and `fire` deletes the row as for a failed firing. `enable`
/// then reloads nothing: the timer never fires. (An update of the mod during the wait fails
/// `no-mod` "removed or updated" and loses the timer the same way.)
#[test]
#[ignore = "slow: S457 full WASM adversary lifecycle"]
fn adv_s96_disable_while_a_firing_waits_loses_the_timer() {
    let env = Env::new(&["latch", "relay", "advo"]);
    page(&env, "advo", "api.after", json!({"id":"x","ms":250}));
    // advo is busy past the due time; the firing waits for its lock.
    let host = std::sync::Arc::clone(&env.host);
    let busy = std::thread::spawn(move || {
        call_as(
            &host,
            Caller::Page,
            "advo",
            "api.cancel-slowly",
            json!({"id":"none"}),
        )
    });
    std::thread::sleep(Duration::from_millis(400));
    env.host.disable(&local("advo")).unwrap();
    busy.join().unwrap().unwrap_err();
    std::thread::sleep(Duration::from_millis(500));
    env.host.enable(&local("advo")).unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(
        page(&env, "advo", "api.fired", Value::Null),
        json!(["x"]),
        "a timer due while its mod was disabled never fired after enable"
    );
}

fn copy_dir(from: &Path, to: &Path) {
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            std::fs::create_dir_all(&target).unwrap();
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// 19, Terms: "`remove` rewrites the timers that carry the removed mod to their own mod, and a
/// later install with the same identity finds no timer that carries it." The origin client is
/// checked once, when a call starts. A host call of `advo` (its `stream-producer.ended`, origin
/// client `relay`) that is already running when `relay` is removed sets a timer after the
/// removal's rewrite; its commit writes the row with the removed mod as origin client, and a
/// later `local/relay` (same identity) would fire with it.
#[test]
#[ignore = "slow: S457 full WASM adversary lifecycle"]
fn adv_s96_timer_set_by_a_call_running_across_the_remove_carries_the_removed_origin() {
    let env = Env::new(&["latch", "relay", "advo"]);
    let s = open_for_relay(&env);
    // The producer closes; its `ended` runs with `relay` as origin client and spins 300 ms.
    page(&env, "advo", "api.close", json!({"s": s}));
    std::thread::sleep(Duration::from_millis(100));
    env.host.remove(&local("relay"), true).unwrap();
    wait("advo's ended", Duration::from_secs(10), || {
        page(&env, "advo", "api.done", Value::Null) == json!(true)
    });
    let Env { dir, host } = env;
    drop(host);
    let rows = timer_rows(dir.path());
    let row = &rows[&format!("{}/leak", id_of("local/advo"))];
    assert_ne!(
        row["origin"], "local/relay",
        "a timer committed after the removal carries the removed mod as origin client: {row}"
    );
}

/// 19.6: an updated mod keeps its timers. A firing that waits for the mod's lock while the mod is
/// updated finds `no-mod` after the lock; it keeps its row, and the update arms it again: the
/// timer fires once, in the new version.
#[test]
#[ignore = "slow: S457 full WASM adversary lifecycle"]
fn ac3_update_while_a_firing_waits_keeps_the_timer() {
    let env = Env::new(&["latch", "relay", "advo"]);
    let copy = tempfile::tempdir().unwrap();
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods/advo");
    copy_dir(&src, copy.path());
    let toml = copy.path().join("mod.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(&toml, text.replace("summary = \"", "summary = \"v2: ")).unwrap();
    page(&env, "advo", "api.after", json!({"id":"x","ms":250}));
    // advo is busy past the due time (long, for a loaded machine); the firing waits for its lock.
    page(&env, "advo", "api.set-slow", json!({"ms": 4000}));
    let busy = in_flight(&env, "advo", "api.cancel-slowly", json!({"id":"none"}));
    let before = env.host.get(&local("advo")).unwrap().package;
    env.host
        .install_folders(&[copy.path().to_path_buf()], 0)
        .unwrap();
    assert_ne!(env.host.get(&local("advo")).unwrap().package, before);
    assert!(
        !busy.0.is_finished(),
        "the update must land during the wait"
    );
    busy.finish();
    std::thread::sleep(Duration::from_millis(1500));
    assert_eq!(
        page(&env, "advo", "api.fired", Value::Null),
        json!(["x"]),
        "a timer whose firing waited across an update of its mod"
    );
}

// ---- third pass (S96-fix2) ---------------------------------------------------------------

// ---- S96-fix3 -----------------------------------------------------------------------------

/// 19.6 (Timers): a timer of a mod in the error state waits, and is armed again when the error
/// clears. After a restart `advo`'s logic part does not load (an error); an update clears it.
#[test]
#[ignore = "slow: S457 full WASM adversary lifecycle"]
fn ac5_a_timer_of_a_mod_in_error_waits_until_the_error_clears() {
    let Env { dir, host } = Env::new(&["latch", "relay", "advo"]);
    page(
        &Env {
            dir: tempfile::tempdir().unwrap(),
            host: std::sync::Arc::clone(&host),
        },
        "advo",
        "api.after",
        json!({"id":"t","ms":300}),
    );
    drop(host);
    std::thread::sleep(Duration::from_millis(300));
    std::fs::write(
        crate::active_mods(dir.path()).join("advo/logic.wasm"),
        b"not wasm",
    )
    .unwrap();
    let host = watane_host::Host::open(
        dir.path(),
        watane_host::Mode::Preview,
        watane_host::Limits::default(),
    )
    .unwrap();
    let env = Env { dir, host };
    assert!(
        env.host.get(&local("advo")).unwrap().error.is_some(),
        "advo has no error"
    );
    std::thread::sleep(Duration::from_millis(1200));
    let copy = tempfile::tempdir().unwrap();
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods/advo");
    copy_dir(&src, copy.path());
    let toml = copy.path().join("mod.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(&toml, text.replace("summary = \"", "summary = \"v2: ")).unwrap();
    env.host
        .install_folders(&[copy.path().to_path_buf()], 0)
        .unwrap();
    assert!(env.host.get(&local("advo")).unwrap().error.is_none());
    wait("the timer", Duration::from_secs(10), || {
        page(&env, "advo", "api.fired", Value::Null) == json!(["t"])
    });
}

// ---- fourth pass (S96-fix3) ---------------------------------------------------------------

/// 19, Terms: "`remove` rewrites the timers that carry the removed mod to their own mod, and a
/// later install with the same identity finds no timer that carries it." 19.6 (Timers) orders
/// the rewrite after `remove`'s catalog change. Between the two, `remove` drops the catalog lock
/// and deletes `mods/<local>`: an install of the same local name lands in that gap (the name is
/// free in the catalog), renames the half-deleted folder to `.old` and puts its own in place;
/// `remove_dir_all` then fails on the new folder and `remove` returns before its rewrite (and
/// before it ends the removed mod's streams). The new install inherits the removed one's timers.
#[test]
#[ignore = "slow: S457 full WASM adversary lifecycle"]
fn adv_s96_install_in_the_remove_gap_inherits_the_removed_origin() {
    let env = Env::new(&["latch", "relay", "advo"]);
    call_as(
        &env.host,
        Caller::Mod(local("relay")),
        "advo",
        "api.after",
        json!({"id":"probe","ms":3_600_000}),
    )
    .unwrap();
    // A big folder makes `remove_dir_all` slow enough for the install to land in the gap.
    let junk = crate::active_mods(env.dir.path()).join("relay/junk");
    for d in 0..40 {
        let sub = junk.join(d.to_string());
        std::fs::create_dir_all(&sub).unwrap();
        for f in 0..1000 {
            std::fs::write(sub.join(f.to_string()), b"x").unwrap();
        }
    }
    let host = std::sync::Arc::clone(&env.host);
    let removing = std::thread::spawn(move || host.remove(&local("relay"), true));
    wait("the catalog change", Duration::from_secs(10), || {
        env.host.get(&local("relay")).is_none()
    });
    super::streams::install(&env.host, &["relay"]);
    let removed = removing.join().unwrap();
    let Env { dir, host } = env;
    drop(host);
    let rows = timer_rows(dir.path());
    let row = &rows[&format!("{}/probe", id_of("local/advo"))];
    assert_ne!(
        row["origin"], "local/relay",
        "remove returned {removed:?}; the new install of local/relay inherits a timer of the removed one: {row}"
    );
}

// ---- S96-fix4 -----------------------------------------------------------------------------

/// A damaged package tree cannot keep authority after removal: the committed generation's
/// package files are retained until the next install, while the catalog removes its row and
/// the dependent timers and streams lose their origin client.
#[test]
#[cfg(target_os = "linux")]
fn ac1_a_damaged_package_tree_leaves_no_authority_behind() {
    let env = Env::new(&["latch", "relay", "advo"]);
    let s = open_for_relay(&env);
    call_as(
        &env.host,
        Caller::Mod(local("relay")),
        "advo",
        "api.after",
        json!({"id":"probe","ms":3_600_000}),
    )
    .unwrap();
    let folder = crate::active_mods(env.dir.path()).join("relay");
    std::fs::remove_dir_all(&folder).unwrap();
    std::fs::write(&folder, b"not a folder").unwrap();
    env.host.remove(&local("relay"), true).unwrap();
    wait("advo's ended", Duration::from_secs(10), || {
        page(&env, "advo", "api.done", Value::Null) == json!(true)
    });
    assert_eq!(
        page(&env, "advo", "api.ended", Value::Null),
        json!([format!("{s} gone")])
    );
    let Env { dir, host } = env;
    drop(host);
    let rows = timer_rows(dir.path());
    let row = &rows[&format!("{}/probe", id_of("local/advo"))];
    assert_ne!(row["origin"], "local/relay", "{row}");
}

/// 19.6 (Timers): a mod in the error state is installed again with the same package (an
/// unchanged reinstall): its component loads, its timer waited and now fires; the row is not
/// deleted as "no timer-sink".
#[test]
#[ignore = "slow: S457 full WASM adversary lifecycle"]
fn ac6_an_unchanged_reinstall_clears_an_error_and_the_timer_fires() {
    let Env { dir, host } = Env::new(&["latch", "relay", "advo"]);
    let first = Env {
        dir: tempfile::tempdir().unwrap(),
        host: std::sync::Arc::clone(&host),
    };
    page(&first, "advo", "api.after", json!({"id":"t","ms":300}));
    drop(first);
    drop(host);
    std::thread::sleep(Duration::from_millis(300));
    std::fs::write(
        crate::active_mods(dir.path()).join("advo/logic.wasm"),
        b"not wasm",
    )
    .unwrap();
    let host = watane_host::Host::open(
        dir.path(),
        watane_host::Mode::Preview,
        watane_host::Limits::default(),
    )
    .unwrap();
    let env = Env { dir, host };
    assert!(env.host.get(&local("advo")).unwrap().error.is_some());
    std::thread::sleep(Duration::from_millis(1200));
    super::streams::install(&env.host, &["advo"]);
    assert!(env.host.get(&local("advo")).unwrap().error.is_none());
    wait("the timer", Duration::from_secs(10), || {
        page(&env, "advo", "api.fired", Value::Null) == json!(["t"])
    });
}
