//! P16 preview fixture validation and isolation (TECHNICAL 6.11).
#![allow(clippy::unwrap_used, reason = "tests may panic")]
use serde_json::json;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use watane_host::watane_pkg::Grant;
use watane_host::{
    Answer, CallCode, Caller, Confirm, Fakes, FollowedKey, FollowedKeyError, FollowedKeySource,
    Harness, Host, InstallRequest, Limits, LocalName, Mode, Requester, Source,
};

fn fixture() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods/keys")
}

#[test]
fn regress_s319_linker_table_has_followed_keys_row() {
    // The linker table (6.4) is in runtime; the allowed-import list in catalog.
    let doc = ["/runtime/TECHNICAL.md", "/catalog/TECHNICAL.md"]
        .map(|p| std::fs::read_to_string(format!("{}{p}", env!("CARGO_MANIFEST_DIR"))).unwrap())
        .join("\n\n");
    let table = doc
        .split("| Import | Linked to |")
        .nth(1)
        .unwrap()
        .split("\n\n")
        .next()
        .unwrap();
    assert!(
        table.contains("followed-keys"),
        "6.4 linker table has no followed-keys row"
    );
    let allowed = doc
        .split("Allowed imports:")
        .nth(1)
        .unwrap()
        .split("Allowed exports:")
        .next()
        .unwrap();
    assert!(
        allowed.contains("followed-keys"),
        "allowed-import list has no followed-keys entry"
    );
}

#[derive(Default)]
struct HomeSource {
    mode: AtomicUsize,
    host: Mutex<Weak<Host>>,
}
impl FollowedKeySource for HomeSource {
    fn list(&self) -> Result<Vec<FollowedKey>, FollowedKeyError> {
        match self.mode.load(Ordering::SeqCst) {
            2 => return Err(FollowedKeyError::Unavailable),
            3 => {
                let host = self.host.lock().unwrap().upgrade().unwrap();
                host.revoke(&LocalName::parse("keys").unwrap(), &Grant::FollowedKeys)
                    .unwrap();
            }
            _ => {}
        }
        Ok(vec![
            FollowedKey {
                key: "k1".into(),
                location: None,
                compromised: true,
            },
            FollowedKey {
                key: "k2".into(),
                location: Some("https://k2.example".into()),
                compromised: false,
            },
        ])
    }
}
struct HomeApp(Arc<HomeSource>);
impl Confirm for HomeApp {
    fn followed_keys(&self) -> Option<Arc<dyn FollowedKeySource>> {
        (self.0.mode.load(Ordering::SeqCst) != 1)
            .then(|| Arc::clone(&self.0) as Arc<dyn FollowedKeySource>)
    }
    fn install(&self, request: InstallRequest) -> Pin<Box<dyn Future<Output = Answer> + Send>> {
        let digest = request.digest;
        Box::pin(async move {
            Answer::Approve {
                digest,
                withhold: vec![],
            }
        })
    }
}

#[test]
fn home_reads_the_app_source_and_checks_the_grant_after_the_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let source = Arc::new(HomeSource::default());
    let host = Arc::new(
        Host::open(
            dir.path(),
            Mode::Home {
                app: Some(Arc::new(HomeApp(Arc::clone(&source)))),
            },
            Limits::default(),
        )
        .unwrap(),
    );
    *source.host.lock().unwrap() = Arc::downgrade(&host);
    let rt = tokio::runtime::Runtime::new().unwrap();
    let plan = host.plan(vec![Source::Folder(fixture())]).unwrap();
    rt.block_on(host.install(plan, Requester::App)).unwrap();
    let local = LocalName::parse("keys").unwrap();
    let call = || host.call(&Caller::Page, &local, "api.read", json!({}));
    assert_eq!(
        call().unwrap(),
        json!("k1||true,k2|https://k2.example|false")
    );
    source.mode.store(1, Ordering::SeqCst);
    assert!(call().unwrap().as_str().unwrap().contains("no-app"));
    source.mode.store(2, Ordering::SeqCst);
    assert!(call().unwrap().as_str().unwrap().contains("unavailable"));
    source.mode.store(3, Ordering::SeqCst);
    assert_eq!(call().unwrap_err().code, CallCode::NotGranted);
}

#[test]
fn followed_keys_scope_and_withdrawal() {
    let home = tempfile::tempdir().unwrap();
    let fixture_dir = tempfile::tempdir().unwrap();
    let file = fixture_dir.path().join("keys.json");
    std::fs::write(&file, r#"[{"key":"a","location":null,"compromised":false},{"key":"b","location":"https://b.example","compromised":true}]"#).unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.set_followed_keys_fixture(&file).unwrap();
    host.install_folders(&[fixture()], 0).unwrap();
    let local = LocalName::parse("keys").unwrap();
    let call = || host.call(&Caller::Page, &local, "api.read", json!({}));
    assert_eq!(call().unwrap(), json!("a||false,b|https://b.example|true"));
    host.revoke(&local, &Grant::FollowedKeys).unwrap();
    assert_eq!(call().unwrap_err().code, CallCode::NotGranted);
}

#[test]
fn harness_fake_uses_wit_result_shape() {
    let mut fakes = Fakes::new();
    fakes.insert(
        "watane:host/followed-keys".into(),
        std::collections::BTreeMap::from([(
            "list".into(),
            json!({"ok":[{"key":"fake","location":null,"compromised":false}]}),
        )]),
    );
    let harness = Harness::open(&fixture(), fakes).unwrap();
    assert_eq!(
        harness.call("api.read", json!({})).unwrap().value,
        json!("fake||false")
    );
}

#[test]
fn fixture_requires_preview_and_unique_keys() {
    let home = tempfile::tempdir().unwrap();
    let input = tempfile::tempdir().unwrap();
    let file = input.path().join("keys.json");
    std::fs::write(
        &file,
        r#"[{"key":"a","location":null,"compromised":false}]"#,
    )
    .unwrap();
    let preview = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    preview.set_followed_keys_fixture(&file).unwrap();
    drop(preview);
    let other_home = tempfile::tempdir().unwrap();
    let home_host = Host::open(
        other_home.path(),
        Mode::Home { app: None },
        Limits::default(),
    )
    .unwrap();
    assert!(home_host.set_followed_keys_fixture(&file).is_err());
    drop(home_host);
    std::fs::write(&file, r#"[{"key":"a","location":null,"compromised":false},{"key":"a","location":null,"compromised":true}]"#).unwrap();
    let preview = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    assert!(preview.set_followed_keys_fixture(&file).is_err());
}
