//! Step 10 (stage 11): S40 to S47 with the fixture `manager` (TECHNICAL 13.2).
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use serde_json::{Value, json};
use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;
use watane_host::watane_pkg::Grant;
use watane_host::{
    Answer, Ask, CallCode, Caller, Confirm, Fakes, Harness, Host, InstallRequest, Limits,
    LocalName, ManageOutcome, ManageRecord, ManageRequest, Mode, Outcome, Reduction, Requester,
    Source,
};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mods")
        .join(name)
}
fn local(name: &str) -> LocalName {
    LocalName::parse(name).unwrap()
}

/// The app: records what it is asked and answers `manage` from a gate.
#[derive(Default)]
struct App {
    withhold: Mutex<Vec<(LocalName, Grant)>>,
    installs: Mutex<Vec<Requester>>,
    reduced: Mutex<Vec<(LocalName, Reduction)>>,
    requests: Mutex<Vec<ManageRequest>>,
    gates: Mutex<VecDeque<oneshot::Receiver<ManageOutcome>>>,
    dropped: AtomicUsize,
}
struct Guard(Arc<App>);
impl Drop for Guard {
    fn drop(&mut self) {
        self.0.dropped.fetch_add(1, Ordering::SeqCst);
    }
}
struct AppRef(Arc<App>);
impl App {
    /// The answer of the next request.
    fn gate(&self) -> oneshot::Sender<ManageOutcome> {
        let (tx, rx) = oneshot::channel();
        self.gates.lock().unwrap().push_back(rx);
        tx
    }
}
impl Confirm for AppRef {
    fn install(&self, request: InstallRequest) -> Pin<Box<dyn Future<Output = Answer> + Send>> {
        let digest = request.digest;
        self.0.installs.lock().unwrap().push(request.requester);
        let withhold = self.0.withhold.lock().unwrap().clone();
        Box::pin(async move { Answer::Approve { digest, withhold } })
    }
    fn manage(
        &self,
        request: ManageRequest,
    ) -> Pin<Box<dyn Future<Output = ManageOutcome> + Send>> {
        self.0.requests.lock().unwrap().push(request);
        let gate = self.0.gates.lock().unwrap().pop_front();
        let guard = Guard(Arc::clone(&self.0));
        Box::pin(async move {
            let _guard = guard;
            match gate {
                Some(rx) => rx.await.unwrap_or(ManageOutcome::Denied),
                None => std::future::pending().await,
            }
        })
    }
    fn reduced(&self, by: &LocalName, reduction: &Reduction) {
        self.0
            .reduced
            .lock()
            .unwrap()
            .push((by.clone(), reduction.clone()));
    }
}

