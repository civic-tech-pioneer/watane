//! S466 compatible outlet updates and sync-model subscription admission (TECHNICAL 9.2).
#![allow(clippy::unwrap_used, reason = "test fixtures may panic")]

use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use watane_host::{Caller, Host, Limits, LocalName, Mode};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mods")
        .join(name)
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

#[tokio::test]
async fn regress_s466_compatible_provider_update_keeps_sync_subscriber() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(
        &[
            fixture("regress-s466-sync-outlet"),
            fixture("regress-s466-sync-sub"),
        ],
        0,
    )
    .unwrap();
    host.install_folders(&[fixture("regress-s466-sync-outlet-next")], 0)
        .expect("a compatible provider update that adds an outlet function was refused");
    assert_eq!(
        host.call_async(
            Caller::Page,
            LocalName::parse("ssrc").unwrap(),
            "api.add".into(),
            json!(null),
        )
        .await
        .unwrap(),
        json!(1)
    );
    assert_eq!(
        host.call_async(
            Caller::Page,
            LocalName::parse("rsub2").unwrap(),
            "api.heard".into(),
            json!(null),
        )
        .await
        .unwrap(),
        json!([1])
    );
}

#[tokio::test]
async fn regress_s466_removing_another_mod_keeps_subscription_link() {
    let home = tempfile::tempdir().unwrap();
    let next_home = tempfile::tempdir().unwrap();
    let old = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    old.install_folders(
        &[
            fixture("regress-s466-sync-outlet"),
            fixture("regress-s466-sync-sub"),
            fixture("shelf"),
        ],
        0,
    )
    .unwrap();
    let next = Host::open(next_home.path(), Mode::Preview, Limits::default()).unwrap();
    next.install_folders(&[fixture("regress-s466-sync-outlet-next")], 0)
        .unwrap();
    drop(old);
    drop(next);

    // Model a home written before S466: the provider grew while the older
    // subscriber's link remained in installed.json. Catalog open keeps it.
    let from = crate::active_mods(next_home.path()).join("ssrc");
    let to = crate::active_mods(home.path()).join("ssrc");
    fs::remove_dir_all(&to).unwrap();
    copy_dir(&from, &to);
    let catalog_path = crate::active_catalog(home.path());
    let mut catalog: Value = serde_json::from_slice(&fs::read(&catalog_path).unwrap()).unwrap();
    let newer: Value =
        serde_json::from_slice(&fs::read(crate::active_catalog(next_home.path())).unwrap())
            .unwrap();
    let new_provider = newer["mods"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["local"] == "ssrc")
        .unwrap()
        .clone();
    let provider = catalog["mods"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|m| m["local"] == "ssrc")
        .unwrap();
    *provider = new_provider;
    fs::write(&catalog_path, serde_json::to_vec(&catalog).unwrap()).unwrap();

    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.remove(&LocalName::parse("shelf").unwrap(), false)
        .unwrap();
    let sub = host
        .mods()
        .into_iter()
        .find(|m| m.local.as_ref() == "rsub2")
        .unwrap();
    assert!(
        sub.links.iter().all(|l| l.provider.is_some()),
        "rsub2's subscription was unbound by an unrelated remove: {:?}",
        sub.links
    );
    host.call_async(
        Caller::Page,
        LocalName::parse("ssrc").unwrap(),
        "api.add".into(),
        json!(null),
    )
    .await
    .unwrap();
    assert_eq!(
        host.call_async(
            Caller::Page,
            LocalName::parse("rsub2").unwrap(),
            "api.heard".into(),
            json!(null),
        )
        .await
        .unwrap(),
        json!([1])
    );
}

#[test]
fn regress_s466_sync_model_subscriber_type_mismatch_is_refused_at_install() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    let error = host
        .install_folders(
            &[
                fixture("regress-s466-sync-outlet"),
                fixture("regress-s466-bad-sync-sub"),
            ],
            0,
        )
        .unwrap_err();
    let message = error.to_string();
    assert_eq!(error.code(), "refused");
    assert!(message.contains("mods:ssrc/changes@0.1.0"), "{message}");
    assert!(
        message.contains("subscription/outlet function type mismatch"),
        "{message}"
    );
}

#[tokio::test]
async fn regress_s466_legacy_malformed_collect_answer_is_skipped() {
    let home = tempfile::tempdir().unwrap();
    let old = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    old.install_folders(&[fixture("s452-offers"), fixture("s452-listener")], 0)
        .unwrap();
    drop(old);

    // A prior host could persist this incompatible collect link. Open does
    // not re-check it; runtime must skip its malformed answer.
    copy_dir(
        &fixture("s452-evil"),
        &crate::active_mods(home.path()).join("s452-evil"),
    );
    let catalog_path = crate::active_catalog(home.path());
    let mut catalog: Value = serde_json::from_slice(&fs::read(&catalog_path).unwrap()).unwrap();
    let listener = catalog["mods"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["local"] == "s452-listener")
        .unwrap();
    let mut evil_record = listener.clone();
    evil_record["local"] = json!("s452-evil");
    evil_record["identity"] = json!("local/s452-evil");
    evil_record["package"] =
        serde_json::to_value(watane_pkg::pack(&fixture("s452-evil"), false).unwrap().id()).unwrap();
    catalog["mods"].as_array_mut().unwrap().push(evil_record);
    fs::write(&catalog_path, serde_json::to_vec(&catalog).unwrap()).unwrap();

    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    assert_eq!(
        host.call_async(
            Caller::Page,
            LocalName::parse("s452-offers").unwrap(),
            "api.list".into(),
            json!(null),
        )
        .await
        .unwrap(),
        json!(["a", "b"])
    );
}
