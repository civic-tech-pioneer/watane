#![allow(clippy::unwrap_used, reason = "tests may panic")]
//! Agent tools (TECHNICAL 19.5, 19.7, 10.2, 10.3; FUNCTIONAL S56, S60, S65, S68): a home with an
//! app whose fake `Confirm` holds each consent answer until the test gives it, the fake `claude`,
//! and the installed mods `toolbox` (imports `agent-tools`), `toolbox-front`, `tool`, `manager`.

use crate::streams::{call_as, fixture, local, wait};
use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tempfile::TempDir;
use watane_host::{
    AccountError, AccountSource, Caller, Confirm, Consent, ConsentAnswer, ConsentRequest, Host,
    JudgeAccount, Limits, Mode, ToolsetName,
};

type Held = tokio::sync::oneshot::Sender<ConsentAnswer>;

/// The app: approves installs, names the fake `claude`, and holds each consent question.
#[derive(Default)]
struct App {
    program: Mutex<Option<PathBuf>>,
    asked: Mutex<Vec<ConsentRequest>>,
    held: Mutex<Vec<Option<Held>>>,
}
struct Asking(Arc<App>);
struct Accounts(PathBuf);
impl AccountSource for Accounts {
    fn openai_token(
        &self,
    ) -> Pin<Box<dyn std::future::Future<Output = Result<String, AccountError>> + Send>> {
        Box::pin(async { Err(AccountError::NoAccount) })
    }
    fn judge(&self, _: &str) -> Result<JudgeAccount, AccountError> {
        Err(AccountError::NoAccount)
    }
    fn claude_binary(&self) -> Result<PathBuf, AccountError> {
        Ok(self.0.clone())
    }
}
impl Confirm for Asking {
    fn install(
        &self,
        request: watane_host::InstallRequest,
    ) -> Pin<Box<dyn std::future::Future<Output = watane_host::Answer> + Send>> {
        let digest = request.digest;
        Box::pin(async move {
            watane_host::Answer::Approve {
                digest,
                withhold: vec![],
            }
        })
    }
    fn accounts(&self) -> Option<Arc<dyn AccountSource>> {
        let program = self.0.program.lock().unwrap().clone()?;
        Some(Arc::new(Accounts(program)))
    }
    fn consent(
        &self,
        request: ConsentRequest,
    ) -> Pin<Box<dyn std::future::Future<Output = ConsentAnswer> + Send>> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        // `held` before `asked`: a test that sees a question may answer it at once (S118).
        self.0.held.lock().unwrap().push(Some(tx));
        self.0.asked.lock().unwrap().push(request);
        Box::pin(async move { rx.await.unwrap_or(ConsentAnswer::Refused) })
    }
}

const MCP_INIT: &str = r#"{"type":"system","subtype":"init","tools":[],"mcp_servers":[{"name":"watane","status":"connected"}],"agents":[],"permissionMode":"default","plugins":[{"name":"watane-run"}]}"#;
/// The tools of `tool:api`, sorted by name (10.1).
const TOOL_NAMES: [&str; 6] = [
    "tool_api_boom",
    "tool_api_double",
    "tool_api_hello",
    "tool_api_refuse",
    "tool_api_slow",
    "tool_api_who",
];

/// The tools of `manager:api`, sorted by name (10.1).
const MANAGER_NAMES: [&str; 16] = [
    "manager_api_close-open-close",
    "manager_api_close-page",
    "manager_api_disable",
    "manager_api_disable-then-fail",
    "manager_api_disable-then-read",
    "manager_api_mods",
    "manager_api_open-page",
    "manager_api_open-page-then-fail",
    "manager_api_request",
    "manager_api_request-enable",
    "manager_api_request-grant",
    "manager_api_request-install",
    "manager_api_request-remove",
    "manager_api_request-update",
    "manager_api_who",
    "manager_api_withdraw",
];

