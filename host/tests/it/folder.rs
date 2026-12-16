//! P16 two-fixture contract and folder lifecycle (TECHNICAL 6.13).
#![allow(clippy::unwrap_used, reason = "tests may panic")]
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use watane_host::watane_pkg::Grant;
use watane_host::{
    Answer, Caller, Confirm, Host, InstallRequest, Limits, LocalName, Mode, Requester, Source,
};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mods")
        .join(name)
}
fn local(name: &str) -> LocalName {
    LocalName::parse(name).unwrap()
}
struct App;
impl Confirm for App {
    fn install(&self, request: InstallRequest) -> Pin<Box<dyn Future<Output = Answer> + Send>> {
        let digest = request.digest;
        Box::pin(async move {
            Answer::Approve {
                digest,
                withhold: vec![(local("folder-bystander"), Grant::PickedFolder)],
            }
        })
    }
}
fn install(host: &Arc<Host>, names: &[&str]) {
    let plan = host
        .plan(names.iter().map(|n| Source::Folder(fixture(n))).collect())
        .unwrap();
    tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(host.install(plan, Requester::App))
        .unwrap();
}
fn call(
    host: &Arc<Host>,
    name: &str,
    function: &str,
    args: Value,
) -> Result<Value, watane_host::CallCode> {
    let host = Arc::clone(host);
    let name = local(name);
    let function = function.to_owned();
    std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(move || {
            host.call(&Caller::Page, &name, &function, args)
                .map_err(|e| e.code)
        })
        .unwrap()
        .join()
        .unwrap()
        .map(|v| match v {
            Value::String(s) => serde_json::from_str(&s).unwrap(),
            other => other,
        })
}

#[test]
fn p16_folder_two_fixture_contract() {
    let dir = tempfile::tempdir().unwrap();
    let host = Host::open(
        dir.path(),
        Mode::Home {
            app: Some(Arc::new(App)),
        },
        Limits::default(),
    )
    .unwrap();
    install(&host, &["folder-holder", "folder-bystander"]);
    let holder = host.get(&local("folder-holder")).unwrap();
    let path = holder.picked_folder.unwrap();
    let installed: Value =
        serde_json::from_slice(&std::fs::read(crate::active_catalog(dir.path())).unwrap()).unwrap();
    let row = installed["mods"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["local"] == "folder-holder")
        .unwrap();
    let binding = &row["folder_binding"];
    assert_eq!(binding["name"].as_str().unwrap().len(), 32);
    assert!(binding["device"].is_u64() && binding["inode"].is_u64());
    assert!(row.get("picked_folder").is_none());
    assert!(binding.get("path").is_none());
    assert!(path.starts_with(dir.path().canonicalize().unwrap().join("folders")));
    assert!(path.is_dir());
    assert_eq!(std::fs::read_dir(&path).unwrap().count(), 0);
    assert_eq!(
        call(
            &host,
            "folder-holder",
            "api.write",
            json!({"path":"note", "bytes":[1,2,3]})
        )
        .unwrap(),
        json!({"ok":null})
    );
    assert_eq!(std::fs::read(path.join("note")).unwrap(), [1, 2, 3]);
    assert_eq!(
        call(&host, "folder-holder", "api.read", json!({"path":"note"})).unwrap(),
        json!({"ok":[1,2,3]})
    );
    assert_eq!(
        call(
            &host,
            "folder-bystander",
            "api.read",
            json!({"path":"note"})
        )
        .unwrap_err(),
        watane_host::CallCode::NotGranted
    );
    assert!(
        host.get(&local("folder-bystander"))
            .unwrap()
            .picked_folder
            .is_none()
    );
}

#[test]
fn s494_picked_folder_v2_links_and_checks_grant() {
    let dir = tempfile::tempdir().unwrap();
    let host = Host::open(
        dir.path(),
        Mode::Home {
            app: Some(Arc::new(App)),
        },
        Limits::default(),
    )
    .unwrap();
    install(&host, &["folder-holder-v2"]);
    assert_eq!(
        call(
            &host,
            "folder-holder-v2",
            "api.write",
            json!({"path":"note", "bytes":[4,5,6]}),
        )
        .unwrap(),
        json!({"ok":null})
    );
    assert_eq!(
        call(
            &host,
            "folder-holder-v2",
            "api.read",
            json!({"path":"note"})
        )
        .unwrap(),
        json!({"ok":[4,5,6]})
    );
    assert_eq!(
        call(&host, "folder-holder-v2", "api.list", json!({"path":""})).unwrap(),
        json!({"ok":["note"]})
    );
    host.revoke(&local("folder-holder-v2"), &Grant::PickedFolder)
        .unwrap();
    assert_eq!(
        call(
            &host,
            "folder-holder-v2",
            "api.read",
            json!({"path":"note"})
        )
        .unwrap_err(),
        watane_host::CallCode::NotGranted
    );
}

#[test]
fn folder_no_supplied_path() {
    let dir = tempfile::tempdir().unwrap();
    let host = Host::open(
        dir.path(),
        Mode::Home {
            app: Some(Arc::new(App)),
        },
        Limits::default(),
    )
    .unwrap();
    install(&host, &["folder-bystander"]);
    let local = local("folder-bystander");
    assert!(matches!(
        host.grant(&local, &Grant::PickedFolder),
        Err(watane_host::HostError::BadRequest(_))
    ));
    assert!(host.get(&local).unwrap().picked_folder.is_none());
    assert_eq!(
        std::fs::read_dir(dir.path().join("folders"))
            .unwrap()
            .count(),
        0
    );
}

