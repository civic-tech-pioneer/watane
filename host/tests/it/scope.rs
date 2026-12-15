//! P22 request scope consent comparisons (TECHNICAL 4.2, 6.15).
#![allow(clippy::unwrap_used, reason = "tests may panic")]
use std::fs;
use std::path::{Path, PathBuf};
use watane_host::watane_pkg::{self as pkg, Grant};
use watane_host::{
    Answer, Confirm, Harness, Host, InstallRequest, Limits, LocalName, Mode, Requester, Source,
};

#[test]
fn s486_harness_named_caller_is_per_call() {
    use serde_json::json;
    let harness = Harness::open(&fixture("scope-shelf"), Default::default()).unwrap();
    assert_eq!(
        harness.call("items.scope", json!({})).unwrap().value,
        json!(null)
    );
    assert_eq!(
        harness
            .call_as("items.who", json!({}), "jev", Some("jev.key"))
            .unwrap()
            .value,
        json!("mod:jev")
    );
    assert_eq!(
        harness
            .call_as("items.scope", json!({}), "jev", Some("jev.key"))
            .unwrap()
            .value,
        json!("jev.key")
    );
    assert_eq!(
        harness
            .call_as("items.scope", json!({}), "other", None)
            .unwrap()
            .value,
        json!(null)
    );
    assert_eq!(
        harness.call("items.who", json!({})).unwrap().value,
        json!("page")
    );
    let identity = Harness::open(&fixture("tool"), Default::default()).unwrap();
    assert_eq!(
        identity
            .call_as("api.who", json!({}), "jev", None)
            .unwrap()
            .value,
        json!("local/jev")
    );
}

