//! P17 app-confirmed signing (app TECHNICAL 6.2, 6.3, 9.2): a granted mod asks for one signature,
//! the consent Broker sees one `Request::ModSign`, and only a yes signs. No window is needed:
//! the Broker is answered by a thread, and the consent view's words are checked on the page
//! script in node.
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use serde_json::{Value, json};
use std::pin::Pin;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};
use watane_app::consent::{Answer, Broker, Request};
use watane_app::{AppIdentitySigner, DistConfirm, Parties};
use watane_dist::{Dist, Options};
use watane_host::watane_pkg::Grant;
use watane_host::{
    CallCode, Caller, Confirm, Host, IdentitySignAsk, IdentitySignError, IdentitySigner,
    InstallRequest, Limits, LocalName, Mode, Requester, Source,
};

// BLAKE3-256 of `yes`, from the reference implementation (the app has no BLAKE3 dependency).
const DIGEST_YES: &str = "dd108192bc0be9701b94b68fc964de0a799d2a83bba1150e3c501312a4cd11cf";
const HOLDER: &str = "local/signer-holder";

fn local(name: &str) -> LocalName {
    LocalName::parse(name).unwrap()
}

struct TestApp(Mutex<Option<Arc<dyn IdentitySigner>>>);
impl Confirm for TestApp {
    fn identity_signer(&self) -> Option<Arc<dyn IdentitySigner>> {
        self.0.lock().unwrap().clone()
    }
    fn install(
        &self,
        request: InstallRequest,
    ) -> Pin<Box<dyn Future<Output = watane_host::Answer> + Send>> {
        Box::pin(async move {
            watane_host::Answer::Approve {
                digest: request.digest,
                withhold: vec![],
            }
        })
    }
}

struct Setup {
    _dirs: Vec<tempfile::TempDir>,
    broker: Arc<Broker>,
    dist: Arc<Dist>,
    host: Arc<Host>,
}
fn dist_with(broker: &Arc<Broker>, home: &std::path::Path) -> Arc<Dist> {
    let confirm = Arc::new(DistConfirm {
        broker: Arc::clone(broker),
        parties: Arc::new(Parties::new()),
        dist: OnceLock::new(),
    });
    let dist = Arc::new(
        Dist::open(
            home,
            Arc::<DistConfirm>::clone(&confirm),
            Options::default(),
        )
        .unwrap(),
    );
    confirm.dist.set(Arc::downgrade(&dist)).unwrap();
    dist
}
fn setup() -> Setup {
    let broker = Broker::new();
    let dist_home = tempfile::tempdir().unwrap();
    let dist = dist_with(&broker, dist_home.path());
    let signer: Arc<dyn IdentitySigner> = Arc::new(AppIdentitySigner(Arc::downgrade(&dist)));
    let host_home = tempfile::tempdir().unwrap();
    let host = Host::open(
        host_home.path(),
        Mode::Home {
            app: Some(Arc::new(TestApp(Mutex::new(Some(signer))))),
        },
        Limits::default(),
    )
    .unwrap();
    let folder =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/signer-holder");
    let plan = host.plan(vec![Source::Folder(folder)]).unwrap();
    tokio::runtime::Runtime::new()
        .unwrap()
        .block_on(host.install(plan, Requester::App))
        .unwrap();
    Setup {
        _dirs: vec![dist_home, host_home],
        broker,
        dist,
        host,
    }
}

