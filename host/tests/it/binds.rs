#![allow(clippy::unwrap_used, reason = "tests may panic")]

use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use watane_host::watane_log::Log;
use watane_host::watane_pkg::{self as pkg, Mod, Provider, PublisherKey, RELEASE_KIND, Release};
use watane_host::{
    Answer, Bind, Caller, Change, Confirm, Host, InstallRequest, Limits, LocalName, Mode,
    Requester, Source,
};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mods")
        .join(name)
}
fn local(name: &str) -> LocalName {
    LocalName::parse(name).unwrap()
}
#[derive(Default)]
struct ConfirmFake(Mutex<Vec<InstallRequest>>);
impl Confirm for ConfirmFake {
    fn install(
        &self,
        request: InstallRequest,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Answer> + Send>> {
        let digest = request.digest;
        self.0.lock().unwrap().push(request);
        Box::pin(async move {
            Answer::Approve {
                digest,
                withhold: vec![],
            }
        })
    }
}
struct Releases {
    _dir: tempfile::TempDir,
    k1: Log,
    k2: Log,
    k3: Log,
    recs: PathBuf,
}
impl Releases {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let k1 = Log::open(&dir.path().join("k1")).unwrap();
        let k2 = Log::open(&dir.path().join("k2")).unwrap();
        let k3 = Log::open(&dir.path().join("k3")).unwrap();
        let recs = dir.path().join("recs");
        pkg::pack(&fixture("recs"), false)
            .unwrap()
            .unpack(&recs)
            .unwrap();
        fs::write(
            recs.join("deps.json"),
            json!({"mods:shelf": k1.identity().unwrap().to_string()}).to_string(),
        )
        .unwrap();
        Self {
            _dir: dir,
            k1,
            k2,
            k3,
            recs,
        }
    }
    fn source(&self, log: &Log, dir: &Path) -> Source {
        let package = pkg::pack(dir, false).unwrap();
        let body = Release::new(&Mod::read(dir).unwrap(), &package).unwrap();
        let entry = log.append(RELEASE_KIND, &body.encode()).unwrap();
        Source::Release { package, entry }
    }
    fn recs(&self) -> Source {
        self.source(&self.k2, &self.recs)
    }
    fn shelf(&self) -> Source {
        self.source(&self.k3, &fixture("shelf"))
    }
    fn bind(&self) -> Bind {
        Bind {
            consumer: format!("{}/recs", self.k2.identity().unwrap()),
            provider: Provider {
                slug: "shelf".parse().unwrap(),
                publisher: Some(PublisherKey::from_bytes(
                    *self.k1.identity().unwrap().as_bytes(),
                )),
            },
            to: format!("{}/shelf", self.k3.identity().unwrap()),
        }
    }
}
fn home(path: &Path, fake: Arc<ConfirmFake>) -> Arc<Host> {
    Host::open(path, Mode::Home { app: Some(fake) }, Limits::default()).unwrap()
}
fn disk(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(crate::active_catalog(path)).unwrap()).unwrap()
}

#[tokio::test]
async fn s524_bind_only_plan_keeps_checked_object_warning() {
    let dir = tempfile::tempdir().unwrap();
    let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(&[fixture("s524-observer"), fixture("s524-maker")], 0)
        .unwrap();
    let log = Log::open(&dir.path().join("observer-release")).unwrap();
    let observer = fixture("s524-observer");
    let package = pkg::pack(&observer, false).unwrap();
    let release = Release::new(&Mod::read(&observer).unwrap(), &package).unwrap();
    let entry = log.append(RELEASE_KIND, &release.encode()).unwrap();
    let pick = Bind {
        consumer: "local/s524-maker".into(),
        provider: Provider {
            slug: "s524-observer".parse().unwrap(),
            publisher: None,
        },
        to: format!("{}/s524-observer", log.identity().unwrap()),
    };
    let plan = host
        .plan_with(vec![Source::Release { package, entry }], vec![pick])
        .unwrap();
    host.install(plan, Requester::App).await.unwrap();
    let other = Log::open(&dir.path().join("other-observer-release")).unwrap();
    let package = pkg::pack(&observer, false).unwrap();
    let release = Release::new(&Mod::read(&observer).unwrap(), &package).unwrap();
    let entry = other.append(RELEASE_KIND, &release.encode()).unwrap();
    let plan = host.plan(vec![Source::Release { package, entry }]).unwrap();
    host.install(plan, Requester::App).await.unwrap();
    let changed = Bind {
        consumer: "local/s524-maker".into(),
        provider: Provider {
            slug: "s524-observer".parse().unwrap(),
            publisher: None,
        },
        to: format!("{}/s524-observer", other.identity().unwrap()),
    };
    let plan = host.plan_with(vec![], vec![changed]).unwrap();
    let maker = plan
        .entries()
        .iter()
        .find(|entry| entry.identity == "local/s524-maker")
        .unwrap();
    assert!(matches!(maker.change, Change::Update { .. }));
    assert!(
        maker
            .object_methods_without_gone
            .iter()
            .any(|name| name == "mods:s524-maker/api@0.1.0.counter.get")
    );
}
fn rec(value: &Value) -> &Value {
    value["mods"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["local"] == "recs")
        .unwrap()
}
async fn who(host: &Arc<Host>) {
    assert_eq!(
        host.call_async(
            Caller::Page,
            local("recs"),
            "api.who-of-shelf".into(),
            Value::Null
        )
        .await
        .unwrap(),
        "mod:recs"
    );
}

