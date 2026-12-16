//! P17 identity signing (TECHNICAL 6.12) and consent outcomes. The test signer signs with
//! a real `watane_log::Log` on a temporary home, which holds the RFC 8032 test-1 key, so the
//! signature of the golden vector of log 4.4 is a literal. `ed25519-compact` verifies the
//! returned signature over the hand-built message and rejects it for each changed field.
#![allow(clippy::unwrap_used, reason = "tests may panic")]
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;
use watane_host::watane_log::{Log, PublicKey};
use watane_host::watane_pkg::Grant;
use watane_host::{
    Answer, CallCode, Caller, Confirm, Fakes, Harness, Host, IdentitySignAsk, IdentitySignError,
    IdentitySignResult, IdentitySigner, InstallRequest, Limits, LocalName, Mode, Requester,
};

const SEED: [u8; 32] = [
    0x9d, 0x61, 0xb1, 0x9d, 0xef, 0xfd, 0x5a, 0x60, 0xba, 0x84, 0x4a, 0xf4, 0x92, 0xec, 0x2c, 0xc4,
    0x44, 0x49, 0xc5, 0x69, 0x7b, 0x32, 0x69, 0x19, 0x70, 0x3b, 0xac, 0x03, 0x1c, 0xae, 0x7f, 0x60,
];
// The golden vector of log 4.4: asker `local/signer-holder`, purpose `attitudes/vote`, bytes `yes`.
const GOLDEN: &str = "b353eb5916f8cfff29fa0c8035106194995fa34ede47f94cbbc829b1c05fbb75916c2fe1a5a5f7d79bb5bb32c122c7ef078bd88b2a0533fdfe130c142bd08c00";
const MESSAGE: &str = "776174616e652f6d6f642d7369676e2f310000136c6f63616c2f7369676e65722d686f6c646572000e6174746974756465732f766f746500000003796573";
const HOLDER: &str = "local/signer-holder";
fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mods")
        .join(name)
}
fn local(name: &str) -> LocalName {
    LocalName::parse(name).unwrap()
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
/// The signed bytes of log TECHNICAL 4.4, built by hand.
fn mod_message(asker: &str, purpose: &str, payload: &[u8]) -> Vec<u8> {
    let mut m = b"watane/mod-sign/1\0".to_vec();
    m.extend((asker.len() as u16).to_be_bytes());
    m.extend(asker.as_bytes());
    m.extend((purpose.len() as u16).to_be_bytes());
    m.extend(purpose.as_bytes());
    m.extend((payload.len() as u32).to_be_bytes());
    m.extend(payload);
    m
}

#[derive(Clone)]
struct Script {
    /// Time before the answer, as when dist's mutex is held by another prompt.
    block: Duration,
    /// Time of the person's answer.
    think: Duration,
    yes: bool,
    /// Withdraw `IdentitySign` of the holder while the prompt is open.
    withdraw: bool,
}
impl Default for Script {
    fn default() -> Self {
        Self {
            block: Duration::ZERO,
            think: Duration::ZERO,
            yes: true,
            withdraw: false,
        }
    }
}
struct Signer {
    log: Log,
    key: PublicKey,
    _home: tempfile::TempDir,
    script: Mutex<Script>,
    asks: Mutex<Vec<IdentitySignAsk>>,
    granted: Mutex<Vec<bool>>,
    signs: AtomicUsize,
    host: Mutex<Weak<Host>>,
}
impl Signer {
    fn new() -> Arc<Self> {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("identity.key");
        std::fs::write(&path, SEED).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(home.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap()
        };
        let log = Log::open(home.path()).unwrap();
        let key = log.identity().unwrap();
        Arc::new(Self {
            log,
            key,
            _home: home,
            script: Mutex::default(),
            asks: Mutex::default(),
            granted: Mutex::default(),
            signs: AtomicUsize::new(0),
            host: Mutex::new(Weak::new()),
        })
    }
    fn script(&self, script: Script) {
        *self.script.lock().unwrap() = script;
    }
    fn reset(&self) {
        self.asks.lock().unwrap().clear();
        self.granted.lock().unwrap().clear();
    }
}
impl IdentitySigner for Signer {
    fn public_key(&self, _asker: &str) -> Result<String, IdentitySignError> {
        Ok(self.key.to_string())
    }
    fn sign(
        &self,
        ask: IdentitySignAsk,
        still_granted: Arc<dyn Fn() -> bool + Send + Sync>,
    ) -> Result<IdentitySignResult, IdentitySignError> {
        self.asks.lock().unwrap().push(ask.clone());
        let script = self.script.lock().unwrap().clone();
        let before = still_granted();
        self.granted.lock().unwrap().push(before);
        if !before {
            return Err(IdentitySignError::NotGranted);
        }
        std::thread::sleep(script.block);
        std::thread::sleep(script.think);
        if script.withdraw {
            let host = self.host.lock().unwrap().upgrade().unwrap();
            host.revoke(&local("signer-holder"), &Grant::IdentitySign)
                .unwrap();
        }
        if !script.yes {
            return Err(IdentitySignError::Refused);
        }
        let after = still_granted();
        self.granted.lock().unwrap().push(after);
        if !after {
            return Err(IdentitySignError::NotGranted);
        }
        let signature = self
            .log
            .sign_mod_message(&ask.asker, &ask.purpose, &ask.bytes, &self.key)
            .map_err(|_| IdentitySignError::Unavailable)?;
        self.signs.fetch_add(1, Ordering::SeqCst);
        Ok(IdentitySignResult {
            asker: ask.asker,
            signature,
        })
    }
}
struct App(Option<Arc<Signer>>);
impl Confirm for App {
    fn identity_signer(&self) -> Option<Arc<dyn IdentitySigner>> {
        self.0.clone().map(|s| s as Arc<dyn IdentitySigner>)
    }
    fn install(&self, request: InstallRequest) -> Pin<Box<dyn Future<Output = Answer> + Send>> {
        let digest = request.digest;
        Box::pin(async move {
            Answer::Approve {
                digest,
                withhold: vec![(local("signer-bystander"), Grant::IdentitySign)],
            }
        })
    }
}

fn open(
    signer: Option<&Arc<Signer>>,
    limits: Limits,
    names: &[&str],
) -> (tempfile::TempDir, Arc<Host>) {
    let dir = tempfile::tempdir().unwrap();
    let host = Host::open(
        dir.path(),
        Mode::Home {
            app: Some(Arc::new(App(signer.cloned()))),
        },
        limits,
    )
    .unwrap();
    if let Some(signer) = signer {
        *signer.host.lock().unwrap() = Arc::downgrade(&host);
    }
    let plan = host
        .plan(
            names
                .iter()
                .map(|n| watane_host::Source::Folder(fixture(n)))
                .collect(),
        )
        .unwrap();
    tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(host.install(plan, Requester::App))
        .unwrap();
    (dir, host)
}
fn call(host: &Arc<Host>, name: &str, function: &str, args: Value) -> Result<Value, CallCode> {
    let host = Arc::clone(host);
    let (name, function) = (local(name), function.to_owned());
    std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(move || {
            host.call(&Caller::Page, &name, &function, args)
                .map_err(|e| e.code)
        })
        .unwrap()
        .join()
        .unwrap()
}
fn sign(host: &Arc<Host>, name: &str, purpose: &str, bytes: &[u8]) -> Result<Value, CallCode> {
    call(
        host,
        name,
        "api.sign",
        json!({"purpose": purpose, "bytes": bytes}),
    )
    .map(|v| serde_json::from_str(v.as_str().unwrap()).unwrap())
}
fn vote(host: &Arc<Host>) -> Result<Value, CallCode> {
    sign(host, "signer-holder", "attitudes/vote", b"yes")
}

// HOST-F-80 (part): a held 0.2 identity-sign.sign leaves the same long-lived
// instance free to answer another call before the participant decides.
#[test]
fn s448_async_identity_sign_does_not_block_another_call() {
    let signer = Signer::new();
    signer.script(Script {
        block: Duration::from_millis(500),
        ..Script::default()
    });
    let (_dir, host) = open(Some(&signer), Limits::default(), &["s448-signer"]);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let signing_host = Arc::clone(&host);
        let pending = tokio::spawn(async move {
            signing_host
                .call_async(
                    Caller::Page,
                    local("s448-signer"),
                    "api.sign".into(),
                    json!(null),
                )
                .await
        });
        tokio::time::timeout(Duration::from_secs(5), async {
            while signer.asks.lock().unwrap().is_empty() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        let quick = tokio::time::timeout(
            Duration::from_millis(200),
            host.call_async(
                Caller::Page,
                local("s448-signer"),
                "api.quick".into(),
                json!(null),
            ),
        )
        .await
        .expect("another call waited for the signature")
        .unwrap();
        assert_eq!(quick, json!(42));
        let signed = pending.await.unwrap().unwrap();
        assert!(signed.as_str().unwrap().contains("signature"), "{signed:?}");
    });
}

#[test]
fn p17_two_fixture_contract() {
    let signer = Signer::new();
    let (_dir, host) = open(
        Some(&signer),
        Limits::default(),
        &["signer-holder", "signer-bystander"],
    );
    let key = signer.key.to_string();
    // a. only the holder reads the key; the bystander fails the whole call, with no ask.
    assert_eq!(key.len(), 52);
    assert_eq!(
        call(&host, "signer-holder", "api.key", json!({})).unwrap(),
        json!(format!("{{\"ok\":\"{key}\"}}"))
    );
    assert_eq!(
        call(&host, "signer-bystander", "api.key", json!({})).unwrap_err(),
        CallCode::NotGranted
    );
    assert_eq!(
        sign(&host, "signer-bystander", "attitudes/vote", b"yes").unwrap_err(),
        CallCode::NotGranted
    );
    assert!(signer.asks.lock().unwrap().is_empty());
    // b. a refusal gives `refused` and no signature.
    signer.script(Script {
        yes: false,
        ..Script::default()
    });
    assert_eq!(vote(&host).unwrap(), json!({"err": "refused"}));
    assert!(!signer.log.has_signed().unwrap());
    assert_eq!(signer.signs.load(Ordering::SeqCst), 0);
    // c and d. a yes gives one signature over the exact message; the asker is the transport's.
    signer.script(Script::default());
    signer.reset();
    let answer = vote(&host).unwrap();
    assert_eq!(answer["ok"]["asker"], json!(HOLDER));
    let signature: Vec<u8> = serde_json::from_value(answer["ok"]["signature"].clone()).unwrap();
    assert_eq!(signature.len(), 64);
    assert_eq!(hex(&signature), GOLDEN);
    // `ed25519-compact`, independent of the log's signer, verifies the returned signature over
    // the hand-built message of log 4.4 and over no message with a changed field.
    let public = ed25519_compact::KeyPair::from_seed(ed25519_compact::Seed::new(SEED)).pk;
    assert_eq!(*public, *signer.key.as_bytes());
    let returned = ed25519_compact::Signature::from_slice(&signature).unwrap();
    let built = mod_message(HOLDER, "attitudes/vote", b"yes");
    assert_eq!(hex(&built), MESSAGE);
    public.verify(&built, &returned).unwrap();
    for (asker, purpose, bytes) in [
        ("local/signer-other", "attitudes/vote", b"yes".as_slice()),
        (HOLDER, "attitudes/other", b"yes"),
        (HOLDER, "attitudes/vote", b"yez"),
    ] {
        assert!(
            public
                .verify(mod_message(asker, purpose, bytes), &returned)
                .is_err(),
            "{asker} {purpose}"
        );
    }
    let asks = signer.asks.lock().unwrap().clone();
    assert_eq!(
        asks,
        vec![IdentitySignAsk {
            asker: HOLDER.into(),
            name: "signer-holder".into(),
            origin: "local".into(),
            origin_client: None,
            purpose: "attitudes/vote".into(),
            bytes: b"yes".to_vec(),
        }]
    );
    // The grant is checked before the prompt and again after the yes.
    assert_eq!(*signer.granted.lock().unwrap(), vec![true, true]);
    // A mod argument cannot set the asker.
    let forged = call(
        &host,
        "signer-holder",
        "api.sign",
        json!({"purpose": "attitudes/vote", "bytes": [], "asker": "local/other"}),
    );
    assert_eq!(forged.unwrap_err(), CallCode::BadRequest);
    // e. a withdrawal while the answer is pending makes the call `not_granted`, with no new signature.
    let signed = signer.signs.load(Ordering::SeqCst);
    signer.script(Script {
        withdraw: true,
        ..Script::default()
    });
    assert_eq!(vote(&host).unwrap_err(), CallCode::NotGranted);
    assert_eq!(signer.signs.load(Ordering::SeqCst), signed);
    host.grant(&local("signer-holder"), &Grant::IdentitySign)
        .unwrap();
    signer.script(Script::default());
    // f. an invalid request fails before the ask.
    signer.reset();
    for purpose in ["", &"a".repeat(65), "a b", "/a", "a//b"] {
        assert_eq!(
            sign(&host, "signer-holder", purpose, b"x").unwrap(),
            json!({"err": "invalid-request"}),
            "{purpose:?}"
        );
    }
    assert_eq!(
        sign(&host, "signer-holder", "a", &vec![0; 65_537]).unwrap(),
        json!({"err": "invalid-request"})
    );
    assert!(signer.asks.lock().unwrap().is_empty());
    assert_eq!(
        sign(&host, "signer-holder", "a", &[]).unwrap()["ok"]["asker"],
        json!(HOLDER)
    );
    // g. no signer: `no-app`.
    let (_dir, bare) = open(None, Limits::default(), &["signer-holder"]);
    assert_eq!(vote(&bare).unwrap(), json!({"err": "no-app"}));
    assert_eq!(
        call(&bare, "signer-holder", "api.key", json!({})).unwrap(),
        json!("{\"err\":\"no-app\"}")
    );
}

fn limits() -> Limits {
    Limits::default()
}
fn is_signed(value: &Value, asker: &str) -> bool {
    value["ok"]["asker"] == json!(asker) && value["ok"]["signature"].as_array().unwrap().len() == 64
}

#[test]
fn ac2_a_yes_reaches_the_guest() {
    let signer = Signer::new();
    let (_dir, host) = open(Some(&signer), limits(), &["signer-holder"]);
    signer.script(Script::default());
    let answer = vote(&host).unwrap();
    assert!(is_signed(&answer, HOLDER), "{answer}");
    // A later call also succeeds.
    signer.script(Script::default());
    assert!(is_signed(&vote(&host).unwrap(), HOLDER));
}

#[test]
fn ac2_a_denial_returns_refused() {
    let signer = Signer::new();
    let (_dir, host) = open(Some(&signer), limits(), &["signer-holder"]);
    signer.script(Script {
        yes: false,
        ..Script::default()
    });
    assert_eq!(vote(&host).unwrap(), json!({"err": "refused"}));
    assert!(!signer.log.has_signed().unwrap());
}

#[test]
fn ac2_a_nested_caller_returns_the_holders_signature() {
    let signer = Signer::new();
    let (_dir, host) = open(Some(&signer), limits(), &["signer-holder", "signer-caller"]);
    signer.script(Script::default());
    let answer = call(&host, "signer-caller", "api.run", json!({})).unwrap();
    let answer: Value = serde_json::from_str(answer.as_str().unwrap()).unwrap();
    assert!(is_signed(&answer, HOLDER), "{answer}");
}

#[test]
fn ac2_a_collect_subscriber_is_in_the_list() {
    let signer = Signer::new();
    let (_dir, host) = open(Some(&signer), limits(), &["menu", "signer-item"]);
    signer.script(Script::default());
    let list = call(&host, "menu", "api.items", json!(null)).unwrap();
    let list = list.as_array().unwrap();
    assert_eq!(list.len(), 1, "{list:?}");
    let answer: Value = serde_json::from_str(list[0].as_str().unwrap()).unwrap();
    assert!(is_signed(&answer, "local/signer-item"), "{answer}");
}

#[test]
fn ac4_a_preview_host_has_no_identity_and_never_calls_a_signer() {
    let dir = tempfile::tempdir().unwrap();
    let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(&[fixture("signer-holder")], 0)
        .unwrap();
    assert_eq!(vote(&host).unwrap(), json!({"err": "no-identity"}));
    assert_eq!(
        call(&host, "signer-holder", "api.key", json!({})).unwrap(),
        json!("{\"err\":\"no-identity\"}")
    );
}

fn fakes(key: &str, value: Value) -> Fakes {
    Fakes::from([(
        "watane:host/identity-sign".to_owned(),
        BTreeMap::from([(key.to_owned(), value)]),
    )])
}

#[test]
fn ac4_a_harness_succeeds_only_with_an_explicit_fake() {
    let holder = fixture("signer-holder");
    let args = json!({"purpose": "attitudes/vote", "bytes": [121, 101, 115]});
    let bare = Harness::open(&holder, Fakes::new()).unwrap();
    assert_eq!(
        bare.call("api.sign", args.clone()).unwrap().value,
        json!("{\"err\":\"no-identity\"}")
    );
    assert_eq!(
        bare.call("api.key", json!({})).unwrap().value,
        json!("{\"err\":\"no-identity\"}")
    );
    let signature: Vec<u8> = (0..64).collect();
    let ok = json!({"ok": {"asker": "local/faked", "signature": signature}});
    let harness = Harness::open(&holder, fakes("sign", ok.clone())).unwrap();
    let shown = harness.call("api.sign", args.clone()).unwrap().value;
    assert_eq!(
        serde_json::from_str::<Value>(shown.as_str().unwrap()).unwrap(),
        ok
    );
    assert_eq!(
        harness.identity_sign_asks(),
        vec![IdentitySignAsk {
            asker: HOLDER.into(),
            name: "signer-holder".into(),
            origin: "local".into(),
            origin_client: None,
            purpose: "attitudes/vote".into(),
            bytes: b"yes".to_vec(),
        }]
    );
    for error in [
        "no-app",
        "no-identity",
        "own-head-unconfirmed",
        "compromised",
        "refused",
        "unavailable",
        "invalid-request",
    ] {
        let harness = Harness::open(&holder, fakes("sign", json!({"err": error}))).unwrap();
        assert_eq!(
            harness.call("api.sign", args.clone()).unwrap().value,
            json!(format!("{{\"err\":\"{error}\"}}"))
        );
    }
    let harness = Harness::open(
        &holder,
        fakes("own-public-key", json!({"ok": "k".repeat(52)})),
    )
    .unwrap();
    assert_eq!(
        harness.call("api.key", json!({})).unwrap().value,
        json!(format!("{{\"ok\":\"{}\"}}", "k".repeat(52)))
    );
}

#[test]
fn ac5_the_linker_table_the_import_list_and_the_wit_carry_identity_sign() {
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
        table.contains("watane:host/identity-sign"),
        "6.4 linker table has no identity-sign row"
    );
    let allowed = doc
        .split("Allowed imports:")
        .nth(1)
        .unwrap()
        .split("Allowed exports:")
        .next()
        .unwrap();
    assert!(
        allowed.contains("identity-sign"),
        "allowed-import list has no identity-sign entry"
    );
    let wit = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/wit/v0.2.0/host.wit"))
        .unwrap();
    assert!(wit.contains("interface identity-sign {"));
    assert_eq!(watane_host::ASYNC_HOST_WIT, wit);
}