struct Home {
    dir: TempDir,
    fake: TempDir,
    app: Arc<App>,
    host: Arc<Host>,
    served: Option<watane_host::Served>,
    client: reqwest::Client,
    rt: tokio::runtime::Runtime,
}
impl Home {
    fn new() -> Self {
        Self::build(None)
    }
    /// A home whose `toolsets.json` is `legacy`, written before the host opens (10.1).
    fn build(legacy: Option<&str>) -> Self {
        let fake = tempfile::tempdir().unwrap();
        let program = fake.path().join("claude");
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-claude/claude"),
            &program,
        )
        .unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(fake.path().join("init"), format!("{MCP_INIT}\n")).unwrap();
        // The fake exits after its lines: the run ends `closed`.
        std::fs::write(fake.path().join("exit"), "0").unwrap();
        let app = Arc::new(App::default());
        *app.program.lock().unwrap() = Some(program);
        let dir = tempfile::tempdir().unwrap();
        if let Some(text) = legacy {
            std::fs::write(
                dir.path().join("home.json"),
                r#"{"watane_home":1,"mode":"home"}"#,
            )
            .unwrap();
            std::fs::write(dir.path().join("toolsets.json"), text).unwrap();
        }
        let confirm: Arc<dyn Confirm> = Arc::new(Asking(Arc::clone(&app)));
        let host = Host::open(
            dir.path(),
            Mode::Home { app: Some(confirm) },
            Limits::default(),
        )
        .unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let plan = host
            .plan(
                ["toolbox", "toolbox-front", "tool", "toolc", "manager"]
                    .iter()
                    .map(|n| watane_host::Source::Folder(fixture(n)))
                    .collect(),
            )
            .unwrap();
        rt.block_on(host.install(plan, watane_host::Requester::App))
            .unwrap();
        host.set_toolset(
            &ToolsetName::parse("t").unwrap(),
            vec!["tool:api".to_owned()],
        )
        .unwrap();
        host.set_toolset(
            &ToolsetName::parse("m").unwrap(),
            vec!["manager:api".to_owned()],
        )
        .unwrap();
        host.set_toolset(
            &ToolsetName::parse("c").unwrap(),
            vec!["toolc:api".to_owned()],
        )
        .unwrap();
        // `toolc` declares `Manage` so that a test can grant it later (19.5); it starts without.
        host.revoke(&local("toolc"), &watane_host::watane_pkg::Grant::Manage)
            .unwrap();
        Self {
            dir,
            fake,
            app,
            host,
            served: None,
            client: reqwest::Client::new(),
            rt,
        }
    }
    /// A home that also serves, for `/mcp/agent`.
    fn serving() -> Self {
        let mut home = Self::new();
        let served = home
            .rt
            .block_on(home.host.serve(0, axum::Router::new()))
            .unwrap();
        home.client = reqwest::Client::builder()
            .resolve("localhost", ([127, 0, 0, 1], served.port).into())
            .build()
            .unwrap();
        home.served = Some(served);
        home
    }
    fn call(&self, target: &str, function: &str, args: Value) -> Value {
        call_as(&self.host, Caller::Page, target, function, args).unwrap()
    }
    /// `toolbox.open` as the page: the handle, or the error text.
    fn open_in(&self, target: &str, toolsets: &[&str]) -> Result<String, String> {
        result(self.call(target, "api.open", json!({"toolsets": toolsets})))
    }
    fn open(&self, toolsets: &[&str]) -> Result<String, String> {
        self.open_in("toolbox", toolsets)
    }
    /// A handle of `toolbox` for `toolsets`, after the app granted the question `i`.
    fn granted(&self, toolsets: &[&str], i: usize) -> String {
        let h = self.open(toolsets).unwrap();
        self.wait_asked(i + 1);
        self.answer(i, ConsentAnswer::Granted);
        self.wait_ready(&h);
        h
    }
    fn describe(&self, h: &str) -> Result<Vec<String>, String> {
        result(self.call("toolbox", "api.describe", json!({"handle": h})))
    }
    fn wait_ready(&self, h: &str) {
        wait("a handle that is ready", Duration::from_secs(20), || {
            self.describe(h).is_ok()
        });
    }
    fn call_tool(&self, h: &str, key: &str, tool: &str, args: &str) -> Result<String, String> {
        result(self.call(
            "toolbox",
            "api.call",
            json!({"handle": h, "key": key, "tool": tool, "args": args}),
        ))
    }
    fn items(&self, s: &str) -> Vec<String> {
        serde_json::from_value(self.call("toolbox", "api.items", json!({"s": s}))).unwrap()
    }
    fn wait_items(&self, s: &str, n: usize) -> Vec<String> {
        wait("items", Duration::from_secs(20), || {
            self.items(s).len() >= n
        });
        self.items(s)
    }
    fn ended(&self) -> Vec<String> {
        serde_json::from_value(self.call("toolbox", "api.ended", Value::Null)).unwrap()
    }
    fn wait_ended(&self, line: &str) {
        let start = std::time::Instant::now();
        while !self.ended().iter().any(|l| l == line) {
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "no ended line {line:?} in {:?}; log: {:?}",
                self.ended(),
                std::fs::read_to_string(self.fake.path().join("claude.log"))
                    .unwrap_or_default()
                    .lines()
                    .filter(|l| !l.starts_with("ENV"))
                    .collect::<Vec<_>>()
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    fn wait_asked(&self, n: usize) {
        wait("a question", Duration::from_secs(20), || {
            self.app.asked.lock().unwrap().len() >= n
        });
    }
    fn asked(&self) -> Vec<ConsentRequest> {
        self.app.asked.lock().unwrap().clone()
    }
    fn answer(&self, i: usize, answer: ConsentAnswer) {
        let tx = self.app.held.lock().unwrap()[i].take().unwrap();
        let _ = tx.send(answer);
    }
    fn consents_of(&self, local: &str) -> Value {
        let text = std::fs::read_to_string(crate::active_catalog(self.dir.path())).unwrap();
        let all: Value = serde_json::from_str(&text).unwrap();
        all["mods"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["local"] == local)
            .unwrap()
            .get("consents")
            .cloned()
            .unwrap_or_else(|| json!([]))
    }
    /// Starts a `claude` with the handle through `toolbox`; its stream id.
    fn launch(&self, h: &str) -> String {
        let launch = json!({"version": 1, "workspace": "scratch", "agent-handle": h});
        self.call(
            "toolbox",
            "api.start",
            json!({"launch": launch.to_string()}),
        )
        .as_str()
        .unwrap()
        .to_owned()
    }
    /// The MCP config that the fake `claude` read on fd 3 (the file of the last launch).
    fn mcp_config(&self) -> Value {
        let file = self.fake.path().join("mcp.json");
        wait("the MCP config", Duration::from_secs(20), || file.exists());
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap()
    }
    /// The bearer token of a handle: a launch, and what `claude` read on fd 3.
    fn token_of(&self, h: &str) -> String {
        let _ = std::fs::remove_file(self.fake.path().join("mcp.json"));
        let s = self.launch(h);
        assert_eq!(s.len(), 32, "no stream id: {s}");
        let config = self.mcp_config();
        let header = config["mcpServers"]["watane"]["headers"]["Authorization"]
            .as_str()
            .unwrap();
        header.strip_prefix("Bearer ").unwrap().to_owned()
    }
    fn port(&self) -> u16 {
        self.served.as_ref().unwrap().port
    }
    /// One JSON-RPC request to `/mcp/<name>`: the status and the body.
    fn mcp(&self, name: &str, token: &str, method: &str, params: Value) -> (u16, Value) {
        let url = format!("http://localhost:{}/mcp/{name}", self.port());
        let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
        self.rt.block_on(async {
            let r = self
                .client
                .post(url)
                .bearer_auth(token)
                .json(&body)
                .send()
                .await
                .unwrap();
            let status = r.status().as_u16();
            (status, r.json().await.unwrap_or(Value::Null))
        })
    }
    fn mcp_names(&self, token: &str) -> Vec<String> {
        let (status, body) = self.mcp("agent", token, "tools/list", json!({}));
        assert_eq!(status, 200, "{body}");
        body["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_owned())
            .collect()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn s574_v2_toolset_requires_configuration_and_consent() {
    let dir = tempfile::tempdir().unwrap();
    let app = Arc::new(App::default());
    let confirm: Arc<dyn Confirm> = Arc::new(Asking(Arc::clone(&app)));
    let host = Host::open(
        dir.path(),
        Mode::Home { app: Some(confirm) },
        Limits::default(),
    )
    .unwrap();
    let plan = host
        .plan(
            ["toolbox", "toolbox-front", "tool"]
                .iter()
                .map(|name| watane_host::Source::Folder(fixture(name)))
                .collect(),
        )
        .unwrap();
    tokio::time::timeout(
        Duration::from_secs(8),
        host.install(plan, watane_host::Requester::App),
    )
    .await
    .expect("install current toolset fixtures")
    .unwrap();

    let absent = tokio::time::timeout(
        Duration::from_secs(8),
        host.call_async(
            Caller::Page,
            local("toolbox"),
            "api.probe".into(),
            json!({"toolsets": []}),
        ),
    )
    .await
    .expect("absent toolset reply")
    .unwrap();
    assert!(
        absent.as_str().unwrap().contains("NotGranted"),
        "{absent:?}"
    );
    assert!(app.asked.lock().unwrap().is_empty());

    host.set_toolset(&ToolsetName::parse("t").unwrap(), vec!["tool:api".into()])
        .unwrap();
    let caller = Arc::clone(&host);
    let pending = tokio::spawn(async move {
        caller
            .call_async(
                Caller::Page,
                local("toolbox"),
                "api.probe".into(),
                json!({"toolsets": ["t"]}),
            )
            .await
    });
    tokio::time::timeout(Duration::from_secs(20), async {
        while app.asked.lock().unwrap().is_empty() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(app.asked.lock().unwrap().len(), 1);
    app.held.lock().unwrap()[0]
        .take()
        .unwrap()
        .send(ConsentAnswer::Granted)
        .unwrap();
    let ready = tokio::time::timeout(Duration::from_secs(20), pending)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(
        ready.as_str().unwrap().contains("tool_api_hello"),
        "{ready:?}"
    );
    let tools = ready.as_str().unwrap();
    assert!(tools.contains("tool_api_double"), "{tools}");
    assert!(tools.contains("idempotent: true"), "{tools}");
    assert!(tools.contains("description:"), "{tools}");
    assert!(tools.contains("input-schema:"), "{tools}");

    let unknown = tokio::time::timeout(
        Duration::from_secs(8),
        host.call_async(
            Caller::Page,
            local("toolbox"),
            "api.call".into(),
            json!({"toolsets": ["t"], "key": "bad", "tool": "not_a_tool", "args": "{}"}),
        ),
    )
    .await
    .expect("unknown tool reply")
    .unwrap();
    assert!(
        unknown.as_str().unwrap().contains("UnknownTool"),
        "{unknown:?}"
    );

    let called = tokio::time::timeout(
        Duration::from_secs(8),
        host.call_async(
            Caller::Page,
            local("toolbox"),
            "api.call".into(),
            json!({"toolsets": ["t"], "key": "hello", "tool": "tool_api_hello", "args": "{\"name\":\"Ada\"}"}),
        ),
    )
        .await
        .expect("allowed tool reply")
        .unwrap();
    assert!(called.as_str().unwrap().contains("Ada"), "{called:?}");

    assert_eq!(app.asked.lock().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn s574_borrowed_toolset_open_reaches_guest_without_consent() {
    let dir = tempfile::tempdir().unwrap();
    let app = Arc::new(App::default());
    let confirm: Arc<dyn Confirm> = Arc::new(Asking(Arc::clone(&app)));
    let host = Host::open(
        dir.path(),
        Mode::Home { app: Some(confirm) },
        Limits::default(),
    )
    .unwrap();
    let plan = host
        .plan(
            ["toolbox", "toolc", "tool"]
                .iter()
                .map(|name| watane_host::Source::Folder(fixture(name)))
                .collect(),
        )
        .unwrap();
    tokio::time::timeout(
        Duration::from_secs(8),
        host.install(plan, watane_host::Requester::App),
    )
    .await
    .expect("install borrowed toolset fixtures")
    .unwrap();
    host.set_toolset(&ToolsetName::parse("t").unwrap(), vec!["tool:api".into()])
        .unwrap();
    host.set_toolset(&ToolsetName::parse("c").unwrap(), vec!["toolc:api".into()])
        .unwrap();
    let caller = Arc::clone(&host);
    let grant = tokio::spawn(async move {
        caller
            .call_async(
                Caller::Page,
                local("toolbox"),
                "api.probe".into(),
                json!({"toolsets": ["c"]}),
            )
            .await
    });
    tokio::time::timeout(Duration::from_secs(8), async {
        while app.asked.lock().unwrap().is_empty() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("toolc consent question");
    app.held.lock().unwrap()[0]
        .take()
        .unwrap()
        .send(ConsentAnswer::Granted)
        .unwrap();
    tokio::time::timeout(Duration::from_secs(8), grant)
        .await
        .expect("toolc consent completes")
        .unwrap()
        .unwrap();
    let caller = Arc::clone(&host);
    let pending = tokio::spawn(async move {
        caller
            .call_async(
                Caller::Page,
                local("toolbox"),
                "api.call".into(),
                json!({"toolsets": ["c"], "key": "borrowed", "tool": "toolc_api_open", "args": "{\"toolsets\":[\"t\"]}"}),
            )
            .await
    });
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            let entered = host
                .call_async(
                    Caller::Page,
                    local("toolc"),
                    "api.attempted".into(),
                    Value::Null,
                )
                .await
                .unwrap();
            if entered == json!(true) {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("borrowed call reaches toolc");
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(app.asked.lock().unwrap().len(), 1);
    assert!(host.get(&local("toolc")).unwrap().consents.is_empty());
    host.disable(&local("toolc")).unwrap();
    pending.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn s574_relay_question_names_front_origin_and_toolbox_via() {
    let dir = tempfile::tempdir().unwrap();
    let app = Arc::new(App::default());
    let confirm: Arc<dyn Confirm> = Arc::new(Asking(Arc::clone(&app)));
    let host = Host::open(
        dir.path(),
        Mode::Home { app: Some(confirm) },
        Limits::default(),
    )
    .unwrap();
    let plan = host
        .plan(
            ["toolbox", "toolbox-front", "tool"]
                .iter()
                .map(|name| watane_host::Source::Folder(fixture(name)))
                .collect(),
        )
        .unwrap();
    tokio::time::timeout(
        Duration::from_secs(8),
        host.install(plan, watane_host::Requester::App),
    )
    .await
    .expect("install relay fixtures")
    .unwrap();
    host.set_toolset(&ToolsetName::parse("t").unwrap(), vec!["tool:api".into()])
        .unwrap();
    let caller = Arc::clone(&host);
    let pending = tokio::spawn(async move {
        caller
            .call_async(
                Caller::Page,
                local("toolbox-front"),
                "api.probe".into(),
                json!({"toolsets": ["t"]}),
            )
            .await
    });
    tokio::time::timeout(Duration::from_secs(8), async {
        while app.asked.lock().unwrap().is_empty() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("relay toolset question");
    let request = app.asked.lock().unwrap()[0].clone();
    assert_eq!(request.origin, local("toolbox-front"));
    assert_eq!(request.via, local("toolbox"));
    assert_eq!(request.functions, TOOL_NAMES.map(str::to_owned));
    assert!(host.get(&local("toolbox")).unwrap().consents.is_empty());
    host.disable(&local("toolbox-front")).unwrap();
    pending.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn s574_refusal_stores_no_consent_and_a_later_open_asks_again() {
    let dir = tempfile::tempdir().unwrap();
    let app = Arc::new(App::default());
    let confirm: Arc<dyn Confirm> = Arc::new(Asking(Arc::clone(&app)));
    let host = Host::open(
        dir.path(),
        Mode::Home { app: Some(confirm) },
        Limits::default(),
    )
    .unwrap();
    let plan = host
        .plan(
            ["toolbox", "tool"]
                .iter()
                .map(|name| watane_host::Source::Folder(fixture(name)))
                .collect(),
        )
        .unwrap();
    tokio::time::timeout(
        Duration::from_secs(8),
        host.install(plan, watane_host::Requester::App),
    )
    .await
    .expect("install refusal fixtures")
    .unwrap();
    host.set_toolset(&ToolsetName::parse("t").unwrap(), vec!["tool:api".into()])
        .unwrap();

    for attempt in 0..2 {
        let caller = Arc::clone(&host);
        let pending = tokio::spawn(async move {
            caller
                .call_async(
                    Caller::Page,
                    local("toolbox"),
                    "api.probe".into(),
                    json!({"toolsets": ["t"]}),
                )
                .await
        });
        tokio::time::timeout(Duration::from_secs(8), async {
            while app.asked.lock().unwrap().len() <= attempt {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("a fresh consent question");
        let request = &app.asked.lock().unwrap()[attempt];
        assert_eq!(request.origin, local("toolbox"));
        assert_eq!(request.via, local("toolbox"));
        assert_eq!(request.functions, TOOL_NAMES.map(str::to_owned));
        app.held.lock().unwrap()[attempt]
            .take()
            .unwrap()
            .send(ConsentAnswer::Refused)
            .unwrap();
        let result = tokio::time::timeout(Duration::from_secs(8), pending)
            .await
            .expect("refused call finishes")
            .unwrap();
        assert!(
            result.unwrap().as_str().unwrap().contains("ConsentRefused"),
            "refusal should reach the future"
        );
        assert!(host.get(&local("toolbox")).unwrap().consents.is_empty());
    }
    assert_eq!(app.asked.lock().unwrap().len(), 2);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn s574_manage_grant_drops_toolset_names_and_requires_new_consent() {
    let dir = tempfile::tempdir().unwrap();
    let app = Arc::new(App::default());
    let confirm: Arc<dyn Confirm> = Arc::new(Asking(Arc::clone(&app)));
    let host = Host::open(
        dir.path(),
        Mode::Home { app: Some(confirm) },
        Limits::default(),
    )
    .unwrap();
    let plan = host
        .plan(
            ["toolbox", "manager"]
                .iter()
                .map(|name| watane_host::Source::Folder(fixture(name)))
                .collect(),
        )
        .unwrap();
    tokio::time::timeout(
        Duration::from_secs(8),
        host.install(plan, watane_host::Requester::App),
    )
    .await
    .expect("install manager fixtures")
    .unwrap();
    let manage = watane_host::watane_pkg::Grant::Manage;
    host.revoke(&local("manager"), &manage).unwrap();
    host.set_toolset(
        &ToolsetName::parse("m").unwrap(),
        vec!["manager:api".into()],
    )
    .unwrap();

    let caller = Arc::clone(&host);
    let first = tokio::spawn(async move {
        caller
            .call_async(
                Caller::Page,
                local("toolbox"),
                "api.probe".into(),
                json!({"toolsets": ["m"]}),
            )
            .await
    });
    tokio::time::timeout(Duration::from_secs(8), async {
        while app.asked.lock().unwrap().is_empty() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("manager toolset consent");
    let names = app.asked.lock().unwrap()[0].functions.clone();
    assert!(!names.is_empty());
    assert_eq!(app.asked.lock().unwrap()[0].origin, local("toolbox"));
    app.held.lock().unwrap()[0]
        .take()
        .unwrap()
        .send(ConsentAnswer::Granted)
        .unwrap();
    let result = tokio::time::timeout(Duration::from_secs(8), first)
        .await
        .expect("first manager describe")
        .unwrap()
        .unwrap();
    assert!(result.as_str().unwrap().contains("manager_api_who"));
    let stored = &host.get(&local("toolbox")).unwrap().consents;
    assert!(!stored.is_empty());

    host.grant(&local("manager"), &manage).unwrap();
    let stored = &host.get(&local("toolbox")).unwrap().consents;
    assert_eq!(
        stored,
        &[Consent::Toolset {
            toolset: "m".into(),
            functions: vec![]
        }]
    );

    let caller = Arc::clone(&host);
    let second = tokio::spawn(async move {
        caller
            .call_async(
                Caller::Page,
                local("toolbox"),
                "api.probe".into(),
                json!({"toolsets": ["m"]}),
            )
            .await
    });
    tokio::time::timeout(Duration::from_secs(8), async {
        while app.asked.lock().unwrap().len() < 2 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("new consent after manage grant");
    assert_eq!(app.asked.lock().unwrap()[1].functions, names);
    app.held.lock().unwrap()[1]
        .take()
        .unwrap()
        .send(ConsentAnswer::Granted)
        .unwrap();
    let result = tokio::time::timeout(Duration::from_secs(8), second)
        .await
        .expect("renewed manager describe")
        .unwrap()
        .unwrap();
    assert!(result.as_str().unwrap().contains("manager_api_who"));
}

#[test]
#[ignore = "slow: S457 real toolset fixtures and host lifecycle"]
fn s448_borrowed_authority_refuses_v2_toolset_open() {
    let home = Home::new();
    let plan = home
        .host
        .plan(vec![watane_host::Source::Folder(fixture("s448-toolbox"))])
        .unwrap();
    home.rt
        .block_on(home.host.install(plan, watane_host::Requester::App))
        .unwrap();
    home.host
        .set_toolset(
            &ToolsetName::parse("v").unwrap(),
            vec!["s448-toolbox:api".into()],
        )
        .unwrap();
    let handle = home.granted(&["v"], 0);
    let stream = home
        .call_tool(&handle, "k", "s448-toolbox_api_probe", "{}")
        .unwrap();
    let items = home.wait_items(&stream, 1);
    assert!(items[0].contains("\"code\":\"not_granted\""), "{items:?}");
    assert_eq!(home.consents_of("s448-toolbox"), json!([]));
}
/// A `result<T, string>` of a fixture, as `Ok(T)` or `Err(text)`.
fn result<T: serde::de::DeserializeOwned>(v: Value) -> Result<T, String> {
    match (v.get("ok"), v.get("err")) {
        (Some(ok), None) => Ok(serde_json::from_value(ok.clone()).unwrap()),
        (None, Some(err)) => Err(err.as_str().unwrap().to_owned()),
        _ => panic!("not a result: {v}"),
    }
}
fn is_hex(s: &str, n: usize) -> bool {
    s.len() == n && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}
fn names(r: Result<Vec<String>, String>) -> Vec<String> {
    r.unwrap()
        .iter()
        .map(|l| l.split('|').next().unwrap().to_owned())
        .collect()
}

// ---- AC1 -----------------------------------------------------------------------------------

#[test]
#[ignore = "slow: S457 real toolset fixtures and host lifecycle"]
fn ac1_open_with_no_toolset_or_one_that_toolsets_json_lacks_is_not_granted() {
    let home = Home::new();
    assert_eq!(home.open(&[]).unwrap_err(), "not-granted");
    assert_eq!(home.open(&["zzz"]).unwrap_err(), "not-granted");
    assert_eq!(home.open(&["t", "zzz"]).unwrap_err(), "not-granted");
    assert_eq!(home.open(&["Not A Name"]).unwrap_err(), "not-granted");
    assert!(home.asked().is_empty());
}

/// The first answer of `describe` that is not `consent-pending`: the one that reads the refusal.
fn first_after_pending(home: &Home, h: &str, use_call: bool) -> String {
    let start = std::time::Instant::now();
    loop {
        let e = if use_call {
            home.call_tool(h, "k", "tool_api_hello", r#"{"name":"x"}"#)
                .unwrap_err()
        } else {
            home.describe(h).unwrap_err()
        };
        if e != "consent-pending:toolset:t" {
            return e;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "still pending");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
// HOST-F-68 (part): checks a toolset consent is asked once (origin client, provider, the functions it covers), the handle answers `consent-pending:toolset:t` while it waits, and a refusal stores nothing and closes the handle; not the workspace or account kinds or a withdrawal of a granted consent (siblings).
#[ignore = "retired 0.1 string-handle ABI; S574 and S448 cover 0.2 resources"]
fn ac1_open_returns_a_handle_at_once_asks_once_and_a_refusal_closes_the_handle_host_f_68() {
    let home = Home::new();
    let h = home.open(&["t"]).unwrap();
    assert!(is_hex(&h, 32), "{h}");
    home.wait_asked(1);
    assert_eq!(
        home.asked(),
        vec![ConsentRequest {
            consent: Consent::Toolset {
                toolset: "t".into(),
                functions: vec![]
            },
            functions: TOOL_NAMES.map(str::to_owned).to_vec(),
            via: local("toolbox"),
            origin: local("toolbox"),
            profile: None,
        }]
    );
    // While the question waits, both fail `consent-pending`.
    assert_eq!(home.describe(&h).unwrap_err(), "consent-pending:toolset:t");
    assert_eq!(
        home.call_tool(&h, "k", "tool_api_hello", r#"{"name":"x"}"#)
            .unwrap_err(),
        "consent-pending:toolset:t"
    );
    assert_eq!(home.asked().len(), 1);
    home.answer(0, ConsentAnswer::Refused);
    // The first use after the refusal reads it; then the handle is closed.
    assert_eq!(
        first_after_pending(&home, &h, false),
        "consent-refused:toolset:t"
    );
    assert_eq!(home.consents_of("toolbox"), json!([]));
    assert_eq!(home.describe(&h).unwrap_err(), "unknown-handle");
    assert_eq!(
        home.call_tool(&h, "k", "tool_api_hello", "{}").unwrap_err(),
        "unknown-handle"
    );
}

#[test]
#[ignore = "retired 0.1 string-handle ABI; S574 and S448 cover 0.2 resources"]
fn ac1_a_call_reads_the_refusal_too() {
    let home = Home::new();
    let h = home.open(&["t"]).unwrap();
    home.wait_asked(1);
    home.answer(0, ConsentAnswer::Refused);
    assert_eq!(
        first_after_pending(&home, &h, true),
        "consent-refused:toolset:t"
    );
    assert_eq!(home.describe(&h).unwrap_err(), "unknown-handle");
}

#[test]
#[ignore = "slow: S457 real toolset fixtures and host lifecycle"]
fn ac1_granted_stores_the_consent_on_the_origin_client_and_a_second_open_asks_nothing() {
    let home = Home::new();
    let h = home.granted(&["t"], 0);
    assert_eq!(
        home.consents_of("toolbox"),
        json!([{"kind":"toolset","toolset":"t","functions":TOOL_NAMES}])
    );
    assert_eq!(names(home.describe(&h)), TOOL_NAMES);
    // A second open of the same toolset asks nothing and is ready at once.
    let h2 = home.open(&["t"]).unwrap();
    assert_ne!(h, h2);
    assert_eq!(names(home.describe(&h2)), TOOL_NAMES);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(home.asked().len(), 1);
}

#[test]
#[ignore = "slow: S457 real toolset fixtures and host lifecycle"]
fn ac1_the_request_names_the_opening_mod_as_via_and_the_origin_client() {
    let home = Home::new();
    let h = result::<String>(home.call("toolbox-front", "api.open", json!({"toolsets": ["t"]})))
        .unwrap();
    home.wait_asked(1);
    let asked = home.asked();
    assert_eq!(asked[0].via, local("toolbox"));
    assert_eq!(asked[0].origin, local("toolbox-front"));
    home.answer(0, ConsentAnswer::Granted);
    // The consent is the origin client's, not the opening mod's.
    // The handle is ready once the consent is stored (the asking thread then marks it).
    wait("the front's handle", Duration::from_secs(20), || {
        result::<Vec<String>>(home.call("toolbox-front", "api.describe", json!({"handle": h})))
            .is_ok()
    });
    assert_ne!(home.consents_of("toolbox-front"), json!([]));
    assert_eq!(home.consents_of("toolbox"), json!([]));
    // The handle is the origin client's: the front reaches it, `toolbox` as page does not.
    let described =
        result::<Vec<String>>(home.call("toolbox-front", "api.describe", json!({"handle": h})))
            .unwrap();
    assert_eq!(described.len(), 6);
    assert_eq!(home.describe(&h).unwrap_err(), "unknown-handle");
}

// ---- AC2 -----------------------------------------------------------------------------------

#[test]
// HOST-F-70 (part): checks `describe` of a handle lists the 6 tools of its toolset with `@parallel` and `@idempotent` as flags beside the description and schema; not the one stream per key, the refusal of manage functions or the tools of other toolsets (siblings).
#[ignore = "retired 0.1 string-handle ABI; S574 and S448 cover 0.2 resources"]
fn ac2_describe_carries_the_annotations_the_description_and_the_schema_host_f_70() {
    let home = Home::new();
    let h = home.granted(&["t"], 0);
    let none = json!({"type":"object","properties":{},"required":[],"additionalProperties":false});
    let uint = json!({"type":"integer","minimum":0,"maximum":4294967295u32});
    let one = |param: &str, schema: &Value| json!({"type":"object","properties":{param:schema},"required":[param],"additionalProperties":false});
    let expected: [(&str, bool, bool, &str, Value); 6] = [
        ("tool_api_boom", false, false, "boom: func()", none.clone()),
        (
            "tool_api_double",
            false,
            true,
            "Doubles a number.\n@idempotent",
            one("n", &uint),
        ),
        (
            "tool_api_hello",
            true,
            false,
            "Says hello.\n@parallel",
            one("name", &json!({"type":"string"})),
        ),
        (
            "tool_api_refuse",
            false,
            false,
            "refuse: func() -> result<string, string>",
            none.clone(),
        ),
        (
            "tool_api_slow",
            false,
            false,
            "Waits, then answers.",
            one("ms", &uint),
        ),
        ("tool_api_who", false, false, "who: func() -> string", none),
    ];
    let lines = home.describe(&h).unwrap();
    assert_eq!(lines.len(), 6);
    for (line, (name, parallel, idempotent, description, schema)) in lines.iter().zip(expected) {
        let fields: Vec<&str> = line.splitn(5, '|').collect();
        assert_eq!(fields[0], name);
        assert_eq!(fields[1], parallel.to_string(), "{name}");
        assert_eq!(fields[2], idempotent.to_string(), "{name}");
        assert_eq!(fields[3], description);
        assert_eq!(
            serde_json::from_str::<Value>(fields[4]).unwrap(),
            schema,
            "{name}"
        );
    }
}

#[test]
// HOST-F-70 (part): checks a `call` with a handle and a live key returns the one stream id, in a chain and across chains, another key and a finished job give another stream; not the annotations, the tools of a handle or the manage functions (siblings).
#[ignore = "retired 0.1 string-handle ABI; S574 and S448 cover 0.2 resources"]
fn ac2_a_key_returns_one_stream_while_the_job_lives_and_the_item_is_the_result_host_f_70() {
    let home = Home::new();
    let h = home.granted(&["t"], 0);
    // In one chain: the second `call` finds the first in the chain's own effects.
    let twice = serde_json::from_value::<Vec<String>>(home.call(
        "toolbox",
        "api.call-twice",
        json!({"handle": h, "key": "k0", "tool": "tool_api_hello", "args": r#"{"name":"a"}"#}),
    ))
    .unwrap();
    assert_eq!(twice[0], twice[1], "{twice:?}");
    assert!(is_hex(&twice[0], 32), "{twice:?}");
    // In two chains, while the job lives.
    let args = r#"{"ms":600}"#;
    let s1 = home.call_tool(&h, "k1", "tool_api_slow", args).unwrap();
    let s2 = home.call_tool(&h, "k1", "tool_api_slow", args).unwrap();
    assert_eq!(s1, s2);
    assert!(is_hex(&s1, 32));
    let other = home.call_tool(&h, "k2", "tool_api_slow", args).unwrap();
    assert_ne!(s1, other);
    assert_eq!(home.wait_items(&s1, 1), vec![r#"{"ok":"slept"}"#]);
    home.wait_ended(&format!("{s1} closed"));
    assert_eq!(home.items(&s1), vec![r#"{"ok":"slept"}"#]);
    // Once the job is over, the key starts a new one.
    let again = home
        .call_tool(&h, "k1", "tool_api_slow", r#"{"ms":1}"#)
        .unwrap();
    assert_ne!(again, s1);
    assert_eq!(home.wait_items(&again, 1), vec![r#"{"ok":"slept"}"#]);
    assert_eq!(home.wait_items(&twice[0], 1), vec![r#"{"ok":"hello a"}"#]);
}

#[test]
// HOST-F-65 (part): checks a tool called through a handle is told the caller `agent:h` plus 30 hex characters, which is not the handle; not the page, local, published or `host` identities or the refusal of a field `caller` (siblings).
#[ignore = "retired 0.1 string-handle ABI; S574 and S448 cover 0.2 resources"]
fn ac2_a_tool_that_fails_or_returns_err_is_an_item_and_the_caller_is_an_agent_name_host_f_65() {
    let home = Home::new();
    let h = home.granted(&["t"], 0);
    let s = home.call_tool(&h, "e", "tool_api_refuse", "{}").unwrap();
    assert_eq!(home.wait_items(&s, 1), vec![r#"{"ok":{"err":"refused"}}"#]);
    let s = home.call_tool(&h, "b", "tool_api_boom", "{}").unwrap();
    let item: Value = serde_json::from_str(&home.wait_items(&s, 1)[0]).unwrap();
    assert_eq!(item["err"]["code"], "trap", "{item}");
    assert!(item["err"]["message"].is_string());
    let s = home.call_tool(&h, "w", "tool_api_who", "{}").unwrap();
    let item: Value = serde_json::from_str(&home.wait_items(&s, 1)[0]).unwrap();
    let who = item["ok"].as_str().unwrap();
    let name = who.strip_prefix("agent:h").unwrap();
    assert!(is_hex(name, 30), "{who}");
    assert!(!h.contains(name), "the handle is not the name: {h} {who}");
    // Arguments that are not JSON are an item too, and no call runs.
    let s = home
        .call_tool(&h, "j", "tool_api_hello", "not json")
        .unwrap();
    let item: Value = serde_json::from_str(&home.wait_items(&s, 1)[0]).unwrap();
    assert_eq!(item["err"]["code"], "bad_request", "{item}");
}

#[test]
// HOST-F-70 (part): checks a handle of toolset `t` calls no tool of another toolset (`manager_api_who`) or an absent tool, both `unknown-tool`; not the annotations, the stream per key or the manage functions listed by consent (siblings).
#[ignore = "retired 0.1 string-handle ABI; S574 and S448 cover 0.2 resources"]
fn ac2_unknown_foreign_and_same_chain_handles_and_unknown_tools_host_f_70() {
    let home = Home::new();
    assert_eq!(
        home.describe(&"a".repeat(32)).unwrap_err(),
        "unknown-handle"
    );
    assert_eq!(
        home.call_tool(&"a".repeat(32), "k", "tool_api_who", "{}")
            .unwrap_err(),
        "unknown-handle"
    );
    let h = home.granted(&["t"], 0);
    assert_eq!(
        home.call_tool(&h, "k", "tool_api_nope", "{}").unwrap_err(),
        "unknown-tool"
    );
    // A tool of a toolset that the handle does not hold is unknown too.
    assert_eq!(
        home.call_tool(&h, "k", "manager_api_who", "{}")
            .unwrap_err(),
        "unknown-tool"
    );
    // A handle of another origin client is foreign: the front calls `toolbox` with itself as origin.
    let foreign =
        result::<Vec<String>>(home.call("toolbox-front", "api.describe", json!({"handle": h})));
    assert_eq!(foreign.unwrap_err(), "unknown-handle");
    // A handle opened in the same chain is not applied yet.
    assert_eq!(
        home.call("toolbox", "api.open-describe", json!({"toolsets": ["t"]})),
        json!("unknown-handle")
    );
    // `close` acts at once.
    home.call("toolbox", "api.close", json!({"handle": h}));
    assert_eq!(home.describe(&h).unwrap_err(), "unknown-handle");
}
// ---- AC3 -----------------------------------------------------------------------------------

#[test]
// HOST-F-70 (part): checks the management functions of a tool mod are listed to the handle when the stored consent names them; not their absence when the consent does not (siblings, the `ac4_` tests).
#[ignore = "retired 0.1 string-handle ABI; S574 and S448 cover 0.2 resources"]
fn ac3_a_manager_function_is_listed_when_the_stored_consent_names_it_host_f_70() {
    let home = Home::new();
    // `manager` holds `Manage` (installed with its grants): its functions are in the question,
    // and a handle lists them because the stored consent names them.
    let h = home.granted(&["m"], 0);
    let asked = home.asked();
    assert!(
        asked[0]
            .functions
            .contains(&"manager_api_disable".to_owned())
    );
    assert!(asked[0].functions.contains(&"manager_api_who".to_owned()));
    let listed = names(home.describe(&h));
    assert_eq!(listed, asked[0].functions);
    let stored = home.consents_of("toolbox");
    assert_eq!(stored[0]["toolset"], "m");
    assert_eq!(stored[0]["functions"], json!(asked[0].functions));
}

// ---- AC4 -----------------------------------------------------------------------------------

#[test]
// HOST-F-75 (part): checks a function that the tool mod gains by an update is not listed, called through `call` or listed or called through `/mcp/agent`, and the stored consent keeps the 6 names, until a new `open` asks with the whole list and `Granted` lists both; not a function of a mod that gained `Manage` or of another mod under a removed mod's name (siblings).
#[ignore = "retired 0.1 string-handle ABI; S574 and S448 cover 0.2 resources"]
fn ac4_a_gained_function_is_left_out_until_a_new_consent_with_the_whole_list_host_f_75() {
    let home = Home::serving();
    let h = home.granted(&["t"], 0);
    let token = home.token_of(&h);
    assert_eq!(home.mcp_names(&token), TOOL_NAMES);
    // `tool` is updated: `api` gains `extra`.
    let plan = home
        .host
        .plan(vec![watane_host::Source::Folder(fixture("tool-plus"))])
        .unwrap();
    home.rt
        .block_on(home.host.install(plan, watane_host::Requester::App))
        .unwrap();
    assert_eq!(names(home.describe(&h)), TOOL_NAMES);
    assert_eq!(
        home.call_tool(&h, "k", "tool_api_extra", "{}").unwrap_err(),
        "unknown-tool"
    );
    assert_eq!(home.mcp_names(&token), TOOL_NAMES);
    let (_, body) = home.mcp(
        "agent",
        &token,
        "tools/call",
        json!({"name": "tool_api_extra", "arguments": {}}),
    );
    assert_eq!(body["error"]["code"], -32602, "{body}");
    assert_eq!(
        home.consents_of("toolbox"),
        json!([{"kind":"toolset","toolset":"t","functions":TOOL_NAMES}])
    );
    // A new open asks with the whole current list; after `Granted` both are listed.
    let all = [
        "tool_api_boom",
        "tool_api_double",
        "tool_api_extra",
        "tool_api_hello",
        "tool_api_refuse",
        "tool_api_slow",
        "tool_api_who",
    ];
    let h2 = home.granted(&["t"], 1);
    assert_eq!(home.asked()[1].functions, all);
    assert_eq!(names(home.describe(&h2)), all);
    assert_eq!(
        home.consents_of("toolbox"),
        json!([{"kind":"toolset","toolset":"t","functions":all}])
    );
    assert_eq!(home.mcp_names(&token), all);
}

#[test]
// HOST-F-75 (part): checks removing the tool mod leaves the stored consent with no function, and the same folder installed again under that local name reaches no handle (`unknown-tool`) until a new `open` asks with the names and `Granted`; not a mod of another slug under the removed name (unchecked) or a gained function or `Manage` (siblings).
#[ignore = "retired 0.1 string-handle ABI; S574 and S448 cover 0.2 resources"]
fn ac4_remove_of_the_tool_mod_leaves_an_empty_list_and_the_names_are_asked_again_host_f_75() {
    let home = Home::new();
    let h = home.granted(&["t"], 0);
    home.host.remove(&local("tool"), false).unwrap();
    assert_eq!(
        home.consents_of("toolbox"),
        json!([{"kind":"toolset","toolset":"t","functions":[]}])
    );
    // The same names come back with a mod installed under that local name.
    let plan = home
        .host
        .plan(vec![watane_host::Source::Folder(fixture("tool"))])
        .unwrap();
    home.rt
        .block_on(home.host.install(plan, watane_host::Requester::App))
        .unwrap();
    assert_eq!(names(home.describe(&h)), Vec::<String>::new());
    assert_eq!(
        home.call_tool(&h, "k", "tool_api_hello", r#"{"name":"x"}"#)
            .unwrap_err(),
        "unknown-tool"
    );
    let h2 = home.open(&["t"]).unwrap();
    home.wait_asked(2);
    assert_eq!(home.asked()[1].functions, TOOL_NAMES);
    home.answer(1, ConsentAnswer::Granted);
    home.wait_ready(&h2);
    assert_eq!(names(home.describe(&h2)), TOOL_NAMES);
}

#[test]
// HOST-F-75 (part): checks a grant of `Manage` to the tool's mod with no update empties the stored list so its function is `unknown-tool` until a new consent; not a gained function, a removed mod or an update that gains `Manage` (siblings).
// HOST-F-70 (part): checks a management function of a toolset is refused (`unknown-tool`, not listed) when the consent no longer names it; not its being listed once named (a sibling).
#[ignore = "retired 0.1 string-handle ABI; S574 and S448 cover 0.2 resources"]
fn ac4_a_grant_of_manage_leaves_an_empty_list_until_a_new_consent_host_f_75_host_f_70() {
    let home = Home::new();
    let manage = watane_host::watane_pkg::Grant::Manage;
    home.host.revoke(&local("manager"), &manage).unwrap();
    let h = home.granted(&["m"], 0);
    let asked = home.asked()[0].functions.clone();
    assert!(!asked.is_empty());
    assert_eq!(names(home.describe(&h)), asked);
    // The participant grants `Manage` (no update): the stored names go.
    home.host.grant(&local("manager"), &manage).unwrap();
    assert_eq!(
        home.consents_of("toolbox"),
        json!([{"kind":"toolset","toolset":"m","functions":[]}])
    );
    assert_eq!(names(home.describe(&h)), Vec::<String>::new());
    assert_eq!(
        home.call_tool(&h, "k", "manager_api_who", "{}")
            .unwrap_err(),
        "unknown-tool"
    );
    // A grant of what was already granted again is no change to another mod's names.
    let again = home.open(&["m"]).unwrap();
    home.wait_asked(2);
    assert_eq!(home.asked()[1].functions, asked);
    home.answer(1, ConsentAnswer::Granted);
    home.wait_ready(&again);
    assert_eq!(names(home.describe(&again)), asked);
}

// ---- AC5 -----------------------------------------------------------------------------------

#[test]
#[ignore = "slow: S457 real toolset fixtures and host lifecycle"]
fn ac5_a_launch_with_a_handle_gets_the_mcp_config_on_fd_3_and_the_token_works_on_mcp_agent() {
    let home = Home::serving();
    let h = home.granted(&["t"], 0);
    let _ = std::fs::remove_file(home.fake.path().join("mcp.json"));
    let s = home.launch(&h);
    assert_eq!(s.len(), 32, "{s}");
    let config = home.mcp_config();
    let url = format!("http://localhost:{}/mcp/agent", home.port());
    assert_eq!(config["mcpServers"]["watane"]["type"], "http");
    assert_eq!(config["mcpServers"]["watane"]["url"], url);
    let header = config["mcpServers"]["watane"]["headers"]["Authorization"]
        .as_str()
        .unwrap()
        .to_owned();
    let token = header.strip_prefix("Bearer wt_").unwrap();
    assert_eq!(token.len(), 43, "{header}");
    let token = format!("wt_{token}");
    // `claude` got the flag, and the stream ended with the run.
    home.wait_ended(&format!("{s} closed"));
    let log = std::fs::read_to_string(home.fake.path().join("claude.log")).unwrap();
    assert!(log.contains("ARG --mcp-config=/dev/fd/3\n"), "{log}");
    // The token lists the handle's tools, and calls one as the agent.
    assert_eq!(home.mcp_names(&token), TOOL_NAMES);
    let (status, body) = home.mcp(
        "agent",
        &token,
        "tools/call",
        json!({"name": "tool_api_hello", "arguments": {"name": "mcp"}}),
    );
    assert_eq!(status, 200);
    assert_eq!(
        body["result"],
        json!({"content": [{"type": "text", "text": "hello mcp"}], "isError": false})
    );
    let (_, body) = home.mcp(
        "agent",
        &token,
        "tools/call",
        json!({"name": "tool_api_who", "arguments": {}}),
    );
    let who = body["result"]["content"][0]["text"].as_str().unwrap();
    assert!(who.starts_with("agent:h") && who.len() == 7 + 30, "{who}");
    assert!(!who.contains(&h));
    // The token is for `/mcp/agent` only.
    assert_eq!(home.mcp("t", &token, "tools/list", json!({})).0, 403);
    // It is in no item, no argument and no file but the pipe's copy.
    assert!(!home.items(&s).iter().any(|i| i.contains(&token)));
    assert!(!log.contains(&token));
    assert!(!tree_holds(home.dir.path(), &token));
    // `close` ends the token.
    home.call("toolbox", "api.close", json!({"handle": h}));
    assert_eq!(home.mcp("agent", &token, "tools/list", json!({})).0, 401);
}
#[test]
// HOST-F-68 (part): checks a launch whose handle waits for its toolset consent pushes `consent-pending` with `what` `toolset:t` once, starts no `claude` before the answer and runs after `Granted`; not the other kinds or a withdrawal (siblings).
#[ignore = "retired 0.1 string-handle ABI; S574 and S448 cover 0.2 resources"]
fn ac5_a_launch_whose_handle_waits_says_consent_pending_once_then_runs_or_ends_refused_host_f_68() {
    let home = Home::serving();
    let pending = r#"{"type":"consent-pending","what":"toolset:t"}"#;
    let h = home.open(&["t"]).unwrap();
    home.wait_asked(1);
    let s = home.launch(&h);
    assert_eq!(home.wait_items(&s, 1), vec![pending]);
    std::thread::sleep(Duration::from_millis(200));
    // No `claude` while the consent waits, and the item is said once.
    assert!(!home.fake.path().join("claude.log").exists());
    assert_eq!(home.items(&s), vec![pending]);
    home.answer(0, ConsentAnswer::Granted);
    assert!(home.mcp_config()["mcpServers"]["watane"]["url"].is_string());
    home.wait_ended(&format!("{s} closed"));
    let items = home.items(&s);
    assert_eq!(items.iter().filter(|i| *i == pending).count(), 1);
    // A refused handle: the run ends without `claude` (`consent-refused` reads `other` here).
    std::fs::remove_file(home.fake.path().join("claude.log")).unwrap();
    let h = home.open(&["m"]).unwrap();
    home.wait_asked(2);
    let s = home.launch(&h);
    home.answer(1, ConsentAnswer::Refused);
    home.wait_ended(&format!("{s} other"));
    assert!(!home.fake.path().join("claude.log").exists());
}
fn tree_holds(dir: &Path, needle: &str) -> bool {
    std::fs::read_dir(dir).unwrap().flatten().any(|e| {
        let path = e.path();
        if path.is_dir() {
            tree_holds(&path, needle)
        } else {
            std::fs::read(&path)
                .map(|b| String::from_utf8_lossy(&b).contains(needle))
                .unwrap_or(false)
        }
    })
}

#[test]
#[ignore = "retired 0.1 string-handle ABI; S574 and S448 cover 0.2 resources"]
fn ac5_a_handle_of_another_origin_client_or_an_unknown_one_is_bad_launch() {
    let home = Home::new();
    // A handle of `toolbox-front` (origin `toolbox-front`), launched by `toolbox`.
    let h = result::<String>(home.call("toolbox-front", "api.open", json!({"toolsets": ["t"]})))
        .unwrap();
    home.wait_asked(1);
    home.answer(0, ConsentAnswer::Granted);
    wait("the consent", Duration::from_secs(20), || {
        home.consents_of("toolbox-front") != json!([])
    });
    for handle in [h.as_str(), &"a".repeat(32), "h", ""] {
        let r = home.launch(handle);
        assert!(r.starts_with("bad-launch:agent-handle:"), "{handle}: {r}");
        assert!(!r.contains("stage"), "{r}");
    }
}

#[test]
#[ignore = "slow: S457 real toolset fixtures and host lifecycle"]
fn ac5_the_end_of_either_mod_ends_the_token() {
    let home = Home::serving();
    // The owner and the origin client are one mod: its disable ends the token.
    let h = home.granted(&["t"], 0);
    let token = home.token_of(&h);
    assert_eq!(home.mcp_names(&token), TOOL_NAMES);
    home.host.disable(&local("toolbox")).unwrap();
    assert_eq!(home.mcp("agent", &token, "tools/list", json!({})).0, 401);
    assert!(home.host.tokens().is_empty(), "{:?}", home.host.tokens());
    home.host.enable(&local("toolbox")).unwrap();
    assert_eq!(home.describe(&h).unwrap_err(), "unknown-handle");
    // A front's handle (origin `toolbox-front`, owner `toolbox`): the end of either ends it.
    for gone in ["toolbox-front", "toolbox"] {
        let before = home.host.tokens().len();
        let _ =
            result::<String>(home.call("toolbox-front", "api.open", json!({"toolsets": ["t"]})))
                .unwrap();
        assert_eq!(home.host.tokens().len(), before + 1);
        home.host.disable(&local(gone)).unwrap();
        assert_eq!(home.host.tokens().len(), before, "{gone}");
        home.host.enable(&local(gone)).unwrap();
    }
}

// ---- AC6 -----------------------------------------------------------------------------------

#[test]
// HOST-F-68 (part): checks withdrawing a toolset consent at once closes the handles and the MCP token that depend on it, ends a live job `gone`, keeps the handle of another origin client and makes the consent not held; not the workspace or account kinds (siblings).
#[ignore = "retired 0.1 string-handle ABI; S574 and S448 cover 0.2 resources"]
fn ac6_withdrawing_a_toolset_consent_closes_the_handles_and_ends_the_live_jobs_host_f_68() {
    let home = Home::serving();
    let h1 = home.granted(&["t"], 0);
    let h2 = home.open(&["t"]).unwrap();
    let token = home.token_of(&h1);
    assert_eq!(home.mcp_names(&token), TOOL_NAMES);
    // A handle of another origin client keeps working.
    let front =
        result::<String>(home.call("toolbox-front", "api.open", json!({"toolsets": ["t"]})))
            .unwrap();
    home.wait_asked(2);
    home.answer(1, ConsentAnswer::Granted);
    wait("the front's handle", Duration::from_secs(20), || {
        result::<Vec<String>>(home.call("toolbox-front", "api.describe", json!({"handle": front})))
            .is_ok()
    });
    let job = home
        .call_tool(&h1, "slow", "tool_api_slow", r#"{"ms":1500}"#)
        .unwrap();
    home.host
        .withdraw_consent(&local("toolbox"), &Consent::parse("toolset:t").unwrap())
        .unwrap();
    // At once: no wait between the withdrawal and what it ends.
    assert_eq!(home.describe(&h1).unwrap_err(), "unknown-handle");
    assert_eq!(home.describe(&h2).unwrap_err(), "unknown-handle");
    assert_eq!(home.mcp("agent", &token, "tools/list", json!({})).0, 401);
    assert_eq!(home.consents_of("toolbox"), json!([]));
    home.wait_ended(&format!("{job} gone"));
    assert!(home.items(&job).is_empty());
    let kept =
        result::<Vec<String>>(home.call("toolbox-front", "api.describe", json!({"handle": front})))
            .unwrap();
    assert_eq!(kept.len(), 6);
    // A consent that is not held is `bad_request`, as before.
    let e = home
        .host
        .withdraw_consent(&local("toolbox"), &Consent::parse("toolset:t").unwrap())
        .unwrap_err();
    assert_eq!(e.code(), "bad_request");
}

// ---- Harness (19.1) --------------------------------------------------------------------------

#[test]
#[ignore = "slow: S457 real toolset fixtures and host lifecycle"]
fn harness_fakes_agent_tools_and_records_open_and_call_as_requests() {
    use watane_host::{Fakes, Harness, RequestRecord};
    let h = Harness::open(&fixture("toolbox"), Fakes::new()).unwrap();
    let out = h.call("api.open", json!({"toolsets": ["t"]})).unwrap();
    assert_eq!(out.value, json!({"ok": format!("{:032x}", 1)}));
    assert_eq!(
        out.requests,
        vec![RequestRecord {
            function: "agent-tools.open".into(),
            args: json!({"toolsets": ["t"]}),
        }]
    );
    let args = json!({"handle": "h", "key": "k", "tool": "x", "args": "{}"});
    let out = h.call("api.call", args.clone()).unwrap();
    assert_eq!(out.value, json!({"ok": "s2"}));
    assert_eq!(
        out.requests,
        vec![RequestRecord {
            function: "agent-tools.call".into(),
            args,
        }]
    );
    let out = h.call("api.describe", json!({"handle": "h"})).unwrap();
    assert_eq!((out.value, out.requests), (json!({"ok": []}), vec![]));
}

// ---- Round 1: an update that gains `Manage`, and the limits of 19.5 ---------------------------

#[test]
// HOST-F-75 (part): checks an update whose approval grants `Manage` to the tool's mod empties the stored list and its function is `unknown-tool`; not a grant without an update, a gained function or a removed mod (siblings).
#[ignore = "retired 0.1 string-handle ABI; S574 and S448 cover 0.2 resources"]
fn ac4_an_update_whose_approval_grants_manage_leaves_an_empty_list_host_f_75() {
    let home = Home::new();
    let h = home.granted(&["t"], 0);
    assert_eq!(names(home.describe(&h)), TOOL_NAMES);
    // `tool` is updated to a version that declares `Manage`; the install grants it.
    let plan = home
        .host
        .plan(vec![watane_host::Source::Folder(fixture("tool-manage"))])
        .unwrap();
    home.rt
        .block_on(home.host.install(plan, watane_host::Requester::App))
        .unwrap();
    assert_eq!(
        home.consents_of("toolbox"),
        json!([{"kind":"toolset","toolset":"t","functions":[]}])
    );
    assert_eq!(names(home.describe(&h)), Vec::<String>::new());
    assert_eq!(
        home.call_tool(&h, "k", "tool_api_hello", r#"{"name":"x"}"#)
            .unwrap_err(),
        "unknown-tool"
    );
}

#[test]
#[ignore = "slow: S457 real toolset fixtures and host lifecycle"]
fn limits_the_33rd_live_handle_of_an_origin_client_and_opener_is_not_granted() {
    let home = Home::new();
    let handles: Vec<String> = (0..32).map(|_| home.open(&["t"]).unwrap()).collect();
    assert_eq!(home.open(&["t"]).unwrap_err(), "not-granted");
    // Another origin client has its own 32.
    result::<String>(home.call("toolbox-front", "api.open", json!({"toolsets": ["t"]}))).unwrap();
    // Closing one frees a slot.
    home.call("toolbox", "api.close", json!({"handle": handles[0]}));
    home.open(&["t"]).unwrap();
    assert_eq!(home.open(&["t"]).unwrap_err(), "not-granted");
}

#[test]
#[ignore = "slow: S457 real toolset fixtures and host lifecycle"]
fn limits_the_opens_a_chain_queued_count_too() {
    let home = Home::new();
    for _ in 0..30 {
        home.open(&["t"]).unwrap();
    }
    let opened: Vec<String> = serde_json::from_value(home.call(
        "toolbox",
        "api.open-many",
        json!({"toolsets": ["t"], "n": 3}),
    ))
    .unwrap();
    assert!(
        is_hex(&opened[0], 32) && is_hex(&opened[1], 32),
        "{opened:?}"
    );
    assert_eq!(opened[2], "not-granted");
    // Another opener's queued handles are not this one's: the front still opens.
    result::<String>(home.call("toolbox-front", "api.open", json!({"toolsets": ["t"]}))).unwrap();
}

#[test]
#[ignore = "slow: S457 real toolset fixtures and host lifecycle"]
fn limits_one_question_waits_per_origin_client_and_toolset_and_one_answer_serves_all() {
    let home = Home::new();
    let (a, b) = (home.open(&["t"]).unwrap(), home.open(&["t"]).unwrap());
    home.wait_asked(1);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(home.asked().len(), 1);
    assert_eq!(home.describe(&b).unwrap_err(), "consent-pending:toolset:t");
    home.answer(0, ConsentAnswer::Granted);
    home.wait_ready(&a);
    home.wait_ready(&b);
    assert_eq!(names(home.describe(&b)), TOOL_NAMES);
    assert_eq!(home.asked().len(), 1);
}

#[test]
#[ignore = "slow: S457 real toolset fixtures and host lifecycle"]
fn limits_one_refusal_refuses_every_handle_that_waited_on_the_question() {
    let home = Home::new();
    let (a, b) = (home.open(&["t"]).unwrap(), home.open(&["t"]).unwrap());
    home.wait_asked(1);
    home.answer(0, ConsentAnswer::Refused);
    assert_eq!(
        first_after_pending(&home, &a, false),
        "consent-refused:toolset:t"
    );
    assert_eq!(
        first_after_pending(&home, &b, false),
        "consent-refused:toolset:t"
    );
    assert_eq!(home.asked().len(), 1);
    // Neither waiter keeps a live token.
    wait("no token", Duration::from_secs(20), || {
        home.host.tokens().is_empty()
    });
    // A later open asks again: the question is over.
    let _ = home.open(&["t"]).unwrap();
    home.wait_asked(2);
}

#[test]
#[ignore = "slow: S457 real toolset fixtures and host lifecycle"]
fn limits_a_question_lives_while_one_waiter_does_and_is_dropped_with_the_last() {
    let home = Home::new();
    let (a, b) = (home.open(&["t"]).unwrap(), home.open(&["t"]).unwrap());
    home.wait_asked(1);
    let dropped = |i: usize| {
        home.app.held.lock().unwrap()[i]
            .as_ref()
            .unwrap()
            .is_closed()
    };
    home.call("toolbox", "api.close", json!({"handle": a}));
    std::thread::sleep(Duration::from_millis(200));
    assert!(!dropped(0));
    home.call("toolbox", "api.close", json!({"handle": b}));
    wait("the dropped question", Duration::from_secs(20), || {
        dropped(0)
    });
    // The next open is not lost behind the dropped question: it asks, and its answer serves it.
    let c = home.open(&["t"]).unwrap();
    home.wait_asked(2);
    home.answer(1, ConsentAnswer::Granted);
    home.wait_ready(&c);
}

// ---- Adversary S103 ------------------------------------------------------------------------

/// 19.5 (Manager functions), 4.4: a grant of `Manage` drops the mod's names from every stored
/// list, because the name alone does not show that its mod changed. A grant that lands while
/// the toolset question waits must not let the answer store those names again: the participant
/// was shown them as the functions of a mod that was no manager.
#[test]
#[ignore = "slow: S457 real toolset fixtures and host lifecycle"]
fn adv_s103_a_manage_grant_while_the_question_waits_is_not_undone_by_the_answer() {
    let home = Home::new();
    let manage = watane_host::watane_pkg::Grant::Manage;
    home.host.revoke(&local("manager"), &manage).unwrap();
    let h = home.open(&["m"]).unwrap();
    home.wait_asked(1);
    assert!(
        home.asked()[0]
            .functions
            .contains(&"manager_api_disable".to_owned())
    );
    // While the question waits, `manager` becomes a manager.
    home.host.grant(&local("manager"), &manage).unwrap();
    home.answer(0, ConsentAnswer::Granted);
    wait("the handle leaves pending", Duration::from_secs(20), || {
        !home
            .describe(&h)
            .is_err_and(|e| e.starts_with("consent-pending"))
    });
    let listed = home.describe(&h).map(|_| names(home.describe(&h)));
    assert!(
        !listed
            .as_ref()
            .is_ok_and(|l| l.contains(&"manager_api_disable".to_owned())),
        "a handle reaches a manager's function that no consent named as one: {listed:?}; stored {}",
        home.consents_of("toolbox")
    );
}

/// S103 fix2 AC2 (19.5): the tool mod is removed while the toolset question waits. `Granted`
/// stores an empty list (or none); the handle is ready and nothing more is asked, since the
/// toolset now has no function.
#[test]
#[ignore = "slow: S457 real toolset fixtures and host lifecycle"]
fn ac2_s103_fix2_a_removal_while_the_question_waits_stores_nothing() {
    let home = Home::new();
    let h = home.open(&["t"]).unwrap();
    home.wait_asked(1);
    assert_eq!(home.asked()[0].functions, TOOL_NAMES);
    home.host.remove(&local("tool"), false).unwrap();
    home.answer(0, ConsentAnswer::Granted);
    home.wait_ready(&h);
    assert_eq!(names(home.describe(&h)), Vec::<String>::new());
    let stored = home.consents_of("toolbox");
    assert!(
        stored == json!([]) || stored == json!([{"kind":"toolset","toolset":"t","functions":[]}]),
        "stored {stored}"
    );
    assert_eq!(home.asked().len(), 1);
}

/// S103 fix2 (19.5): the tool mod is removed and installed again under the same local name
/// while the question of a toolset of two mods waits. `Granted` stores the other mod's names
/// only; the handle is ready with them, and the next `open` asks the whole list again.
#[test]
#[ignore = "slow: S457 real toolset fixtures and host lifecycle"]
fn s103_fix2_a_reinstall_while_the_question_waits_keeps_only_the_other_mods_names() {
    let home = Home::new();
    home.host
        .set_toolset(
            &ToolsetName::parse("tm").unwrap(),
            vec!["tool:api".to_owned(), "manager:api".to_owned()],
        )
        .unwrap();
    let h = home.open(&["tm"]).unwrap();
    home.wait_asked(1);
    // The names as literals: the manager's 16 functions, then the tool's 6, sorted (10.1).
    let others: Vec<String> = MANAGER_NAMES.iter().map(|n| (*n).to_owned()).collect();
    let all: Vec<String> = MANAGER_NAMES
        .iter()
        .chain(TOOL_NAMES.iter())
        .map(|n| (*n).to_owned())
        .collect();
    assert_eq!(home.asked()[0].functions, all);
    home.host.remove(&local("tool"), false).unwrap();
    let plan = home
        .host
        .plan(vec![watane_host::Source::Folder(fixture("tool"))])
        .unwrap();
    home.rt
        .block_on(home.host.install(plan, watane_host::Requester::App))
        .unwrap();
    home.answer(0, ConsentAnswer::Granted);
    home.wait_ready(&h);
    assert_eq!(names(home.describe(&h)), others);
    assert_eq!(
        home.consents_of("toolbox"),
        json!([{"kind":"toolset","toolset":"tm","functions":others}])
    );
    assert_eq!(home.asked().len(), 1);
    let again = home.open(&["tm"]).unwrap();
    home.wait_asked(2);
    assert_eq!(home.asked()[1].functions, all);
    home.answer(1, ConsentAnswer::Granted);
    home.wait_ready(&again);
    assert_eq!(names(home.describe(&again)), all);
}

/// S103 fix2 (19.5): `tool` is updated to a version granted `Manage` while the question waits.
/// `Granted` stores none of its names; the handle is ready without them.
#[test]
#[ignore = "slow: S457 real toolset fixtures and host lifecycle"]
fn s103_fix2_an_update_that_grants_manage_while_the_question_waits_is_not_undone() {
    let home = Home::new();
    let h = home.open(&["t"]).unwrap();
    home.wait_asked(1);
    assert_eq!(home.asked()[0].functions, TOOL_NAMES);
    let plan = home
        .host
        .plan(vec![watane_host::Source::Folder(fixture("tool-manage"))])
        .unwrap();
    home.rt
        .block_on(home.host.install(plan, watane_host::Requester::App))
        .unwrap();
    home.answer(0, ConsentAnswer::Granted);
    home.wait_ready(&h);
    assert_eq!(names(home.describe(&h)), Vec::<String>::new());
    assert_eq!(
        home.consents_of("toolbox"),
        json!([{"kind":"toolset","toolset":"t","functions":[]}])
    );
}

// ---- S103 review r1: the authority at the run (19, Terms; 19.5; 10.1) -----------------------------

fn workspace_launch(folder: &str) -> String {
    json!({"version": 1, "workspace": folder, "profile": "coder"}).to_string()
}
/// A canonical empty folder.
fn new_folder() -> (TempDir, String) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().canonicalize().unwrap().display().to_string();
    (dir, path)
}
impl Home {
    /// The calls that `toolc` saw, in order.
    fn seen(&self) -> Vec<String> {
        serde_json::from_value(self.call("toolc", "api.seen", Value::Null)).unwrap()
    }
    /// The item of a job that the opening mod has: the `err` code.
    fn err_code(&self, job: &str) -> String {
        let item: Value = serde_json::from_str(&self.wait_items(job, 1)[0]).unwrap();
        item["err"]["code"].as_str().unwrap_or_default().to_owned()
    }
    /// Removes `local` and installs the same fixture again: the same identity, another install.
    fn reinstall(&self, local_name: &str, fixture_name: &str) {
        self.host.remove(&local(local_name), false).unwrap();
        let plan = self
            .host
            .plan(vec![watane_host::Source::Folder(fixture(fixture_name))])
            .unwrap();
        self.rt
            .block_on(self.host.install(plan, watane_host::Requester::App))
            .unwrap();
    }
    /// Waits until `n` runs of agent tools stand at the hold.
    fn wait_held(&self, hold: &watane_host::AgentHold, n: usize) {
        wait("a run at the hold", Duration::from_secs(20), || {
            hold.waiting() >= n
        });
    }
    /// Waits until `n` runs of agent tools ended.
    fn wait_finished(&self, hold: &watane_host::AgentHold, n: usize) {
        wait("the run to end", Duration::from_secs(20), || {
            hold.finished() >= n
        });
    }
}

/// F1.1, narrowed by review r2 (F2.2; 19.5, Borrowed authority): through a job, the tool runs on
/// the handle's origin client's borrowed authority, so a `claude-code.start` (a stream that
/// outlives the call) is refused `not_granted`. Neither the consent that only the tool's mod holds
/// nor the origin client's is used: no question is asked.
#[test]
#[ignore = "slow: S457 real toolset fixtures and host lifecycle"]
fn s103_r1_ac1_a_job_runs_the_tool_as_the_handles_origin_client() {
    let home = Home::new();
    let (_dir, f) = new_folder();
    // `toolc` holds the folder for its own requests (origin `toolc`).
    home.call(
        "toolc",
        "api.start",
        json!({"launch": workspace_launch(&f)}),
    );
    home.wait_asked(1);
    assert_eq!(home.asked()[0].origin, local("toolc"));
    home.answer(0, ConsentAnswer::Granted);
    wait("the consent", Duration::from_secs(20), || {
        home.consents_of("toolc") != json!([])
    });
    let h = home.granted(&["c"], 1);
    let job = home
        .call_tool(
            &h,
            "k",
            "toolc_api_start",
            &json!({"launch": workspace_launch(&f)}).to_string(),
        )
        .unwrap();
    assert_eq!(home.err_code(&job), "not_granted");
    assert_eq!(home.asked().len(), 2);
}

/// F1.1 through `/mcp/agent` `tools/call`, narrowed as above: the start is refused, no question.
#[test]
#[ignore = "slow: S457 real toolset fixtures and host lifecycle"]
fn s103_r1_ac1_a_tools_call_runs_the_tool_as_the_handles_origin_client() {
    let home = Home::serving();
    let (_dir, f) = new_folder();
    home.call(
        "toolc",
        "api.start",
        json!({"launch": workspace_launch(&f)}),
    );
    home.wait_asked(1);
    home.answer(0, ConsentAnswer::Granted);
    wait("the consent", Duration::from_secs(20), || {
        home.consents_of("toolc") != json!([])
    });
    let h = home.granted(&["c"], 1);
    let token = home.token_of(&h);
    let (status, body) = home.mcp(
        "agent",
        &token,
        "tools/call",
        json!({"name": "toolc_api_start", "arguments": {"launch": workspace_launch(&f)}}),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["result"]["isError"], true, "{body}");
    let text = body["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.starts_with("not_granted:"), "{body}");
    assert_eq!(home.asked().len(), 2);
}

/// F2.1 (review r2; 19.5, Borrowed authority): a tool that runs on the handle's origin client's
/// borrowed authority cannot open a handle, though that client holds the toolset's consent; the
/// same `open` as an ordinary call of the mod returns a handle.
#[test]
#[ignore = "slow: S457 real toolset fixtures and host lifecycle"]
fn s103_r2_f2_1_an_open_under_borrowed_authority_is_not_granted() {
    let home = Home::new();
    let h = home.granted(&["c"], 0);
    let job = home
        .call_tool(&h, "k", "toolc_api_open", r#"{"toolsets":["c"]}"#)
        .unwrap();
    let item: Value = serde_json::from_str(&home.wait_items(&job, 1)[0]).unwrap();
    assert_eq!(item, json!({"ok": "ToolsError::NotGranted"}));
    assert_eq!(home.asked().len(), 1);
    // The ordinary open: `toolc` as its own origin client gets a handle (its question waits).
    let opened = home.call("toolc", "api.open", json!({"toolsets": ["c"]}));
    let opened = opened.as_str().unwrap();
    assert_eq!(opened.len(), 32, "{opened}");
    assert!(opened.chars().all(|c| c.is_ascii_hexdigit()), "{opened}");
}

/// F2.1 through `/mcp/agent`: the same refusal.
#[test]
#[ignore = "slow: S457 real toolset fixtures and host lifecycle"]
fn s103_r2_f2_1_an_open_from_a_tools_call_is_not_granted() {
    let home = Home::serving();
    let h = home.granted(&["c"], 0);
    let token = home.token_of(&h);
    let (status, body) = home.mcp(
        "agent",
        &token,
        "tools/call",
        json!({"name": "toolc_api_open", "arguments": {"toolsets": ["c"]}}),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        body["result"]["content"][0]["text"], "ToolsError::NotGranted",
        "{body}"
    );
    // Refused, not asked: no question was added.
    assert_eq!(home.asked().len(), 1);
}

/// F2.2 (review r2; 19.5, Borrowed authority): arming a timer under borrowed authority is refused
/// `not_granted`, through a job and through `tools/call`, so no firing can carry the client's
/// authority after the call; the same `after` as an ordinary call of the mod is armed.
#[test]
#[ignore = "slow: S457 real toolset fixtures and host lifecycle"]
fn s103_r2_f2_2_a_timer_under_borrowed_authority_is_not_granted() {
    let home = Home::serving();
    let h = home.granted(&["c"], 0);
    let job = home
        .call_tool(&h, "k", "toolc_api_arm", r#"{"id":"t"}"#)
        .unwrap();
    assert_eq!(home.err_code(&job), "not_granted");
    let token = home.token_of(&h);
    let (status, body) = home.mcp(
        "agent",
        &token,
        "tools/call",
        json!({"name": "toolc_api_arm", "arguments": {"id": "t"}}),
    );
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["result"]["isError"], true, "{body}");
    let text = body["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.starts_with("not_granted:"), "{body}");
    // Both refused calls were rolled back whole: `toolc` noted neither.
    assert_eq!(home.seen(), Vec::<String>::new());
    assert_eq!(
        home.call("toolc", "api.arm", json!({"id": "t"})),
        json!("ok")
    );
    assert_eq!(home.seen(), ["arm"]);
}

/// F1.1: the install generation of the origin client is the handle's. The origin client that was
/// removed and installed again under the same identity is another install: the tool does not run.
#[test]
#[ignore = "slow: S457 real toolset fixtures and host lifecycle"]
fn s103_r1_ac1_a_reinstalled_origin_client_is_gone_and_the_tool_does_not_run() {
    let home = Home::new();
    let h = home.granted(&["c"], 0);
    let hold = home.host.hold_agent_runs();
    home.call_tool(&h, "k", "toolc_api_touch", "{}").unwrap();
    home.wait_held(&hold, 1);
    home.reinstall("toolbox", "toolbox");
    hold.release();
    home.wait_finished(&hold, 1);
    assert_eq!(home.seen(), Vec::<String>::new());
}

/// F1.2 (19.5, Authority at the run): a `grant` of `Manage` to the tool's mod between the `call`
/// and the run drops its names: the item is `unknown-tool` and the tool saw no call.
#[test]
#[ignore = "slow: S457 real toolset fixtures and host lifecycle"]
fn s103_r1_ac2_a_job_whose_tool_mod_became_a_manager_before_it_ran_does_not_run() {
    let home = Home::new();
    let h = home.granted(&["c"], 0);
    let hold = home.host.hold_agent_runs();
    let job = home.call_tool(&h, "k", "toolc_api_touch", "{}").unwrap();
    home.wait_held(&hold, 1);
    home.host
        .grant(&local("toolc"), &watane_host::watane_pkg::Grant::Manage)
        .unwrap();
    hold.release();
    assert_eq!(home.err_code(&job), "unknown-tool");
    assert_eq!(home.seen(), Vec::<String>::new());
}

/// F1.2: the tool's mod removed and installed again under the same local name between the `call`
/// and the run.
#[test]
#[ignore = "slow: S457 real toolset fixtures and host lifecycle"]
fn s103_r1_ac2_a_job_whose_tool_mod_was_reinstalled_before_it_ran_does_not_run() {
    let home = Home::new();
    let h = home.granted(&["c"], 0);
    let hold = home.host.hold_agent_runs();
    let job = home.call_tool(&h, "k", "toolc_api_touch", "{}").unwrap();
    home.wait_held(&hold, 1);
    home.reinstall("toolc", "toolc");
    hold.release();
    assert_eq!(home.err_code(&job), "unknown-tool");
    assert_eq!(home.seen(), Vec::<String>::new());
}

/// F1.2: the tool's mod reinstalled and its names consented to again between the `call` and the
/// run: the tool is in the handle's tools again, but its mod is not the install the call resolved.
#[test]
#[ignore = "slow: S457 real toolset fixtures and host lifecycle"]
fn s103_r1_ac2_a_job_resolved_to_an_install_that_was_replaced_and_consented_again_does_not_run() {
    let home = Home::new();
    let h = home.granted(&["c"], 0);
    let hold = home.host.hold_agent_runs();
    let job = home.call_tool(&h, "k", "toolc_api_touch", "{}").unwrap();
    home.wait_held(&hold, 1);
    home.reinstall("toolc", "toolc");
    // The reinstall may hold its declared `Manage` again; without it its names are tools.
    let _ = home
        .host
        .revoke(&local("toolc"), &watane_host::watane_pkg::Grant::Manage);
    home.granted(&["c"], 1);
    let names: Vec<String> = home
        .describe(&h)
        .unwrap()
        .iter()
        .map(|d| d.split('|').next().unwrap().to_owned())
        .collect();
    assert_eq!(
        names,
        [
            "toolc_api_arm",
            "toolc_api_open",
            "toolc_api_seen",
            "toolc_api_slow",
            "toolc_api_start",
            "toolc_api_touch"
        ]
    );
    hold.release();
    assert_eq!(home.err_code(&job), "unknown-tool");
    assert_eq!(home.seen(), Vec::<String>::new());
}

/// F1.2: the tool's mod removed (and not installed again) between the `call` and the run.
#[test]
#[ignore = "slow: S457 real toolset fixtures and host lifecycle"]
fn s103_r1_ac2_a_job_whose_tool_mod_was_removed_before_it_ran_is_unknown_tool() {
    let home = Home::new();
    let h = home.granted(&["c"], 0);
    let hold = home.host.hold_agent_runs();
    let job = home.call_tool(&h, "k", "toolc_api_touch", "{}").unwrap();
    home.wait_held(&hold, 1);
    home.host.remove(&local("toolc"), false).unwrap();
    hold.release();
    assert_eq!(home.err_code(&job), "unknown-tool");
}

/// F1.2: a withdrawn toolset consent ends the job's stream `gone`, and the held run does not run.
#[test]
#[ignore = "slow: S457 real toolset fixtures and host lifecycle"]
fn s103_r1_ac2_a_job_whose_toolset_consent_was_withdrawn_before_it_ran_does_not_run() {
    let home = Home::new();
    let h = home.granted(&["c"], 0);
    let hold = home.host.hold_agent_runs();
    let job = home.call_tool(&h, "k", "toolc_api_touch", "{}").unwrap();
    home.wait_held(&hold, 1);
    home.host
        .withdraw_consent(&local("toolbox"), &Consent::parse("toolset:c").unwrap())
        .unwrap();
    hold.release();
    home.wait_finished(&hold, 1);
    home.wait_ended(&format!("{job} gone"));
    assert_eq!(home.seen(), Vec::<String>::new());
}

/// F1.2: a `tools/call` whose lookup and dispatch straddle the change answers `-32602`.
#[test]
#[ignore = "slow: S457 real toolset fixtures and host lifecycle"]
fn s103_r1_ac2_a_tools_call_that_straddles_a_narrowing_answers_invalid_params() {
    let home = Home::serving();
    let h = home.granted(&["c"], 0);
    let token = home.token_of(&h);
    assert_eq!(
        home.mcp_names(&token),
        [
            "toolc_api_arm",
            "toolc_api_open",
            "toolc_api_seen",
            "toolc_api_slow",
            "toolc_api_start",
            "toolc_api_touch"
        ]
    );
    let (status, body) = std::thread::scope(|scope| {
        // The hold is the scope's: a failed assertion drops it, which frees the paused run, so the
        // scope's join does not wait for it (review r2, P2.1).
        let hold = home.host.hold_agent_runs();
        let call = scope.spawn(|| {
            home.mcp(
                "agent",
                &token,
                "tools/call",
                json!({"name": "toolc_api_touch", "arguments": {}}),
            )
        });
        home.wait_held(&hold, 1);
        home.host
            .grant(&local("toolc"), &watane_host::watane_pkg::Grant::Manage)
            .unwrap();
        hold.release();
        call.join().unwrap()
    });
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["error"]["code"], -32602, "{body}");
    assert_eq!(home.seen(), Vec::<String>::new());
}
