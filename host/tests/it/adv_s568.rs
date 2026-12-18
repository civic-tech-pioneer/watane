//! S568 adversary: a call that ends while another call's frame is kept (host runtime TECHNICAL 6.6).
#![allow(clippy::unwrap_used, reason = "tests may panic")]
use serde_json::{Value, json};
use std::path::Path;
use std::time::{Duration, Instant};
use watane_host::{Caller, Host, Limits, LocalName, Mode};

fn timer_keys(home: &Path) -> std::collections::BTreeSet<String> {
    use redb::{ReadableDatabase, ReadableTable};
    let start = Instant::now();
    let db = loop {
        match redb::Database::open(home.join("state/state.redb")) {
            Ok(db) => break db,
            Err(error) => {
                assert!(start.elapsed() < Duration::from_secs(5), "{error}");
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    };
    let txn = db.begin_read().unwrap();
    let Ok(table) = txn.open_table(redb::TableDefinition::<&str, &str>::new("timers")) else {
        return Default::default();
    };
    table
        .iter()
        .unwrap()
        .map(|r| r.unwrap().0.value().to_owned())
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn adv_s568_returned_call_commits_its_own_frame() {
    // Keep repeated fresh instances and 16-way contention in the default
    // guard, while bounding the total guest calls in the integration binary.
    for _ in 0..6 {
        burst().await;
    }
}

async fn burst() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    let f = |n: &str| {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/mods")
            .join(n)
    };
    host.install_folders(&[f("async-provider"), f("async-page")], 0)
        .unwrap();
    let page = LocalName::parse("async-page").unwrap();
    let mut calls = tokio::task::JoinSet::new();
    for i in 0..16 {
        let host = std::sync::Arc::clone(&host);
        let page = page.clone();
        calls.spawn(async move {
            let mut armed = vec![];
            for j in 0..12 {
                if (i + j) % 2 == 0 {
                    let _ = host
                        .call_async(
                            Caller::Page,
                            page.clone(),
                            "api.count-words".into(),
                            Value::Null,
                        )
                        .await;
                } else {
                    let id = format!("t{i}-{j}");
                    if host
                        .call_async(
                            Caller::Page,
                            page.clone(),
                            "api.arm-timer".into(),
                            json!({"id": id}),
                        )
                        .await
                        .is_ok()
                    {
                        armed.push(id);
                    }
                }
            }
            armed
        });
    }
    let mut armed = vec![];
    while let Some(c) = calls.join_next().await {
        armed.extend(c.unwrap());
    }
    // Disable joins the actor threads so they release redb's file lock before inspection.
    host.disable(&page).unwrap();
    host.disable(&LocalName::parse("async-provider").unwrap())
        .unwrap();
    drop(host);
    let prefix = blake3::hash(b"local/async-page").to_hex()[..32].to_owned();
    let keys = timer_keys(home.path());
    let lost: Vec<_> = armed
        .iter()
        .filter(|id| !keys.contains(&format!("{prefix}/{id}")))
        .collect();
    assert!(
        lost.is_empty(),
        "calls returned ok but their commit was lost: {lost:?}"
    );
}