struct World {
    _dir: tempfile::TempDir,
    host: Arc<Host>,
    app: Arc<App>,
    runtime: tokio::runtime::Runtime,
}
impl World {
    fn new(names: &[&str], withhold: Vec<(LocalName, Grant)>) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let app = Arc::new(App::default());
        *app.withhold.lock().unwrap() = withhold;
        let host = Host::open(
            dir.path(),
            Mode::Home {
                app: Some(Arc::new(AppRef(Arc::clone(&app)))),
            },
            Limits::default(),
        )
        .unwrap();
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let plan = host
            .plan(names.iter().map(|n| Source::Folder(fixture(n))).collect())
            .unwrap();
        runtime
            .block_on(host.install(plan, Requester::App))
            .unwrap();
        app.installs.lock().unwrap().clear();
        Self {
            _dir: dir,
            host,
            app,
            runtime,
        }
    }
    fn standard() -> Self {
        Self::new(&["counter", "manager", "recs", "shelf"], vec![])
    }
    fn call(
        &self,
        who: &str,
        function: &str,
        args: Value,
    ) -> Result<Value, watane_host::CallError> {
        let host = Arc::clone(&self.host);
        let who = local(who);
        let function = function.to_owned();
        std::thread::Builder::new()
            .stack_size(16 << 20)
            .spawn(move || host.call(&Caller::Page, &who, &function, args))
            .unwrap()
            .join()
            .unwrap()
    }
    fn manager(&self, function: &str, args: Value) -> Value {
        self.call("manager", function, args).unwrap()
    }
    fn code(&self, who: &str, function: &str) -> CallCode {
        self.call(who, function, json!({})).unwrap_err().code
    }
    fn recs_call_grant(&self) -> Value {
        self.manager("api.mods", json!({}))[2]["grants"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["grant"].get("call").is_some())
            .unwrap()["grant"]
            .clone()
    }
    fn state(&self, id: &str) -> Value {
        self.manager("api.request", json!({ "id": id }))
    }
    fn wait_state(&self, id: &str, want: Value) {
        let end = Instant::now() + Duration::from_secs(5);
        while self.state(id) != want {
            assert!(Instant::now() < end, "request {id} never became {want}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}
fn is_id(v: &Value) -> bool {
    let s = v.as_str().unwrap();
    s.len() == 32
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[test]
// HOST-F-49 (part): checks the list of every installed mod in order with version, publisher, release, origin (null for a local mod), enabled state, grants, links and binds; not a publisher or origin value of a published mod, or a non-empty bind; a sibling checks the ungranted call.
fn ac1_s40_mods_lists_every_mod_in_order_with_literal_json_host_f_49() {
    let w = World::standard();
    let mods = w.manager("api.mods", json!({}));
    let names: Vec<_> = mods
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["local"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["counter", "manager", "recs", "shelf"]);
    let recs = &mods[2];
    assert_eq!(recs["identity"], "local/recs");
    assert_eq!(recs["enabled"], true);
    assert_eq!(recs["version"], "0.1.0");
    assert_eq!(recs["publisher"], Value::Null);
    assert_eq!(recs["origin"], Value::Null);
    assert_eq!(recs["binds"], json!([]));
    assert_eq!(recs["has-page"], true);
    assert_eq!(recs["has-logic"], true);
    assert_eq!(
        recs["links"],
        json!([
            {"kind":"call","interface":"mods:shelf/items@0.1.0","provider":"shelf","provider-interface":"mods:shelf/items@0.1.0"},
            {"kind":"subscribe","interface":"mods:shelf/events@0.1.0","provider":"shelf","provider-interface":"mods:shelf/events@0.1.0"},
        ])
    );
    assert_eq!(
        recs["grants"],
        json!([
            {"grant":"storage","granted":true},
            {"grant":{"call":{"interface":"mods:shelf/items@0.1.0","provider":"local/shelf"}},"granted":true},
            {"grant":{"subscribe":{"interface":"mods:shelf/events@0.1.0","provider":"local/shelf"}},"granted":true},
        ])
    );
    assert_eq!(mods[1]["name"], "Desk");
    assert!(
        mods[1]["grants"]
            .as_array()
            .unwrap()
            .contains(&json!({"grant":"manage","granted":true}))
    );
}

#[test]
fn s481_manage_withdraws_the_any_host_grant() {
    fn copy(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let target = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy(&entry.path(), &target);
            } else {
                fs::copy(entry.path(), target).unwrap();
            }
        }
    }
    let w = World::new(&["manager"], vec![]);
    let mod_dir = tempfile::tempdir().unwrap();
    copy(&fixture("accounts-v2"), mod_dir.path());
    let file = mod_dir.path().join("mod.toml");
    let mut toml = fs::read_to_string(&file).unwrap();
    toml.push_str("any_host = true\n");
    fs::write(file, toml).unwrap();
    let plan = w
        .host
        .plan(vec![Source::Folder(mod_dir.path().to_path_buf())])
        .unwrap();
    w.runtime
        .block_on(w.host.install(plan, Requester::App))
        .unwrap();
    let state = |w: &World| {
        w.manager("api.mods", json!({}))
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["local"] == "accounts-v2")
            .unwrap()["grants"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["grant"] == "http-any")
            .unwrap()["granted"]
            .clone()
    };
    assert_eq!(state(&w), json!(true));
    assert_eq!(
        w.manager(
            "api.withdraw",
            json!({"local":"accounts-v2","grant":"http-any"})
        ),
        json!({"ok":null})
    );
    assert_eq!(state(&w), json!(false));
    assert_eq!(
        w.app.reduced.lock().unwrap().as_slice(),
        &[(
            local("manager"),
            Reduction::Withdraw {
                local: local("accounts-v2"),
                grant: Grant::HttpAny
            }
        )]
    );
}

#[test]
// HOST-F-49 (part): checks a manager without the grant to manage fails `api.mods` with not granted; not the list itself (a sibling checks it).
fn ac1_s40_without_the_grant_mods_fails_not_granted_host_f_49() {
    let w = World::new(
        &["manager", "counter"],
        vec![(local("manager"), Grant::Manage)],
    );
    assert_eq!(w.code("manager", "api.mods"), CallCode::NotGranted);
}

#[test]
// HOST-F-50
fn ac2_s41_reductions_tell_the_app_then_act_host_f_50() {
    let w = World::standard();
    assert_eq!(
        w.manager("api.disable", json!({"local":"counter"})),
        json!({"ok":null})
    );
    assert_eq!(
        *w.app.reduced.lock().unwrap(),
        vec![(local("manager"), Reduction::Disable(local("counter")))]
    );
    assert_eq!(w.code("counter", "api.get"), CallCode::Disabled);

    let grant = w.recs_call_grant();
    assert_eq!(
        w.manager("api.withdraw", json!({"local":"recs","grant":grant})),
        json!({"ok":null})
    );
    assert_eq!(w.code("recs", "api.suggest"), CallCode::NotGranted);

    let before = fs::read(crate::active_catalog(w.host.home())).unwrap();
    assert_eq!(
        w.manager("api.close-page", json!({"local":"shelf"})),
        json!({"ok":null})
    );
    assert_eq!(
        w.app.reduced.lock().unwrap().last().unwrap().1,
        Reduction::ClosePage(local("shelf"))
    );
    assert_eq!(
        fs::read(crate::active_catalog(w.host.home())).unwrap(),
        before
    );

    let nope = w.manager("api.disable", json!({"local":"nope"}));
    assert_eq!(nope["err"]["failure"]["code"], "no_mod");
    assert_eq!(w.app.reduced.lock().unwrap().len(), 3);
    // Without a question: the app was never asked a request.
    assert!(w.app.requests.lock().unwrap().is_empty());
}

#[test]
#[ignore = "slow: S457 full host install and management lifecycle"]
fn ac2_s82_open_page_reaches_the_app_on_a_served_host_in_chain_order() {
    let w = World::standard();
    let served = w
        .runtime
        .block_on(w.host.serve(0, axum::Router::new()))
        .unwrap();
    let before = fs::read(crate::active_catalog(w.host.home())).unwrap();
    assert_eq!(
        w.manager("api.open-page", json!({"local":"shelf"})),
        json!({"ok":null})
    );
    assert_eq!(
        *w.app.reduced.lock().unwrap(),
        vec![(local("manager"), Reduction::OpenPage(local("shelf")))]
    );
    assert_eq!(
        fs::read(crate::active_catalog(w.host.home())).unwrap(),
        before
    );
    w.app.reduced.lock().unwrap().clear();
    assert_eq!(
        w.manager("api.close-open-close", json!({"local":"shelf"})),
        Value::Null
    );
    assert_eq!(
        *w.app.reduced.lock().unwrap(),
        vec![
            (local("manager"), Reduction::ClosePage(local("shelf"))),
            (local("manager"), Reduction::OpenPage(local("shelf"))),
            (local("manager"), Reduction::ClosePage(local("shelf"))),
        ]
    );
    w.runtime.block_on(served.shutdown());
}

#[test]
#[ignore = "slow: S457 full host install and management lifecycle"]
fn ac3_s82_open_page_refuses_invalid_targets_without_effects() {
    let w = World::new(&["manager", "counter", "hog"], vec![]);
    w.host.disable(&local("counter")).unwrap();
    for (name, code) in [
        ("nope", "no_mod"),
        ("counter", "bad_request"),
        ("hog", "bad_request"),
        ("Bad!", "bad_request"),
    ] {
        let result = w.manager("api.open-page", json!({"local":name}));
        assert_eq!(result["err"]["failure"]["code"], code, "{name}: {result}");
        assert!(w.app.reduced.lock().unwrap().is_empty());
    }
}

#[test]
#[ignore = "slow: S457 full host install and management lifecycle"]
fn ac3_s82_open_page_requires_manage_and_discards_a_failed_call() {
    let w = World::standard();
    // Page presence comes from ui/, even before the host has a page URL.
    assert_eq!(
        w.manager("api.open-page", json!({"local":"shelf"})),
        json!({"ok":null})
    );
    assert_eq!(
        *w.app.reduced.lock().unwrap(),
        vec![(local("manager"), Reduction::OpenPage(local("shelf")))]
    );
    w.app.reduced.lock().unwrap().clear();
    assert_eq!(
        w.call(
            "manager",
            "api.open-page-then-fail",
            json!({"local":"shelf"})
        )
        .unwrap_err()
        .code,
        CallCode::Trap
    );
    assert!(w.app.reduced.lock().unwrap().is_empty());
    w.host.revoke(&local("manager"), &Grant::Manage).unwrap();
    assert_eq!(
        w.call("manager", "api.open-page", json!({"local":"shelf"}))
            .unwrap_err()
            .code,
        CallCode::NotGranted
    );
    assert!(w.app.reduced.lock().unwrap().is_empty());
}

// TECHNICAL 6.10: a detached commit can land after the root already applied
// its effects, and must still deliver its manage reduction.
#[test]
fn s592_detached_commit_applies_its_manage_effect() {
    let w = World::new(&["s592-detached-manager", "shelf"], vec![]);
    w.call("s592-detached-manager", "api.kick", json!(null))
        .unwrap();
    assert!(w.app.reduced.lock().unwrap().is_empty());
    w.call("s592-detached-manager", "api.release", json!(null))
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let reduced = w.app.reduced.lock().unwrap().clone();
        if !reduced.is_empty() {
            assert_eq!(
                reduced,
                vec![(
                    local("s592-detached-manager"),
                    Reduction::OpenPage(local("shelf"))
                )]
            );
            break;
        }
        assert!(Instant::now() < deadline, "detached manage was not applied");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn adv_s592_detached_manage_overtakes_root_manage_order() {
    let w = World::new(&["adv-s592-order", "counter", "shelf"], vec![]);
    for spins in (0..40).chain((0..40).map(|_| 1)).chain((0..40).map(|_| 3)) {
        w.host.enable(&local("counter")).unwrap();
        w.app.reduced.lock().unwrap().clear();
        w.call("adv-s592-order", "api.kick", json!([spins]))
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let reduced = loop {
            let reduced = w.app.reduced.lock().unwrap().clone();
            if reduced.len() == 3 {
                break reduced;
            }
            assert!(Instant::now() < deadline, "spins {spins}: {reduced:?}");
            std::thread::sleep(Duration::from_millis(5));
        };
        let order: Vec<_> = reduced.into_iter().map(|(_, r)| r).collect();
        assert_eq!(
            order,
            vec![
                Reduction::Disable(local("counter")),
                Reduction::OpenPage(local("shelf")),
                Reduction::ClosePage(local("shelf")),
            ],
            "spins {spins}: effects applied out of commit order"
        );
    }
}

#[test]
fn s592_subscriber_detached_commit_applies_its_manage_effect() {
    let w = World::new(
        &["s466-source", "s592-detached-subscriber", "shelf"],
        vec![],
    );
    w.call("s466-source", "api.emit", json!({"value": 1}))
        .unwrap();
    assert!(w.app.reduced.lock().unwrap().is_empty());
    w.call("s592-detached-subscri", "api.release", json!(null))
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let reduced = w.app.reduced.lock().unwrap().clone();
        if !reduced.is_empty() {
            assert_eq!(
                reduced,
                vec![(
                    local("s592-detached-subscri"),
                    Reduction::OpenPage(local("shelf"))
                )]
            );
            break;
        }
        assert!(
            Instant::now() < deadline,
            "subscriber's detached manage was lost"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
#[ignore = "slow: S457 full host install and management lifecycle"]
fn ac4_s82_harness_fakes_and_records_open_page() {
    let h = harness_fakes();
    assert_eq!(
        h.call("api.open-page", json!({"local":"uninstalled"}))
            .unwrap(),
        Outcome {
            value: json!({"ok":null}),
            events: vec![],
            manages: vec![ManageRecord {
                function: "open-page".into(),
                args: json!({"local":"uninstalled"})
            }],
            requests: vec![],
        }
    );
}

#[test]
fn ac5_s82_manager_component_exports_open_page() {
    let w = World::new(&["manager"], vec![]);
    let function = w
        .host
        .functions(&local("manager"))
        .unwrap()
        .into_iter()
        .find(|f| f.name == "open-page")
        .expect("manager exports open-page");
    assert_eq!(function.params, vec![("local".into(), "string".into())]);
    assert_eq!(
        function.result.as_deref(),
        Some(
            "result<_, variant { failure(record { code: string, message: string }), refused(enum { bad-request, no-mod, no-function, disabled, not-granted, conflict, cancelled, trap, internal, limit-memory, limit-handles, limit-inbound, limit-depth, limit-state-size, limit-state-quota, limit-call-buffer, limit-tool-calls }) }>"
        )
    );
}

#[test]
// HOST-F-51 (part): checks a grant request gets a 32 hex id, reaches the app as `Ask::Grant` by the manager, is pending then approved, and the host does not act itself; not install, update, enable or remove requests, or the one-open-request limit (siblings check the update and remove kinds and the limit).
fn ac3_s42_a_request_is_pending_then_decided_by_the_app_host_f_51() {
    let w = World::standard();
    let grant = w.recs_call_grant();
    w.manager("api.withdraw", json!({"local":"recs","grant":grant}));
    let gate = w.app.gate();
    let result = w.manager("api.request-grant", json!({"local":"recs","grant":grant}));
    let id = result["ok"].as_str().unwrap().to_owned();
    assert!(is_id(&result["ok"]), "{result}");
    {
        let requests = w.app.requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].id.as_str(), id);
        assert_eq!(requests[0].by, local("manager"));
        assert!(
            matches!(&requests[0].ask, Ask::Grant { local: l, grant: Grant::Call { .. } } if l == &local("recs"))
        )
    };
    assert_eq!(w.state(&id), json!("pending"));
    gate.send(ManageOutcome::Approved).unwrap();
    w.wait_state(&id, json!("approved"));
    // The app acts, not the host: the grant is still withdrawn.
    assert_eq!(w.code("recs", "api.suggest"), CallCode::NotGranted);
    assert_eq!(
        w.manager("api.request-enable", json!({"local":"counter"}))["err"]["failure"]["code"],
        "bad_request"
    );
    assert_eq!(w.state("0123456789abcdef0123456789abcdef"), Value::Null);
}

fn bump(dir: &Path, text: &str) {
    fs::write(dir.join("ui/app.js"), text).unwrap();
}
fn counter_copy() -> tempfile::TempDir {
    fn copy(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let dest = to.join(entry.file_name());
            if entry.path().is_dir() {
                copy(&entry.path(), &dest);
            } else {
                fs::copy(entry.path(), dest).unwrap();
            }
        }
    }
    let dir = tempfile::tempdir().unwrap();
    copy(&fixture("counter"), dir.path());
    dir
}

#[test]
// HOST-F-52 (part): checks an update with no new grant asked by a manager reaches the app once with that requester, an app-asked update does not, and a manager without the grant is refused; not a first install (a sibling checks it).
fn ac4_s43_an_install_that_a_manager_asked_is_always_asked_host_f_52() {
    let w = World::standard();
    let copy = counter_copy();
    bump(copy.path(), "// S43 first change\n");
    let plan = w
        .host
        .plan(vec![Source::Folder(copy.path().to_owned())])
        .unwrap();
    assert!(!plan.needs_confirmation());
    w.runtime
        .block_on(w.host.install(plan, Requester::Mod(local("manager"))))
        .unwrap();
    assert_eq!(
        *w.app.installs.lock().unwrap(),
        vec![Requester::Mod(local("manager"))]
    );

    bump(copy.path(), "// S43 second change\n");
    let plan = w
        .host
        .plan(vec![Source::Folder(copy.path().to_owned())])
        .unwrap();
    w.runtime
        .block_on(w.host.install(plan, Requester::App))
        .unwrap();
    assert_eq!(w.app.installs.lock().unwrap().len(), 1);

    w.host.revoke(&local("manager"), &Grant::Manage).unwrap();
    bump(copy.path(), "// S43 third change\n");
    let plan = w
        .host
        .plan(vec![Source::Folder(copy.path().to_owned())])
        .unwrap();
    let error = w
        .runtime
        .block_on(w.host.install(plan, Requester::Mod(local("manager"))))
        .unwrap_err();
    assert_eq!(error.code(), "refused");
    assert_eq!(w.app.installs.lock().unwrap().len(), 1);
}

#[test]
// HOST-F-52 (part): checks a first install that a manager asked reaches the app once with that requester; not an update (a sibling checks it).
#[ignore = "slow: S457 real manager install and confirmation lifecycle"]
fn ac4_s43_a_first_install_that_a_manager_asked_is_asked_host_f_52() {
    let w = World::standard();
    let plan = w.host.plan(vec![Source::Folder(fixture("echo"))]).unwrap();
    w.runtime
        .block_on(w.host.install(plan, Requester::Mod(local("manager"))))
        .unwrap();
    assert_eq!(
        *w.app.installs.lock().unwrap(),
        vec![Requester::Mod(local("manager"))]
    );
    assert!(w.host.get(&local("echo")).is_some());
}

#[test]
// HOST-F-51 (part): checks a remove request and an update request reach the app, a second request while one is open fails `request_open` naming the first id, and a new one succeeds after the app answers; not install, enable or grant requests (a sibling checks the grant kind).
fn ac5_s44_one_request_at_a_time_host_f_51() {
    let w = World::standard();
    let gate = w.app.gate();
    let first = w.manager(
        "api.request-remove",
        json!({"local":"shelf","delete-data":true}),
    );
    let id = first["ok"].as_str().unwrap().to_owned();
    assert!(matches!(
        &w.app.requests.lock().unwrap()[0].ask,
        Ask::Remove {
            delete_data: true,
            ..
        }
    ));
    for (function, args) in [
        ("api.request-update", json!({"local":"counter"})),
        (
            "api.request-remove",
            json!({"local":"counter","delete-data":false}),
        ),
    ] {
        let second = w.manager(function, args);
        assert_eq!(second["err"]["failure"]["code"], "request_open");
        assert!(
            second["err"]["failure"]["message"]
                .as_str()
                .unwrap()
                .contains(&id)
        );
    }
    assert_eq!(w.app.requests.lock().unwrap().len(), 1);
    gate.send(ManageOutcome::Failed("no disk".into())).unwrap();
    w.wait_state(&id, json!({"failed": "no disk"}));
    let third = w.manager("api.request-update", json!({"local":"counter"}));
    assert!(is_id(&third["ok"]), "{third}");
    assert!(matches!(
        &w.app.requests.lock().unwrap()[1].ask,
        Ask::Update(l) if l == &local("counter")
    ));
}

#[test]
// HOST-F-53
fn ac6_s45_losing_the_grant_denies_a_pending_request_and_drops_its_future_host_f_53() {
    let w = World::standard();
    let id = w.manager("api.request-enable", json!({"local":"counter"}));
    assert_eq!(id["err"]["failure"]["code"], "bad_request");
    w.manager("api.disable", json!({"local":"counter"}));
    let _gate = w.app.gate();
    let id = w.manager("api.request-enable", json!({"local":"counter"}))["ok"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(w.app.dropped.load(Ordering::SeqCst), 0);
    w.host.revoke(&local("manager"), &Grant::Manage).unwrap();
    let end = Instant::now() + Duration::from_secs(5);
    while w.app.dropped.load(Ordering::SeqCst) == 0 {
        assert!(Instant::now() < end, "the future was not dropped");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(w.code("manager", "api.mods"), CallCode::NotGranted);
    w.host.grant(&local("manager"), &Grant::Manage).unwrap();
    assert_eq!(w.state(&id), json!("denied"));
}

#[test]
// HOST-F-54 (part): checks a failed call tells the app nothing and disables nothing, and a succeeding call does; not a failed withdraw or request, which no manager fixture function fails.
fn ac7_s46_a_failed_call_reduces_nothing_host_f_54() {
    let w = World::standard();
    assert_eq!(
        w.call(
            "manager",
            "api.disable-then-fail",
            json!({"local":"counter"})
        )
        .unwrap_err()
        .code,
        CallCode::Trap
    );
    assert!(w.host.get(&local("counter")).unwrap().enabled);
    assert!(w.app.reduced.lock().unwrap().is_empty());
    assert_eq!(
        w.manager("api.disable-then-read", json!({"local":"counter"})),
        json!(true)
    );
    assert!(!w.host.get(&local("counter")).unwrap().enabled);
    assert_eq!(w.app.reduced.lock().unwrap().len(), 1);
}

#[test]
// HOST-F-55 (part): checks in a preview a request is refused at once and a reduction still works; not a participant home with no app (a sibling checks it).
fn ac8_s47_a_preview_refuses_requests_but_reduces_host_f_55() {
    let dir = tempfile::tempdir().unwrap();
    let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(&[fixture("manager"), fixture("counter")], 0)
        .unwrap();
    let call = |function: &'static str, args: Value| {
        let host = Arc::clone(&host);
        std::thread::Builder::new()
            .stack_size(16 << 20)
            .spawn(move || host.call(&Caller::Page, &local("manager"), function, args))
            .unwrap()
            .join()
            .unwrap()
            .unwrap()
    };
    let refused = call("api.request-enable", json!({"local":"counter"}));
    assert_eq!(refused["err"]["failure"]["code"], "refused");
    assert_eq!(
        call("api.disable", json!({"local":"counter"})),
        json!({"ok":null})
    );
    assert!(!host.get(&local("counter")).unwrap().enabled);
}

#[test]
// HOST-F-55 (part): checks in a participant home with no app a request is refused at once and a reduction still works; not a preview (a sibling checks it).
fn ac8_s47_a_home_with_no_app_refuses_requests_but_reduces_host_f_55() {
    let dir = tempfile::tempdir().unwrap();
    // Installed with an app, then opened again as a participant home with no app.
    let first = Host::open(
        dir.path(),
        Mode::Home {
            app: Some(Arc::new(AppRef(Arc::new(App::default())))),
        },
        Limits::default(),
    )
    .unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let plan = first
        .plan(vec![
            Source::Folder(fixture("manager")),
            Source::Folder(fixture("counter")),
        ])
        .unwrap();
    runtime
        .block_on(first.install(plan, Requester::App))
        .unwrap();
    drop(first);
    let host = Host::open(dir.path(), Mode::Home { app: None }, Limits::default()).unwrap();
    let call = |function: &'static str, args: Value| {
        let host = Arc::clone(&host);
        std::thread::Builder::new()
            .stack_size(16 << 20)
            .spawn(move || host.call(&Caller::Page, &local("manager"), function, args))
            .unwrap()
            .join()
            .unwrap()
            .unwrap()
    };
    let refused = call("api.request-enable", json!({"local":"counter"}));
    assert_eq!(refused["err"]["failure"]["code"], "refused");
    assert_eq!(
        call("api.disable", json!({"local":"counter"})),
        json!({"ok":null})
    );
    assert!(!host.get(&local("counter")).unwrap().enabled);
}

fn harness_fakes() -> Harness {
    Harness::open(&fixture("manager"), Fakes::new()).unwrap()
}
#[test]
// HOST-F-56 (part): checks the harness fakes disable and withdraw, request-remove, -install and -update with literal results, records each in order (a failed call records nothing) and answers `mods` with the empty list; not close-page or the grant and enable requests, or a fake list (a sibling checks it).
fn ac8_s47_harness_fakes_and_records_host_f_56() {
    let h = harness_fakes();
    assert_eq!(
        h.call("api.disable", json!({"local":"x"})).unwrap(),
        Outcome {
            value: json!({"ok":null}),
            events: vec![],
            manages: vec![ManageRecord {
                function: "disable".into(),
                args: json!({"local":"x"}),
            }],
            requests: vec![],
        }
    );
    let out = h
        .call("api.withdraw", json!({"local":"x","grant":"storage"}))
        .unwrap();
    assert_eq!(
        out.manages,
        vec![ManageRecord {
            function: "withdraw".into(),
            args: json!({"local":"x","grant":"storage"}),
        }]
    );
    let out = h.call("api.mods", json!({})).unwrap();
    assert_eq!((out.value, out.manages), (json!([]), vec![]));
    let one = h
        .call(
            "api.request-remove",
            json!({"local":"x","delete-data":true}),
        )
        .unwrap();
    assert_eq!(one.value, json!({"ok":"r1"}));
    assert_eq!(
        one.manages,
        vec![ManageRecord {
            function: "request-remove".into(),
            args: json!({"local":"x","delete-data":true}),
        }]
    );
    assert_eq!(
        h.call("api.request-install", json!({"release":"x","link":null}))
            .unwrap()
            .value,
        json!({"ok":"r2"})
    );
    // A failed call records nothing and takes no number.
    h.call("api.disable-then-fail", json!({"local":"x"}))
        .unwrap_err();
    assert_eq!(
        h.call("api.request-update", json!({"local":"x"}))
            .unwrap()
            .value,
        json!({"ok":"r3"})
    );
    assert_eq!(
        h.call("api.request", json!({"id":"r1"})).unwrap().value,
        json!("pending")
    );
}

#[test]
// HOST-F-56 (part): checks the harness returns the fake `mods` list from the file; not the recording of reductions and requests (a sibling checks it).
fn ac8_s47_harness_returns_the_fake_list_host_f_56() {
    let info = json!({
        "local":"a","identity":"local/a","slug":"a","name":"A","summary":"s","version":"0.1.0",
        "publisher":null,"release":null,"origin":null,"enabled":true,"has-page":false,
        "has-logic":true,"grants":[{"grant":"storage","granted":false}],"links":[],"binds":[],
        "error":null
    });
    let mut fakes = Fakes::new();
    fakes.insert(
        "watane:host/manage".into(),
        [("mods".to_owned(), json!([info]))].into(),
    );
    let h = Harness::open(&fixture("manager"), fakes).unwrap();
    assert_eq!(h.call("api.mods", json!({})).unwrap().value, json!([info]));
}

#[test]
#[ignore = "slow: S457 full host install and management lifecycle"]
fn ac8_s47_a_served_manager_hears_catalog_after_a_disable() {
    let w = World::standard();
    let served = w
        .runtime
        .block_on(w.host.serve(free_port(), axum::Router::new()))
        .unwrap();
    let port = served.port;
    let client = reqwest::Client::builder()
        .resolve("manager.localhost", ([127, 0, 0, 1], port).into())
        .build()
        .unwrap();
    let message = w.runtime.block_on(async {
        let mut response = client
            .get(format!("http://manager.localhost:{port}/events"))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        let host = Arc::clone(&w.host);
        let disabler = tokio::task::spawn_blocking(move || {
            std::thread::Builder::new()
                .stack_size(16 << 20)
                .spawn(move || {
                    host.call(
                        &Caller::Page,
                        &local("manager"),
                        "api.disable",
                        json!({"local":"counter"}),
                    )
                })
                .unwrap()
                .join()
                .unwrap()
        });
        let mut seen = String::new();
        let found = tokio::time::timeout(Duration::from_secs(5), async {
            while let Some(chunk) = response.chunk().await.unwrap() {
                seen.push_str(&String::from_utf8_lossy(&chunk));
                if seen.contains(r#"data: {"type":"catalog"}"#) {
                    return true;
                }
            }
            false
        })
        .await
        .unwrap_or(false);
        disabler.await.unwrap().unwrap();
        (found, seen)
    });
    w.runtime.block_on(served.shutdown());
    assert!(message.0, "no catalog message in {:?}", message.1);
}

#[test]
fn ac9_s5_3_a_component_that_imports_manage_without_the_world_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    fn copy(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let dest = to.join(entry.file_name());
            if entry.path().is_dir() {
                copy(&entry.path(), &dest);
            } else {
                fs::copy(entry.path(), dest).unwrap();
            }
        }
    }
    let manager = dir.path().join("manager");
    copy(&fixture("manager"), &manager);
    fs::write(
        manager.join("wit/world.wit"),
        "package mods:manager@0.1.0;\ninterface api { who: func() -> string; }\nworld manager { import watane:host/caller@0.2.0; export api; }\n",
    )
    .unwrap();
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    let error = host.install_folders(&[manager], 0).unwrap_err();
    assert_eq!(error.code(), "invalid_mod");
    assert!(error.to_string().contains("watane:host/manage"), "{error}");
}

