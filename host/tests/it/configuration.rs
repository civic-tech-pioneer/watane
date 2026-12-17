#![allow(clippy::unwrap_used, reason = "tests may panic")]
//! S405-3: the initial-configuration install and the existing-home install (TECHNICAL 4.3, 12.1).

use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use tempfile::TempDir;
use watane_host::watane_log::{Entry, Log};
use watane_host::watane_pkg::{self as pkg, Grant, Mod, Package, RELEASE_KIND, Release};
use watane_host::{
    Answer, Confirm, Host, HostError, InstallRequest, Installed, Limits, LocalName, Mode, Plan,
    Requester, Source,
};

#[derive(Clone, Copy)]
enum Armed {
    No,
    Any,
    Only([u8; 32]),
}
struct Fake {
    armed: Mutex<Armed>,
    approve: bool,
    installs: Mutex<Vec<InstallRequest>>,
    initials: Mutex<Vec<[u8; 32]>>,
    reports: Mutex<Vec<Installed>>,
}
impl Fake {
    fn new(armed: Armed, approve: bool) -> Arc<Self> {
        Arc::new(Self {
            armed: Mutex::new(armed),
            approve,
            installs: Mutex::default(),
            initials: Mutex::default(),
            reports: Mutex::default(),
        })
    }
}
struct Handle(Arc<Fake>);
impl Confirm for Handle {
    fn install(&self, request: InstallRequest) -> Pin<Box<dyn Future<Output = Answer> + Send>> {
        let digest = request.digest;
        self.0.installs.lock().unwrap().push(request);
        let approve = self.0.approve;
        Box::pin(async move {
            if approve {
                Answer::Approve {
                    digest,
                    withhold: vec![],
                }
            } else {
                Answer::Deny
            }
        })
    }
    fn initial_configuration(&self, digest: [u8; 32]) -> bool {
        self.0.initials.lock().unwrap().push(digest);
        match *self.0.armed.lock().unwrap() {
            Armed::No => false,
            Armed::Any => true,
            Armed::Only(only) => only == digest,
        }
    }
    fn installed(&self, report: &Installed) {
        self.0.reports.lock().unwrap().push(report.clone());
    }
}

struct Rig {
    dir: TempDir,
    host: Arc<Host>,
    fake: Arc<Fake>,
    rt: tokio::runtime::Runtime,
}
fn rig(armed: Armed, approve: bool) -> Rig {
    let fake = Fake::new(armed, approve);
    let dir = tempfile::tempdir().unwrap();
    let app: Arc<dyn Confirm> = Arc::new(Handle(Arc::clone(&fake)));
    let host = Host::open(dir.path(), Mode::Home { app: Some(app) }, Limits::default()).unwrap();
    Rig {
        dir,
        host,
        fake,
        rt: tokio::runtime::Runtime::new().unwrap(),
    }
}
fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mods")
        .join(name)
}
/// A release of a fixture signed by the publisher `who`.
fn release(rig: &Rig, fixture_name: &str, who: &str) -> (Package, Entry) {
    let folder = fixture(fixture_name);
    let package = pkg::pack(&folder, false).unwrap();
    let body = Release::new(&Mod::read(&folder).unwrap(), &package).unwrap();
    let log = Log::open(&rig.dir.path().join("logs").join(who)).unwrap();
    (package, log.append(RELEASE_KIND, &body.encode()).unwrap())
}
fn source(pair: &(Package, Entry)) -> Source {
    Source::Release {
        package: pair.0.clone(),
        entry: pair.1.clone(),
    }
}
fn http(host: &str) -> Grant {
    Grant::Http {
        host: host.parse().unwrap(),
    }
}
fn text(s: &str) -> Vec<u8> {
    assert!(s.len() < 24);
    let mut out = vec![0x60 + s.len() as u8];
    out.extend(s.as_bytes());
    out
}
fn granted(host: &Host, local: &LocalName) -> Vec<(Grant, bool)> {
    host.get(local)
        .unwrap()
        .grants
        .into_iter()
        .map(|g| (g.grant, g.granted))
        .collect()
}
fn plan_of(rig: &Rig, pair: &(Package, Entry)) -> Plan {
    rig.host.plan(vec![source(pair)]).unwrap()
}

