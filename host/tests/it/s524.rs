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

#[tokio::test]
async fn s524_withdrawn_creation_grant_traps_holder_and_restarts_it() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(&[fixture("s524-maker"), fixture("s524-holder")], 0)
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
async fn s524_maker_returns_standin_to_holder() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(&[fixture("s524-maker"), fixture("s524-holder")], 0)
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
