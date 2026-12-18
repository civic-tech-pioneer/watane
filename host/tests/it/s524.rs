//! A mod-defined object returned across a live call link.
#![allow(clippy::unwrap_used, reason = "integration fixtures may panic")]

use serde_json::json;
use std::path::{Path, PathBuf};
use watane_host::{CallCode, Caller, Host, Limits, LocalName, Mode};
use watane_pkg::Grant;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mods")
        .join(name)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn s524_withdraw_waits_for_in_flight_object_method() {
    use std::sync::{Arc, mpsc};
    use std::time::Duration;
    let home = tempfile::tempdir().unwrap();
    let host = Arc::new(Host::open(home.path(), Mode::Preview, Limits::default()).unwrap());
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
    let holder = LocalName::parse("s524-holder").unwrap();
    let observer = LocalName::parse("s524-observer").unwrap();
    host.call_async(Caller::Page, holder.clone(), "api.hold".into(), json!(null))
        .await
        .unwrap();
    let grant = host
        .get(&holder)
        .unwrap()
        .grants
        .into_iter()
        .find(|state| matches!(state.grant, Grant::Call { .. }))
        .unwrap()
        .grant;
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
    let (done_tx, done_rx) = mpsc::channel();
    let withdrawing = Arc::clone(&host);
    let withdrawing_holder = holder.clone();
    let watched_grant = grant.clone();
    let withdraw = std::thread::spawn(move || {
        withdrawing.revoke(&withdrawing_holder, &grant).unwrap();
        done_tx.send(()).unwrap();
    });
    // Wait for the catalog to publish the withdrawal. A thread-start signal
    // did not prove revoke had reached its drain on a loaded runner.
    let published = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if host
                .get(&holder)
                .unwrap()
                .grants
                .iter()
                .any(|state| state.grant == watched_grant && !state.granted)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    let completed_while_held = done_rx.recv_timeout(Duration::from_millis(50)).is_ok();
    // Release the guest even if withdrawal violated the fence, so this test
    // cannot leave its actor waiting forever on a failed assertion.
    host.call_async(
        Caller::Page,
        observer.clone(),
        "api.entered".into(),
        json!(null),
    )
    .await
    .unwrap();
    published.expect("withdrawal was not published");
    assert!(
        !completed_while_held,
        "withdrawal finished before the method was released"
    );
    assert_eq!(in_flight.await.unwrap().unwrap(), json!(11));
    done_rx.recv_timeout(Duration::from_secs(5)).unwrap();
    withdraw.join().unwrap();
    assert_eq!(
        host.call_async(Caller::Page, holder, "api.read-checked".into(), json!(null))
            .await
            .unwrap(),
        json!(true)
    );
    assert_eq!(
        host.call_async(Caller::Page, observer, "api.count".into(), json!(null))
            .await
            .unwrap(),
        json!(2),
        "checked method reached maker after the creation grant was withdrawn"
    );
}

#[tokio::test]
async fn s524_last_standin_drop_completes_maker_destructor() {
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
    let holder = LocalName::parse("s524-holder").unwrap();
    let maker = LocalName::parse("s524-maker").unwrap();
    host.call_async(Caller::Page, holder.clone(), "api.hold".into(), json!(null))
        .await
        .unwrap();
    assert_eq!(
        host.call_async(
            Caller::Page,
            maker.clone(),
            "api.dropped".into(),
            json!(null)
        )
        .await
        .unwrap(),
        json!(0)
    );
    host.call_async(
        Caller::Page,
        holder.clone(),
        "api.release".into(),
        json!(null),
    )
    .await
    .unwrap();
    assert_eq!(
        host.call_async(
            Caller::Page,
            maker.clone(),
            "api.dropped".into(),
            json!(null)
        )
        .await
        .unwrap(),
        json!(1)
    );

    host.call_async(Caller::Page, holder.clone(), "api.hold".into(), json!(null))
        .await
        .unwrap();
    host.disable(&maker).unwrap();
    host.call_async(
        Caller::Page,
        holder.clone(),
        "api.release".into(),
        json!(null),
    )
    .await
    .unwrap();
    assert_eq!(
        host.call_async(Caller::Page, holder, "api.empty".into(), json!(null))
            .await
            .unwrap(),
        json!(true)
    );
}