#[tokio::test]
async fn s486_caller_scope_fixture_is_preview_only() {
    use serde_json::json;
    use watane_host::{Caller, validate_caller_scope_fixture};
    let home = tempfile::tempdir().unwrap();
    let file = home.path().join("scope.json");
    fs::write(&file, br#"{"shelf":{"caller":"jev","scope":"jev.key"}}"#).unwrap();
    let real = Host::open(
        &home.path().join("real"),
        Mode::Home { app: None },
        Limits::default(),
    )
    .unwrap();
    assert!(real.set_caller_scope_fixture(&file).is_err());
    let preview = Host::open(
        &home.path().join("preview"),
        Mode::Preview,
        Limits::default(),
    )
    .unwrap();
    preview.set_caller_scope_fixture(&file).unwrap();
    preview
        .install_folders(&[fixture("scope-shelf")], 0)
        .unwrap();
    let shelf = LocalName::parse("shelf").unwrap();
    assert_eq!(
        preview
            .call_async(Caller::Page, shelf.clone(), "items.who".into(), json!({}))
            .await
            .unwrap(),
        json!("mod:jev")
    );
    assert_eq!(
        preview
            .call_async(Caller::Page, shelf, "items.scope".into(), json!({}))
            .await
            .unwrap(),
        json!("jev.key")
    );
    fs::write(
        &file,
        br#"{"async-page":{"caller":"jev","scope":"jev.key"}}"#,
    )
    .unwrap();
    let async_preview = Host::open(
        &home.path().join("async-preview"),
        Mode::Preview,
        Limits::default(),
    )
    .unwrap();
    async_preview.set_caller_scope_fixture(&file).unwrap();
    async_preview
        .install_folders(&[fixture("async-provider"), fixture("async-page")], 0)
        .unwrap();
    assert_eq!(
        async_preview
            .call_async(
                Caller::Page,
                LocalName::parse("async-page").unwrap(),
                "api.self-identity".into(),
                json!({})
            )
            .await
            .unwrap(),
        json!("local/jev|local/async-page")
    );
    assert!(
        validate_caller_scope_fixture(br#"{"shelf":{"caller":"jev"},"shelf":{"caller":"other"}}"#)
            .is_err()
    );
    assert!(
        validate_caller_scope_fixture(br#"{"shelf":{"caller":"jev","scope":"bad\u200btext"}}"#)
            .is_err()
    );
    assert!(
        validate_caller_scope_fixture(br#"{"shelf":{"caller":"jev","scope":"bad\u0000text"}}"#)
            .is_err()
    );
}

struct WithholdScopeChange;
impl Confirm for WithholdScopeChange {
    fn install(
        &self,
        request: InstallRequest,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Answer> + Send>> {
        let withhold = if request.entries.iter().any(|entry| {
            entry.installed_request_scopes.get("mods:shelf/items")
                != entry.request_scopes.get("mods:shelf/items")
                && entry
                    .installed_request_scopes
                    .contains_key("mods:shelf/items")
        }) {
            let call = request
                .entries
                .iter()
                .find(|entry| entry.slug.as_str() == "recs")
                .unwrap()
                .new_grants
                .iter()
                .find(|grant| matches!(grant, Grant::Call { .. }))
                .unwrap()
                .clone();
            vec![(LocalName::parse("recs").unwrap(), call)]
        } else {
            vec![]
        };
        Box::pin(async move {
            Answer::Approve {
                digest: request.digest,
                withhold,
            }
        })
    }
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mods")
        .join(name)
}
fn consumer(scope: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    pkg::pack(&fixture("recs"), false)
        .unwrap()
        .unpack(&dir.path().join("recs"))
        .unwrap();
    fs::write(dir.path().join("recs/mod.toml"), format!("name = 'recs'\nsummary = 'S11 recs fixture.'\n[request_scopes]\n'mods:shelf/items' = '{scope}'\n")).unwrap();
    dir
}
#[test]
fn scope_only_update_asks() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    let first = consumer("jev.key");
    host.install_folders(&[first.path().join("recs"), fixture("shelf")], 0)
        .unwrap();
    let second = consumer("jev.other");
    let plan = host
        .plan(vec![Source::Folder(second.path().join("recs"))])
        .unwrap();
    let entry = plan
        .entries()
        .iter()
        .find(|e| e.slug.as_str() == "recs")
        .unwrap();
    assert_eq!(entry.request_scopes["mods:shelf/items"], "jev.other");
    assert_eq!(
        entry.installed_request_scopes["mods:shelf/items"],
        "jev.key"
    );
    assert!(
        entry
            .new_grants
            .iter()
            .any(|g| matches!(g, Grant::Call { .. }))
    );
}

#[tokio::test]
async fn home_withholds_scope_only_update() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(
        home.path(),
        Mode::Home {
            app: Some(std::sync::Arc::new(WithholdScopeChange)),
        },
        Limits::default(),
    )
    .unwrap();
    let first = consumer("jev.key");
    host.install(
        host.plan(vec![
            Source::Folder(first.path().join("recs")),
            Source::Folder(fixture("shelf")),
        ])
        .unwrap(),
        Requester::App,
    )
    .await
    .unwrap();
    let local = LocalName::parse("recs").unwrap();
    let installed = host.get(&local).unwrap();
    assert!(
        installed
            .grants
            .iter()
            .any(|state| matches!(state.grant, Grant::Call { .. }) && state.granted)
    );

    let second = consumer("jev.other");
    let plan = host
        .plan(vec![Source::Folder(second.path().join("recs"))])
        .unwrap();
    let entry = plan
        .entries()
        .iter()
        .find(|entry| entry.slug.as_str() == "recs")
        .unwrap();
    assert!(
        entry
            .new_grants
            .iter()
            .any(|grant| matches!(grant, Grant::Call { .. }))
    );
    host.install(plan, Requester::App).await.unwrap();
    let installed = host.get(&local).unwrap();
    assert_eq!(installed.request_scopes["mods:shelf/items"], "jev.other");
    assert!(
        installed
            .grants
            .iter()
            .any(|state| matches!(state.grant, Grant::Call { .. }) && !state.granted)
    );
}

#[tokio::test]
async fn scope_current_caller_only() {
    use serde_json::json;
    use watane_host::{Caller, LocalName};
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    let scoped = tempfile::tempdir().unwrap();
    pkg::pack(&fixture("scope-recs"), false)
        .unwrap()
        .unpack(&scoped.path().join("recs"))
        .unwrap();
    fs::write(scoped.path().join("recs/mod.toml"), "name = 'recs'\nsummary = 'Scope consumer.'\n[request_scopes]\n'mods:shelf/items' = 'jev.key'\n").unwrap();
    host.install_folders(&[scoped.path().join("recs"), fixture("scope-shelf")], 0)
        .unwrap();
    let recs = LocalName::parse("recs").unwrap();
    let shelf = LocalName::parse("shelf").unwrap();
    assert_eq!(
        host.call_async(
            Caller::Page,
            recs.clone(),
            "api.scope-of-shelf".into(),
            json!(null)
        )
        .await
        .unwrap(),
        json!("jev.key")
    );
    assert_eq!(
        host.call_async(Caller::Page, shelf, "items.scope".into(), json!(null))
            .await
            .unwrap(),
        json!(null)
    );
    host.install_folders(&[fixture("scope-recs")], 0).unwrap();
    assert_eq!(
        host.call_async(Caller::Page, recs, "api.scope-of-shelf".into(), json!(null))
            .await
            .unwrap(),
        json!(null)
    );
}