#[test]
// HOST-F-78 (part): checks a fresh home installs the signed grants without `Confirm::install` and reports the app; not the continuing home, which a sibling checks.
fn ac1_fresh_home_installs_exact_grants_without_confirm_install() {
    let rig = rig(Armed::No, true);
    let pair = release(&rig, "accounts-v2", "a");
    let plan = plan_of(&rig, &pair);
    let local = plan.entries()[0].local.clone();
    let withhold = vec![(local.clone(), http("api.openai.com"))];
    let digest = plan.initial_digest(&withhold);
    *rig.fake.armed.lock().unwrap() = Armed::Only(digest);
    let installed = rig
        .rt
        .block_on(rig.host.install_initial_configuration(plan, withhold))
        .unwrap();
    assert_eq!(installed.len(), 1);
    assert!(rig.fake.installs.lock().unwrap().is_empty());
    assert_eq!(*rig.fake.initials.lock().unwrap(), vec![digest]);
    let state = granted(&rig.host, &local);
    assert_eq!(state.len(), 2, "accounts-v2 declares two HTTP grants");
    for (grant, on) in state {
        assert_eq!(on, grant != http("api.openai.com"), "{grant:?}");
    }
    let reports = rig.fake.reports.lock().unwrap();
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].requester, Requester::App);
    assert_eq!(reports[0].new, vec![local]);
}

#[test]
fn ac2_initial_digest_is_blake3_of_plan_digest_and_sorted_pairs() {
    let rig = rig(Armed::No, true);
    let pair = release(&rig, "accounts-v2", "a");
    let plan = plan_of(&rig, &pair);
    let local = plan.entries()[0].local.clone();
    let a = (local.clone(), http("api.openai.com"));
    let b = (local.clone(), http("judge.test"));
    let encode = |host: &str| {
        let mut out = vec![0x82];
        out.extend(text(local.as_ref()));
        out.extend([0x82, 0x01]);
        out.extend(text(host));
        out
    };
    let mut pairs = [encode("api.openai.com"), encode("judge.test")];
    pairs.sort();
    let mut bytes = plan.digest().to_vec();
    bytes.extend(pairs.concat());
    let expected = *blake3::hash(&bytes).as_bytes();
    assert_eq!(plan.initial_digest(&[a.clone(), b.clone()]), expected);
    assert_eq!(plan.initial_digest(&[b.clone(), a.clone()]), expected);
    assert_ne!(plan.initial_digest(std::slice::from_ref(&a)), expected);
    assert_ne!(plan.initial_digest(&[a]), plan.initial_digest(&[b]));
    assert_eq!(
        plan.initial_digest(&[]),
        *blake3::hash(&plan.digest()).as_bytes()
    );
}

#[test]
// HOST-F-78 (part): checks a continuing home asks for whole-plan consent and a false one-shot answer falls back; not the fresh-home skip, which a sibling checks.
fn ac3_continuing_home_and_false_answer_ask_for_confirm_install() {
    let rig = rig(Armed::Any, true);
    let first = release(&rig, "counter", "a");
    let plan = plan_of(&rig, &first);
    rig.rt
        .block_on(rig.host.install(plan, Requester::App))
        .unwrap();
    rig.fake.installs.lock().unwrap().clear();
    rig.fake.initials.lock().unwrap().clear();
    // After a committed install: ordinary consent, the armed answer is ignored.
    let second = release(&rig, "accounts-v2", "b");
    let plan = plan_of(&rig, &second);
    let count = plan.entries().len();
    rig.rt
        .block_on(rig.host.install_initial_configuration(plan, vec![]))
        .unwrap();
    let installs = rig.fake.installs.lock().unwrap();
    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].requester, Requester::App);
    assert_eq!(installs[0].entries.len(), count);
    drop(installs);
    assert!(rig.fake.initials.lock().unwrap().is_empty());
    // After remove-all: still continuing.
    for m in rig.host.mods() {
        rig.host.remove(&m.local, true).unwrap();
    }
    assert!(rig.host.mods().is_empty());
    rig.fake.installs.lock().unwrap().clear();
    let plan = plan_of(&rig, &second);
    rig.rt
        .block_on(rig.host.install_initial_configuration(plan, vec![]))
        .unwrap();
    assert_eq!(rig.fake.installs.lock().unwrap().len(), 1);
    assert!(rig.fake.initials.lock().unwrap().is_empty());
}

