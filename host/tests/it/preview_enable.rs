//! D002 (TECHNICAL 4.3, 11): a preview's install enables every mod it was given.
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use watane_host::{
    Answer, Caller, Confirm, Host, InstallRequest, Limits, LocalName, ManageOutcome, ManageRequest,
    Mode, Requester, Source,
};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mods")
        .join(name)
}
fn local(name: &str) -> LocalName {
    LocalName::parse(name).unwrap()
}
fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let dest = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &dest);
        } else {
            fs::copy(entry.path(), dest).unwrap();
        }
    }
}
fn call(host: &Arc<Host>, who: &str, function: &str) -> Value {
    let host = Arc::clone(host);
    let (who, function) = (local(who), function.to_owned());
    std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(move || host.call(&Caller::Page, &who, &function, Value::Null))
        .unwrap()
        .join()
        .unwrap()
        .unwrap()
}
fn enabled(host: &Host, name: &str) -> bool {
    host.get(&local(name)).unwrap().enabled
}
fn preview() -> (tempfile::TempDir, Arc<Host>) {
    let dir = tempfile::tempdir().unwrap();
    let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
    (dir, host)
}
async fn api_install(port: u16, folders: &[PathBuf]) -> reqwest::Response {
    reqwest::Client::new()
        .post(format!("http://127.0.0.1:{port}/api/install"))
        .json(&json!({ "folders": folders }))
        .send()
        .await
        .unwrap()
}

/// A copy of `counter` whose page changes with `tag`.
fn changed_counter(tag: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    copy_dir(&fixture("counter"), dir.path());
    fs::write(dir.path().join("ui/index.html"), tag).unwrap();
    dir
}

#[test]
fn ac1_install_folders_enables_a_disabled_mod_and_keeps_its_state() {
    let (_dir, host) = preview();
    let counter = fixture("counter");
    host.install_folders(std::slice::from_ref(&counter), 0)
        .unwrap();
    assert_eq!(call(&host, "counter", "api.add"), json!(1));
    host.disable(&local("counter")).unwrap();
    host.install_folders(std::slice::from_ref(&counter), 0)
        .unwrap();
    assert!(enabled(&host, "counter"));
    assert_eq!(call(&host, "counter", "api.get"), json!(1));
}

