#![allow(clippy::unwrap_used, reason = "tests may panic")]

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use watane_host::{Host, Limits};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mods")
        .join(name)
}

fn page() -> tempfile::TempDir {
    let folder = tempfile::tempdir().unwrap();
    for file in ["mod.toml", "wit/world.wit", "ui/index.html", "ui/app.js"] {
        let dest = folder.path().join(file);
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::copy(fixture("hello").join(file), dest).unwrap();
    }
    folder
}

#[test]
#[ignore = "slow: S457 real watane subprocess and HTTP lifecycle"]
fn s404_conflicting_packages_for_one_identity_refuse_whole_plan() {
    use watane_host::{Mode, Source};
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    let changed = page();
    fs::write(
        changed.path().join("mod.toml"),
        "name = \"Different Hello\"\nsummary = \"Different package for one identity\"\n",
    )
    .unwrap();
    let error = host
        .plan(vec![
            Source::Folder(fixture("hello")),
            Source::Folder(changed.path().to_owned()),
        ])
        .unwrap_err();
    assert_eq!(error.code(), "plan_conflict");
    assert!(error.to_string().contains("local/hello"));
    assert!(host.mods().is_empty());
}

fn catalog(home: &Path) -> Value {
    serde_json::from_slice(&fs::read(crate::active_catalog(home)).unwrap()).unwrap()
}

#[test]
#[ignore = "slow: S457 real watane subprocess and HTTP lifecycle"]
fn s404_removal_publishes_a_tree_without_the_removed_mod() {
    use watane_host::Mode;
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(&[fixture("hello"), fixture("counter")], 0)
        .unwrap();
    let before = fs::read_to_string(home.path().join("catalog.current")).unwrap();
    let mods = crate::active_mods(home.path());
    assert!(mods.join("hello").is_dir());
    assert!(mods.join("counter").is_dir());

    host.remove(&watane_host::LocalName::parse("hello").unwrap(), true)
        .unwrap();

    let after = fs::read_to_string(home.path().join("catalog.current")).unwrap();
    assert_ne!(before, after);
    let active = crate::active_mods(home.path());
    assert!(!active.join("hello").exists());
    assert!(active.join("counter").is_dir());
    assert_eq!(catalog(home.path())["mods"].as_array().unwrap().len(), 1);
}

#[tokio::test]
// F-INST-13 (part): checks a diamond plan has one shared provider and one complete
// consent request with its bindings and grants; not the app's display or withholding.
#[ignore = "slow: S457 real watane subprocess and HTTP lifecycle"]
async fn s404_diamond_has_one_shared_provider_and_one_complete_consent() {
    use std::pin::Pin;
    use std::sync::{Arc, Mutex};
    use watane_host::{Answer, Confirm, InstallRequest, Mode, Requester, Source};
    #[derive(Default)]
    struct Capture(Mutex<Vec<InstallRequest>>);
    impl Confirm for Capture {
        fn install(&self, request: InstallRequest) -> Pin<Box<dyn Future<Output = Answer> + Send>> {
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
    let home = tempfile::tempdir().unwrap();
    let capture = Arc::new(Capture::default());
    let host = Host::open(
        home.path(),
        Mode::Home {
            app: Some(Arc::<Capture>::clone(&capture)),
        },
        Limits::default(),
    )
    .unwrap();
    let plan = host
        .plan(
            ["s404-a", "s404-b", "s404-c", "s404-d"]
                .into_iter()
                .map(|slug| Source::Folder(fixture(slug)))
                .collect(),
        )
        .unwrap();
    assert!(plan.missing().is_empty());
    assert_eq!(plan.entries().len(), 4);
    assert_eq!(
        plan.entries()
            .iter()
            .filter(|entry| entry.slug.as_str() == "s404-d")
            .count(),
        1
    );
    let edges: Vec<_> = plan
        .entries()
        .iter()
        .flat_map(|entry| &entry.edges)
        .map(|edge| {
            (
                edge.consumer.to_string(),
                edge.selected.to_string(),
                edge.interface.to_string(),
                edge.required.slug.to_string(),
            )
        })
        .collect();
    assert_eq!(edges.len(), 4);
    for (consumer, provider) in [
        ("s404-a", "s404-b"),
        ("s404-a", "s404-c"),
        ("s404-b", "s404-d"),
        ("s404-c", "s404-d"),
    ] {
        assert!(
            edges
                .iter()
                .any(|(from, to, interface, required)| from == consumer
                    && to == provider
                    && interface == &format!("mods:{provider}/api@0.1.0")
                    && required == provider)
        );
    }
    host.install(plan, Requester::App).await.unwrap();
    let requests = capture.0.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].entries.len(), 4);
    for (slug, grants) in [("s404-a", 2), ("s404-b", 1), ("s404-c", 1), ("s404-d", 0)] {
        assert_eq!(
            requests[0]
                .entries
                .iter()
                .find(|entry| entry.slug.as_str() == slug)
                .unwrap()
                .grants
                .len(),
            grants,
            "{slug} grant count"
        );
    }
    assert_eq!(host.mods().len(), 4);
    assert_eq!(
        host.read_installed_mod(&watane_host::LocalName::parse("s404-d").unwrap())
            .unwrap()
            .slug()
            .as_str(),
        "s404-d"
    );
}

#[tokio::test]
#[ignore = "slow: S457 real watane subprocess and HTTP lifecycle"]
async fn s404_changed_digest_after_confirmation_installs_nothing() {
    use std::pin::Pin;
    use std::sync::Arc;
    use watane_host::{Answer, Confirm, InstallRequest, Mode, Requester, Source};
    struct WrongDigest;
    impl Confirm for WrongDigest {
        fn install(&self, _: InstallRequest) -> Pin<Box<dyn Future<Output = Answer> + Send>> {
            Box::pin(async {
                Answer::Approve {
                    digest: [0; 32],
                    withhold: vec![],
                }
            })
        }
    }
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(
        home.path(),
        Mode::Home {
            app: Some(Arc::new(WrongDigest)),
        },
        Limits::default(),
    )
    .unwrap();
    let plan = host.plan(vec![Source::Folder(fixture("counter"))]).unwrap();
    assert_ne!(plan.digest(), [0; 32]);
    assert_eq!(
        host.install(plan, Requester::App).await.unwrap_err().code(),
        "stale_plan"
    );
    assert!(host.mods().is_empty());
    assert!(!home.path().join("catalog.current").exists());
}

#[test]
#[ignore = "slow: S457 real watane subprocess and HTTP lifecycle"]
fn s404_digest_binds_plan_content_and_revision() {
    use watane_host::{Mode, Source};
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    let counter = || host.plan(vec![Source::Folder(fixture("counter"))]).unwrap();
    let first = counter().digest();
    assert_eq!(first, counter().digest());
    assert_ne!(
        first,
        host.plan(vec![Source::Folder(fixture("hello"))])
            .unwrap()
            .digest()
    );
    host.install_folders(&[fixture("counter")], 0).unwrap();
    assert_ne!(first, counter().digest());
}