/// Withdraws the manager's `Manage` while the participant decides.
struct Revoker(std::sync::OnceLock<Arc<Host>>);
impl Confirm for Revoker {
    fn install(&self, request: InstallRequest) -> Pin<Box<dyn Future<Output = Answer> + Send>> {
        let digest = request.digest;
        if let Requester::Mod(by) = &request.requester {
            self.0.get().unwrap().revoke(by, &Grant::Manage).unwrap();
        }
        Box::pin(async move {
            Answer::Approve {
                digest,
                withhold: vec![],
            }
        })
    }
}

#[test]
#[ignore = "slow: S457 full host install and management lifecycle"]
fn ac4_s43_a_manager_install_is_checked_again_before_the_commit() {
    let dir = tempfile::tempdir().unwrap();
    let app = Arc::new(Revoker(std::sync::OnceLock::new()));
    let host = Host::open(
        dir.path(),
        Mode::Home {
            app: Some(Arc::<Revoker>::clone(&app)),
        },
        Limits::default(),
    )
    .unwrap();
    app.0.set(Arc::clone(&host)).ok().unwrap();
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let plan = host
        .plan(vec![
            Source::Folder(fixture("manager")),
            Source::Folder(fixture("counter")),
        ])
        .unwrap();
    runtime
        .block_on(host.install(plan, Requester::App))
        .unwrap();
    let copy = counter_copy();
    bump(copy.path(), "// S43 changed while asked\n");
    let plan = host
        .plan(vec![Source::Folder(copy.path().to_owned())])
        .unwrap();
    let error = runtime
        .block_on(host.install(plan, Requester::Mod(local("manager"))))
        .unwrap_err();
    assert_eq!(error.code(), "refused");
    let installed = fs::read(crate::active_mods(dir.path()).join("counter/ui/app.js")).unwrap();
    assert_eq!(
        installed,
        fs::read(fixture("counter").join("ui/app.js")).unwrap()
    );
}

#[test]
#[ignore = "slow: S457 full host install and management lifecycle"]
fn ac9_s96_a_listed_mod_can_hold_the_claude_grants() {
    let info = json!({
        "local":"a","identity":"local/a","slug":"a","name":"A","summary":"s","version":"0.1.0",
        "publisher":null,"release":null,"origin":null,"enabled":true,"has-page":false,
        "has-logic":true,
        "grants":[
            {"grant":"claude-code","granted":true},
            {"grant":"claude-code-shell","granted":false}
        ],
        "links":[],"binds":[],"error":null
    });
    let mut fakes = Fakes::new();
    fakes.insert(
        "watane:host/manage".into(),
        [("mods".to_owned(), json!([info]))].into(),
    );
    let h = Harness::open(&fixture("manager"), fakes).unwrap();
    assert_eq!(h.call("api.mods", json!({})).unwrap().value, json!([info]));
}