#[test]
fn grant_folder_twice_is_bad_request() {
    let dir = tempfile::tempdir().unwrap();
    let host = Host::open(
        dir.path(),
        Mode::Home {
            app: Some(Arc::new(App)),
        },
        Limits::default(),
    )
    .unwrap();
    install(&host, &["folder-holder"]);
    let local = local("folder-holder");
    let folder = host.get(&local).unwrap().picked_folder.unwrap();
    assert_eq!(
        folder.parent(),
        Some(dir.path().canonicalize().unwrap().join("folders").as_path())
    );
    assert_eq!(
        std::fs::read_dir(folder.parent().unwrap()).unwrap().count(),
        1
    );
    assert!(matches!(
        host.grant_folder(&local),
        Err(watane_host::HostError::BadRequest(_))
    ));
    assert_eq!(
        std::fs::read_dir(folder.parent().unwrap()).unwrap().count(),
        1
    );
}

#[test]
fn folder_withdraw_keep_return_and_delete() {
    let dir = tempfile::tempdir().unwrap();
    let host = Host::open(
        dir.path(),
        Mode::Home {
            app: Some(Arc::new(App)),
        },
        Limits::default(),
    )
    .unwrap();
    install(&host, &["folder-holder"]);
    let first = host
        .get(&local("folder-holder"))
        .unwrap()
        .picked_folder
        .unwrap();
    assert_eq!(
        call(
            &host,
            "folder-holder",
            "api.write",
            json!({"path":"note", "bytes":[7]})
        )
        .unwrap(),
        json!({"ok":null})
    );
    host.revoke(&local("folder-holder"), &Grant::PickedFolder)
        .unwrap();
    assert_eq!(
        call(&host, "folder-holder", "api.read", json!({"path":"note"})).unwrap_err(),
        watane_host::CallCode::NotGranted
    );
    assert_eq!(std::fs::read(first.join("note")).unwrap(), [7]);
    host.grant_folder(&local("folder-holder")).unwrap();
    assert_eq!(
        call(&host, "folder-holder", "api.read", json!({"path":"note"})).unwrap(),
        json!({"ok":[7]})
    );
    host.remove(&local("folder-holder"), false).unwrap();
    assert!(first.exists());
    let installed: Value =
        serde_json::from_slice(&std::fs::read(crate::active_catalog(dir.path())).unwrap()).unwrap();
    assert_eq!(
        installed["kept_folders"]["local/folder-holder"]["name"],
        first.file_name().unwrap().to_string_lossy().as_ref()
    );
    install(&host, &["folder-holder"]);
    assert_eq!(
        host.get(&local("folder-holder"))
            .unwrap()
            .picked_folder
            .unwrap(),
        first
    );
    host.remove(&local("folder-holder"), true).unwrap();
    assert!(!first.exists());
}

#[test]
fn failed_delete_becomes_inaccessible_orphan_and_does_not_block_open() {
    let dir = tempfile::tempdir().unwrap();
    let host = Host::open(
        dir.path(),
        Mode::Home {
            app: Some(Arc::new(App)),
        },
        Limits::default(),
    )
    .unwrap();
    install(&host, &["folder-holder"]);
    let path = host
        .get(&local("folder-holder"))
        .unwrap()
        .picked_folder
        .unwrap();
    let mut deep = path.clone();
    for i in 0..33 {
        deep.push(format!("d{i}"));
        std::fs::create_dir(&deep).unwrap();
    }
    assert!(host.remove(&local("folder-holder"), true).is_err());
    assert!(host.get(&local("folder-holder")).is_none());
    assert!(path.exists());
    let installed: Value =
        serde_json::from_slice(&std::fs::read(crate::active_catalog(dir.path())).unwrap()).unwrap();
    let orphan = &installed["orphan_folders"][0];
    assert_eq!(orphan["identity"], "local/folder-holder");
    assert_eq!(
        orphan["binding"]["name"],
        path.file_name().unwrap().to_string_lossy().as_ref()
    );
    assert!(orphan.get("path").is_none());
    drop(host);
    let reopened = Host::open(
        dir.path(),
        Mode::Home {
            app: Some(Arc::new(App)),
        },
        Limits::default(),
    )
    .unwrap();
    assert!(reopened.mods().is_empty());
}

#[test]
fn folder_manager_withdraw_keeps_files_and_cannot_request_grant() {
    let dir = tempfile::tempdir().unwrap();
    let host = Host::open(
        dir.path(),
        Mode::Home {
            app: Some(Arc::new(App)),
        },
        Limits::default(),
    )
    .unwrap();
    install(&host, &["manager", "folder-holder"]);
    let path = host
        .get(&local("folder-holder"))
        .unwrap()
        .picked_folder
        .unwrap();
    assert_eq!(
        call(
            &host,
            "folder-holder",
            "api.write",
            json!({"path":"note", "bytes":[9]})
        )
        .unwrap(),
        json!({"ok":null})
    );
    let withdrawn = call(
        &host,
        "manager",
        "api.withdraw",
        json!({"local":"folder-holder", "grant":"picked-folder"}),
    )
    .unwrap();
    assert_eq!(withdrawn, json!({"ok":null}));
    assert_eq!(std::fs::read(path.join("note")).unwrap(), [9]);
    assert_eq!(
        call(&host, "folder-holder", "api.read", json!({"path":"note"})).unwrap_err(),
        watane_host::CallCode::NotGranted
    );
    let refused = call(
        &host,
        "manager",
        "api.request-grant",
        json!({"local":"folder-holder", "grant":"picked-folder"}),
    );
    assert!(matches!(refused, Ok(Value::Object(_))));
    assert_eq!(refused.unwrap()["err"]["failure"]["code"], "not_declared");
}
