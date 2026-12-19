//! C-session on the real host with a scripted Claude process and two tool sessions.
#![allow(clippy::unwrap_used, reason = "integration assertions may panic")]

use crate::streams::{fixture, local};
use serde_json::{Value, json};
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

async fn host_with_tools(fake: &std::path::Path) -> (tempfile::TempDir, Arc<Host>) {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(
        home.path(),
        Mode::Home {
            app: Some(Arc::new(FakeApp(fake.to_path_buf()))),
        },
        Limits::default(),
    )
    .unwrap();
    let plan = host
        .plan(
            [
                "s596-kernel",
                "tool",
                "toolbox",
                "latch",
                "relay",
                "relay-front",
            ]
            .iter()
            .map(|name| Source::Folder(fixture(name)))
            .collect(),
        )
        .unwrap();
    host.install(plan, Requester::App).await.unwrap();
    host.set_toolset(
        &ToolsetName::parse("t").unwrap(),
        vec!["tool:api".into(), "relay-front:api".into()],
    )
    .unwrap();
    (home, host)
}

// HOST-F-76 (part): two OpenAI-path resources present distinct values; a resource
// presents the same value twice; the tool mod sees its starter's value.
#[tokio::test]
async fn c_session_openai_calls_share_only_their_own_identity() {
    let fake = tempfile::tempdir().unwrap();
    let (_home, host) = host_with_tools(&fake.path().join("unused")).await;
    let result = host
        .call_async(
            Caller::Page,
            local("s596-kernel"),
            "api.openai-sessions".into(),
            json!(null),
        )
        .await
        .unwrap();
    let parts: Vec<_> = result.as_str().unwrap().split('|').collect();
    assert_eq!(parts.len(), 6, "{result}");
    assert_ne!(parts[0], parts[1]);
    assert!(parts[0].starts_with("agent:h") && parts[0].len() == 37);
    assert_eq!(parts[2].trim_matches('"'), parts[0]);
    assert_eq!(parts[3].trim_matches('"'), parts[0]);
    assert_eq!(parts[4].trim_matches('"'), parts[1]);
    assert!(parts[5].contains("UnknownTool"), "{result}");
}

#[tokio::test]
async fn adv_s596_openai_nested_callee_sees_tool_mod_identity() {
    let fake = tempfile::tempdir().unwrap();
    let (_home, host) = host_with_tools(&fake.path().join("unused")).await;
    let answer = host
        .call_async(
            Caller::Page,
            local("s596-kernel"),
            "api.openai-nested".into(),
            json!(null),
        )
        .await
        .unwrap();
    let (identity, seen) = answer.as_str().unwrap().split_once('|').unwrap();
    assert!(identity.starts_with("agent:h"), "{answer}");
    assert_eq!(seen, "\"local/relay-front\"", "{answer}");
}

#[tokio::test]
async fn s596_session_tools_after_parent_drop_are_cancelled() {
    let fake = tempfile::tempdir().unwrap();
    let (_home, host) = host_with_tools(&fake.path().join("unused")).await;
    let answer = host
        .call_async(
            Caller::Page,
            local("s596-kernel"),
            "api.session-tools-after-drop".into(),
            json!(null),
        )
        .await
        .unwrap();
    assert_eq!(
        answer,
        "Err(ToolsError::Cancelled)|Err(ToolsError::Cancelled)"
    );
}

#[tokio::test]
async fn s596_start_with_tools_refuses_launch_agent_handle() {
    let fake = tempfile::tempdir().unwrap();
    let (_home, host) = host_with_tools(&fake.path().join("unused")).await;
    let answer = host
        .call_async(
            Caller::Page,
            local("s596-kernel"),
            "api.start-with-handle-refused".into(),
            json!(null),
        )
        .await
        .unwrap();
    assert!(
        answer.as_str().unwrap().contains("agent-handle"),
        "{answer}"
    );
}