#[test]
fn ac3_false_answer_falls_back_and_refusal_installs_nothing() {
    let rig = rig(Armed::No, true);
    let pair = release(&rig, "counter", "a");
    let plan = plan_of(&rig, &pair);
    rig.rt
        .block_on(rig.host.install_initial_configuration(plan, vec![]))
        .unwrap();
    assert_eq!(rig.fake.initials.lock().unwrap().len(), 1);
    assert_eq!(rig.fake.installs.lock().unwrap().len(), 1);
    assert_eq!(rig.host.mods().len(), 1);

    let refused = self::rig(Armed::No, false);
    let pair = release(&refused, "counter", "a");
    let plan = plan_of(&refused, &pair);
    let error = refused
        .rt
        .block_on(refused.host.install_initial_configuration(plan, vec![]))
        .unwrap_err();
    assert!(matches!(error, HostError::Refused(_)), "{error:?}");
    assert_eq!(refused.fake.installs.lock().unwrap().len(), 1);
    assert!(refused.host.mods().is_empty());
}

#[test]
fn ac4_unexpected_entries_and_digests_do_not_use_the_bypass() {
    let rig = rig(Armed::Any, true);
    // A folder source.
    let plan = rig
        .host
        .plan(vec![Source::Folder(fixture("counter"))])
        .unwrap();
    let error = rig
        .rt
        .block_on(rig.host.install_initial_configuration(plan, vec![]))
        .unwrap_err();
    assert!(
        matches!(&error, HostError::Refused(m) if m.contains("verified release")),
        "{error:?}"
    );
    // A withheld grant that the entry does not declare.
    let pair = release(&rig, "counter", "a");
    let plan = plan_of(&rig, &pair);
    let local = plan.entries()[0].local.clone();
    let error = rig
        .rt
        .block_on(
            rig.host
                .install_initial_configuration(plan, vec![(local, http("nope.test"))]),
        )
        .unwrap_err();
    assert!(
        matches!(&error, HostError::Refused(m) if m.contains("withheld grant")),
        "{error:?}"
    );
    assert!(rig.host.mods().is_empty());
    assert!(rig.fake.initials.lock().unwrap().is_empty());
    assert!(rig.fake.installs.lock().unwrap().is_empty());

    // The answer was for another withheld set: the digest does not match, so consent is asked.
    let pair = release(&rig, "accounts-v2", "b");
    let plan = plan_of(&rig, &pair);
    let local = plan.entries()[0].local.clone();
    let armed = plan.initial_digest(&[(local.clone(), http("api.openai.com"))]);
    *rig.fake.armed.lock().unwrap() = Armed::Only(armed);
    rig.rt
        .block_on(
            rig.host
                .install_initial_configuration(plan, vec![(local.clone(), http("judge.test"))]),
        )
        .unwrap();
    assert_eq!(rig.fake.installs.lock().unwrap().len(), 1);
    // The ordinary answer withheld nothing.
    assert!(granted(&rig.host, &local).iter().all(|(_, on)| *on));
}

#[test]
fn ac5_existing_configuration_always_asks_even_when_unchanged() {
    let rig = rig(Armed::Any, true);
    let pair = release(&rig, "counter", "a");
    let plan = plan_of(&rig, &pair);
    rig.rt
        .block_on(rig.host.install(plan, Requester::App))
        .unwrap();
    rig.fake.installs.lock().unwrap().clear();
    let plan = plan_of(&rig, &pair);
    assert!(!plan.needs_confirmation());
    let count = plan.entries().len();
    rig.rt
        .block_on(rig.host.install_existing_configuration(plan))
        .unwrap();
    let installs = rig.fake.installs.lock().unwrap();
    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].requester, Requester::App);
    assert_eq!(installs[0].entries.len(), count);
    drop(installs);
    assert!(rig.fake.initials.lock().unwrap().is_empty());

    let refused = self::rig(Armed::Any, false);
    let pair = release(&refused, "counter", "a");
    let plan = plan_of(&refused, &pair);
    let error = refused
        .rt
        .block_on(refused.host.install_existing_configuration(plan))
        .unwrap_err();
    assert!(matches!(error, HostError::Refused(_)), "{error:?}");
    assert!(refused.host.mods().is_empty());
}

