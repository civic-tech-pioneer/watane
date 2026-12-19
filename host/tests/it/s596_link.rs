//! S596: an identified Claude session crosses the provider-to-kernel mod link.
#![allow(clippy::unwrap_used, reason = "tests may panic")]
use crate::streams::{fixture, local};
use serde_json::json;
use std::os::unix::fs::PermissionsExt;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;
use watane_host::{
    AccountError, AccountSource, Answer, Caller, Confirm, ConsentAnswer, ConsentRequest, Host,
    InstallRequest, JudgeAccount, Limits, Mode, Requester, Source, ToolsetName,
};

struct FakeApp(std::path::PathBuf);
impl AccountSource for FakeApp {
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
impl Confirm for FakeApp {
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
    fn accounts(&self) -> Option<Arc<dyn AccountSource>> {
        Some(Arc::new(Self(self.0.clone())))
    }
}
#[tokio::test]
async fn s596_provider_returns_identified_session_to_kernel() {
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
    let host = Host::open(
        home.path(),
        Mode::Home {
            app: Some(Arc::new(FakeApp(program))),
        },
        Limits::default(),
    )
    .unwrap();
    let plan = host
        .plan(
            ["tool", "s596-link-provider", "s596-link-kernel"]
                .iter()
                .map(|name| Source::Folder(fixture(name)))
                .collect(),
        )
        .unwrap();
    host.install(plan, Requester::App).await.unwrap();
    host.set_toolset(&ToolsetName::parse("t").unwrap(), vec!["tool:api".into()])
        .unwrap();
    let served = host.serve(0, axum::Router::new()).await.unwrap();
    let result = tokio::time::timeout(
        Duration::from_secs(20),
        host.call_async(
            Caller::Page,
            local("s596-link-kernel"),
            "api.begin".into(),
            json!({"launch":"{\"version\":1,\"workspace\":\"scratch\"}"}),
        ),
    )
    .await
    .unwrap()
    .unwrap();
    let text = result.as_str().unwrap();
    let (identity, event) = text
        .split_once('|')
        .unwrap_or_else(|| panic!("identity and event: {text}"));
    assert!(
        identity.starts_with("agent:h") && identity.len() == 37,
        "{text}"
    );
    assert!(event.contains("\"type\":\"initialized\""), "{text}");
    let forged = host
        .call_async(
            Caller::Page,
            local("s596-link-kernel"),
            "api.begin-wrong".into(),
            json!({"launch":"{\"version\":1,\"workspace\":\"scratch\"}"}),
        )
        .await;
    assert!(
        format!("{forged:?}").contains("session identity does not match"),
        "{forged:?}"
    );
    served.shutdown().await;
}