#[tokio::test]
async fn s596_claude_run_exit_ends_session_token() {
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
    std::fs::write(fake.path().join("exit"), "0").unwrap();
    let (_home, host) = host_with_tools(&program).await;
    let served = host.serve(0, axum::Router::new()).await.unwrap();
    let answer = tokio::time::timeout(
        Duration::from_secs(20),
        host.call_async(
            Caller::Page,
            local("s596-kernel"),
            "api.claude-start".into(),
            json!({"launch":"{\"version\":1,\"workspace\":\"scratch\"}"}),
        ),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(answer.as_str().unwrap().starts_with("agent:h"), "{answer}");
    let config: Value =
        serde_json::from_slice(&std::fs::read(fake.path().join("mcp.json")).unwrap()).unwrap();
    let url = config["mcpServers"]["watane"]["url"].as_str().unwrap();
    let token = config["mcpServers"]["watane"]["headers"]["Authorization"]
        .as_str()
        .unwrap()
        .strip_prefix("Bearer ")
        .unwrap();
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let status = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let status = client
                .post(url)
                .bearer_auth(token)
                .json(&json!({"jsonrpc":"2.0","id":1,"method":"ping"}))
                .send()
                .await
                .unwrap()
                .status();
            if status == 401 {
                break status;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(status, 401);
    served.shutdown().await;
}

// HOST-F-76 (part), HOST-F-77: fake Claude receives a per-session MCP token;
// the tool mod sees the start answer's identity and an ungranted tool stays refused.
#[tokio::test]
async fn c_session_claude_mcp_routes_to_consent_and_revokes_at_stop() {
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
    let (_home, host) = host_with_tools(&program).await;
    let served = host.serve(0, axum::Router::new()).await.unwrap();
    let answer = tokio::time::timeout(
        Duration::from_secs(20),
        host.call_async(
            Caller::Page,
            local("s596-kernel"),
            "api.claude-start".into(),
            json!({"launch":"{\"version\":1,\"workspace\":\"scratch\"}"}),
        ),
    )
    .await
    .unwrap()
    .unwrap();
    let identity = answer.as_str().unwrap();
    assert!(
        identity.starts_with("agent:h") && identity.len() == 37,
        "{answer}"
    );
    let config: Value =
        serde_json::from_slice(&std::fs::read(fake.path().join("mcp.json")).unwrap()).unwrap();
    let url = config["mcpServers"]["watane"]["url"].as_str().unwrap();
    let auth = config["mcpServers"]["watane"]["headers"]["Authorization"]
        .as_str()
        .unwrap();
    let token = auth.strip_prefix("Bearer ").unwrap();
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let identity_as_token = client
        .post(url)
        .bearer_auth(identity)
        .json(&json!({"jsonrpc":"2.0","id":1,"method":"ping"}))
        .send()
        .await
        .unwrap();
    assert_eq!(identity_as_token.status(), 401);
    for _ in 0..2 {
        let response: Value = client.post(url).bearer_auth(token).json(&json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"tool_api_who","arguments":{}}})).send().await.unwrap().json().await.unwrap();
        assert_eq!(response["result"]["content"][0]["text"], identity);
    }
    let refused: Value = client.post(url).bearer_auth(token).json(&json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"toolbox_api_spin","arguments":{"ms":1}}})).send().await.unwrap().json().await.unwrap();
    assert!(refused["error"].is_object(), "{refused}");
    host.call_async(
        Caller::Page,
        local("s596-kernel"),
        "api.claude-close".into(),
        json!(null),
    )
    .await
    .unwrap();
    let status = client
        .post(url)
        .bearer_auth(token)
        .json(&json!({"jsonrpc":"2.0","id":1,"method":"ping"}))
        .send()
        .await
        .unwrap()
        .status();
    assert_eq!(status, 401);
    let second = tokio::time::timeout(
        Duration::from_secs(20),
        host.call_async(
            Caller::Page,
            local("s596-kernel"),
            "api.claude-start".into(),
            json!({"launch":"{\"version\":1,\"workspace\":\"scratch\"}"}),
        ),
    )
    .await
    .unwrap()
    .unwrap();
    let second_identity = second.as_str().unwrap();
    assert_ne!(identity, second_identity);
    let second_config: Value =
        serde_json::from_slice(&std::fs::read(fake.path().join("mcp.json")).unwrap()).unwrap();
    let second_token = second_config["mcpServers"]["watane"]["headers"]["Authorization"]
        .as_str()
        .unwrap()
        .strip_prefix("Bearer ")
        .unwrap();
    assert_ne!(token, second_token);
    let response: Value = client.post(url).bearer_auth(second_token).json(&json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"tool_api_who","arguments":{}}})).send().await.unwrap().json().await.unwrap();
    assert_eq!(response["result"]["content"][0]["text"], second_identity);
    host.call_async(
        Caller::Page,
        local("s596-kernel"),
        "api.claude-close".into(),
        json!(null),
    )
    .await
    .unwrap();
    let shell = tokio::time::timeout(Duration::from_secs(20), host.call_async(
        Caller::Page, local("s596-kernel"), "api.claude-shell-start".into(),
        json!({"launch":"{\"version\":1,\"workspace\":\"scratch\",\"sandbox\":{\"enabled\":true}}"}),
    )).await.unwrap().unwrap();
    let shell_identity = shell.as_str().unwrap();
    assert!(
        shell_identity.starts_with("agent:h") && shell_identity.len() == 37,
        "{shell}"
    );
    let shell_config: Value =
        serde_json::from_slice(&std::fs::read(fake.path().join("mcp.json")).unwrap()).unwrap();
    let shell_token = shell_config["mcpServers"]["watane"]["headers"]["Authorization"]
        .as_str()
        .unwrap()
        .strip_prefix("Bearer ")
        .unwrap();
    let response: Value = client.post(url).bearer_auth(shell_token).json(&json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"tool_api_who","arguments":{}}})).send().await.unwrap().json().await.unwrap();
    assert_eq!(response["result"]["content"][0]["text"], shell_identity);
    host.call_async(
        Caller::Page,
        local("s596-kernel"),
        "api.claude-close".into(),
        json!(null),
    )
    .await
    .unwrap();
    served.shutdown().await;
}

