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

fn origin_fakes() -> Fakes {
    let mut fakes = Fakes::new();
    fakes.insert(
        "watane:host/timers".into(),
        [("firing-origin".into(), json!({"ok":"page"}))].into(),
    );
    fakes
}

#[test]
fn regress_s450_harness_start_reports_unknown_workflow() {
    let harness = Harness::open(&fixture("wf-provider"), origin_fakes()).unwrap();
    for attempt in 0..5 {
        let started = harness
            .call(
                "workflow.start",
                json!({"workflow":"nope","id":format!("u{attempt}"),"input":[49]}),
            )
            .unwrap();
        assert_eq!(
            started.value,
            json!({"future":{"err":"unknown-workflow"}}),
            "attempt {attempt}"
        );
    }
}

#[test]
fn regress_s450_harness_start_rejoins_a_finished_run() {
    let harness = Harness::open(&fixture("wf-provider"), origin_fakes()).unwrap();
    let args = json!({"workflow":"review","id":"fin","input":[49]});
    harness.call("workflow.start", args.clone()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        let status = harness
            .call("workflow.status", json!({"workflow":"review","id":"fin"}))
            .unwrap()
            .value;
        if status == json!("done") {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    for attempt in 0..5 {
        assert_eq!(
            harness.call("workflow.start", args.clone()).unwrap().value,
            json!({"future":{"ok":[51]}}),
            "attempt {attempt}"
        );
    }
}

#[test]
fn regress_s450_harness_start_reports_id_reused_while_run_is_pending() {
    let harness = Harness::open(&fixture("wf-provider"), origin_fakes()).unwrap();
    let args = json!({"workflow":"review","id":"reused","input":[49,48,48]});
    assert_eq!(
        harness.call("workflow.start", args.clone()).unwrap().value,
        json!({"future":null})
    );
    assert_eq!(
        harness.call("workflow.start", args).unwrap().value,
        json!({"future":null})
    );
    assert_eq!(
        harness
            .call(
                "workflow.start",
                json!({"workflow":"review","id":"reused","input":[49]}),
            )
            .unwrap()
            .value,
        json!({"future":{"err":"id-reused"}})
    );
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
    assert_eq!(started.value, json!({"future":null}));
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
fn regress_s450_harness_start_answers_while_run_is_pending() {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut fakes = Fakes::new();
        fakes.insert(
            "watane:host/timers".into(),
            [("firing-origin".into(), json!({"ok":"page"}))].into(),
        );
        let harness = Harness::open(&fixture("wf-provider"), fakes).unwrap();
        // Input 100: the fixture's second step never finishes on its first run.
        let started = harness.call(
            "workflow.start",
            json!({"workflow":"review","id":"never-ends","input":[49,48,48]}),
        );
        let _ = tx.send(started.map(|outcome| outcome.value));
    });
    let answer = rx
        .recv_timeout(Duration::from_secs(20))
        .expect("workflow.start under a firing-origin fake did not answer in 20 s");
    assert_eq!(answer.unwrap(), json!({"future":null}));
}

#[test]
fn regress_s450_harness_reads_the_start_future() {
    let harness = Harness::open(&fixture("wf-provider"), Fakes::new()).unwrap();
    let started = harness.call(
        "workflow.start",
        json!({"workflow":"review","id":"h2","input":[49]}),
    );
    let error = started.unwrap_err();
    assert!(error.message.contains("firing-origin fake"), "{error:?}");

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