#[test]
#[ignore = "slow: S457 real watane subprocess and HTTP lifecycle"]
fn s404_only_active_generation_remains_after_two_installs() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), watane_host::Mode::Preview, Limits::default()).unwrap();
    host.install_folders(&[fixture("counter")], 0).unwrap();
    host.install_folders(&[fixture("hello")], 0).unwrap();
    assert_eq!(
        fs::read_dir(home.path().join("generations"))
            .unwrap()
            .count(),
        1
    );
    assert_eq!(host.mods().len(), 2);
}

#[test]
#[ignore = "slow: S457 real watane subprocess and HTTP lifecycle"]
fn s404_bad_catalog_pointer_fails_closed() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), watane_host::Mode::Preview, Limits::default()).unwrap();
    host.install_folders(&[fixture("counter")], 0).unwrap();
    drop(host);
    fs::write(home.path().join("catalog.current"), "../outside\n").unwrap();
    let error = Host::open(home.path(), watane_host::Mode::Preview, Limits::default()).unwrap_err();
    assert_eq!(error.code(), "bad_home");
}

#[test]
#[ignore = "slow: S457 real watane subprocess and HTTP lifecycle"]
fn s404_generation_recovery_ignores_uncommitted_stage_and_opens_committed_plan() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), watane_host::Mode::Preview, Limits::default()).unwrap();
    host.install_folders(&[fixture("counter")], 0).unwrap();
    let old = std::fs::read_to_string(home.path().join("catalog.current")).unwrap();
    let orphan = home.path().join("generations").join("999999999");
    std::fs::create_dir(&orphan).unwrap();
    drop(host);
    let host = Host::open(home.path(), watane_host::Mode::Preview, Limits::default()).unwrap();
    assert_eq!(
        std::fs::read_to_string(home.path().join("catalog.current")).unwrap(),
        old
    );
    assert!(!orphan.exists());
    assert!(
        host.get(&watane_host::LocalName::parse("counter").unwrap())
            .is_some()
    );
    assert!(
        host.get(&watane_host::LocalName::parse("hello").unwrap())
            .is_none()
    );
    host.install_folders(&[fixture("hello")], 0).unwrap();
    drop(host);
    let host = Host::open(home.path(), watane_host::Mode::Preview, Limits::default()).unwrap();
    assert!(
        host.get(&watane_host::LocalName::parse("counter").unwrap())
            .is_some()
    );
    assert!(
        host.get(&watane_host::LocalName::parse("hello").unwrap())
            .is_some()
    );
    assert_ne!(
        std::fs::read_to_string(home.path().join("catalog.current")).unwrap(),
        old
    );
}

#[test]
#[ignore = "slow: S457 real watane subprocess and HTTP lifecycle"]
fn s404_legacy_empty_catalog_migration_has_noninitial_revision() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), watane_host::Mode::Preview, Limits::default()).unwrap();
    drop(host);
    fs::write(
        home.path().join("installed.json"),
        r#"{"watane_installed":1,"generation":0,"mods":[]}"#,
    )
    .unwrap();
    let host = Host::open(home.path(), watane_host::Mode::Preview, Limits::default()).unwrap();
    assert_eq!(catalog(home.path())["generation"], 1);
    assert!(host.mods().is_empty());
    assert!(home.path().join("catalog.current").is_file());
}

#[tokio::test]
// F-INST-12 (part): checks a staging failure installs none of the plan's mods
// and names the stage failure; not every earlier planning failure.
#[ignore = "slow: S457 real watane subprocess and HTTP lifecycle"]
async fn s404_late_stage_failure_leaves_every_mod_uninstalled() {
    use watane_host::{Mode, Requester, Source};
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    let plan = host
        .plan(vec![
            Source::Folder(fixture("counter")),
            Source::Folder(fixture("hello")),
        ])
        .unwrap();
    assert_eq!(plan.entries().len(), 2);
    for entry in fs::read_dir(home.path().join("staging")).unwrap() {
        let stage = entry.unwrap().path();
        let world = stage.join("mod/wit/world.wit");
        if fs::read_to_string(&world).is_ok_and(|text| text.contains("hello")) {
            fs::remove_dir_all(stage.join("mod")).unwrap();
            break;
        }
    }
    let error = host.install(plan, Requester::App).await.unwrap_err();
    assert_eq!(error.code(), "stage_failure");
    assert!(error.to_string().contains("hello"));
    assert!(host.mods().is_empty());
    assert!(!home.path().join("catalog.current").exists());
    assert_eq!(
        fs::read_dir(home.path().join("generations"))
            .unwrap()
            .count(),
        0
    );
}

#[test]
#[ignore = "slow: S457 real watane subprocess and HTTP lifecycle"]
fn ac1_installed_and_persisted_ids_match_pack_for_both_parts() {
    for name in ["counter", "hello"] {
        let folder = fixture(name);
        let expected = watane_pkg::pack(&folder, false).unwrap().id();
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), watane_host::Mode::Preview, Limits::default()).unwrap();
        let installed = host.install_folders(&[folder], 0).unwrap();
        assert_eq!(installed[0].package, expected);
        assert_eq!(
            catalog(home.path())["mods"][0]["package"],
            expected.to_string()
        );
        drop(host);
        let host = Host::open(home.path(), watane_host::Mode::Preview, Limits::default()).unwrap();
        let served = host.install_folders(&[fixture(name)], 0).unwrap();
        assert_eq!(served[0].package, expected);
        assert_eq!(catalog(home.path())["generation"], 1);
    }
}

#[test]
fn ac2_pack_skipped_files_are_absent_from_install() {
    let folder = page();
    for file in [
        ".git/x",
        ".hidden",
        "ui/.hidden",
        "logic/target/x",
        "logic/src/lib.rs",
    ] {
        let path = folder.path().join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "excluded").unwrap();
    }
    let expected = watane_pkg::pack(folder.path(), false).unwrap().id();
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), watane_host::Mode::Preview, Limits::default()).unwrap();
    let installed = host.install_folders(&[folder.path().into()], 0).unwrap();
    for file in [".git", ".hidden", "ui/.hidden", "logic"] {
        assert!(
            !crate::active_mods(home.path())
                .join("hello")
                .join(file)
                .exists(),
            "{file}"
        );
    }
    assert_eq!(installed[0].package, expected);
}

