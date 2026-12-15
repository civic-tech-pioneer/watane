//! A maker's destructor cannot hold a holder's store teardown (TECHNICAL 6.6).

use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use watane_host::{Caller, Host, Limits, LocalName, Mode};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mods")
        .join(name)
}

fn installed(maker: &str) -> (tempfile::TempDir, Arc<Host>, LocalName) {
    let home = tempfile::tempdir().expect("temporary home");
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).expect("open host");
    host.install_folders(
        &[
            fixture("s524-observer"),
            fixture(maker),
            fixture("s524-sink"),
            fixture("s524-holder"),
        ],
        0,
    )
    .expect("install fixture mods");
    (
        home,
        host,
        LocalName::parse("s524-holder").expect("holder local name"),
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn s524_spinning_maker_destructor_does_not_block_holder_disable() {
    let (_home, host, holder) = installed("adv-s524-drop-spin");
    host.call_async(Caller::Page, holder.clone(), "api.hold".into(), json!(null))
        .await
        .unwrap();
    let disabling = Arc::clone(&host);
    let done = tokio::task::spawn_blocking(move || disabling.disable(&holder));
    tokio::time::timeout(Duration::from_secs(2), done)
        .await
        .expect("holder disable waited on the maker's guest destructor")
        .unwrap()
        .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn s524_spinning_maker_destructor_does_not_withhold_holder_trap_reply() {
    let (_home, host, holder) = installed("adv-s524-drop-spin");
    host.call_async(Caller::Page, holder.clone(), "api.hold".into(), json!(null))
        .await
        .unwrap();
    let trapped = tokio::time::timeout(
        Duration::from_secs(2),
        host.call_async(Caller::Page, holder, "api.trap".into(), json!(null)),
    )
    .await
    .expect("holder trap reply waited on the maker's guest destructor");
    trapped.expect_err("holder trap should return an error");
}

#[tokio::test]
async fn s524_explicit_last_drop_still_completes_maker_destructor() {
    let (_home, host, holder) = installed("s524-maker");
    host.call_async(Caller::Page, holder.clone(), "api.hold".into(), json!(null))
        .await
        .unwrap();
    host.call_async(Caller::Page, holder, "api.release".into(), json!(null))
        .await
        .unwrap();
    let maker = LocalName::parse("s524-maker").unwrap();
    assert_eq!(
        host.call_async(Caller::Page, maker, "api.dropped".into(), json!(null))
            .await
            .unwrap(),
        json!(1)
    );
}