// Adversary S596: a nested mod called by the tool mod sees the tool mod as its caller,
// not the session identity.
#[tokio::test]
async fn adv_s596_nested_callee_sees_session_identity() {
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
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(
        home.path(),
        Mode::Home {
            app: Some(Arc::new(FakeApp(program.clone()))),
        },
        Limits::default(),
    )
    .unwrap();
    let plan = host
        .plan(
            [
                "s596-kernel",
                "tool",
                "toolbox",
                "latch",
                "relay",
                "relay-front",
            ]
            .iter()
            .map(|name| Source::Folder(fixture(name)))
            .collect(),
        )
        .unwrap();
    host.install(plan, Requester::App).await.unwrap();
    host.set_toolset(
        &ToolsetName::parse("t").unwrap(),
        vec!["tool:api".into(), "relay-front:api".into()],
    )
    .unwrap();
    let served = host.serve(0, axum::Router::new()).await.unwrap();
    let answer = tokio::time::timeout(
        Duration::from_secs(20),
        host.call_async(
            Caller::Page,
            local("s596-kernel"),
            "api.claude-start".into(),
            json!({"launch":"{\"version\":1,\"workspace\":\"scratch\"}"}),
        ),
    )
    .await
    .unwrap()
    .unwrap();
    let identity = answer.as_str().unwrap().to_owned();
    let config: Value =
        serde_json::from_slice(&std::fs::read(fake.path().join("mcp.json")).unwrap()).unwrap();
    let url = config["mcpServers"]["watane"]["url"].as_str().unwrap();
    let token = config["mcpServers"]["watane"]["headers"]["Authorization"]
        .as_str()
        .unwrap()
        .strip_prefix("Bearer ")
        .unwrap();
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let response: Value = client.post(url).bearer_auth(token)
        .json(&json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"relay-front_api_who","arguments":{}}}))
        .send().await.unwrap().json().await.unwrap();
    let seen = response["result"]["content"][0]["text"].clone();
    host.call_async(
        Caller::Page,
        local("s596-kernel"),
        "api.claude-close".into(),
        json!(null),
    )
    .await
    .unwrap();
    served.shutdown().await;
    assert_ne!(
        seen,
        json!(identity),
        "nested relay saw the session identity: {response}"
    );
    assert_eq!(seen, json!("local/relay-front"), "{response}");
}