#[test]
#[ignore = "slow: S457 real watane subprocess and HTTP lifecycle"]
fn ac3_unchanged_keeps_generation_one_byte_updates_package() {
    let folder = page();
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), watane_host::Mode::Preview, Limits::default()).unwrap();
    let folders = [folder.path().into()];
    let first = host.install_folders(&folders, 0).unwrap();
    let before = fs::read(crate::active_catalog(home.path())).unwrap();
    let same = host.install_folders(&folders, 0).unwrap();
    assert_eq!(same[0].package, first[0].package);
    assert_eq!(
        fs::read(crate::active_catalog(home.path())).unwrap(),
        before
    );
    let path = folder.path().join("ui/index.html");
    let mut bytes = fs::read(&path).unwrap();
    bytes[0] ^= 1;
    fs::write(path, bytes).unwrap();
    let updated = host.install_folders(&folders, 0).unwrap();
    assert_ne!(updated[0].package, first[0].package);
    assert_eq!(
        updated[0].package,
        watane_pkg::pack(folder.path(), false).unwrap().id()
    );
    assert_eq!(catalog(home.path())["generation"], 2);
}

#[test]
// HOST-F-20 (part): checks that an invalid package fails `invalid_mod` and the error names the input and the cause; not call errors, which a sibling checks.
fn ac4_package_errors_name_input_and_leave_no_staging_host_f_20() {
    for symlink in [false].into_iter().chain(cfg!(unix).then_some(true)) {
        let folder = page();
        if symlink {
            #[cfg(unix)] // Uses a Unix symlink fixture.
            std::os::unix::fs::symlink("index.html", folder.path().join("ui/link")).unwrap();
        } else {
            fs::File::create(folder.path().join("ui/large"))
                .unwrap()
                .set_len(watane_pkg::MAX_PACKAGE_BYTES + 1)
                .unwrap();
        }
        let expected = watane_pkg::pack(folder.path(), false)
            .unwrap_err()
            .to_string();
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), watane_host::Mode::Preview, Limits::default()).unwrap();
        let error = host
            .install_folders(&[fixture("hello"), folder.path().into()], 0)
            .unwrap_err();
        assert_eq!(error.code(), "invalid_mod");
        match error {
            watane_host::HostError::InvalidMod { input, reason } => {
                assert_eq!(input, folder.path().display().to_string());
                assert_eq!(reason, expected);
            }
            other => panic!("{other}"),
        }
        assert_eq!(
            fs::read_dir(home.path().join("staging")).unwrap().count(),
            0
        );
        assert_eq!(
            fs::read_dir(crate::active_mods(home.path()))
                .unwrap()
                .count(),
            0
        );
    }
}

#[test]
// HOST-F-5 (part): checks that a preview grants every grant that a mod declares (storage, call, subscribe) as granted, with no app to ask; not a plan that the participant approves.
// HOST-F-23 (part): checks the installed order in a preview; not the order of a plan in a participant home, which a sibling checks.
// HOST-F-43 (part): checks that the link names its provider by local name in `installed.json`; not that a bind uses it, which `binds.rs` checks.
fn ac1_s11_providers_install_first_and_links_are_literal_json_host_f_5_host_f_23_host_f_43() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), watane_host::Mode::Preview, Limits::default()).unwrap();
    host.install_folders(&[fixture("recs"), fixture("shelf")], 0)
        .unwrap();
    let disk = catalog(home.path());
    assert_eq!(
        disk["mods"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["local"].clone())
            .collect::<Vec<_>>(),
        vec![serde_json::json!("shelf"), serde_json::json!("recs")]
    );
    assert_eq!(
        disk["mods"][1]["links"],
        serde_json::json!([
            {"kind":"call","interface":"mods:shelf/items@0.1.0","provider":"shelf","provider_interface":"mods:shelf/items@0.1.0"},
            {"kind":"subscribe","interface":"mods:shelf/events@0.1.0","provider":"shelf","provider_interface":"mods:shelf/events@0.1.0"}
        ])
    );
    // A preview asks no one: every declared grant is held, and no other.
    assert_eq!(
        disk["mods"][0]["grants"],
        serde_json::json!([{"grant":{"kind":"storage"},"granted":true}])
    );
    assert_eq!(
        disk["mods"][1]["grants"],
        serde_json::json!([
            {"grant":{"kind":"storage"},"granted":true},
            {"grant":{"kind":"call","interface":"mods:shelf/items@0.1.0","provider":{"slug":"shelf","publisher":null}},"granted":true},
            {"grant":{"kind":"subscribe","interface":"mods:shelf/events@0.1.0","provider":{"slug":"shelf","publisher":null}},"granted":true}
        ])
    );
}

#[test]
#[ignore = "slow: S457 real watane subprocess and HTTP lifecycle"]
fn ac2_s11_missing_provider_refuses_without_installing_anything() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), watane_host::Mode::Preview, Limits::default()).unwrap();
    let error = host.install_folders(&[fixture("recs")], 0).unwrap_err();
    assert_eq!(error.code(), "missing_providers");
    assert!(error.to_string().contains("shelf"));
    assert!(error.to_string().contains("0.1.0"));
    assert_eq!(
        fs::read_dir(crate::active_mods(home.path()))
            .unwrap()
            .count(),
        0
    );
}
#[test]
// HOST-F-24 (part): checks that a call cycle is refused at install and names its path; not a collect cycle, which `collect.rs` checks.
fn ac3_s11_call_cycle_names_closed_path_host_f_24() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), watane_host::Mode::Preview, Limits::default()).unwrap();
    let error = host
        .install_folders(&[fixture("cyc-a"), fixture("cyc-b")], 0)
        .unwrap_err();
    assert_eq!(error.code(), "cycle");
    assert!(
        error.to_string().contains("cyc-a -> cyc-b -> cyc-a"),
        "{error}"
    );
    assert_eq!(
        fs::read_dir(crate::active_mods(home.path()))
            .unwrap()
            .count(),
        0
    );
}

