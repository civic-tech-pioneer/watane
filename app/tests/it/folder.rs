//! P16 app consent and bound folder lifecycle (app TECHNICAL 6.3, host 4.4).
#![allow(clippy::unwrap_used, reason = "tests may panic")]
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;
use watane_host::watane_pkg::Grant;
use watane_host::{
    Answer, Confirm, Host, InstallRequest, Limits, LocalName, Mode, Requester, Source,
};

struct Approve;
impl Confirm for Approve {
    fn install(&self, request: InstallRequest) -> Pin<Box<dyn Future<Output = Answer> + Send>> {
        Box::pin(async move {
            Answer::Approve {
                digest: request.digest,
                withhold: vec![],
            }
        })
    }
}
fn local() -> LocalName {
    LocalName::parse("folder-holder").unwrap()
}
fn setup() -> (tempfile::TempDir, Arc<Host>) {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(
        home.path(),
        Mode::Home {
            app: Some(Arc::new(Approve)),
        },
        Limits::default(),
    )
    .unwrap();
    install(&host);
    (home, host)
}
fn install(host: &Arc<Host>) {
    let source =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../host/tests/fixtures/mods/folder-holder");
    let plan = host.plan(vec![Source::Folder(source)]).unwrap();
    tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(host.install(plan, Requester::App))
        .unwrap();
}
fn consent_dom() {
    let result = std::process::Command::new("node")
        .args(["tests/support/consent_dom.mjs", "p16"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}
#[test]
// APP-F-88 (part): checks that one consent view names both mods, the provider binding and each grant,
// and withholding a required grant names affected mods while an optional one adds no warning;
// not the real host plan or the completed install.
fn s404_whole_plan_dom_app_f_88() {
    let result = std::process::Command::new("node")
        .args(["tests/support/consent_dom.mjs", "s404"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}
#[test]
fn folder_line_new_unchecked() {
    consent_dom();
}
#[test]
fn s524_object_method_warning_dom() {
    let result = std::process::Command::new("node")
        .args(["tests/support/consent_dom.mjs", "s524"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}
#[test]
fn folder_update_keeps_binding() {
    let (_home, host) = setup();
    let before = host.get(&local()).unwrap().picked_folder.unwrap();
    std::fs::write(before.join("kept"), b"yes").unwrap();
    install(&host);
    assert_eq!(host.get(&local()).unwrap().picked_folder.unwrap(), before);
    assert_eq!(std::fs::read(before.join("kept")).unwrap(), b"yes");
}
#[test]
fn folder_detail_path_and_keep_words() {
    let (_home, host) = setup();
    let path = host.get(&local()).unwrap().picked_folder.unwrap();
    host.revoke(&local(), &Grant::PickedFolder).unwrap();
    assert_eq!(host.get(&local()).unwrap().picked_folder.unwrap(), path);
    consent_dom();
    let result = std::process::Command::new("node")
        .args(["tests/support/manager_dom.mjs", "p16-folder"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}
#[test]
fn folder_give_reattaches() {
    let (_home, host) = setup();
    let path = host.get(&local()).unwrap().picked_folder.unwrap();
    std::fs::write(path.join("kept"), b"yes").unwrap();
    host.revoke(&local(), &Grant::PickedFolder).unwrap();
    host.grant_folder(&local()).unwrap();
    assert_eq!(host.get(&local()).unwrap().picked_folder.unwrap(), path);
    assert_eq!(std::fs::read(path.join("kept")).unwrap(), b"yes");
}
