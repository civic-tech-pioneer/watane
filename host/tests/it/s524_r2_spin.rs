//! A 0.2.0 guest's CPU loop ends when the participant disables its mod.

use serde_json::json;
use std::path::Path;
use std::sync::{Arc, mpsc};
use std::time::Duration;
use watane_host::{Caller, Host, Limits, LocalName, Mode};

#[derive(Clone, Copy)]
enum Stop {
    Disable,
    Remove,
    Update,
}

async fn spinning_call_ends_on(stop: Stop, reenable: bool) {
    let home = tempfile::tempdir().expect("temporary home");
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).expect("open host");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods/adv-s524-spin");
    host.install_folders(&[fixture], 0)
        .expect("install fixture");
    let local = LocalName::parse("adv-s524-spin").expect("spin local name");
    let calling = Arc::clone(&host);
    let spun = local.clone();
    let call = tokio::spawn(async move {
        calling
            .call_async(Caller::Page, spun, "api.spin".into(), json!(null))
            .await
    });
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!call.is_finished(), "spin returned before disable");
    if reenable {
        host.enable(&local).expect("re-enable an enabled mod");
    }
    let (done, finished) = mpsc::channel();
    let disabling = Arc::clone(&host);
    std::thread::spawn(move || {
        let result = match stop {
            Stop::Disable => disabling.disable(&local),
            Stop::Remove => disabling.remove(&local, false),
            Stop::Update => {
                let updated = tempfile::tempdir().expect("update fixture directory");
                let source =
                    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods/adv-s524-spin");
                std::fs::create_dir_all(updated.path().join("wit")).expect("update WIT directory");
                for file in ["mod.toml", "logic.wasm", "wit/world.wit"] {
                    std::fs::copy(source.join(file), updated.path().join(file))
                        .expect("copy update fixture");
                }
                std::fs::create_dir_all(updated.path().join("ui")).expect("update UI directory");
                std::fs::write(
                    updated.path().join("ui/index.html"),
                    "<!doctype html><title>spin</title>",
                )
                .expect("update UI entry");
                std::fs::write(updated.path().join("ui/app.js"), "// update")
                    .expect("update package bytes");
                disabling
                    .install_folders(&[updated.path().to_path_buf()], 0)
                    .map(|_| ())
            }
        };
        let _ = done.send(result);
    });
    match finished.recv_timeout(Duration::from_secs(10)) {
        Ok(result) => result.expect("stop spinning mod"),
        Err(_) => {
            eprintln!("disable joined the actor before advancing the epoch");
            std::process::exit(1);
        }
    }
    assert!(
        tokio::time::timeout(Duration::from_secs(5), call)
            .await
            .expect("spinning call completion")
            .expect("spinning call task")
            .is_err(),
        "disabled spinner completed successfully"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn adv_s524_disable_waits_for_spinning_call() {
    spinning_call_ends_on(Stop::Disable, false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn adv_s524_remove_waits_for_spinning_call() {
    spinning_call_ends_on(Stop::Remove, false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn adv_s524_update_waits_for_spinning_call() {
    spinning_call_ends_on(Stop::Update, false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn adv_s524_reenable_then_disable_ends_spinning_call() {
    for _ in 0..12 {
        spinning_call_ends_on(Stop::Disable, true).await;
    }
}