#[test]
fn ac1_s11_consumer_can_link_to_an_already_installed_provider() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), watane_host::Mode::Preview, Limits::default()).unwrap();
    host.install_folders(&[fixture("shelf")], 0).unwrap();
    host.install_folders(&[fixture("recs")], 0).unwrap();
    assert_eq!(
        catalog(home.path())["mods"][1]["links"][0]["provider"],
        "shelf"
    );
}
#[tokio::test]
// HOST-F-30 (part): checks that a provider of another publisher than the pinned one does not link; not the WIT package or the version.
async fn ac2_s11_participant_pin_never_links_to_a_local_provider_host_f_30() {
    struct Approve;
    impl watane_host::Confirm for Approve {
        fn install(
            &self,
            request: watane_host::InstallRequest,
        ) -> std::pin::Pin<Box<dyn std::future::Future<Output = watane_host::Answer> + Send>>
        {
            let digest = request.digest;
            Box::pin(async move {
                watane_host::Answer::Approve {
                    digest,
                    withhold: vec![],
                }
            })
        }
    }
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(
        home.path(),
        watane_host::Mode::Home {
            app: Some(std::sync::Arc::new(Approve)),
        },
        Limits::default(),
    )
    .unwrap();
    host.install(
        host.plan(vec![watane_host::Source::Folder(fixture("shelf"))])
            .unwrap(),
        watane_host::Requester::App,
    )
    .await
    .unwrap();
    let folder = tempfile::tempdir().unwrap();
    let dir = folder.path().join("recs");
    watane_pkg::pack(&fixture("recs"), false)
        .unwrap()
        .unpack(&dir)
        .unwrap();
    fs::write(
        dir.join("deps.json"),
        r#"{"mods:shelf":"yryonyebyryonyebyryonyebyryonyebyryonyebyryonyebyryo"}"#,
    )
    .unwrap();
    let plan = host
        .plan(vec![
            watane_host::Source::Folder(fixture("counter")),
            watane_host::Source::Folder(dir),
        ])
        .unwrap();
    assert_eq!(plan.missing().len(), 1);
    assert_eq!(plan.missing()[0].provider.slug.as_str(), "shelf");
    assert_eq!(
        plan.missing()[0]
            .provider
            .publisher
            .as_ref()
            .unwrap()
            .to_string(),
        "yryonyebyryonyebyryonyebyryonyebyryonyebyryonyebyryo"
    );
    let error = host
        .install(plan, watane_host::Requester::App)
        .await
        .unwrap_err();
    assert_eq!(error.code(), "missing_providers");
    assert_eq!(
        fs::read_dir(crate::active_mods(home.path()))
            .unwrap()
            .count(),
        1
    );
    assert!(!crate::active_mods(home.path()).join("counter").exists());
    assert_eq!(catalog(home.path())["generation"], 1);
}

mod participant {
    use super::*;
    use serde_json::json;
    use std::collections::VecDeque;
    use std::pin::Pin;
    use std::sync::{Arc, Mutex};
    use watane_host::{
        Answer, Caller, Change, Confirm, InstallRequest, LocalName, Mode, Requester, Source,
    };
    use watane_pkg::Grant;

    #[derive(Default)]
    struct Fake {
        requests: Mutex<Vec<InstallRequest>>,
        answers: Mutex<VecDeque<Answer>>,
    }
    impl Fake {
        fn new(answers: Vec<Answer>) -> Arc<Self> {
            Arc::new(Self {
                answers: Mutex::new(answers.into()),
                ..Self::default()
            })
        }
        fn count(&self) -> usize {
            self.requests.lock().unwrap().len()
        }
    }
    impl Confirm for Fake {
        fn install(&self, request: InstallRequest) -> Pin<Box<dyn Future<Output = Answer> + Send>> {
            let digest = request.digest;
            self.requests.lock().unwrap().push(request);
            let mut answer = self
                .answers
                .lock()
                .unwrap()
                .pop_front()
                .expect("unexpected confirmation");
            if let Answer::Approve {
                digest: approved, ..
            } = &mut answer
            {
                *approved = digest;
            }
            Box::pin(async move { answer })
        }
    }
    fn approve() -> Answer {
        Answer::Approve {
            digest: [0; 32],
            withhold: vec![],
        }
    }
    fn local(s: &str) -> LocalName {
        LocalName::parse(s).unwrap()
    }
    fn home(fake: Arc<Fake>) -> (tempfile::TempDir, Arc<Host>) {
        let dir = tempfile::tempdir().unwrap();
        let host = Host::open(
            dir.path(),
            Mode::Home { app: Some(fake) },
            Limits::default(),
        )
        .unwrap();
        (dir, host)
    }
    fn plan(host: &Host, names: &[&str]) -> watane_host::Plan {
        host.plan(names.iter().map(|n| Source::Folder(fixture(n))).collect())
            .unwrap()
    }
    async fn install(host: &Host, names: &[&str]) {
        host.install(plan(host, names), Requester::App)
            .await
            .unwrap();
    }
    async fn call(host: &Arc<Host>, name: &str, function: &str, args: Value) -> Value {
        host.call_async(Caller::Page, local(name), function.into(), args)
            .await
            .unwrap()
    }
    async fn denied(host: &Arc<Host>, name: &str, function: &str) {
        let e = host
            .call_async(Caller::Page, local(name), function.into(), Value::Null)
            .await
            .unwrap_err();
        assert_eq!(serde_json::to_value(e).unwrap()["code"], "not_granted");
    }

