//! A live 0.2.0 Claude session across two installed mods.
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::streams::{fixture, local};
use futures_util::{SinkExt, StreamExt};
use serde_json::json;
use std::os::unix::fs::PermissionsExt;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use watane_host::{
    AccountError, AccountSource, Answer, Caller, Confirm, Consent, ConsentAnswer, ConsentRequest,
    Host, InstallRequest, JudgeAccount, Limits, Mode, Requester, Source, ToolsetName,
};

struct GrantToolset;
struct CountProfileAsks(AtomicUsize);
impl Confirm for CountProfileAsks {
    fn install(
        &self,
        request: InstallRequest,
    ) -> Pin<Box<dyn std::future::Future<Output = Answer> + Send>> {
        Box::pin(async move {
            Answer::Approve {
                digest: request.digest,
                withhold: vec![],
            }
        })
    }
    fn consent(
        &self,
        request: ConsentRequest,
    ) -> Pin<Box<dyn std::future::Future<Output = ConsentAnswer> + Send>> {
        assert!(matches!(request.consent, Consent::ProfileManager { .. }));
        self.0.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { ConsentAnswer::Granted })
    }
}
struct AnswerToolsets {
    answers: Mutex<Vec<ConsentAnswer>>,
    asked: AtomicUsize,
    hold_first: Option<Arc<tokio::sync::Notify>>,
}
impl Confirm for AnswerToolsets {
    fn install(
        &self,
        request: InstallRequest,
    ) -> Pin<Box<dyn std::future::Future<Output = Answer> + Send>> {
        Box::pin(async move {
            Answer::Approve {
                digest: request.digest,
                withhold: vec![],
            }
        })
    }
    fn consent(
        &self,
        request: ConsentRequest,
    ) -> Pin<Box<dyn std::future::Future<Output = ConsentAnswer> + Send>> {
        assert!(matches!(request.consent, Consent::Toolset { .. }));
        let ask_number = self.asked.fetch_add(1, Ordering::SeqCst) + 1;
        let answer = self.answers.lock().unwrap().remove(0);
        let hold = self.hold_first.clone();
        Box::pin(async move {
            if ask_number == 1 {
                if let Some(hold) = hold {
                    hold.notified().await;
                } else {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
            }
            answer
        })
    }
}
struct ClaudeAccount(std::path::PathBuf);
impl AccountSource for ClaudeAccount {
    fn openai_token(
        &self,
    ) -> Pin<Box<dyn std::future::Future<Output = Result<String, AccountError>> + Send>> {
        Box::pin(async { Err(AccountError::NoAccount) })
    }
    fn judge(&self, _: &str) -> Result<JudgeAccount, AccountError> {
        Err(AccountError::NoAccount)
    }
    fn claude_binary(&self) -> Result<std::path::PathBuf, AccountError> {
        Ok(self.0.clone())
    }
}
struct WorkspaceApp {
    program: std::path::PathBuf,
    answers: Mutex<Vec<ConsentAnswer>>,
    asked: AtomicUsize,
}
impl Confirm for WorkspaceApp {
    fn install(
        &self,
        request: InstallRequest,
    ) -> Pin<Box<dyn std::future::Future<Output = Answer> + Send>> {
        Box::pin(async move {
            Answer::Approve {
                digest: request.digest,
                withhold: vec![],
            }
        })
    }
    fn accounts(&self) -> Option<Arc<dyn AccountSource>> {
        Some(Arc::new(ClaudeAccount(self.program.clone())))
    }
    fn consent(
        &self,
        request: ConsentRequest,
    ) -> Pin<Box<dyn std::future::Future<Output = ConsentAnswer> + Send>> {
        assert!(matches!(
            request.consent,
            watane_host::Consent::Workspace { .. }
        ));
        self.asked.fetch_add(1, Ordering::SeqCst);
        let answer = self.answers.lock().unwrap().remove(0);
        Box::pin(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            answer
        })
    }
}
impl Confirm for GrantToolset {
    fn install(
        &self,
        request: InstallRequest,
    ) -> Pin<Box<dyn std::future::Future<Output = Answer> + Send>> {
        Box::pin(async move {
            Answer::Approve {
                digest: request.digest,
                withhold: vec![],
            }
        })
    }
    fn consent(
        &self,
        _: ConsentRequest,
    ) -> Pin<Box<dyn std::future::Future<Output = ConsentAnswer> + Send>> {
        Box::pin(async { ConsentAnswer::Granted })
    }
}

