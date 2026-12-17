//! Holder store teardown releases its relay hands and the maker's object.

use serde_json::json;
use std::path::Path;
use watane_host::{Caller, Host, Limits, LocalName, Mode};

fn fixture(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mods")
        .join(name)
}

#[tokio::test]
async fn s524_holder_restart_runs_maker_destructor() {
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
    host.disable(&holder).unwrap();
    host.enable(&holder).unwrap();
    assert_eq!(
        host.call_async(Caller::Page, holder, "api.empty".into(), json!(null))
            .await
            .unwrap(),
        json!(true)
    );
    assert_eq!(
        host.call_async(Caller::Page, maker, "api.dropped".into(), json!(null))
            .await
            .unwrap(),
        json!(1)
    );
}

#[tokio::test]
async fn s524_trapped_holder_does_not_drop_new_store_hand() {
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
    host.call_async(Caller::Page, holder.clone(), "api.trap".into(), json!(null))
        .await
        .unwrap_err();
    host.call_async(Caller::Page, holder.clone(), "api.hold".into(), json!(null))
        .await
        .unwrap();
    assert_eq!(
        host.call_async(Caller::Page, holder.clone(), "api.read".into(), json!(null))
            .await
            .unwrap(),
        json!(11)
    );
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
    host.call_async(Caller::Page, holder, "api.release".into(), json!(null))
        .await
        .unwrap();
    assert_eq!(
        host.call_async(Caller::Page, maker, "api.dropped".into(), json!(null))
            .await
            .unwrap(),
        json!(2)
    );
}