    #[test]
    // HOST-F-22 (part): checks each entry's publisher, grants, providers and a new change; not an update or a missing provider, which siblings check.
    // HOST-F-23 (part): checks the order of a plan, the provider first; not the order of the install, which a sibling checks.
    // HOST-F-28 (part): checks that a plan of folders has no publisher and no release; not the install.
    fn ac1_s12a_plan_is_provider_first_and_serializes_host_f_22_host_f_23_host_f_28() {
        let (_dir, host) = home(Fake::default().into());
        let p = plan(&host, &["recs", "shelf"]);
        assert!(p.needs_confirmation());
        assert_eq!(
            p.entries()
                .iter()
                .map(|e| e.local.to_string())
                .collect::<Vec<_>>(),
            ["shelf", "recs"]
        );
        for e in p.entries() {
            assert!(e.publisher.is_none());
            assert!(matches!(e.change, Change::New));
        }
        assert_eq!(p.entries()[1].providers, [local("shelf")]);
        let value = serde_json::to_value(&p).unwrap();
        // All plan fields are checked against a literal; package bytes have an
        // independent Python canonical framing and BLAKE3 oracle. The package
        // includes vendored host.wit, so S596's additive WIT changes these IDs.
        assert_eq!(value, expected_plan());
        drop(p);
        assert_eq!(
            fs::read_dir(host.home().join("staging")).unwrap().count(),
            0
        );
    }
    fn expected_plan() -> Value {
        json!({"entries":[
            {"local":"shelf","identity":"local/shelf","slug":"shelf","name":"shelf","summary":"S11 shelf fixture.","version":"0.1.0","publisher":null,"package":"4d4640bba60d92bd8f5fc4aa85ea2ebd4cedc88462760d5405b53ab65bd13adc","release":null,"origin":null,"change":{"kind":"new"},"grants":[{"kind":"storage"}],"new_grants":[{"kind":"storage"}],"providers":[],"edges":[],"binds":[],"optional_grants":[],"affected_by_withheld":{"storage":["recs","shelf"]},"kept_state":false},
            {"local":"recs","identity":"local/recs","slug":"recs","name":"recs","summary":"S11 recs fixture.","version":"0.1.0","publisher":null,"package":"ed9d5230a4b8f883e7f2275dd8fe191ec9144db13a3031f6b696eb6e2a7d10f0","release":null,"origin":null,"change":{"kind":"new"},"grants":[{"kind":"storage"},{"kind":"call","interface":"mods:shelf/items@0.1.0","provider":{"slug":"shelf","publisher":null}},{"kind":"subscribe","interface":"mods:shelf/events@0.1.0","provider":{"slug":"shelf","publisher":null}}],"new_grants":[{"kind":"storage"},{"kind":"call","interface":"mods:shelf/items@0.1.0","provider":{"slug":"shelf","publisher":null}},{"kind":"subscribe","interface":"mods:shelf/events@0.1.0","provider":{"slug":"shelf","publisher":null}}],"providers":["shelf"],"edges":[{"consumer":"recs","interface":"mods:shelf/items@0.1.0","required":{"slug":"shelf","publisher":null},"selected":"shelf"},{"consumer":"recs","interface":"mods:shelf/events@0.1.0","required":{"slug":"shelf","publisher":null},"selected":"shelf"}],"binds":[],"optional_grants":[],"affected_by_withheld":{"storage":["recs"],"call mods:shelf/items":["recs"],"subscribe mods:shelf/events":["recs"]},"kept_state":false}],"missing":[]})
    }
    #[tokio::test]
    // HOST-F-22 (part): checks the missing provider with its version and consumer; not the entries, which a sibling checks.
    async fn ac2_s12a_missing_provider_never_asks_or_installs_host_f_22() {
        let fake = Fake::new(vec![]);
        let (dir, host) = home(Arc::clone(&fake));
        let p = plan(&host, &["recs"]);
        assert_eq!(
            serde_json::to_value(p.missing()).unwrap(),
            json!([{"provider":{"slug":"shelf","publisher":null},"version":"0.1.0","release":null,"needed_by":"local/recs"}])
        );
        assert_eq!(
            host.install(p, Requester::App).await.unwrap_err().code(),
            "missing_providers"
        );
        assert_eq!(fake.count(), 0);
        assert_eq!(
            fs::read_dir(crate::active_mods(dir.path()))
                .unwrap()
                .count(),
            0
        );
    }
    #[test]
    // HOST-F-21 (part): checks a mod with no part; not an import outside its world, which a sibling checks, or a mod with more than one page or logic part.
    // HOST-F-24 (part): checks that a call cycle is refused in a plan and names its path; not a collect cycle, which `collect.rs` checks.
    fn ac3_s12a_plan_rejects_cycle_and_empty_host_f_21_host_f_24() {
        let (_dir, host) = home(Fake::default().into());
        let e = host
            .plan(vec![
                Source::Folder(fixture("cyc-a")),
                Source::Folder(fixture("cyc-b")),
            ])
            .unwrap_err();
        assert_eq!(e.code(), "cycle");
        assert!(e.to_string().contains("cyc-a -> cyc-b -> cyc-a"));
        assert_eq!(
            host.plan(vec![Source::Folder(fixture("empty"))])
                .unwrap_err()
                .code(),
            "invalid_mod"
        );
    }
    #[tokio::test]
    // HOST-F-25 (part): checks that a denied new mod is not installed and an approved one installs without the grant withheld; not a plan that only adds a grant to an installed mod.
    async fn ac4_s12a_confirmation_denies_and_withholds_storage_host_f_25() {
        let fake = Fake::new(vec![
            Answer::Deny,
            Answer::Approve {
                digest: [0; 32],
                withhold: vec![(local("counter"), Grant::Storage)],
            },
        ]);
        let (dir, host) = home(Arc::clone(&fake));
        assert_eq!(
            host.install(plan(&host, &["counter"]), Requester::App)
                .await
                .unwrap_err()
                .code(),
            "refused"
        );
        assert_eq!(fake.count(), 1);
        assert!(!crate::active_mods(dir.path()).join("counter").exists());
        install(&host, &["counter"]).await;
        assert!(!host.get(&local("counter")).unwrap().grants[0].granted);
        assert_eq!(
            catalog(dir.path())["mods"][0]["grants"],
            json!([{"grant":{"kind":"storage"},"granted":false}])
        );
        let requests = fake.requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        assert!(matches!(requests[1].requester, Requester::App));
        assert_eq!(requests[1].entries.len(), 1);
        assert_eq!(requests[1].entries[0].local, local("counter"));
    }
    #[tokio::test]
    #[ignore = "slow: S457 real watane subprocess and HTTP lifecycle"]
    async fn ac5_s12a_local_api_reaches_confirm() {
        let fake = Fake::new(vec![approve()]);
        let (_dir, host) = home(Arc::clone(&fake));
        let served = host.serve(0, axum::Router::new()).await.unwrap();
        let r = reqwest::Client::new()
            .post(format!("http://127.0.0.1:{}/api/install", served.port))
            .json(&json!({"folders":[fixture("counter")]}))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
        assert_eq!(
            r.json::<Value>().await.unwrap()["installed"][0]["local"],
            "counter"
        );
        assert!(matches!(
            fake.requests.lock().unwrap()[0].requester,
            Requester::LocalApi
        ));
        served.shutdown().await;
    }
    #[tokio::test]
    // HOST-F-22 (part): checks the update change of an entry; not the other fields, which a sibling checks.
    // HOST-F-27
    async fn ac6_s12a_update_keeps_state_and_withdrawn_grants_without_asking_host_f_22_host_f_27() {
        let fake = Fake::new(vec![approve()]);
        let (_dir, host) = home(Arc::clone(&fake));
        install(&host, &["counter"]).await;
        call(&host, "counter", "api.add", Value::Null).await;
        call(&host, "counter", "api.add", Value::Null).await;
        let copy = tempfile::tempdir().unwrap();
        let folder = copy.path().join("counter");
        watane_pkg::pack(&fixture("counter"), false)
            .unwrap()
            .unpack(&folder)
            .unwrap();
        let ui = folder.join("ui/index.html");
        let mut bytes = fs::read(&ui).unwrap();
        bytes[0] ^= 1;
        fs::write(&ui, bytes).unwrap();
        let p = host.plan(vec![Source::Folder(folder.clone())]).unwrap();
        assert!(!p.needs_confirmation());
        assert_eq!(
            serde_json::to_value(&p.entries()[0].change).unwrap(),
            json!({"kind":"update","from_version":"0.1.0"})
        );
        host.install(p, Requester::App).await.unwrap();
        assert_eq!(call(&host, "counter", "api.get", Value::Null).await, 2);
        host.revoke(&local("counter"), &Grant::Storage).unwrap();
        fs::write(ui, b"another build").unwrap();
        host.install(
            host.plan(vec![Source::Folder(folder)]).unwrap(),
            Requester::App,
        )
        .await
        .unwrap();
        assert!(!host.get(&local("counter")).unwrap().grants[0].granted);
        assert_eq!(fake.count(), 1);
    }
    #[tokio::test]
    // HOST-F-31 (part): checks that a withdrawn call grant fails the call `not_granted` while another call of the mod works; not a call whose provider is not linked, which a sibling checks.
    // HOST-F-35 (part): checks that a call grant and a subscribe grant are withdrawn and given back; not enable, disable or remove, which siblings check.
    // HOST-F-36 (part): checks a call grant; not the storage grant, which a sibling checks.
    async fn ac7_s12a_call_and_subscription_grants_stop_and_resume_host_f_31_host_f_35_host_f_36() {
        let (_dir, host) = home(Fake::new(vec![approve()]));
        install(&host, &["shelf", "recs"]).await;
        call(&host, "shelf", "items.add", json!({"title":"Dune"})).await;
        let grants = host.get(&local("recs")).unwrap().grants;
        let call_grant = &grants
            .iter()
            .find(|g| matches!(g.grant, Grant::Call { .. }))
            .unwrap()
            .grant;
        let sub = &grants
            .iter()
            .find(|g| matches!(g.grant, Grant::Subscribe { .. }))
            .unwrap()
            .grant;
        host.revoke(&local("recs"), call_grant).unwrap();
        denied(&host, "recs", "api.suggest").await;
        assert_eq!(call(&host, "recs", "api.ping", Value::Null).await, "pong");
        host.grant(&local("recs"), call_grant).unwrap();
        assert_eq!(
            call(&host, "recs", "api.suggest", Value::Null).await,
            "Dune"
        );
        host.revoke(&local("recs"), sub).unwrap();
        call(&host, "shelf", "items.add", json!({"title":"X"})).await;
        assert_eq!(
            call(&host, "recs", "api.received", Value::Null).await,
            json!(["Dune"])
        );
        host.grant(&local("recs"), sub).unwrap();
        call(&host, "shelf", "items.add", json!({"title":"Y"})).await;
        assert_eq!(
            call(&host, "recs", "api.received", Value::Null).await,
            json!(["Dune", "Y"])
        );
        for result in [
            host.grant(&local("shelf"), call_grant),
            host.revoke(&local("shelf"), sub),
        ] {
            assert_eq!(result.unwrap_err().code(), "not_declared");
        }
    }
    #[tokio::test]
    // HOST-F-31 (part): checks that a call whose provider was removed fails `not_granted`; not a grant that was withdrawn, which a sibling checks.
    // HOST-F-35 (part): checks remove with the data kept and with the data deleted; not enable, disable or the grants, which siblings check.
    async fn ac9_s12a_remove_keeps_or_deletes_state_and_unbinds_links_host_f_31_host_f_35() {
        let (_dir, host) = home(Fake::new(vec![approve(), approve(), approve(), approve()]));
        install(&host, &["counter"]).await;
        call(&host, "counter", "api.add", Value::Null).await;
        host.remove(&local("counter"), false).unwrap();
        assert!(host.get(&local("counter")).is_none());
        assert!(catalog(host.home())["mods"].as_array().unwrap().is_empty());
        install(&host, &["counter"]).await;
        assert_eq!(call(&host, "counter", "api.get", Value::Null).await, 1);
        host.remove(&local("counter"), true).unwrap();
        install(&host, &["counter"]).await;
        assert_eq!(call(&host, "counter", "api.get", Value::Null).await, 0);
        install(&host, &["recs", "shelf"]).await;
        host.remove(&local("shelf"), false).unwrap();
        assert!(
            host.get(&local("recs"))
                .unwrap()
                .links
                .iter()
                .all(|l| l.provider.is_none())
        );
        denied(&host, "recs", "api.suggest").await;
    }
    #[tokio::test]
    #[ignore = "slow: S457 real watane subprocess and HTTP lifecycle"]
    async fn ac1_call_async_releases_host_after_delivery_and_errors() {
        let (_dir, host) = home(Fake::new(vec![approve()]));
        install(&host, &["shelf", "recs"]).await;
        call(&host, "shelf", "items.add", json!({"title":"Dune"})).await;
        assert_eq!(Arc::strong_count(&host), 1);
        assert_eq!(
            call(&host, "recs", "api.received", Value::Null).await,
            json!(["Dune"])
        );
        let error = host
            .call_async(
                Caller::Page,
                local("shelf"),
                "items.missing".into(),
                Value::Null,
            )
            .await
            .unwrap_err();
        assert_eq!(serde_json::to_value(error).unwrap()["code"], "no_function");
        assert_eq!(Arc::strong_count(&host), 1);
    }