#[tokio::test]
async fn s524_withdrawn_creation_grant_traps_holder_and_restarts_it() {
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
    let holder = LocalName::parse("s524-holder").unwrap();
    host.call_async(Caller::Page, holder.clone(), "api.hold".into(), json!(null))
        .await
        .unwrap();
    let grant = host
        .get(&holder)
        .unwrap()
        .grants
        .into_iter()
        .find(|state| matches!(state.grant, Grant::Call { .. }))
        .unwrap()
        .grant;
    host.revoke(&holder, &grant).unwrap();
    assert_eq!(
        host.call_async(
            Caller::Page,
            holder.clone(),
            "api.read-checked".into(),
            json!(null)
        )
        .await
        .unwrap(),
        json!(true)
    );
    assert_eq!(
        host.call_async(
            Caller::Page,
            holder.clone(),
            "api.empty".into(),
            json!(null)
        )
        .await
        .unwrap(),
        json!(false)
    );
    let error = host
        .call_async(Caller::Page, holder.clone(), "api.read".into(), json!(null))
        .await
        .unwrap_err();
    assert_eq!(error.code, CallCode::Trap);
    assert_eq!(
        host.call_async(Caller::Page, holder, "api.empty".into(), json!(null))
            .await
            .unwrap(),
        json!(true)
    );
}

#[tokio::test]
async fn s524_disabled_maker_returns_gone_then_plain_method_traps() {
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
    let holder = LocalName::parse("s524-holder").unwrap();
    host.call_async(Caller::Page, holder.clone(), "api.hold".into(), json!(null))
        .await
        .unwrap();
    host.disable(&LocalName::parse("s524-maker").unwrap())
        .unwrap();
    assert_eq!(
        host.call_async(
            Caller::Page,
            holder.clone(),
            "api.read-checked".into(),
            json!(null)
        )
        .await
        .unwrap(),
        json!(true)
    );
    assert_eq!(
        host.call_async(
            Caller::Page,
            holder.clone(),
            "api.empty".into(),
            json!(null)
        )
        .await
        .unwrap(),
        json!(false)
    );
    assert_eq!(
        host.call_async(Caller::Page, holder.clone(), "api.read".into(), json!(null))
            .await
            .unwrap_err()
            .code,
        CallCode::Trap
    );
    assert_eq!(
        host.call_async(Caller::Page, holder, "api.empty".into(), json!(null))
            .await
            .unwrap(),
        json!(true)
    );
}

#[tokio::test]
async fn s524_removed_maker_returns_gone_then_plain_method_traps() {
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
    let holder = LocalName::parse("s524-holder").unwrap();
    host.call_async(Caller::Page, holder.clone(), "api.hold".into(), json!(null))
        .await
        .unwrap();
    host.remove(&LocalName::parse("s524-maker").unwrap(), false)
        .unwrap();
    assert_eq!(
        host.call_async(
            Caller::Page,
            holder.clone(),
            "api.read-checked".into(),
            json!(null)
        )
        .await
        .unwrap(),
        json!(true)
    );
    assert_eq!(
        host.call_async(Caller::Page, holder.clone(), "api.read".into(), json!(null))
            .await
            .unwrap_err()
            .code,
        CallCode::Trap
    );
    assert_eq!(
        host.call_async(Caller::Page, holder, "api.empty".into(), json!(null))
            .await
            .unwrap(),
        json!(true)
    );
}

#[tokio::test]
async fn s524_maker_returns_standin_to_holder() {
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
    let result = host
        .call_async(
            Caller::Page,
            LocalName::parse("s524-holder").unwrap(),
            "api.receive".into(),
            json!(null),
        )
        .await
        .unwrap();
    assert_eq!(result, json!(7));
}

#[tokio::test]
async fn s524_holder_moves_counter_to_sink_without_sink_maker_grant() {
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
    let holder = LocalName::parse("s524-holder").unwrap();
    let sink = LocalName::parse("s524-sink").unwrap();
    for grant in host
        .get(&sink)
        .unwrap()
        .grants
        .into_iter()
        .filter(|state| matches!(&state.grant, Grant::Call { .. }) && state.granted)
    {
        host.revoke(&sink, &grant.grant).unwrap();
    }
    assert!(
        !host
            .get(&sink)
            .unwrap()
            .grants
            .iter()
            .any(|state| matches!(&state.grant, Grant::Call { .. }) && state.granted)
    );
    assert_eq!(
        host.call_async(Caller::Page, holder.clone(), "api.pass".into(), json!(null))
            .await
            .unwrap(),
        json!(11)
    );
}
