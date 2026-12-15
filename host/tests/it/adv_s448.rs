//! S448 adversary: 0.2.0 session and toolset resources across links, futures and consent.
#![allow(clippy::unwrap_used, reason = "tests may panic")]
use crate::streams::{fixture, local};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use watane_host::{
    Answer, CallError, Caller, Confirm, ConsentAnswer, ConsentRequest, Host, InstallRequest,
    Limits, Mode, Requester, Source, ToolsetName,
};

const LAUNCH: &str = r#"{"version":1,"workspace":"scratch"}"#;

fn rig(mods: &[&str]) -> (tempfile::TempDir, tempfile::TempDir, Arc<Host>) {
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
    let folders: Vec<_> = mods.iter().map(|m| fixture(m)).collect();
    host.install_folders(&folders, 0).unwrap();
    (home, fake, host)
}
async fn call(host: &Arc<Host>, m: &str, f: &str, args: Value) -> Result<Value, CallError> {
    tokio::time::timeout(
        Duration::from_secs(20),
        host.call_async(Caller::Page, local(m), f.into(), args),
    )
    .await
    .expect("call timed out")
}
// Stopping a session signals its process group, but the live-process quota still
// counts it until the leader exits. A following launch must work once those
// processes are gone, even if the OS has not reaped them at the first attempt.
async fn drop_session_after_prior_stops(host: &Arc<Host>) -> Value {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let result = call(
                host,
                "s448-provider",
                "api.drop-session",
                json!({"launch": LAUNCH}),
            )
            .await
            .unwrap();
            if result == json!("dropped") {
                return result;
            }
            assert_eq!(
                result,
                json!("StartError::Failed(\"too many claude processes\")"),
                "a stopped session returned an unexpected launch error"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("stopped Claude sessions did not release their launch slots")
}
fn pids(fake: &std::path::Path) -> Vec<String> {
    std::fs::read_to_string(fake.join("claude.log"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.strip_prefix("PID ").map(str::to_owned))
        .collect()
}
fn alive(pid: &str) -> bool {
    let out = std::process::Command::new("ps")
        .args(["-o", "stat=", "-p", pid])
        .output()
        .unwrap();
    out.status.success() && !String::from_utf8_lossy(&out.stdout).trim().starts_with('Z')
}

async fn adv_cancel_stream(host: &Arc<Host>, mod_name: &str, function: &str) {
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
    let (mut socket, _) = tokio_tungstenite::connect_async(request).await.unwrap();
    let _ = socket.next().await.unwrap().unwrap();
    socket
        .send(Message::Text(
            json!({"id":"1","fn":function,"args":null})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    for _ in 0..2 {
        let _ = socket.next().await.unwrap().unwrap();
    }
    socket.close(None).await.unwrap();
    drop(socket);
}

// Host 6.7 rule 3: a cancelled events borrow must not trap the instance or
// close a session that the mod kept in an earlier call.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn adv_s448_post_cancel_events_traps_and_ends_held_session() {
    let (_home, fake, host) = rig(&["s448-provider"]);
    assert_eq!(
        call(
            &host,
            "s448-provider",
            "api.hold",
            json!({"launch": LAUNCH})
        )
        .await
        .unwrap(),
        json!("held")
    );
    let pid = pids(fake.path()).pop().expect("claude started");
    adv_cancel_stream(&host, "s448-provider", "api.post-cancel-events").await;
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if call(&host, "s448-provider", "api.post-cancel-done", json!(null))
                .await
                .unwrap()
                == json!(true)
            {
                break;
            }
            assert!(
                alive(&pid),
                "a cancelled events import ended the held session"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("cancelled events call did not finish");
    assert!(
        alive(&pid),
        "a cancelled events import ended the held session"
    );
    assert_eq!(
        call(&host, "s448-provider", "api.post-cancel-done", json!(null))
            .await
            .unwrap(),
        json!(true),
        "the instance that ran the cancelled task was replaced"
    );
}

struct AdvGrant;
impl Confirm for AdvGrant {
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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn adv_s448_post_cancel_describe_traps_and_ends_held_toolset() {
    let home = tempfile::tempdir().unwrap();
    let app: Arc<dyn Confirm> = Arc::new(AdvGrant);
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
                .map(|n| Source::Folder(fixture(n)))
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
        call(&host, "s448-toolbox", "api.hold-toolset", json!(null))
            .await
            .unwrap(),
        json!("held")
    );
    adv_cancel_stream(&host, "s448-toolbox", "api.post-cancel-describe").await;
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if call(&host, "s448-toolbox", "api.post-cancel-done", json!(null))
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
    .expect("cancelled describe call did not finish");
    assert_eq!(
        call(&host, "s448-toolbox", "api.post-cancel-done", json!(null))
            .await
            .unwrap(),
        json!(true),
        "a cancelled describe import trapped the instance and closed its held toolset"
    );
}

// Spec 6 Sandbox, host 6.7 rule 3 and 19.1: a provider that returns a session
// wrapped in an option or list must not end its caller's instance.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn adv_s448_session_in_option_or_list_is_refused_at_link() {
    let home = tempfile::tempdir().unwrap();
    let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
    let error = host
        .install_folders(&[fixture("adv448p"), fixture("adv448c")], 0)
        .expect_err("wrapped host resource link was admitted");
    assert!(
        error
            .to_string()
            .contains("host resource may cross a link only as a provider result<session,E>"),
        "{error:?}"
    );
}

// Host 19.1, 19.3 and 6.6: a start whose progress stream and session future are
// dropped unread must not leave a `claude` that nobody can close, nor use up
// the origin client's four processes.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn adv_s448_dropped_session_future_stops_claude() {
    let (_home, fake, host) = rig(&["s448-provider"]);
    for _ in 0..4 {
        let dropped = call(
            &host,
            "s448-provider",
            "api.drop-future",
            json!({"launch": LAUNCH}),
        )
        .await
        .unwrap();
        assert_eq!(dropped, json!("dropped"));
    }
    let next = drop_session_after_prior_stops(&host).await;
    let running = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let running: Vec<_> = pids(fake.path()).into_iter().filter(|p| alive(p)).collect();
            if running.is_empty() {
                break running;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("unowned Claude processes still run");
    assert!(
        running.is_empty(),
        "unowned claude processes still run: {running:?}"
    );
    assert_eq!(
        next,
        json!("dropped"),
        "the origin client cannot start claude any more"
    );
}

// A Wasmtime trap drops its store without calling the host resource
// destructor. The actor must close every session that store kept before its
// next instance starts, or four ordinary guest panics deny Claude on device.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn adv_s448_trapped_instance_leaves_kept_session_running() {
    let (_home, fake, host) = rig(&["s448-provider"]);
    for _ in 0..4 {
        let error = call(
            &host,
            "s448-provider",
            "api.trap-kept",
            json!({"launch": LAUNCH}),
        )
        .await
        .expect_err("deliberate guest trap returned normally");
        assert_eq!(error.code, watane_host::CallCode::Trap, "{error:?}");
    }
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if pids(fake.path()).iter().all(|pid| !alive(pid)) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("a trapped instance left a kept Claude session running");
    assert_eq!(
        call(
            &host,
            "s448-provider",
            "api.drop-session",
            json!({"launch": LAUNCH}),
        )
        .await
        .unwrap(),
        json!("dropped"),
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn adv_s448_drop_progress_or_future_alone_stops_session() {
    let (_home, fake, host) = rig(&["s448-provider"]);
    let progress = call(
        &host,
        "s448-provider",
        "api.drop-progress-only",
        json!({"launch": LAUNCH}),
    )
    .await
    .unwrap();
    assert!(
        progress.as_str().unwrap().starts_with("Err("),
        "{progress:?}"
    );
    for _ in 0..4 {
        assert_eq!(
            call(
                &host,
                "s448-provider",
                "api.drop-future-only",
                json!({"launch": LAUNCH})
            )
            .await
            .unwrap(),
            json!("future-dropped"),
        );
    }
    let next = drop_session_after_prior_stops(&host).await;
    assert_eq!(
        next,
        json!("dropped"),
        "session slots were retained after future drops"
    );
    call(&host, "s448-provider", "api.release-progress", json!(null))
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if pids(fake.path()).iter().all(|pid| !alive(pid)) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("dropped session readers left Claude alive");
}

struct Deny(AtomicUsize);
impl Confirm for Deny {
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
        self.0.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { ConsentAnswer::Refused })
    }
}

// HOST-F-68, host 19.5 Limits and 19.7: a denied 0.2.0 open leaves nothing, so a
// later open is asked again; 32 denials must not use up the 32 live handles.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn adv_s448_denied_toolset_opens_ask_again() {
    let home = tempfile::tempdir().unwrap();
    let app = Arc::new(Deny(AtomicUsize::new(0)));
    let confirm: Arc<dyn Confirm> = Arc::<Deny>::clone(&app);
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
                .map(|n| Source::Folder(fixture(n)))
                .collect(),
        )
        .unwrap();
    host.install(plan, Requester::App).await.unwrap();
    host.set_toolset(&ToolsetName::parse("t").unwrap(), vec!["tool:api".into()])
        .unwrap();
    let mut last = json!(null);
    for _ in 0..33 {
        last = call(&host, "s448-toolbox", "api.probe", json!(null))
            .await
            .unwrap();
    }
    assert!(
        last.as_str().unwrap().contains("ConsentRefused"),
        "{last:?}"
    );
    assert_eq!(
        app.0.load(Ordering::SeqCst),
        33,
        "the 33rd open was not asked"
    );
}