/// Answers each request that reaches the Broker with `decide` and keeps what it saw.
struct Answerer {
    seen: Arc<Mutex<Vec<Request>>>,
    stop: Arc<std::sync::atomic::AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Answerer {
    fn start(broker: &Arc<Broker>, decide: impl Fn(&Request) -> Answer + Send + 'static) -> Self {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let thread = {
            let (broker, seen, stop) = (Arc::clone(broker), Arc::clone(&seen), Arc::clone(&stop));
            std::thread::spawn(move || {
                let deadline = Instant::now() + Duration::from_secs(60);
                while !stop.load(std::sync::atomic::Ordering::SeqCst) && Instant::now() < deadline {
                    if let Some((id, request)) = broker.current() {
                        let answer = decide(&request);
                        seen.lock().unwrap().push(request);
                        broker.answer(&id, answer).unwrap();
                    }
                    std::thread::sleep(Duration::from_millis(2));
                }
            })
        };
        Self {
            seen,
            stop,
            thread: Some(thread),
        }
    }
    fn seen(&self) -> Vec<Request> {
        self.seen.lock().unwrap().clone()
    }
}
impl Drop for Answerer {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn call(host: &Arc<Host>, function: &str, args: Value) -> Result<Value, CallCode> {
    let host = Arc::clone(host);
    let function = function.to_owned();
    std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(move || {
            tokio::runtime::Runtime::new()
                .unwrap()
                .block_on(host.call_async(
                    Caller::Page,
                    local("signer-holder"),
                    function,
                    args,
                ))
                .map_err(|e| e.code)
        })
        .unwrap()
        .join()
        .unwrap()
}
fn vote(host: &Arc<Host>) -> Result<Value, CallCode> {
    call(
        host,
        "api.sign",
        json!({"purpose": "attitudes/vote", "bytes": b"yes".to_vec()}),
    )
    .map(|v| serde_json::from_str(v.as_str().unwrap()).unwrap())
}

/// The message of log 4.4, written out here so the check does not use the signer's own code.
fn message(asker: &str, purpose: &str, bytes: &[u8]) -> Vec<u8> {
    let mut out = b"watane/mod-sign/1\0".to_vec();
    out.extend((asker.len() as u16).to_be_bytes());
    out.extend(asker.as_bytes());
    out.extend((purpose.len() as u16).to_be_bytes());
    out.extend(purpose.as_bytes());
    out.extend((bytes.len() as u32).to_be_bytes());
    out.extend(bytes);
    out
}

fn approve() -> Answer {
    Answer::Approve { withheld: vec![] }
}

// AC1: one request per call, with the transport's asker; yes signs over the 4.4 message, no
// refuses, and no yes is remembered.
#[test]
fn p17_sign_confirmation() {
    let s = setup();
    let key = s.dist.identity().unwrap();
    assert!(!s.dist.has_signed().unwrap());
    let answerer = Answerer::start(&s.broker, |_| approve());
    let answer = vote(&s.host).unwrap();
    // AC4: the signature alone, with no entry, makes the home one that has signed.
    assert!(s.dist.has_signed().unwrap());
    assert_eq!(s.dist.own().unwrap().head, None);
    assert_eq!(answer["ok"]["asker"], json!(HOLDER));
    let signature: Vec<u8> = serde_json::from_value(answer["ok"]["signature"].clone()).unwrap();
    assert_eq!(signature.len(), 64);
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key.as_bytes())
        .verify(&message(HOLDER, "attitudes/vote", b"yes"), &signature)
        .unwrap();
    // `own-public-key` is the key that verified.
    let shown = call(&s.host, "api.key", json!({})).unwrap();
    assert_eq!(shown, json!(format!("{{\"ok\":\"{key}\"}}")));
    assert_eq!(
        answerer.seen(),
        vec![Request::ModSign {
            asker: HOLDER.into(),
            name: "signer-holder".into(),
            origin: "local".into(),
            origin_client: None,
            purpose: "attitudes/vote".into(),
            length: 3,
            digest: DIGEST_YES.into(),
        }]
    );
    drop(answerer);
    // Deny gives `refused`.
    let answerer = Answerer::start(&s.broker, |_| Answer::Deny);
    assert_eq!(vote(&s.host).unwrap(), json!({"err": "refused"}));
    assert_eq!(answerer.seen().len(), 1);
    drop(answerer);
    // Two calls, two requests: a yes is not remembered.
    let answerer = Answerer::start(&s.broker, |_| approve());
    vote(&s.host).unwrap();
    vote(&s.host).unwrap();
    assert_eq!(answerer.seen().len(), 2);
}