#[test]
// HOST-F-78 (part): checks `install` by the app, the local API and a mod never consults the one-shot answer, though it would accept; not the two configuration methods, which siblings check.
fn ac6_plain_install_never_consults_the_one_shot_answer() {
    let rig = rig(Armed::Any, true);
    let pair = release(&rig, "counter", "a");
    let plan = plan_of(&rig, &pair);
    rig.rt
        .block_on(rig.host.install(plan, Requester::App))
        .unwrap();
    let other = release(&rig, "accounts-v2", "b");
    let plan = plan_of(&rig, &other);
    rig.rt
        .block_on(rig.host.install(plan, Requester::LocalApi))
        .unwrap();
    let third = release(&rig, "hello", "c");
    let plan = plan_of(&rig, &third);
    let by = LocalName::parse("counter").unwrap();
    let error = rig
        .rt
        .block_on(rig.host.install(plan, Requester::Mod(by)))
        .unwrap_err();
    assert!(matches!(error, HostError::Refused(_)), "{error:?}");
    assert!(rig.fake.initials.lock().unwrap().is_empty());
    // A fresh home too: the plain install of a plan the one-shot answer would accept.
    let fresh = self::rig(Armed::Any, true);
    let pair = release(&fresh, "counter", "a");
    let plan = plan_of(&fresh, &pair);
    fresh
        .rt
        .block_on(fresh.host.install(plan, Requester::App))
        .unwrap();
    assert!(fresh.fake.initials.lock().unwrap().is_empty());
    assert_eq!(fresh.fake.installs.lock().unwrap().len(), 1);
}

#[test]
// HOST-F-78 (part): checks a withheld pair must name the declared grant exactly, since commit withholds by equality; not a missing grant, which a sibling checks.
fn ac4_a_withheld_grant_of_another_interface_version_is_refused() {
    let rig = rig(Armed::Any, true);
    let shelf = release(&rig, "shelf", "a");
    // `recs` calls `shelf`, pinned to the publisher `a` that released it.
    let recs_dir = rig.dir.path().join("recs");
    pkg::pack(&fixture("recs"), false)
        .unwrap()
        .unpack(&recs_dir)
        .unwrap();
    let log = Log::open(&rig.dir.path().join("logs").join("a")).unwrap();
    std::fs::write(
        recs_dir.join("deps.json"),
        format!(r#"{{"mods:shelf": "{}"}}"#, log.identity().unwrap()),
    )
    .unwrap();
    let package = pkg::pack(&recs_dir, false).unwrap();
    let body = Release::new(&Mod::read(&recs_dir).unwrap(), &package).unwrap();
    let recs = (package, log.append(RELEASE_KIND, &body.encode()).unwrap());
    let plan = rig.host.plan(vec![source(&shelf), source(&recs)]).unwrap();
    let entry = plan
        .entries()
        .iter()
        .find(|e| e.local.as_ref() == "recs")
        .unwrap();
    let local = entry.local.clone();
    let Some(Grant::Call { provider, .. }) = entry
        .grants
        .iter()
        .find(|g| matches!(g, Grant::Call { .. }))
        .cloned()
    else {
        panic!("recs declares a call grant");
    };
    let other = Grant::Call {
        interface: "mods:shelf/items@0.2.0".parse().unwrap(),
        provider,
    };
    assert!(!entry.grants.contains(&other));
    let error = rig
        .rt
        .block_on(
            rig.host
                .install_initial_configuration(plan, vec![(local, other)]),
        )
        .unwrap_err();
    assert!(
        matches!(&error, HostError::Refused(m) if m.contains("withheld grant")),
        "{error:?}"
    );
    assert!(rig.host.mods().is_empty());
    assert!(rig.fake.initials.lock().unwrap().is_empty());
}

/// A `Confirm` that keeps the default `initial_configuration`.
struct Plain(Arc<Fake>);
impl Confirm for Plain {
    fn install(&self, request: InstallRequest) -> Pin<Box<dyn Future<Output = Answer> + Send>> {
        let digest = request.digest;
        self.0.installs.lock().unwrap().push(request);
        Box::pin(async move {
            Answer::Approve {
                digest,
                withhold: vec![],
            }
        })
    }
}

#[test]
// HOST-F-78 (part): checks an app that does not answer the one-shot question gets `Confirm::install` in a fresh home; not an answer of false, which a sibling checks.
fn ac3_the_default_one_shot_answer_is_no() {
    let fake = Fake::new(Armed::No, true);
    let dir = tempfile::tempdir().unwrap();
    let app: Arc<dyn Confirm> = Arc::new(Plain(Arc::clone(&fake)));
    let host = Host::open(dir.path(), Mode::Home { app: Some(app) }, Limits::default()).unwrap();
    let rig = Rig {
        dir,
        host,
        fake,
        rt: tokio::runtime::Runtime::new().unwrap(),
    };
    let pair = release(&rig, "counter", "a");
    let plan = plan_of(&rig, &pair);
    rig.rt
        .block_on(rig.host.install_initial_configuration(plan, vec![]))
        .unwrap();
    assert_eq!(rig.fake.installs.lock().unwrap().len(), 1);
}