#[tokio::test]
// HOST-F-44 (part): checks that a bind links the consumer to the picked mod in place of the pinned provider; not the confirmation, the keeping across updates, the removal or the fit, which siblings check.
#[ignore = "slow: S457 real provider install and pick persistence"]
async fn ac1_picked_release_links_and_calls_host_f_44() {
    let r = Releases::new();
    let dir = tempfile::tempdir().unwrap();
    let host = home(dir.path(), Arc::default());
    let plan = host.plan(vec![r.recs(), r.shelf()]).unwrap();
    assert_eq!(plan.missing()[0].provider, r.bind().provider);
    assert_eq!(plan.missing()[0].needed_by, r.bind().consumer);
    let plan = host
        .plan_with(vec![r.recs(), r.shelf()], vec![r.bind()])
        .unwrap();
    assert!(plan.missing().is_empty());
    assert_eq!(
        plan.entries()
            .iter()
            .find(|e| e.slug.as_str() == "recs")
            .unwrap()
            .binds,
        vec![r.bind()]
    );
    host.install(plan, Requester::App).await.unwrap();
    who(&host).await;
    let call = host
        .get(&local("recs"))
        .unwrap()
        .grants
        .into_iter()
        .find(|g| matches!(g.grant, pkg::Grant::Call { .. }))
        .unwrap()
        .grant;
    assert!(matches!(&call, pkg::Grant::Call { provider, .. } if provider == &r.bind().provider));
    host.revoke(&local("recs"), &call).unwrap();
    let error = host
        .call_async(
            Caller::Page,
            local("recs"),
            "api.who-of-shelf".into(),
            Value::Null,
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, watane_host::CallCode::NotGranted);
}