// AC3: the grant withdrawn while the prompt is open fails the call and signs nothing.
#[test]
fn p17_withdrawal_while_prompt_open_signs_nothing() {
    let s = setup();
    assert!(!s.dist.has_signed().unwrap());
    let host = Arc::clone(&s.host);
    let answerer = Answerer::start(&s.broker, move |_| {
        host.revoke(&local("signer-holder"), &Grant::IdentitySign)
            .unwrap();
        approve()
    });
    assert_eq!(vote(&s.host).unwrap_err(), CallCode::NotGranted);
    assert_eq!(answerer.seen().len(), 1);
    assert!(!s.dist.has_signed().unwrap());
}

fn ask() -> IdentitySignAsk {
    IdentitySignAsk {
        asker: HOLDER.into(),
        name: "Signer Holder".into(),
        origin: "local".into(),
        origin_client: Some("agent".into()),
        purpose: "attitudes/vote".into(),
        bytes: b"yes".to_vec(),
    }
}
fn granted() -> Arc<dyn Fn() -> bool + Send + Sync> {
    Arc::new(|| true)
}

// AC3: a keyless home, an unconfirmed restored home and a compromised own channel each give
// their error and the Broker is never asked.
#[test]
fn p17_errors_of_the_own_channel() {
    let broker = Broker::new();
    // A keyless home, opened keyless from the start: no drop, which Windows refuses as
    // Unsupported.
    let keyless = tempfile::tempdir().unwrap();
    let dist = Arc::new(Dist::open_keyless(keyless.path(), Options::default()).unwrap());
    let signer = AppIdentitySigner(Arc::downgrade(&dist));
    assert_eq!(
        signer.public_key(HOLDER),
        Err(IdentitySignError::NoIdentity)
    );
    assert_eq!(
        signer.sign(ask(), granted()).unwrap_err(),
        IdentitySignError::NoIdentity
    );
    // A home restored from a backup, head not yet confirmed.
    let source = tempfile::tempdir().unwrap();
    let backup = dist_with(&broker, source.path()).backup("pw").unwrap();
    let restored = tempfile::tempdir().unwrap();
    let dist = dist_with(&broker, restored.path());
    dist.restore(&backup, "pw").unwrap();
    let signer = AppIdentitySigner(Arc::downgrade(&dist));
    assert_eq!(
        signer.sign(ask(), granted()).unwrap_err(),
        IdentitySignError::OwnHeadUnconfirmed
    );
    // A compromised own channel: a second home with the same key makes another entry 0.
    let a = tempfile::tempdir().unwrap();
    let backup = dist_with(&broker, a.path()).backup("pw").unwrap();
    let key = dist_with(&broker, a.path()).identity().unwrap();
    let la = watane_host::watane_log::Log::open(&a.path().join("log")).unwrap();
    la.append("a", b"one").unwrap();
    let b = tempfile::tempdir().unwrap();
    let lb = watane_host::watane_log::Log::open(&b.path().join("log")).unwrap();
    lb.restore_identity(&backup, "pw").unwrap();
    lb.confirm_own_head().unwrap();
    let other = lb.append("a", b"two").unwrap();
    la.ingest(&key, &[other]).unwrap();
    drop((la, lb));
    let dist = dist_with(&broker, a.path());
    let signer = AppIdentitySigner(Arc::downgrade(&dist));
    assert_eq!(
        signer.sign(ask(), granted()).unwrap_err(),
        IdentitySignError::Compromised
    );
    assert!(broker.current().is_none());
    // A dropped Dist is unavailable, never a panic.
    let gone = AppIdentitySigner(Weak::new());
    assert_eq!(
        gone.sign(ask(), granted()).unwrap_err(),
        IdentitySignError::Unavailable
    );
}

// AC2: the consent view's words, run on the shipped page script.
#[test]
fn p17_consent_view_words_and_gate() {
    assert!(
        std::process::Command::new("node")
            .args(["tests/support/consent_dom.mjs", "p17"])
            .status()
            .unwrap()
            .success()
    );
}