    fn held_route() -> (
        axum::Router,
        tokio::sync::oneshot::Receiver<()>,
        tokio::sync::oneshot::Sender<()>,
    ) {
        let (entered_tx, entered_rx) = tokio::sync::oneshot::channel();
        let (release_tx, release_rx) = tokio::sync::oneshot::channel();
        let gates = Arc::new(tokio::sync::Mutex::new(Some((entered_tx, release_rx))));
        let extra = axum::Router::new().route(
            "/api/held",
            axum::routing::get(move || {
                let gates = Arc::clone(&gates);
                async move {
                    let (entered, release) = gates.lock().await.take().unwrap();
                    let _ = entered.send(());
                    let _ = release.await;
                    "done"
                }
            }),
        );
        (extra, entered_rx, release_tx)
    }

    async fn shutdown_after_request_release(delay: std::time::Duration) {
        let (_dir, host) = home(Fake::default().into());
        let (extra, entered, release) = held_route();
        let served = host.serve(0, extra).await.unwrap();
        let port = served.port;
        let request = tokio::spawn(async move {
            reqwest::get(format!("http://127.0.0.1:{port}/api/held"))
                .await
                .unwrap()
                .text()
                .await
                .unwrap()
        });
        entered.await.unwrap();
        let released = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = Arc::clone(&released);
        let releaser = tokio::spawn(async move {
            tokio::time::sleep(delay).await;
            flag.store(true, std::sync::atomic::Ordering::Release);
            release.send(()).unwrap();
        });
        tokio::time::timeout(std::time::Duration::from_secs(30), served.shutdown())
            .await
            .unwrap();
        assert!(
            released.load(std::sync::atomic::Ordering::Acquire),
            "shutdown returned before request release"
        );
        assert_eq!(Arc::strong_count(&host), 1);
        releaser.await.unwrap();
        assert_eq!(request.await.unwrap(), "done");
    }

    #[tokio::test]
    #[ignore = "slow: S457 real watane subprocess and HTTP lifecycle"]
    async fn ac3_shutdown_waits_for_request_release() {
        // Keep the boundary scheduling assertion in the timing test below.
        shutdown_after_request_release(std::time::Duration::from_millis(10)).await;
    }

    #[tokio::test]
    #[ignore = "timing: run on a quiescent machine; release between four- and five-second deadlines"]
    async fn ac3_shutdown_waits_for_release_between_listener_and_shutdown_deadlines() {
        shutdown_after_request_release(std::time::Duration::from_millis(4500)).await;
    }