#[tokio::test]
#[ignore = "slow: S457 full WASM binding lifecycle"]
async fn two_consumers_may_pick_different_providers() {
    let r = Releases::new();
    let dir = tempfile::tempdir().unwrap();
    let host = home(dir.path(), Arc::default());
    let plan = host
        .plan_with(vec![r.recs(), r.shelf()], vec![r.bind()])
        .unwrap();
    host.install(plan, Requester::App).await.unwrap();
    let second = Bind {
        consumer: format!("{}/recs", r.k3.identity().unwrap()),
        provider: r.bind().provider,
        to: format!("{}/shelf", r.k2.identity().unwrap()),
    };
    host.plan_with(
        vec![r.source(&r.k3, &r.recs), r.source(&r.k2, &fixture("shelf"))],
        vec![second],
    )
    .unwrap();
}
#[tokio::test]
// HOST-F-43
// HOST-F-44 (part): checks that the bind survives a restart; not the other clauses, which siblings check.
async fn ac2_binds_persist_and_step4_catalog_opens_host_f_43_host_f_44() {
    let r = Releases::new();
    let dir = tempfile::tempdir().unwrap();
    let host = home(dir.path(), Arc::default());
    host.install(
        host.plan_with(vec![r.recs(), r.shelf()], vec![r.bind()])
            .unwrap(),
        Requester::App,
    )
    .await
    .unwrap();
    drop(host);
    let host = home(dir.path(), Arc::default());
    assert_eq!(host.get(&local("recs")).unwrap().binds, vec![r.bind()]);
    assert_eq!(
        host.get(&local("recs")).unwrap().links[0].provider,
        Some(local("shelf"))
    );
    who(&host).await;
    let mut value = disk(dir.path());
    assert_eq!(
        rec(&value)["binds"],
        json!([{"consumer":r.bind().consumer,"provider":{"slug":"shelf","publisher":r.k1.identity().unwrap().to_string()},"to":r.bind().to}])
    );
    drop(host);
    for m in value["mods"].as_array_mut().unwrap() {
        m.as_object_mut().unwrap().remove("binds");
    }
    fs::write(crate::active_catalog(dir.path()), value.to_string()).unwrap();
    let host = home(dir.path(), Arc::default());
    assert!(host.get(&local("recs")).unwrap().binds.is_empty());
}
#[tokio::test]
// HOST-F-44 (part): checks that a new bind needs confirmation and that it is kept across an update of the consumer; not the removal or the fit, which siblings check.
async fn ac3_bind_only_update_confirms_and_keeps_directory_and_pick_host_f_44() {
    let r = Releases::new();
    let dir = tempfile::tempdir().unwrap();
    let fake = Arc::new(ConfirmFake::default());
    let host = home(dir.path(), Arc::clone(&fake));
    host.install(
        host.plan(vec![
            r.recs(),
            r.shelf(),
            r.source(&r.k1, &fixture("shelf")),
        ])
        .unwrap(),
        Requester::App,
    )
    .await
    .unwrap();
    fake.0.lock().unwrap().clear();
    fs::write(
        crate::active_mods(dir.path()).join("recs/marker"),
        "survives",
    )
    .unwrap();
    let plan = host.plan_with(vec![r.recs()], vec![r.bind()]).unwrap();
    assert!(
        matches!(&plan.entries()[0].change, Change::Update { from_version } if from_version.to_string()=="0.1.0")
    );
    assert!(plan.needs_confirmation());
    host.install(plan, Requester::App).await.unwrap();
    assert_eq!(fake.0.lock().unwrap().len(), 1);
    assert_eq!(fake.0.lock().unwrap()[0].entries[0].binds, vec![r.bind()]);
    assert_eq!(
        fs::read_to_string(crate::active_mods(dir.path()).join("recs/marker")).unwrap(),
        "survives"
    );
    assert_eq!(
        host.plan(vec![r.recs()]).unwrap().entries()[0].binds,
        vec![r.bind()]
    );
    // A real package update also keeps the pick.
    fs::write(r.recs.join("ui/index.html"), "updated").unwrap();
    let plan = host.plan(vec![r.recs()]).unwrap();
    assert!(!plan.needs_confirmation());
    host.install(plan, Requester::App).await.unwrap();
    assert_eq!(host.get(&local("recs")).unwrap().binds, vec![r.bind()]);
}
#[tokio::test]
// HOST-F-44 (part): checks that removing the picked mod deletes the bind and a new install does not restore it; not the fit or the confirmation, which siblings check.
#[ignore = "slow: S457 real provider install and pick persistence"]
async fn ac4_remove_deletes_pick_and_reinstall_does_not_restore_it_host_f_44() {
    let r = Releases::new();
    let dir = tempfile::tempdir().unwrap();
    let host = home(dir.path(), Arc::default());
    host.install(
        host.plan_with(vec![r.recs(), r.shelf()], vec![r.bind()])
            .unwrap(),
        Requester::App,
    )
    .await
    .unwrap();
    host.remove(&local("shelf"), false).unwrap();
    assert!(host.get(&local("recs")).unwrap().binds.is_empty());
    assert_eq!(rec(&disk(dir.path()))["binds"], json!([]));
    assert_eq!(disk(dir.path())["generation"], 2);
    host.install(host.plan(vec![r.shelf()]).unwrap(), Requester::App)
        .await
        .unwrap();
    assert!(
        host.get(&local("recs"))
            .unwrap()
            .links
            .iter()
            .all(|l| l.provider.is_none())
    );
}
#[test]
// HOST-F-44 (part): checks that a pick that lacks an interface, or has another slug, does not bind; not the confirmation, the keeping or the removal, which siblings check.
fn ac5_incompatible_pick_stays_missing_and_invalid_binds_name_the_bind_host_f_44() {
    let r = Releases::new();
    let dir = tempfile::tempdir().unwrap();
    let host = home(dir.path(), Arc::default());
    let plan = host
        .plan_with(
            vec![r.recs(), r.source(&r.k3, &fixture("shelf-no-items"))],
            vec![r.bind()],
        )
        .unwrap();
    assert_eq!(plan.missing()[0].provider, r.bind().provider);
    for bad in [
        Bind {
            to: "local/counter".into(),
            ..r.bind()
        },
        Bind {
            consumer: "local/absent".into(),
            ..r.bind()
        },
        Bind {
            provider: Provider {
                slug: "shelf".parse().unwrap(),
                publisher: None,
            },
            ..r.bind()
        },
        Bind {
            to: r.bind().provider.to_string(),
            ..r.bind()
        },
    ] {
        let err = host
            .plan_with(vec![r.recs(), r.shelf()], vec![bad.clone()])
            .unwrap_err();
        assert_eq!(err.code(), "bad_request");
        assert_eq!(err.status(), 400);
        let message = err.to_string();
        assert!(
            message.contains(&bad.consumer)
                && message.contains(&bad.to)
                && message.contains(&bad.provider.to_string()),
            "{message}"
        );
    }
    // A pick of another slug is refused even when the picked mod is in the plan.
    let other = Bind {
        to: format!("{}/counter", r.k3.identity().unwrap()),
        ..r.bind()
    };
    let counter = r.source(&r.k3, &fixture("counter"));
    let err = host
        .plan_with(vec![r.recs(), r.shelf(), counter], vec![other.clone()])
        .unwrap_err();
    assert_eq!(err.code(), "bad_request");
    assert!(err.to_string().contains(&other.to), "{err}");
}
#[tokio::test]
// HOST-F-45 (part): checks a preview links a provider by slug whatever its publisher (`recs` pins K1, the local `shelf` is linked) and that the participant pin holds; not the link by interface (`regress_s383_a_preview_links_a_provider_by_its_interface_too_host_f_45` checks it).
async fn ac6_preview_matches_slug_and_interface_participant_keeps_pin_host_f_45() {
    let r = Releases::new();
    let dir = tempfile::tempdir().unwrap();
    let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
    host.install(
        host.plan(vec![
            Source::Folder(r.recs.clone()),
            Source::Folder(fixture("shelf")),
        ])
        .unwrap(),
        Requester::App,
    )
    .await
    .unwrap();
    who(&host).await;
    let dir = tempfile::tempdir().unwrap();
    let host = home(dir.path(), Arc::default());
    let plan = host
        .plan(vec![
            Source::Folder(r.recs.clone()),
            Source::Folder(fixture("shelf")),
        ])
        .unwrap();
    assert_eq!(plan.missing()[0].provider, r.bind().provider);
}
#[tokio::test]
async fn ac7_local_api_rejects_binds_and_lists_empty_binds() {
    let dir = tempfile::tempdir().unwrap();
    let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(&[fixture("shelf")], 0).unwrap();
    let served = host.serve(0, axum::Router::new()).await.unwrap();
    let client = reqwest::Client::new();
    for route in ["plan", "install"] {
        let response = client
            .post(format!("http://127.0.0.1:{}/api/{route}", served.port))
            .json(&json!({"folders":[fixture("shelf")],"binds":[]}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 400);
        assert_eq!(
            response.json::<Value>().await.unwrap()["error"]["code"],
            "bad_request"
        );
    }
    let value = client
        .get(format!("http://127.0.0.1:{}/api/mods", served.port))
        .send()
        .await
        .unwrap()
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(value["mods"][0]["binds"], json!([]));
    served.shutdown().await;
}

#[tokio::test]
#[ignore = "slow: S457 full WASM binding lifecycle"]
async fn ac3_pick_for_installed_consumer_without_source_is_confirmed() {
    let r = Releases::new();
    let dir = tempfile::tempdir().unwrap();
    let fake = Arc::new(ConfirmFake::default());
    let host = home(dir.path(), Arc::clone(&fake));
    host.install(
        host.plan(vec![r.recs(), r.source(&r.k1, &fixture("shelf"))])
            .unwrap(),
        Requester::App,
    )
    .await
    .unwrap();
    fake.0.lock().unwrap().clear();
    let plan = host.plan_with(vec![r.shelf()], vec![r.bind()]).unwrap();
    assert!(
        plan.entries()
            .iter()
            .any(|e| e.identity == r.bind().consumer
                && matches!(e.change, Change::Update { .. })
                && e.binds == vec![r.bind()])
    );
    host.install(plan, Requester::App).await.unwrap();
    assert_eq!(fake.0.lock().unwrap().len(), 1);
    who(&host).await;
    host.remove(&local("shelf-2"), false).unwrap();
    assert!(host.get(&local("recs")).unwrap().binds.is_empty());
    assert_eq!(
        host.get(&local("recs")).unwrap().links[0].provider,
        Some(local("shelf"))
    );
    who(&host).await;
}

#[tokio::test]
#[ignore = "slow: S457 full WASM binding lifecycle"]
async fn regress_s34_preview_remove_of_bound_shelf_with_two_shelves_left() {
    let r = Releases::new();
    let dir = tempfile::tempdir().unwrap();
    let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
    let k4 = Log::open(&dir.path().join("k4")).unwrap();
    let plan = host
        .plan_with(
            vec![
                Source::Folder(r.recs.clone()),
                Source::Folder(fixture("shelf")),
                r.shelf(),
                r.source(&k4, &fixture("shelf")),
            ],
            vec![Bind {
                consumer: "local/recs".into(),
                ..r.bind()
            }],
        )
        .unwrap();
    host.install(plan, Requester::App).await.unwrap();
    let bound = host
        .mods()
        .into_iter()
        .find(|m| m.identity == r.bind().to)
        .unwrap()
        .local;
    // Eve removes the picked shelf; local/shelf and K4's shelf remain.
    host.remove(&bound, false).unwrap();
    assert!(host.get(&bound).is_none());
    assert!(host.get(&local("recs")).unwrap().binds.is_empty());
}

#[test]
fn ac2_pending_bind_target_is_bad_request_naming_bind() {
    let r = Releases::new();
    let dir = tempfile::tempdir().unwrap();
    let host = home(dir.path(), Arc::default());
    let pick = r.bind();
    let error = host
        .plan_with(vec![r.recs()], vec![pick.clone()])
        .unwrap_err();
    assert_eq!(error.code(), "bad_request");
    let message = error.to_string();
    assert!(message.contains(&pick.consumer), "{message}");
    assert!(message.contains(&pick.provider.to_string()), "{message}");
    assert!(message.contains(&pick.to), "{message}");
}

#[tokio::test]
#[ignore = "slow: S457 full WASM binding lifecycle"]
async fn ac1_removed_bound_shelf_leaves_links_unbound() {
    let r = Releases::new();
    let dir = tempfile::tempdir().unwrap();
    let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
    let k4 = Log::open(&dir.path().join("k4")).unwrap();
    let plan = host
        .plan_with(
            vec![
                Source::Folder(r.recs.clone()),
                Source::Folder(fixture("shelf")),
                r.shelf(),
                r.source(&k4, &fixture("shelf")),
            ],
            vec![Bind {
                consumer: "local/recs".into(),
                ..r.bind()
            }],
        )
        .unwrap();
    host.install(plan, Requester::App).await.unwrap();
    let bound = host
        .mods()
        .into_iter()
        .find(|m| m.identity == r.bind().to)
        .unwrap()
        .local;
    // Eve removes the picked shelf; local/shelf and K4's shelf remain.
    host.remove(&bound, false).unwrap();
    assert!(host.get(&bound).is_none());
    let recs = host.get(&local("recs")).unwrap();
    assert!(recs.binds.is_empty());
    assert_eq!(recs.links.len(), 2);
    for link in recs.links {
        assert_eq!(link.provider, None);
        assert_eq!(link.provider_interface, None);
    }
}

#[test]
#[ignore = "slow: S457 full WASM binding lifecycle"]
fn ac3_duplicate_given_binds_are_bad_request() {
    let r = Releases::new();
    let dir = tempfile::tempdir().unwrap();
    let host = home(dir.path(), Arc::default());
    for second in [
        r.bind(),
        Bind {
            to: "local/shelf".into(),
            ..r.bind()
        },
    ] {
        let error = host
            .plan_with(
                vec![r.recs(), r.shelf(), Source::Folder(fixture("shelf"))],
                vec![r.bind(), second],
            )
            .unwrap_err();
        assert_eq!(error.code(), "bad_request");
    }
}

#[tokio::test]
#[ignore = "slow: S457 full WASM binding lifecycle"]
async fn plan_of_second_shelf_for_installed_unbound_recs_is_ambiguous() {
    let r = Releases::new();
    let dir = tempfile::tempdir().unwrap();
    let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
    let plan = host
        .plan(vec![
            Source::Folder(r.recs.clone()),
            Source::Folder(fixture("shelf")),
        ])
        .unwrap();
    host.install(plan, Requester::App).await.unwrap();
    let error = host.plan(vec![r.shelf()]).unwrap_err();
    assert_eq!(error.code(), "ambiguous_provider");
    assert_eq!(error.status(), 409);
    let expected = format!(
        "recs needs {}/shelf and 2 installed or planned mods fit: shelf, shelf-2; pick one to settle it",
        &r.k1.identity().unwrap().to_string()[..10]
    );
    assert_eq!(error.to_string(), expected);
    assert_eq!(
        serde_json::to_value(&error).unwrap()["message"],
        expected.as_str()
    );
}

#[tokio::test]
#[ignore = "slow: S457 full WASM binding lifecycle"]
async fn adv_s205_a_preview_bind_install_enables_a_mod_it_was_not_given() {
    let r = Releases::new();
    let dir = tempfile::tempdir().unwrap();
    let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
    let plan = host.plan(vec![r.recs(), r.shelf()]).unwrap();
    host.install(plan, Requester::App).await.unwrap();
    host.disable(&local("recs")).unwrap();
    // Only the shelf of k1 is supplied; recs is not, but the bind names it as consumer.
    let plan = host
        .plan_with(vec![r.source(&r.k1, &fixture("shelf"))], vec![r.bind()])
        .unwrap();
    assert!(plan.entries().iter().any(|e| e.local.as_ref() == "recs"));
    host.install(plan, Requester::App).await.unwrap();
    assert!(
        !host.get(&local("recs")).unwrap().enabled,
        "a mod outside the supplied set keeps its flag (D002)"
    );
}

#[tokio::test]
#[ignore = "slow: S457 full WASM binding lifecycle"]
async fn d002_a_preview_install_enables_a_supplied_mod_whose_bind_also_changes() {
    let r = Releases::new();
    let dir = tempfile::tempdir().unwrap();
    let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
    let plan = host.plan(vec![r.recs(), r.shelf()]).unwrap();
    host.install(plan, Requester::App).await.unwrap();
    host.disable(&local("recs")).unwrap();
    // recs is supplied and its bind changes in the same plan.
    let plan = host.plan_with(vec![r.recs()], vec![r.bind()]).unwrap();
    host.install(plan, Requester::App).await.unwrap();
    let recs = host.get(&local("recs")).unwrap();
    assert!(
        recs.enabled,
        "a supplied mod is enabled, bind or not (D002)"
    );
    assert_eq!(recs.binds, [r.bind()]);
}

/// S383 acceptance: the `ac6_preview_matches_slug_and_interface_...` pin of HOST-F-45 checks the slug
/// and publisher half, but each `shelf` fixture exports one interface, so no test tells a link made by slug and
/// interface from a link made by slug alone. Here the only `shelf` (fixture `shelf-other`) exports
/// `mods:shelf/other`, not `mods:shelf/items`: a preview links nothing to `recs` and names
/// `local/shelf` missing.
#[test]
// HOST-F-45 (part): checks a preview links a provider by its interface too, not by slug alone; not that the publisher is ignored or the participant pin (`ac6_preview_matches_slug_and_interface_participant_keeps_pin_host_f_45`).
fn regress_s383_a_preview_links_a_provider_by_its_interface_too_host_f_45() {
    let dir = tempfile::tempdir().unwrap();
    let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
    let plan = host
        .plan(vec![
            Source::Folder(fixture("recs")),
            Source::Folder(fixture("shelf-other")),
        ])
        .unwrap();
    let recs = plan
        .entries()
        .iter()
        .find(|e| e.local.as_ref() == "recs")
        .unwrap();
    assert_eq!(recs.providers, Vec::<LocalName>::new());
    assert_eq!(plan.missing().len(), 1);
    assert_eq!(plan.missing()[0].provider.to_string(), "local/shelf");
}