#[tokio::test]
async fn s574_claude_start_rejects_invalid_launch_fields_before_a_process() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(&[fixture("s448-provider"), fixture("s448-client")], 0)
        .unwrap();
    for (launch, field) in [
        (r#"{"version":2,"workspace":"scratch"}"#, "version"),
        (r#"{"version":1,"workspace":"scratch","bogus":1}"#, "bogus"),
        (
            r#"{"version":1,"workspace":"scratch","model":"bad model"}"#,
            "model",
        ),
        (
            r#"{"version":1,"workspace":"scratch","allow":["Read"]}"#,
            "allow",
        ),
    ] {
        let result = host
            .call_async(
                Caller::Page,
                local("s448-client"),
                "api.begin".into(),
                json!({"launch":launch}),
            )
            .await
            .unwrap();
        assert!(
            result
                .as_str()
                .is_some_and(|error| error.contains("BadLaunch") && error.contains(field)),
            "{launch}: {result}"
        );
    }
}

#[tokio::test]
async fn s574_claude_settings_protect_workspace_files_on_a_0_2_session() {
    let home = tempfile::tempdir().unwrap();
    let fake = tempfile::tempdir().unwrap();
    let program = fake.path().join("claude");
    std::fs::copy(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/fake-claude/claude"
        ),
        &program,
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(
        fake.path().join("init"),
        format!("{}\n", crate::claude::INIT),
    )
    .unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.set_fake_claude(&program).unwrap();
    host.install_folders(&[fixture("s448-provider"), fixture("s448-client")], 0)
        .unwrap();
    let result = host
        .call_async(
            Caller::Page,
            local("s448-client"),
            "api.begin".into(),
            json!({"launch":"{\"version\":1,\"workspace\":\"scratch\"}"}),
        )
        .await
        .unwrap();
    assert!(
        result.as_str().is_some_and(|s| s.contains("initialized")),
        "{result}"
    );
    let log = std::fs::read_to_string(fake.path().join("claude.log")).unwrap();
    let settings = log
        .lines()
        .filter_map(|line| line.strip_prefix("ARG --settings="))
        .next()
        .expect("settings argument");
    let settings: serde_json::Value = serde_json::from_str(settings).unwrap();
    assert_eq!(settings["sandbox"]["allowUnsandboxedCommands"], false);
    let deny = settings["permissions"]["deny"].as_array().unwrap();
    let user = std::path::PathBuf::from(std::env::var("HOME").unwrap())
        .canonicalize()
        .unwrap();
    let private_read = format!("Read(/{})", user.join(".aws/**").display());
    assert!(
        deny.iter().any(|entry| entry == &private_read),
        "missing {private_read}"
    );
    for rule in [
        "Write(**/.aws/**)",
        "Edit(.git/**)",
        "Write(.claude/**)",
        "NotebookEdit(**/AGENTS.md)",
    ] {
        assert!(deny.iter().any(|entry| entry == rule), "missing {rule}");
    }
}

#[tokio::test]
async fn s448_linked_session_moves_once_and_reads_events() {
    let home = tempfile::tempdir().unwrap();
    let fake = tempfile::tempdir().unwrap();
    let program = fake.path().join("claude");
    std::fs::copy(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/fake-claude/claude"
        ),
        &program,
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(
        fake.path().join("init"),
        format!("{}\n", crate::claude::INIT),
    )
    .unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.set_fake_claude(&program).unwrap();
    host.install_folders(&[fixture("s448-provider"), fixture("s448-client")], 0)
        .unwrap();
    let result = tokio::time::timeout(
        Duration::from_secs(20),
        host.call_async(
            Caller::Page,
            local("s448-client"),
            "api.begin".into(),
            json!({"launch":"{\"version\":1,\"workspace\":\"scratch\"}"}),
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(
        result
            .as_str()
            .unwrap()
            .contains("\"type\":\"initialized\""),
        "{result:?}"
    );
    assert!(result.as_str().unwrap().contains("NotYours"), "{result:?}");
    assert!(
        !host
            .functions(&local("s448-provider"))
            .unwrap()
            .iter()
            .any(|f| f.name == "begin")
    );
    let page_error = host
        .call_async(
            Caller::Page,
            local("s448-provider"),
            "api.begin".into(),
            json!({"launch":"{\"version\":1,\"workspace\":\"scratch\"}"}),
        )
        .await
        .unwrap_err();
    assert_eq!(page_error.code, watane_host::CallCode::NoFunction);
}

#[tokio::test]
async fn s448_session_refuses_a_second_link_handoff() {
    let home = tempfile::tempdir().unwrap();
    let fake = tempfile::tempdir().unwrap();
    let program = fake.path().join("claude");
    std::fs::copy(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/fake-claude/claude"
        ),
        &program,
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(
        fake.path().join("init"),
        format!("{}\n", crate::claude::INIT),
    )
    .unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.set_fake_claude(&program).unwrap();
    host.install_folders(
        &[
            fixture("s448-provider"),
            fixture("s448-client"),
            fixture("s448-foreign"),
        ],
        0,
    )
    .unwrap();
    let result = tokio::time::timeout(
        Duration::from_secs(20),
        host.call_async(
            Caller::Page,
            local("s448-foreign"),
            "api.try-forward".into(),
            json!({"launch":"{\"version\":1,\"workspace\":\"scratch\"}"}),
        ),
    )
    .await
    .unwrap();
    let error = result.expect_err("a session moved across two links");
    assert_eq!(error.code, watane_host::CallCode::NotGranted, "{error:?}");
}

#[test]
fn s448_toolset_resource_cannot_cross_a_mod_link() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    let error = host
        .install_folders(&[fixture("s448-toolset-bad")], 0)
        .unwrap_err();
    assert!(
        error.to_string().contains("toolset never crosses a link"),
        "{error:?}"
    );
}

#[tokio::test]
#[ignore = "slow: S457 real Claude and toolset session lifecycle"]
async fn s448_failed_start_task_releases_immediate_session() {
    let home = tempfile::tempdir().unwrap();
    let fake = tempfile::tempdir().unwrap();
    let program = fake.path().join("claude");
    std::fs::copy(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/fake-claude/claude"
        ),
        &program,
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(
        fake.path().join("init"),
        format!("{}\n", crate::claude::INIT),
    )
    .unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.set_fake_claude(&program).unwrap();
    host.install_folders(&[fixture("s448-provider"), fixture("s448-client")], 0)
        .unwrap();
    let launch = json!({"launch":"{\"version\":1,\"workspace\":\"scratch\"}"});
    for _ in 0..4 {
        let failed = host
            .call_async(
                Caller::Page,
                local("s448-provider"),
                "api.fail-after-start".into(),
                launch.clone(),
            )
            .await;
        assert!(failed.is_err(), "failed task returned a value");
    }
    let result = tokio::time::timeout(
        Duration::from_secs(20),
        host.call_async(
            Caller::Page,
            local("s448-client"),
            "api.begin".into(),
            launch,
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(
        result
            .as_str()
            .unwrap()
            .contains("\"type\":\"initialized\""),
        "{result:?}"
    );
}

#[tokio::test]
async fn s448_handed_off_session_accepts_say_and_interrupt() {
    let home = tempfile::tempdir().unwrap();
    let fake = tempfile::tempdir().unwrap();
    let program = fake.path().join("claude");
    std::fs::copy(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/fake-claude/claude"
        ),
        &program,
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(
        fake.path().join("init"),
        format!("{}\n", crate::claude::INIT),
    )
    .unwrap();
    std::fs::write(
        fake.path().join("after.2"),
        b"{\"type\":\"result\",\"subtype\":\"success\"}\n",
    )
    .unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.set_fake_claude(&program).unwrap();
    host.install_folders(&[fixture("s448-provider"), fixture("s448-client")], 0)
        .unwrap();
    let result = tokio::time::timeout(
        Duration::from_secs(20),
        host.call_async(
            Caller::Page,
            local("s448-client"),
            "api.write".into(),
            json!({"launch":"{\"version\":1,\"workspace\":\"scratch\"}"}),
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(result.as_str().unwrap().contains("result"), "{result:?}");
    let log = std::fs::read_to_string(fake.path().join("claude.log")).unwrap();
    assert!(log.contains("hello"), "{log}");
}

#[tokio::test]
async fn s448_toolset_open_progress_describe_and_async_call() {
    let home = tempfile::tempdir().unwrap();
    let app: Arc<dyn Confirm> = Arc::new(GrantToolset);
    let host = Host::open(
        home.path(),
        Mode::Home { app: Some(app) },
        Limits::default(),
    )
    .unwrap();
    let plan = host
        .plan(
            ["s448-toolbox", "tool", "toolbox"]
                .iter()
                .map(|name| Source::Folder(fixture(name)))
                .collect(),
        )
        .unwrap();
    host.install(plan, Requester::App).await.unwrap();
    host.set_toolset(&ToolsetName::parse("t").unwrap(), vec!["tool:api".into()])
        .unwrap();
    host.set_toolset(
        &ToolsetName::parse("limit").unwrap(),
        vec!["toolbox:api".into()],
    )
    .unwrap();
    let result = tokio::time::timeout(
        Duration::from_secs(20),
        host.call_async(
            Caller::Page,
            local("s448-toolbox"),
            "api.probe".into(),
            json!(null),
        ),
    )
    .await
    .unwrap()
    .unwrap();
    let text = result.as_str().unwrap();
    assert!(text.contains("ConsentPending"), "{text}");
    assert!(text.contains("count:6"), "{text}");
    assert!(text.contains("Ada"), "{text}");
    let limited = tokio::time::timeout(
        Duration::from_secs(20),
        host.call_async(
            Caller::Page,
            local("s448-toolbox"),
            "api.probe-limit".into(),
            json!(null),
        ),
    )
    .await
    .unwrap()
    .unwrap_err();
    assert_eq!(
        limited.code,
        watane_host::CallCode::Limit(watane_host::Limit::ToolCalls),
        "{limited:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "slow: S457 real Claude and toolset session lifecycle"]
async fn s448_drop_progress_or_future_alone_closes_toolset() {
    let home = tempfile::tempdir().unwrap();
    let app: Arc<dyn Confirm> = Arc::new(GrantToolset);
    let host = Host::open(
        home.path(),
        Mode::Home { app: Some(app) },
        Limits::default(),
    )
    .unwrap();
    let plan = host
        .plan(
            ["s448-toolbox", "tool"]
                .iter()
                .map(|name| Source::Folder(fixture(name)))
                .collect(),
        )
        .unwrap();
    host.install(plan, Requester::App).await.unwrap();
    host.set_toolset(&ToolsetName::parse("t").unwrap(), vec!["tool:api".into()])
        .unwrap();
    let progress = host
        .call_async(
            Caller::Page,
            local("s448-toolbox"),
            "api.drop-progress-only".into(),
            json!(null),
        )
        .await
        .unwrap();
    assert!(
        progress.as_str().unwrap().starts_with("Err("),
        "{progress:?}"
    );
    for _ in 0..32 {
        assert_eq!(
            host.call_async(
                Caller::Page,
                local("s448-toolbox"),
                "api.drop-future-only".into(),
                json!(null)
            )
            .await
            .unwrap(),
            json!("future-dropped"),
        );
    }
    let next = host
        .call_async(
            Caller::Page,
            local("s448-toolbox"),
            "api.probe".into(),
            json!(null),
        )
        .await
        .unwrap();
    assert!(
        next.as_str().unwrap().contains("Ada"),
        "toolset slots were retained after future drops: {next:?}"
    );
    host.call_async(
        Caller::Page,
        local("s448-toolbox"),
        "api.release-progress".into(),
        json!(null),
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn s448_two_pending_toolsets_each_report_progress() {
    let home = tempfile::tempdir().unwrap();
    let app: Arc<dyn Confirm> = Arc::new(GrantToolset);
    let host = Host::open(
        home.path(),
        Mode::Home { app: Some(app) },
        Limits::default(),
    )
    .unwrap();
    let plan = host
        .plan(
            ["s448-toolbox", "tool"]
                .iter()
                .map(|name| Source::Folder(fixture(name)))
                .collect(),
        )
        .unwrap();
    host.install(plan, Requester::App).await.unwrap();
    for name in ["t", "u"] {
        host.set_toolset(&ToolsetName::parse(name).unwrap(), vec!["tool:api".into()])
            .unwrap();
    }
    let result = tokio::time::timeout(
        Duration::from_secs(20),
        host.call_async(
            Caller::Page,
            local("s448-toolbox"),
            "api.probe-progress".into(),
            json!(null),
        ),
    )
    .await
    .unwrap()
    .unwrap();
    let text = result.as_str().unwrap();
    assert_eq!(text.matches("toolset:t").count(), 1, "{text}");
    assert_eq!(text.matches("toolset:u").count(), 1, "{text}");
}

#[tokio::test]
#[ignore = "slow: S457 real Claude and toolset session lifecycle"]
async fn s448_toolset_denial_leaves_no_grant_and_asks_again() {
    let home = tempfile::tempdir().unwrap();
    let app = Arc::new(AnswerToolsets {
        answers: Mutex::new(vec![ConsentAnswer::Refused, ConsentAnswer::Granted]),
        asked: AtomicUsize::new(0),
        hold_first: None,
    });
    let confirm: Arc<dyn Confirm> = Arc::<AnswerToolsets>::clone(&app);
    let host = Host::open(
        home.path(),
        Mode::Home { app: Some(confirm) },
        Limits::default(),
    )
    .unwrap();
    let plan = host
        .plan(
            ["s448-toolbox", "tool"]
                .iter()
                .map(|name| Source::Folder(fixture(name)))
                .collect(),
        )
        .unwrap();
    host.install(plan, Requester::App).await.unwrap();
    host.set_toolset(&ToolsetName::parse("t").unwrap(), vec!["tool:api".into()])
        .unwrap();
    let denied = tokio::time::timeout(
        Duration::from_secs(20),
        host.call_async(
            Caller::Page,
            local("s448-toolbox"),
            "api.probe".into(),
            json!(null),
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(
        denied.as_str().unwrap().contains("ConsentRefused"),
        "{denied:?}"
    );
    assert!(
        host.get(&local("s448-toolbox"))
            .unwrap()
            .consents
            .is_empty()
    );
    let allowed = tokio::time::timeout(
        Duration::from_secs(20),
        host.call_async(
            Caller::Page,
            local("s448-toolbox"),
            "api.probe".into(),
            json!(null),
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(allowed.as_str().unwrap().contains("Ada"), "{allowed:?}");
    assert_eq!(app.asked.load(Ordering::SeqCst), 2);
}

#[tokio::test]
#[ignore = "slow: S457 real Claude and toolset session lifecycle"]
async fn s448_stopped_toolset_open_discards_late_approval() {
    let home = tempfile::tempdir().unwrap();
    let hold_first = Arc::new(tokio::sync::Notify::new());
    let app = Arc::new(AnswerToolsets {
        answers: Mutex::new(vec![ConsentAnswer::Granted, ConsentAnswer::Granted]),
        asked: AtomicUsize::new(0),
        hold_first: Some(Arc::clone(&hold_first)),
    });
    let confirm: Arc<dyn Confirm> = Arc::<AnswerToolsets>::clone(&app);
    let host = Host::open(
        home.path(),
        Mode::Home { app: Some(confirm) },
        Limits::default(),
    )
    .unwrap();
    let plan = host
        .plan(
            ["s448-toolbox", "tool"]
                .iter()
                .map(|name| Source::Folder(fixture(name)))
                .collect(),
        )
        .unwrap();
    host.install(plan, Requester::App).await.unwrap();
    host.set_toolset(&ToolsetName::parse("t").unwrap(), vec!["tool:api".into()])
        .unwrap();
    let failed = tokio::time::timeout(
        Duration::from_secs(20),
        host.call_async(
            Caller::Page,
            local("s448-toolbox"),
            "api.fail-after-open".into(),
            json!(null),
        ),
    )
    .await
    .unwrap();
    assert!(failed.is_err(), "failed task returned a value");
    let asked_after_failed = app.asked.load(Ordering::SeqCst);
    assert!(
        host.get(&local("s448-toolbox"))
            .unwrap()
            .consents
            .is_empty()
    );
    hold_first.notify_one();
    let result = tokio::time::timeout(
        Duration::from_secs(20),
        host.call_async(
            Caller::Page,
            local("s448-toolbox"),
            "api.probe".into(),
            json!(null),
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(result.as_str().unwrap().contains("Ada"), "{result:?}");
    assert!(app.asked.load(Ordering::SeqCst) > asked_after_failed);
}

#[tokio::test]
#[ignore = "slow: S457 real Claude and toolset session lifecycle"]
async fn s448_dropped_toolset_future_stops_consent_request() {
    let home = tempfile::tempdir().unwrap();
    let hold_first = Arc::new(tokio::sync::Notify::new());
    let app = Arc::new(AnswerToolsets {
        answers: Mutex::new(vec![ConsentAnswer::Granted, ConsentAnswer::Granted]),
        asked: AtomicUsize::new(0),
        hold_first: Some(Arc::clone(&hold_first)),
    });
    let confirm: Arc<dyn Confirm> = Arc::<AnswerToolsets>::clone(&app);
    let host = Host::open(
        home.path(),
        Mode::Home { app: Some(confirm) },
        Limits::default(),
    )
    .unwrap();
    let plan = host
        .plan(
            ["s448-toolbox", "tool"]
                .iter()
                .map(|name| Source::Folder(fixture(name)))
                .collect(),
        )
        .unwrap();
    host.install(plan, Requester::App).await.unwrap();
    host.set_toolset(&ToolsetName::parse("t").unwrap(), vec!["tool:api".into()])
        .unwrap();
    let dropped = host
        .call_async(
            Caller::Page,
            local("s448-toolbox"),
            "api.drop-pending".into(),
            json!(null),
        )
        .await
        .unwrap();
    assert_eq!(dropped, json!("dropped"));
    let asked_after_drop = app.asked.load(Ordering::SeqCst);
    hold_first.notify_one();
    let result = host
        .call_async(
            Caller::Page,
            local("s448-toolbox"),
            "api.probe".into(),
            json!(null),
        )
        .await
        .unwrap();
    assert!(result.as_str().unwrap().contains("Ada"), "{result:?}");
    assert!(app.asked.load(Ordering::SeqCst) > asked_after_drop);
}

#[tokio::test]
#[ignore = "slow: S457 real Claude and toolset session lifecycle"]
async fn s448_workspace_denial_asks_again_then_grants_session() {
    let home = tempfile::tempdir().unwrap();
    let fake = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let program = fake.path().join("claude");
    std::fs::copy(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/fake-claude/claude"
        ),
        &program,
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(
        fake.path().join("init"),
        format!("{}\n", crate::claude::INIT),
    )
    .unwrap();
    let app = Arc::new(WorkspaceApp {
        program,
        answers: Mutex::new(vec![ConsentAnswer::Refused, ConsentAnswer::Granted]),
        asked: AtomicUsize::new(0),
    });
    let confirm: Arc<dyn Confirm> = Arc::<WorkspaceApp>::clone(&app);
    let host = Host::open(
        home.path(),
        Mode::Home { app: Some(confirm) },
        Limits::default(),
    )
    .unwrap();
    let plan = host
        .plan(
            ["s448-provider", "s448-client"]
                .iter()
                .map(|name| Source::Folder(fixture(name)))
                .collect(),
        )
        .unwrap();
    host.install(plan, Requester::App).await.unwrap();
    let launch = json!({"launch": json!({"version":1,"workspace":workspace.path().canonicalize().unwrap().to_string_lossy()}).to_string()});
    let denied = tokio::time::timeout(
        Duration::from_secs(20),
        host.call_async(
            Caller::Page,
            local("s448-client"),
            "api.consent".into(),
            launch.clone(),
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(
        denied.as_str().unwrap().contains("ConsentRefused"),
        "{denied:?}"
    );
    let granted = tokio::time::timeout(
        Duration::from_secs(20),
        host.call_async(
            Caller::Page,
            local("s448-client"),
            "api.consent".into(),
            launch,
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(
        granted.as_str().unwrap().contains("initialized"),
        "{granted:?}"
    );
    assert_eq!(app.asked.load(Ordering::SeqCst), 2);
}

#[tokio::test]
#[ignore = "slow: S457 real Claude and toolset session lifecycle"]
async fn s448_stopped_claude_start_discards_late_approval() {
    let home = tempfile::tempdir().unwrap();
    let fake = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let program = fake.path().join("claude");
    std::fs::copy(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/fake-claude/claude"
        ),
        &program,
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(
        fake.path().join("init"),
        format!("{}\n", crate::claude::INIT),
    )
    .unwrap();
    let app = Arc::new(WorkspaceApp {
        program,
        answers: Mutex::new(vec![ConsentAnswer::Granted, ConsentAnswer::Granted]),
        asked: AtomicUsize::new(0),
    });
    let confirm: Arc<dyn Confirm> = Arc::<WorkspaceApp>::clone(&app);
    let host = Host::open(
        home.path(),
        Mode::Home { app: Some(confirm) },
        Limits::default(),
    )
    .unwrap();
    let plan = host
        .plan(
            ["s448-provider", "s448-client"]
                .iter()
                .map(|name| Source::Folder(fixture(name)))
                .collect(),
        )
        .unwrap();
    host.install(plan, Requester::App).await.unwrap();
    let launch = json!({"launch": json!({"version":1,"workspace":workspace.path().canonicalize().unwrap().to_string_lossy()}).to_string()});
    let failed = tokio::time::timeout(
        Duration::from_secs(20),
        host.call_async(
            Caller::Page,
            local("s448-provider"),
            "api.fail-after-pending".into(),
            launch.clone(),
        ),
    )
    .await
    .unwrap();
    assert!(failed.is_err(), "failed task returned a value");
    let asked_after_failed = tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            let asked = app.asked.load(Ordering::SeqCst);
            if asked > 0 {
                break asked;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    assert!(
        host.get(&local("s448-provider"))
            .unwrap()
            .consents
            .is_empty()
    );
    assert!(
        !fake.path().join("claude.log").exists(),
        "stopped start launched Claude"
    );
    let result = tokio::time::timeout(
        Duration::from_secs(20),
        host.call_async(
            Caller::Page,
            local("s448-client"),
            "api.consent".into(),
            launch,
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(
        result.as_str().unwrap().contains("initialized"),
        "{result:?}"
    );
    assert!(app.asked.load(Ordering::SeqCst) > asked_after_failed);
}

#[tokio::test]
#[ignore = "slow: S457 real Claude and toolset session lifecycle"]
async fn s448_two_pending_claude_workspaces_each_report_progress() {
    let home = tempfile::tempdir().unwrap();
    let fake = tempfile::tempdir().unwrap();
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let program = fake.path().join("claude");
    std::fs::copy(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/fake-claude/claude"
        ),
        &program,
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(
        fake.path().join("init"),
        format!("{}\n", crate::claude::INIT),
    )
    .unwrap();
    let app = Arc::new(WorkspaceApp {
        program,
        answers: Mutex::new(vec![ConsentAnswer::Granted, ConsentAnswer::Granted]),
        asked: AtomicUsize::new(0),
    });
    let confirm: Arc<dyn Confirm> = Arc::<WorkspaceApp>::clone(&app);
    let host = Host::open(
        home.path(),
        Mode::Home { app: Some(confirm) },
        Limits::default(),
    )
    .unwrap();
    let plan = host
        .plan(
            ["s448-provider", "s448-client"]
                .iter()
                .map(|name| Source::Folder(fixture(name)))
                .collect(),
        )
        .unwrap();
    host.install(plan, Requester::App).await.unwrap();
    let launch = json!({
        "version": 1,
        "workspace": first.path().canonicalize().unwrap().to_string_lossy(),
        "extra-workspaces": [second.path().canonicalize().unwrap().to_string_lossy()],
    });
    let result = tokio::time::timeout(
        Duration::from_secs(20),
        host.call_async(
            Caller::Page,
            local("s448-client"),
            "api.consent".into(),
            json!({"launch":launch.to_string()}),
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(
        result.as_str().unwrap().contains("initialized"),
        "{result:?}"
    );
    assert_eq!(app.asked.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn s448_withdrawing_workspace_consent_ends_held_session() {
    let home = tempfile::tempdir().unwrap();
    let fake = tempfile::tempdir().unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let program = fake.path().join("claude");
    std::fs::copy(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/fake-claude/claude"
        ),
        &program,
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(
        fake.path().join("init"),
        format!("{}\n", crate::claude::INIT),
    )
    .unwrap();
    let app = Arc::new(WorkspaceApp {
        program,
        answers: Mutex::new(vec![ConsentAnswer::Granted]),
        asked: AtomicUsize::new(0),
    });
    let confirm: Arc<dyn Confirm> = app;
    let host = Host::open(
        home.path(),
        Mode::Home { app: Some(confirm) },
        Limits::default(),
    )
    .unwrap();
    let plan = host
        .plan(vec![Source::Folder(fixture("s448-provider"))])
        .unwrap();
    host.install(plan, Requester::App).await.unwrap();
    let folder = workspace
        .path()
        .canonicalize()
        .unwrap()
        .to_string_lossy()
        .to_string();
    let launch = json!({"launch": json!({"version":1,"workspace":folder}).to_string()});
    let call_host = Arc::clone(&host);
    let call = tokio::spawn(async move {
        call_host
            .call_async(
                Caller::Page,
                local("s448-provider"),
                "api.watch".into(),
                launch,
            )
            .await
    });
    tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            let log = std::fs::read_to_string(fake.path().join("claude.log")).unwrap_or_default();
            if log.contains("watch-ready") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    host.withdraw_consent(
        &local("s448-provider"),
        &Consent::parse(&format!("workspace:local/s448-provider:{folder}")).unwrap(),
    )
    .unwrap();
    let end = tokio::time::timeout(Duration::from_secs(20), call)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(end.as_str().unwrap().contains("Gone"), "{end:?}");
}

#[tokio::test]
#[ignore = "slow: S457 real Claude and toolset session lifecycle"]
async fn s448_handed_off_session_answers_an_ask() {
    let home = tempfile::tempdir().unwrap();
    let fake = tempfile::tempdir().unwrap();
    let program = fake.path().join("claude");
    std::fs::copy(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/fake-claude/claude"
        ),
        &program,
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(
        fake.path().join("init"),
        format!("{}\n", crate::claude::INIT),
    )
    .unwrap();
    std::fs::write(fake.path().join("lines"), b"{\"type\":\"control_request\",\"request_id\":\"r1\",\"request\":{\"subtype\":\"can_use_tool\",\"tool_name\":\"Read\",\"input\":{\"file_path\":\"a.txt\"},\"tool_use_id\":\"t1\"}}\n").unwrap();
    std::fs::write(
        fake.path().join("after.2"),
        b"{\"type\":\"result\",\"subtype\":\"success\"}\n",
    )
    .unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.set_fake_claude(&program).unwrap();
    host.install_folders(&[fixture("s448-provider"), fixture("s448-client")], 0)
        .unwrap();
    let result = tokio::time::timeout(
        Duration::from_secs(20),
        host.call_async(
            Caller::Page,
            local("s448-client"),
            "api.answer".into(),
            json!({"launch":"{\"version\":1,\"workspace\":\"scratch\",\"ask\":true}"}),
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(result.as_str().unwrap().contains("Ok(());"), "{result:?}");
    assert!(
        result.as_str().unwrap().contains("ask-resolved"),
        "{result:?}"
    );
    assert!(
        result.as_str().unwrap().contains("\"type\":\"result\""),
        "{result:?}"
    );
    let log = std::fs::read_to_string(fake.path().join("claude.log")).unwrap();
    assert!(
        log.lines()
            .any(|line| line.starts_with("IN ") && line.contains("control_response")),
        "{log}"
    );
}

#[tokio::test]
async fn s448_toolset_withdrawal_closes_held_resource() {
    let home = tempfile::tempdir().unwrap();
    let app: Arc<dyn Confirm> = Arc::new(GrantToolset);
    let host = Host::open(
        home.path(),
        Mode::Home { app: Some(app) },
        Limits::default(),
    )
    .unwrap();
    let plan = host
        .plan(
            ["s448-toolbox", "tool"]
                .iter()
                .map(|name| Source::Folder(fixture(name)))
                .collect(),
        )
        .unwrap();
    host.install(plan, Requester::App).await.unwrap();
    host.set_toolset(&ToolsetName::parse("t").unwrap(), vec!["tool:api".into()])
        .unwrap();
    let hold = host.hold_agent_runs();
    let call_host = Arc::clone(&host);
    let call = tokio::spawn(async move {
        call_host
            .call_async(
                Caller::Page,
                local("s448-toolbox"),
                "api.probe-withdraw".into(),
                json!(null),
            )
            .await
    });
    tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            if host
                .get(&local("s448-toolbox"))
                .unwrap()
                .consents
                .iter()
                .any(|c| matches!(c, Consent::Toolset { .. }))
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    tokio::time::timeout(Duration::from_secs(20), async {
        while hold.waiting() == 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    host.withdraw_consent(
        &local("s448-toolbox"),
        &Consent::parse("toolset:t").unwrap(),
    )
    .unwrap();
    hold.release();
    let result = tokio::time::timeout(Duration::from_secs(20), call)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(result.as_str().unwrap().contains("NotYours"), "{result:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "slow: S457 real Claude and toolset session lifecycle"]
async fn s448_cancelled_task_cannot_send_post_cancel_claude_line() {
    fn alive(pid: u32) -> bool {
        // A zombie is gone for this purpose. `ps` works on Linux and macOS.
        let out = std::process::Command::new("ps")
            .args(["-o", "stat=", "-p", &pid.to_string()])
            .output()
            .unwrap();
        out.status.success() && !String::from_utf8_lossy(&out.stdout).trim().starts_with('Z')
    }
    let home = tempfile::tempdir().unwrap();
    let fake = tempfile::tempdir().unwrap();
    let program = fake.path().join("claude");
    std::fs::copy(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/fake-claude/claude"
        ),
        &program,
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    std::fs::write(
        fake.path().join("init"),
        format!("{}\n", crate::claude::INIT),
    )
    .unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    host.set_fake_claude(&program).unwrap();
    host.install_folders(&[fixture("s448-provider"), fixture("s448-client")], 0)
        .unwrap();
    let launch = "{\"version\":1,\"workspace\":\"scratch\"}";
    assert_eq!(
        host.call_async(
            Caller::Page,
            local("s448-client"),
            "api.hold".into(),
            json!({"launch":launch}),
        )
        .await
        .unwrap(),
        json!("held")
    );
    let served = host.serve(0, axum::Router::new()).await.unwrap();
    let origin = format!("http://s448-client.localhost:{}", served.port);
    let url = format!("ws://127.0.0.1:{}/channel", served.port);
    let mut request = url.into_client_request().unwrap();
    request.headers_mut().insert(
        "Host",
        origin.trim_start_matches("http://").parse().unwrap(),
    );
    request
        .headers_mut()
        .insert("Origin", origin.parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    let _ = socket.next().await.unwrap().unwrap();
    socket
        .send(Message::Text(
            json!({"id":"1","fn":"api.post-cancel","args":null})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    let mut saw_reply = false;
    let mut saw_item = false;
    for _ in 0..2 {
        let message = socket.next().await.unwrap().unwrap().into_text().unwrap();
        saw_reply |= message.contains("\"id\":\"1\"") && message.contains("stream");
        saw_item |= message.contains("\"type\":\"stream\"");
    }
    assert!(saw_reply && saw_item, "missing page stream reply or item");
    let pid = tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            let log = std::fs::read_to_string(fake.path().join("claude.log")).unwrap_or_default();
            if let Some(pid) = log.lines().find_map(|line| {
                line.strip_prefix("PID ")
                    .and_then(|n| n.parse::<u32>().ok())
            }) {
                break pid;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    socket.close(None).await.unwrap();
    drop(socket);
    let adverse = tokio::time::timeout(Duration::from_secs(1), async {
        loop {
            let log = std::fs::read_to_string(fake.path().join("claude.log")).unwrap_or_default();
            if log.contains("POST-CANCEL") || !alive(pid) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    let log = std::fs::read_to_string(fake.path().join("claude.log")).unwrap();
    let pid_alive = alive(pid);
    let awoke = host
        .call_async(
            Caller::Page,
            local("s448-provider"),
            "api.post-cancel-awoke".into(),
            json!(null),
        )
        .await
        .unwrap();
    let _ = host
        .call_async(
            Caller::Page,
            local("s448-provider"),
            "api.release".into(),
            json!(null),
        )
        .await;
    assert!(
        adverse.is_err(),
        "held session ended or sent a post-cancel line; alive: {pid_alive}; log: {log}"
    );
    assert_eq!(
        awoke,
        json!(true),
        "post-cancel session import was not attempted"
    );
    assert!(
        !log.contains("POST-CANCEL"),
        "cancelled task sent to Claude: {log}"
    );
}

async fn cancel_stream_call(host: &Arc<Host>, mod_name: &str, function: &str) {
    let served = host.serve(0, axum::Router::new()).await.unwrap();
    let origin = format!("http://{mod_name}.localhost:{}", served.port);
    let url = format!("ws://127.0.0.1:{}/channel", served.port);
    let mut request = url.into_client_request().unwrap();
    request.headers_mut().insert(
        "Host",
        origin.trim_start_matches("http://").parse().unwrap(),
    );
    request
        .headers_mut()
        .insert("Origin", origin.parse().unwrap());
    let (mut socket, _) = connect_async(request).await.unwrap();
    let _ = socket.next().await.unwrap().unwrap();
    socket
        .send(Message::Text(
            json!({"id":"1","fn":function,"args":null})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    let mut saw_reply = false;
    let mut saw_item = false;
    for _ in 0..2 {
        let message = socket.next().await.unwrap().unwrap().into_text().unwrap();
        saw_reply |= message.contains("\"id\":\"1\"") && message.contains("stream");
        saw_item |= message.contains("\"type\":\"stream\"");
    }
    assert!(saw_reply && saw_item, "missing page stream reply or item");
    socket.close(None).await.unwrap();
    drop(socket);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn s448_cancelled_task_cannot_call_a_held_toolset() {
    let home = tempfile::tempdir().unwrap();
    let app: Arc<dyn Confirm> = Arc::new(GrantToolset);
    let host = Host::open(
        home.path(),
        Mode::Home { app: Some(app) },
        Limits::default(),
    )
    .unwrap();
    let plan = host
        .plan(
            ["s448-toolbox", "s448-tool-fence"]
                .iter()
                .map(|name| Source::Folder(fixture(name)))
                .collect(),
        )
        .unwrap();
    host.install(plan, Requester::App).await.unwrap();
    host.set_toolset(
        &ToolsetName::parse("t").unwrap(),
        vec!["s448-tool-fence:api".into()],
    )
    .unwrap();
    assert_eq!(
        host.call_async(
            Caller::Page,
            local("s448-toolbox"),
            "api.hold-toolset".into(),
            json!(null)
        )
        .await
        .unwrap(),
        json!("held")
    );
    cancel_stream_call(&host, "s448-toolbox", "api.post-cancel-call").await;
    let ran = tokio::time::timeout(Duration::from_secs(1), async {
        loop {
            let count = host
                .call_async(
                    Caller::Page,
                    local("s448-tool-fence"),
                    "api.count".into(),
                    json!(null),
                )
                .await
                .unwrap();
            if count != json!(0) {
                break count;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    let awoke = host
        .call_async(
            Caller::Page,
            local("s448-toolbox"),
            "api.post-cancel-awoke".into(),
            json!(null),
        )
        .await
        .unwrap();
    assert!(ran.is_err(), "cancelled task ran tool: {ran:?}");
    assert_eq!(
        awoke,
        json!(true),
        "post-cancel toolset import was not attempted"
    );
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if host
                .call_async(
                    Caller::Page,
                    local("s448-toolbox"),
                    "api.post-cancel-done".into(),
                    json!(null),
                )
                .await
                .unwrap()
                == json!(true)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("post-cancel toolset call did not complete");
    let result = host
        .call_async(
            Caller::Page,
            local("s448-toolbox"),
            "api.post-cancel-result".into(),
            json!(null),
        )
        .await
        .unwrap();
    assert!(
        result.as_str().is_some_and(|text| text.starts_with("Err(")),
        "cancelled toolset call succeeded: {result:?}"
    );
    let _ = host
        .call_async(
            Caller::Page,
            local("s448-toolbox"),
            "api.release-toolset".into(),
            json!(null),
        )
        .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "slow: S457 real Claude and toolset session lifecycle"]
async fn s448_cancelled_task_cannot_ask_agent_access() {
    let home = tempfile::tempdir().unwrap();
    let app = Arc::new(CountProfileAsks(AtomicUsize::new(0)));
    let confirm: Arc<dyn Confirm> = Arc::<CountProfileAsks>::clone(&app);
    let host = Host::open(
        home.path(),
        Mode::Home { app: Some(confirm) },
        Limits::default(),
    )
    .unwrap();
    let plan = host
        .plan(vec![Source::Folder(fixture("s448-agent"))])
        .unwrap();
    host.install(plan, Requester::App).await.unwrap();
    cancel_stream_call(&host, "agent", "api.post-cancel-ask").await;
    let asked = tokio::time::timeout(Duration::from_secs(1), async {
        loop {
            let count = app.0.load(Ordering::SeqCst);
            if count > 0 {
                break count;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    let awoke = host
        .call_async(
            Caller::Page,
            local("agent"),
            "api.post-cancel-awoke".into(),
            json!(null),
        )
        .await
        .unwrap();
    assert!(asked.is_err(), "cancelled task asked person: {asked:?}");
    assert_eq!(
        awoke,
        json!(true),
        "post-cancel access import was not attempted"
    );
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if host
                .call_async(
                    Caller::Page,
                    local("agent"),
                    "api.post-cancel-done".into(),
                    json!(null),
                )
                .await
                .unwrap()
                == json!(true)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("post-cancel access ask did not complete");
    let result = host
        .call_async(
            Caller::Page,
            local("agent"),
            "api.post-cancel-result".into(),
            json!(null),
        )
        .await
        .unwrap();
    assert!(
        result.as_str().is_some_and(|text| text.starts_with("Err(")),
        "cancelled access ask succeeded: {result:?}"
    );
    assert!(
        host.profile_manager_leases().is_empty(),
        "cancelled task asked for a lease"
    );
}