    async fn shutdown_with_held_route_and_spin(bound: std::time::Duration) {
        let dir = tempfile::tempdir().unwrap();
        let host = Host::open(
            dir.path(),
            Mode::Home {
                app: Some(Fake::new(vec![approve()])),
            },
            Limits::default(),
        )
        .unwrap();
        install(&host, &["hog"]).await;
        let (extra, entered, release) = held_route();
        let served = host.serve(0, extra).await.unwrap();
        let port = served.port;
        let held = tokio::spawn(async move {
            reqwest::get(format!("http://127.0.0.1:{port}/api/held"))
                .await
                .unwrap()
                .text()
                .await
                .unwrap()
        });
        entered.await.unwrap();
        let spinner = tokio::spawn(async move {
            reqwest::Client::new()
                .post(format!("http://127.0.0.1:{port}/call"))
                .header("Host", format!("hog.localhost:{port}"))
                .header("Origin", format!("http://hog.localhost:{port}"))
                .json(&json!({"fn":"api.spin","args":null}))
                .send()
                .await
                .unwrap()
                .json::<Value>()
                .await
        });
        // Caller + Served + router owner + call worker + invocation chain.
        tokio::time::timeout(std::time::Duration::from_secs(30), async {
            while Arc::strong_count(&host) < 5 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let result = tokio::time::timeout(bound, served.shutdown()).await;
        // The person's disable ends the spinning call so the test leaves no live worker.
        host.disable(&LocalName::parse("hog").unwrap()).unwrap();
        let _ = release.send(());
        assert_eq!(held.await.unwrap(), "done");
        let _ = tokio::time::timeout(std::time::Duration::from_secs(5), spinner)
            .await
            .unwrap();
        assert!(
            result.is_ok(),
            "shutdown exceeded its bound with active requests"
        );
    }

    #[tokio::test]
    #[ignore = "slow: S457 real watane subprocess and HTTP lifecycle"]
    async fn ac3_shutdown_finishes_with_never_released_route_and_slow_call() {
        // Wide hang guard. Overlap both requests to keep default waits short.
        shutdown_with_held_route_and_spin(std::time::Duration::from_secs(30)).await;
    }

    #[tokio::test]
    #[ignore = "timing: run on a quiescent machine; five-second shutdown during a spinning call"]
    async fn ac3_shutdown_five_second_bound_with_never_released_route_and_slow_call() {
        shutdown_with_held_route_and_spin(std::time::Duration::from_millis(5500)).await;
    }

    async fn shutdown_with_open_events(bound: std::time::Duration) {
        let (_dir, host) = home(Fake::new(vec![approve()]));
        install(&host, &["shelf"]).await;
        let served = host.serve(0, axum::Router::new()).await.unwrap();
        let response = reqwest::Client::new()
            .get(format!("http://127.0.0.1:{}/events", served.port))
            .header("Host", format!("shelf.localhost:{}", served.port))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        tokio::time::timeout(bound, served.shutdown())
            .await
            .unwrap();
        assert_eq!(Arc::strong_count(&host), 1);
        response.text().await.unwrap();
    }

    #[tokio::test]
    #[ignore = "slow: S457 real watane subprocess and HTTP lifecycle"]
    async fn ac3_shutdown_closes_open_events_and_releases_host() {
        shutdown_with_open_events(std::time::Duration::from_secs(30)).await;
    }

    #[tokio::test]
    #[ignore = "timing: run on a quiescent machine; idle events shutdown returns promptly"]
    async fn ac3_shutdown_open_events_returns_at_once() {
        shutdown_with_open_events(std::time::Duration::from_secs(1)).await;
    }
    #[tokio::test]
    // HOST-F-35 (part): checks disable and enable; not remove or the grants, which siblings check.
    // HOST-F-37 (part): checks the mod list, the enabled flag, the link and the provider state after a restart; not grants, which a sibling checks.
    async fn ac10_s12a_disable_enable_and_restart_host_f_35_host_f_37() {
        let fake = Fake::new(vec![approve()]);
        let (dir, mut host) = home(Arc::clone(&fake));
        install(&host, &["shelf", "recs"]).await;
        call(&host, "shelf", "items.add", json!({"title":"Dune"})).await;
        for enabled in [false, true] {
            if enabled {
                host.enable(&local("shelf")).unwrap();
            } else {
                host.disable(&local("shelf")).unwrap();
            }
            drop(host);
            host = Host::open(
                dir.path(),
                Mode::Home {
                    app: Some(Arc::<Fake>::clone(&fake)),
                },
                Limits::default(),
            )
            .unwrap();
            assert_eq!(host.get(&local("shelf")).unwrap().enabled, enabled);
            assert_eq!(
                host.mods()
                    .iter()
                    .map(|m| m.local.to_string())
                    .collect::<Vec<_>>(),
                ["recs", "shelf"]
            );
            let served = host.serve(0, axum::Router::new()).await.unwrap();
            let client = reqwest::Client::new();
            let url = format!("http://127.0.0.1:{}", served.port);
            let header = format!("shelf.localhost:{}", served.port);
            let r = client
                .post(format!("{url}/call"))
                .header("Host", &header)
                .header("Origin", format!("http://{header}"))
                .json(&json!({"fn":"items.all","args":null}))
                .send()
                .await
                .unwrap();
            assert_eq!(r.status(), if enabled { 200 } else { 409 });
            if !enabled {
                assert_eq!(
                    r.json::<Value>().await.unwrap()["error"]["code"],
                    "disabled"
                );
            }
            assert_eq!(
                client
                    .get(format!("{url}/"))
                    .header("Host", header)
                    .send()
                    .await
                    .unwrap()
                    .status(),
                if enabled { 200 } else { 404 }
            );
            if enabled {
                assert_eq!(
                    call(&host, "recs", "api.suggest", Value::Null).await,
                    "Dune"
                );
            } else {
                denied(&host, "recs", "api.suggest").await;
            }
            served.shutdown().await;
        }
    }
    #[tokio::test]
    // HOST-F-38 (part): checks the Origin refusal, the 404 on a mod origin and the body limit of extra routes; not the Host refusal, which a sibling checks.
    async fn ac11_s12a_extra_routes_have_guards_and_their_own_body_limit_host_f_38() {
        use axum::Router;
        use axum::extract::DefaultBodyLimit;
        use axum::routing::{get, post};
        let (_dir, host) = home(Fake::default().into());
        let extra = Router::new()
            .route("/api/hello", get(|| async { "hello" }))
            .route(
                "/api/upload",
                post(|bytes: axum::body::Bytes| async move { bytes.len().to_string() }),
            )
            .layer(DefaultBodyLimit::max(8 << 20));
        let served = host.serve(0, extra).await.unwrap();
        let client = reqwest::Client::new();
        let url = format!("http://127.0.0.1:{}", served.port);
        assert_eq!(
            client
                .get(format!("{url}/api/hello"))
                .send()
                .await
                .unwrap()
                .text()
                .await
                .unwrap(),
            "hello"
        );
        assert_eq!(
            client
                .get(format!("{url}/api/hello"))
                .header("Origin", "null")
                .send()
                .await
                .unwrap()
                .status(),
            403
        );
        assert_eq!(
            client
                .get(format!("{url}/api/hello"))
                .header("Host", format!("counter.localhost:{}", served.port))
                .send()
                .await
                .unwrap()
                .status(),
            404
        );
        assert_eq!(
            client
                .post(format!("{url}/api/upload"))
                .body(vec![b'x'; 3 << 20])
                .send()
                .await
                .unwrap()
                .text()
                .await
                .unwrap(),
            "3145728"
        );
        served.shutdown().await;
    }
    #[tokio::test]
    #[ignore = "slow: S457 real watane subprocess and HTTP lifecycle"]
    async fn ac4_s12a_stale_plan_never_asks_or_overwrites_catalog() {
        let fake = Fake::new(vec![approve()]);
        let (_dir, host) = home(Arc::clone(&fake));
        let pending = plan(&host, &["counter"]);
        install(&host, &["shelf"]).await;
        assert_eq!(
            host.install(pending, Requester::App)
                .await
                .unwrap_err()
                .code(),
            "stale_plan"
        );
        assert_eq!(fake.count(), 1);
        assert!(host.get(&local("counter")).is_none());
        assert!(host.get(&local("shelf")).is_some());
        assert_eq!(
            fs::read_dir(host.home().join("staging")).unwrap().count(),
            0
        );
    }

    #[tokio::test]
    async fn ac5_s12a_api_plan_and_mods_are_read_only() {
        let fake = Fake::new(vec![]);
        let (_dir, host) = home(Arc::clone(&fake));
        let served = host.serve(0, axum::Router::new()).await.unwrap();
        let client = reqwest::Client::new();
        let url = format!("http://127.0.0.1:{}", served.port);
        let response = client
            .post(format!("{url}/api/plan"))
            .json(&json!({"folders":[fixture("recs"),fixture("shelf")]}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        assert_eq!(response.json::<Value>().await.unwrap(), expected_plan());
        assert_eq!(
            client
                .get(format!("{url}/api/mods"))
                .send()
                .await
                .unwrap()
                .json::<Value>()
                .await
                .unwrap(),
            json!({"mods":[]})
        );
        assert_eq!(
            client
                .get(format!("{url}/api/status"))
                .send()
                .await
                .unwrap()
                .json::<Value>()
                .await
                .unwrap()["app"],
            true
        );
        assert_eq!(fake.count(), 0);
        assert_eq!(
            fs::read_dir(host.home().join("staging")).unwrap().count(),
            0
        );
        assert_eq!(
            fs::read_dir(crate::active_mods(host.home()))
                .unwrap()
                .count(),
            0
        );
        served.shutdown().await;
    }

    #[tokio::test]
    // HOST-F-39 (part): checks the version, publisher, grants, links, a null origin and release, and the enabled flag of an enabled and a disabled mod; not a non-null origin or release.
    async fn ac13_s12a_mods_report_version_publisher_grants_links_origin_and_enabled_host_f_39() {
        let (_dir, host) = home(Fake::new(vec![approve()]));
        install(&host, &["shelf", "recs"]).await;
        host.disable(&local("shelf")).unwrap();
        let served = host.serve(0, axum::Router::new()).await.unwrap();
        let value = reqwest::get(format!("http://127.0.0.1:{}/api/mods", served.port))
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap();
        served.shutdown().await;
        let mods = value["mods"].as_array().unwrap();
        assert_eq!(mods.len(), 2);
        let (recs, shelf) = (&mods[0], &mods[1]);
        assert_eq!(
            (recs["local"].as_str(), shelf["local"].as_str()),
            (Some("recs"), Some("shelf"))
        );
        assert_eq!(recs["version"], "0.1.0");
        assert_eq!(recs["publisher"], Value::Null);
        assert_eq!(recs["origin"], Value::Null);
        assert_eq!(recs["release"], Value::Null);
        assert_eq!(recs["enabled"], true);
        assert_eq!(shelf["enabled"], false);
        assert_eq!(
            recs["grants"],
            json!([
                {"grant":{"kind":"storage"},"granted":true},
                {"grant":{"kind":"call","interface":"mods:shelf/items@0.1.0","provider":{"slug":"shelf","publisher":null}},"granted":true},
                {"grant":{"kind":"subscribe","interface":"mods:shelf/events@0.1.0","provider":{"slug":"shelf","publisher":null}},"granted":true}
            ])
        );
        assert_eq!(
            recs["links"],
            json!([
                {"kind":"call","interface":"mods:shelf/items@0.1.0","provider":"shelf","provider_interface":"mods:shelf/items@0.1.0"},
                {"kind":"subscribe","interface":"mods:shelf/events@0.1.0","provider":"shelf","provider_interface":"mods:shelf/events@0.1.0"}
            ])
        );
    }

    #[tokio::test]
    // HOST-F-17 (part): checks that a participant host issues a token in its process for a toolset and a handle; not the token of a preview, which siblings check.
    async fn ac12_s12a_toolsets_and_live_tokens_are_manageable_without_secrets_host_f_17() {
        use watane_host::{Handle, ToolsetName};
        let (dir, mut host) = home(Fake::default().into());
        let t = ToolsetName::parse("t").unwrap();
        host.set_toolset(&t, vec!["counter:api".into()]).unwrap();
        drop(host);
        host = Host::open(dir.path(), Mode::Home { app: None }, Limits::default()).unwrap();
        assert_eq!(
            serde_json::to_value(host.toolsets()).unwrap(),
            json!({"t":["counter:api"]})
        );
        let token = host
            .issue_token(&t, &Handle::parse("alice").unwrap())
            .unwrap();
        let v = serde_json::to_value(host.tokens()).unwrap();
        assert_eq!(v, json!([{"id":token.id(),"toolset":"t","handle":"alice"}]));
        assert!(!v.to_string().contains(token.as_str()));
        assert!(host.end_token(&token.id()));
        assert!(host.tokens().is_empty());
        let served = host.serve(0, axum::Router::new()).await.unwrap();
        let r = reqwest::Client::new()
            .post(format!("http://127.0.0.1:{}/mcp/t", served.port))
            .bearer_auth(token.as_str())
            .json(&json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 401);
        host.remove_toolset(&t).unwrap();
        assert!(host.toolsets().is_empty());
        assert_eq!(host.remove_toolset(&t).unwrap_err().code(), "no_toolset");
        served.shutdown().await;
    }
}

#[tokio::test]
#[should_panic(expected = "Overlapping method route")]
async fn ac11_s12a_extra_router_cannot_replace_builtin_api() {
    let dir = tempfile::tempdir().unwrap();
    let host = Host::open(dir.path(), watane_host::Mode::Preview, Limits::default()).unwrap();
    let extra =
        axum::Router::new().route("/api/install", axum::routing::post(|| async { "bypass" }));
    let _ = host.serve(0, extra).await;
}
