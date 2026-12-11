//! Regressions found accepting S450: a workflow under the Harness (TECHNICAL 2.6).
#![allow(clippy::unwrap_used, reason = "regression tests")]
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use watane_host::{Fakes, Harness};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mods")
        .join(name)
}

#[test]
fn regress_s450_harness_runs_a_workflows_steps() {
    let mut fakes = Fakes::new();
    fakes.insert(
        "watane:host/timers".into(),
        [("firing-origin".to_string(), json!({"ok":"page"}))].into(),
    );
    let harness = Harness::open(&fixture("wf-provider"), fakes).unwrap();
    let started = harness
        .call(
            "workflow.start",
            json!({"workflow":"review","id":"h1","input":[49]}),
        )
        .unwrap();
    assert_eq!(started.value, json!({"future":{"ok":[51]}}));
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut status = Value::Null;
    while Instant::now() < deadline {
        status = harness
            .call("workflow.status", json!({"workflow":"review","id":"h1"}))
            .unwrap()
            .value;
        if status == json!("done") {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(status, json!("done"));
    assert_eq!(
        harness.call("api.counts", Value::Null).unwrap().value,
        json!([1, 1])
    );
}

#[test]
fn regress_s450_harness_reads_the_start_future() {
    let harness = Harness::open(&fixture("wf-provider"), Fakes::new()).unwrap();
    let started = harness.call(
        "workflow.start",
        json!({"workflow":"review","id":"h2","input":[49]}),
    );
    assert!(started.is_ok(), "{started:?}");

    let fakes = serde_json::from_value(json!({"watane:workflow/workflow": {
        "start": {"future":{"ok":[56]}}
    }}))
    .unwrap();
    let consumer = Harness::open(&fixture("wf-middle"), fakes).unwrap();
    assert_eq!(
        consumer
            .call("api.run", json!({"id":"fake","input":1}))
            .unwrap()
            .value,
        json!("8")
    );
}

#[test]
fn regress_s450_harness_consumer_status_answers() {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let harness = Harness::open(&fixture("wf-middle"), Fakes::new()).unwrap();
        let _ = tx.send(format!(
            "{:?}",
            harness.call("api.status", json!({"id":"a"}))
        ));
    });
    let refusal = rx
        .recv_timeout(Duration::from_secs(20))
        .expect("api.status through watane:workflow did not answer in 20 s");
    assert!(
        refusal.contains("no fake for watane:workflow/workflow.status"),
        "{refusal}"
    );
    let fakes = serde_json::from_value(json!({"watane:workflow/workflow": {
        "status": "done"
    }}))
    .unwrap();
    let harness = Harness::open(&fixture("wf-middle"), fakes).unwrap();
    assert_eq!(
        harness.call("api.status", json!({"id":"a"})).unwrap().value,
        json!("Some(RunStatus::Done)")
    );
}

#[test]
fn regress_s450_harness_restarts_with_pending_workflow_actor() {
    let mut fakes = Fakes::new();
    fakes.insert(
        "watane:host/timers".into(),
        [("firing-origin".into(), json!({"ok":"page"}))].into(),
    );
    let harness = Harness::open(&fixture("wf-provider"), fakes).unwrap();
    let started = harness
        .call("api.kick", json!({"id":"pending-restart", "input":100}))
        .unwrap();
    assert_eq!(started.value, json!("recorded"));
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if harness.call("api.counts", Value::Null).unwrap().value == json!([1, 1]) {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(
        harness.call("api.counts", Value::Null).unwrap().value,
        json!([1, 1])
    );
    let harness = harness.restart().unwrap();
    assert!(harness.home().exists());
}
