//! Review regressions for object-call fences (TECHNICAL 6.6).
#![allow(clippy::unwrap_used, reason = "integration fixtures may panic")]

use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use watane_host::{CallCode, Caller, Host, Limits, LocalName, Mode};
use watane_pkg::Grant;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mods")
        .join(name)
}

fn installed() -> (tempfile::TempDir, Arc<Host>) {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(
        &[
            fixture("s524-observer"),
            fixture("s524-maker"),
            fixture("s524-sink"),
            fixture("s524-holder"),
        ],
        0,
    )
    .unwrap();
    (home, host)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn s524_disable_interrupts_in_flight_object_method_before_drain() {
    let (_home, host) = installed();
    let holder = LocalName::parse("s524-holder").unwrap();
    let observer = LocalName::parse("s524-observer").unwrap();
    host.call_async(Caller::Page, holder.clone(), "api.hold".into(), json!(null))
        .await
        .unwrap();
    let calling = Arc::clone(&host);
    let calling_holder = holder.clone();
    let in_flight = tokio::spawn(async move {
        calling
            .call_async(
                Caller::Page,
                calling_holder,
                "api.read-slow".into(),
                json!(null),
            )
            .await
    });
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if host
                .call_async(
                    Caller::Page,
                    observer.clone(),
                    "api.count".into(),
                    json!(null),
                )
                .await
                .unwrap()
                == json!(1)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let disabling = Arc::clone(&host);
    // The guest remains at its observer gate. Disable must interrupt and
    // drain it without a test-side release or a 300 ms scheduling deadline.
    let disabled = tokio::time::timeout(
        Duration::from_secs(5),
        tokio::task::spawn_blocking(move || {
            disabling.disable(&LocalName::parse("s524-maker").unwrap())
        }),
    )
    .await;
    if disabled.is_err() {
        // Let the held guest return so a failed assertion can shut down cleanly.
        host.call_async(
            Caller::Page,
            observer.clone(),
            "api.entered".into(),
            json!(null),
        )
        .await
        .unwrap();
    }
    disabled
        .expect("disable did not interrupt the held method")
        .unwrap()
        .unwrap();
    let Err(_) = in_flight.await.unwrap() else {
        panic!("the disabled maker's in-flight call completed")
    };
}

#[tokio::test]
async fn s524_maker_nested_not_granted_does_not_end_holder() {
    let (_home, host) = installed();
    let holder = LocalName::parse("s524-holder").unwrap();
    let maker = LocalName::parse("s524-maker").unwrap();
    host.call_async(Caller::Page, holder.clone(), "api.hold".into(), json!(null))
        .await
        .unwrap();
    let grant = host
        .get(&maker)
        .unwrap()
        .grants
        .into_iter()
        .find(|state| matches!(state.grant, Grant::Call { .. }))
        .unwrap()
        .grant;
    host.revoke(&maker, &grant).unwrap();
    let error = host
        .call_async(
            Caller::Page,
            holder.clone(),
            "api.read-slow".into(),
            json!(null),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, CallCode::NotGranted, "{error:?}");
    assert_eq!(
        host.call_async(Caller::Page, holder, "api.marker".into(), json!(null))
            .await
            .unwrap(),
        json!(1)
    );
}