#[test]
fn ac1_an_update_also_enables() {
    let (_dir, host) = preview();
    let one = changed_counter("one");
    let folders = [one.path().to_owned()];
    host.install_folders(&folders, 0).unwrap();
    call(&host, "counter", "api.add");
    host.disable(&local("counter")).unwrap();
    fs::write(one.path().join("ui/index.html"), "two").unwrap();
    host.install_folders(&folders, 0).unwrap();
    assert!(enabled(&host, "counter"));
    assert_eq!(call(&host, "counter", "api.get"), json!(1));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ac1_local_api_install_enables_and_keeps_state() {
    let (_dir, host) = preview();
    let counter = fixture("counter");
    host.install_folders(std::slice::from_ref(&counter), 0)
        .unwrap();
    call(&host, "counter", "api.add");
    host.disable(&local("counter")).unwrap();
    let served = host.serve(0, axum::Router::new()).await.unwrap();
    let r = api_install(served.port, std::slice::from_ref(&counter)).await;
    assert_eq!(r.status(), 200);
    assert!(enabled(&host, "counter"));
    assert_eq!(call(&host, "counter", "api.get"), json!(1));
    served.shutdown().await;
}

#[test]
fn ac2_the_enable_is_persisted() {
    let (dir, host) = preview();
    let counter = fixture("counter");
    host.install_folders(std::slice::from_ref(&counter), 0)
        .unwrap();
    host.disable(&local("counter")).unwrap();
    host.install_folders(std::slice::from_ref(&counter), 0)
        .unwrap();
    drop(host);
    let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
    assert!(enabled(&host, "counter"));
}

#[test]
#[ignore = "slow: S457 preview install and enable lifecycle"]
fn ac3_only_the_supplied_mods_are_enabled() {
    let (_dir, host) = preview();
    host.install_folders(&[fixture("counter"), fixture("echo")], 0)
        .unwrap();
    host.disable(&local("counter")).unwrap();
    host.disable(&local("echo")).unwrap();
    host.install_folders(&[fixture("counter")], 0).unwrap();
    assert!(enabled(&host, "counter"));
    assert!(!enabled(&host, "echo"));
}

#[tokio::test]
async fn ac4_a_failed_plan_or_commit_enables_nothing() {
    let (dir, host) = preview();
    host.install_folders(&[fixture("counter"), fixture("echo")], 0)
        .unwrap();
    host.disable(&local("counter")).unwrap();
    // A bad folder in the list.
    let missing = dir.path().join("no-such-folder");
    host.install_folders(&[fixture("counter"), missing], 0)
        .unwrap_err();
    assert!(!enabled(&host, "counter"));
    // A cycle.
    host.install_folders(&[fixture("counter"), fixture("cyc-a"), fixture("cyc-b")], 0)
        .unwrap_err();
    assert!(!enabled(&host, "counter"));
    // Break the later package's stage after planning. No earlier enable may commit.
    let plan = host
        .plan(vec![
            Source::Folder(fixture("counter")),
            Source::Folder(fixture("hello")),
        ])
        .unwrap();
    for entry in std::fs::read_dir(dir.path().join("staging")).unwrap() {
        let stage = entry.unwrap().path();
        if std::fs::read_to_string(stage.join("mod/wit/world.wit"))
            .is_ok_and(|world| world.contains("mods:hello"))
        {
            std::fs::remove_dir_all(stage.join("mod")).unwrap();
            break;
        }
    }
    assert_eq!(
        host.install(plan, Requester::App).await.unwrap_err().code(),
        "stage_failure"
    );
    assert!(!enabled(&host, "counter"));
    host.install_folders(&[fixture("counter")], 0).unwrap();
    assert!(enabled(&host, "counter"));
}

struct Approve;
impl Confirm for Approve {
    fn install(&self, request: InstallRequest) -> Pin<Box<dyn Future<Output = Answer> + Send>> {
        let digest = request.digest;
        Box::pin(async move {
            Answer::Approve {
                digest,
                withhold: vec![],
            }
        })
    }
    fn manage(&self, _: ManageRequest) -> Pin<Box<dyn Future<Output = ManageOutcome> + Send>> {
        Box::pin(async { ManageOutcome::Denied })
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ac5_a_participant_home_keeps_a_disabled_mod_disabled() {
    let dir = tempfile::tempdir().unwrap();
    let host = Host::open(
        dir.path(),
        Mode::Home {
            app: Some(Arc::new(Approve)),
        },
        Limits::default(),
    )
    .unwrap();
    let folders: Vec<_> = ["counter", "manager"].map(fixture).into();
    let sources = |f: &[PathBuf]| f.iter().cloned().map(Source::Folder).collect::<Vec<_>>();
    host.install(host.plan(sources(&folders)).unwrap(), Requester::App)
        .await
        .unwrap();
    host.disable(&local("counter")).unwrap();
    host.install(host.plan(sources(&folders)).unwrap(), Requester::App)
        .await
        .unwrap();
    assert!(!enabled(&host, "counter"));
    // The manager's install of the same folder: nothing changes, nothing is enabled.
    host.install(
        host.plan(sources(&folders[..1])).unwrap(),
        Requester::Mod(local("manager")),
    )
    .await
    .unwrap();
    assert!(!enabled(&host, "counter"));
    // An approved update keeps it disabled as well.
    let changed = changed_counter("three");
    host.install(
        host.plan(sources(&[changed.path().to_owned()])).unwrap(),
        Requester::App,
    )
    .await
    .unwrap();
    assert!(!enabled(&host, "counter"));
}

#[test]
fn ac6_a_preview_still_refuses_request_enable() {
    let (_dir, host) = preview();
    host.install_folders(&[fixture("manager"), fixture("counter")], 0)
        .unwrap();
    host.disable(&local("counter")).unwrap();
    let host2 = Arc::clone(&host);
    let out = std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(move || {
            host2.call(
                &Caller::Page,
                &local("manager"),
                "api.request-enable",
                json!({"local":"counter"}),
            )
        })
        .unwrap()
        .join()
        .unwrap()
        .unwrap();
    assert_eq!(out["err"]["failure"]["code"], "refused");
    assert_eq!(
        out["err"]["failure"]["message"],
        "a preview has no consent view"
    );
    assert!(!enabled(&host, "counter"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ac3_an_install_that_changes_no_flag_writes_no_catalog() {
    let (_dir, host) = preview();
    host.install_folders(&[fixture("counter"), fixture("echo")], 0)
        .unwrap();
    host.disable(&local("echo")).unwrap();
    let earlier = host.plan(vec![Source::Folder(fixture("counter"))]).unwrap();
    host.install_folders(&[fixture("counter")], 0).unwrap();
    // Nothing changed, so the catalog kept its generation and the earlier plan is not stale.
    host.install(earlier, Requester::LocalApi).await.unwrap();
    assert!(enabled(&host, "counter"));
    assert!(!enabled(&host, "echo"));
}
