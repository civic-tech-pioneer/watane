#![allow(clippy::unwrap_used, reason = "tests may panic")]
//! Current account and WASI HTTP traffic (TECHNICAL 19.4, 19.5, 19.7, 19.9):
//! a TLS test server that the host reaches through `set_test_net`, a fake
//! `AccountSource` and a fake `Confirm`. Oracles are literal request and response bytes.

use crate::streams::{call_as, fixture, local, wait};
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use watane_host::watane_pkg::Grant;
use watane_host::{
    Account, AccountError, AccountSource, Caller, Confirm, ConsentAnswer, ConsentRequest, Host,
    JudgeAccount, Limits, Mode, TestNet,
};

// ---- the TLS test server -------------------------------------------------------------------

struct Pki {
    root_pem: String,
    config: Arc<rustls::ServerConfig>,
}
/// One root and one certificate for `api.openai.com` and `second.test`, made once.
fn pki() -> &'static Pki {
    static PKI: OnceLock<Pki> = OnceLock::new();
    PKI.get_or_init(|| make_pki(&["api.openai.com", "second.test", "judge.test"]))
}

#[cfg(all(unix, watane_dev_profile, debug_assertions))]
pub(super) fn scripted_preview_root() -> &'static str {
    &pki().root_pem
}

fn make_pki(names: &[&str]) -> Pki {
    use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair};
    let ca_key = KeyPair::generate().unwrap();
    let mut ca = CertificateParams::new(Vec::<String>::new()).unwrap();
    ca.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    ca.distinguished_name
        .push(DnType::CommonName, "watane test root");
    let ca_cert = ca.self_signed(&ca_key).unwrap();
    let leaf_key = KeyPair::generate().unwrap();
    let leaf = CertificateParams::new(
        names
            .iter()
            .map(|name| (*name).to_owned())
            .collect::<Vec<_>>(),
    )
    .unwrap()
    .signed_by(&leaf_key, &Issuer::from_params(&ca, &ca_key))
    .unwrap();
    let key = rustls::pki_types::PrivatePkcs8KeyDer::from(leaf_key.serialize_der());
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(vec![leaf.der().clone()], key.into())
    .unwrap();
    Pki {
        root_pem: ca_cert.pem(),
        config: Arc::new(config),
    }
}

/// A request as the server read it.
#[derive(Debug, Clone)]
struct Seen {
    method: String,
    target: String,
    /// Names in lower case, values as sent.
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}
impl Seen {
    fn header(&self, name: &str) -> Vec<&str> {
        self.headers
            .iter()
            .filter(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
            .collect()
    }
}
#[derive(Default)]
struct Stats {
    /// TCP connections accepted.
    connections: AtomicUsize,
    /// Connections that the client closed, as a handler saw (`until_closed`).
    closed: AtomicUsize,
    requests: Mutex<Vec<Seen>>,
}
impl Stats {
    fn requests(&self) -> Vec<Seen> {
        self.requests.lock().unwrap().clone()
    }
}
struct Conn {
    tls: tokio_rustls::server::TlsStream<tokio::net::TcpStream>,
    stats: Arc<Stats>,
}
impl Conn {
    async fn head(&mut self, status: &str, headers: &[(&str, &str)]) {
        let mut text = format!("HTTP/1.1 {status}\r\n");
        for (n, v) in headers {
            text.push_str(&format!("{n}: {v}\r\n"));
        }
        text.push_str("\r\n");
        self.write(text.as_bytes()).await;
    }
    /// Writes, and returns whether the client was still there.
    async fn write(&mut self, bytes: &[u8]) -> bool {
        self.tls.write_all(bytes).await.is_ok() && self.tls.flush().await.is_ok()
    }
    /// Waits until the client closes the connection.
    async fn until_closed(&mut self) {
        let mut buf = [0_u8; 64];
        while matches!(self.tls.read(&mut buf).await, Ok(n) if n > 0) {}
        self.stats.closed.fetch_add(1, Ordering::SeqCst);
    }
    async fn finish(mut self) {
        let _ = self.tls.shutdown().await;
    }
}
struct Server {
    addr: SocketAddr,
    stats: Arc<Stats>,
    _rt: tokio::runtime::Runtime,
}
impl Server {
    fn start<F, Fut>(handler: F) -> Self
    where
        F: Fn(Conn) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        Self::start_with_pki(pki(), handler)
    }

    fn start_with_pki<F, Fut>(pki: &Pki, handler: F) -> Self
    where
        F: Fn(Conn) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let listener = rt
            .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
            .unwrap();
        let addr = listener.local_addr().unwrap();
        let stats = Arc::new(Stats::default());
        let (acceptor, handler) = (
            tokio_rustls::TlsAcceptor::from(Arc::clone(&pki.config)),
            Arc::new(handler),
        );
        let seen_stats = Arc::clone(&stats);
        rt.spawn(async move {
            loop {
                let Ok((tcp, _)) = listener.accept().await else {
                    return;
                };
                seen_stats.connections.fetch_add(1, Ordering::SeqCst);
                let (acceptor, handler, stats) = (
                    acceptor.clone(),
                    Arc::clone(&handler),
                    Arc::clone(&seen_stats),
                );
                tokio::spawn(async move {
                    let Ok(mut tls) = acceptor.accept(tcp).await else {
                        return;
                    };
                    let Some(seen) = read_request(&mut tls).await else {
                        return;
                    };
                    stats.requests.lock().unwrap().push(seen.clone());
                    handler(Conn { tls, stats }).await;
                });
            }
        });
        Self {
            addr,
            stats,
            _rt: rt,
        }
    }
}
/// Reads the head and the `content-length` body of one request.
async fn read_request(
    tls: &mut tokio_rustls::server::TlsStream<tokio::net::TcpStream>,
) -> Option<Seen> {
    let mut buf = Vec::new();
    let end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        let mut chunk = [0_u8; 4096];
        let n = tls.read(&mut chunk).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..end]).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, target) = (first.next()?.to_owned(), first.next()?.to_owned());
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(n, v)| (n.to_ascii_lowercase(), v.trim().to_owned()))
        .collect();
    let length: usize = headers
        .iter()
        .find(|(n, _)| n == "content-length")
        .and_then(|(_, v)| v.parse().ok())
        .unwrap_or(0);
    let mut body = buf[end + 4..].to_vec();
    while body.len() < length {
        let mut chunk = [0_u8; 4096];
        let n = tls.read(&mut chunk).await.ok()?;
        if n == 0 {
            return None;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    if headers
        .iter()
        .any(|(name, value)| name == "transfer-encoding" && value == "chunked")
    {
        while !body.windows(5).any(|bytes| bytes == b"0\r\n\r\n") {
            let mut chunk = [0_u8; 4096];
            let n = tls.read(&mut chunk).await.ok()?;
            if n == 0 {
                return None;
            }
            body.extend_from_slice(&chunk[..n]);
        }
        let mut decoded = Vec::new();
        let mut at = 0;
        loop {
            let end = body[at..].windows(2).position(|bytes| bytes == b"\r\n")? + at;
            let size = usize::from_str_radix(std::str::from_utf8(&body[at..end]).ok()?, 16).ok()?;
            if size == 0 {
                break;
            }
            at = end + 2;
            decoded.extend_from_slice(body.get(at..at + size)?);
            at += size + 2;
        }
        body = decoded;
    }
    Some(Seen {
        method,
        target,
        headers,
        body,
    })
}

#[test]
#[ignore = "slow: S457 TLS server and full host lifecycle"]
fn ac2_v2_account_request_uses_fake_tls_and_host_token() {
    let mut rig = Rig::new(Some(ConsentAnswer::Granted));
    let plan = rig
        .host()
        .plan(vec![watane_host::Source::Folder(fixture("accounts-v2"))])
        .unwrap();
    rig.rt
        .block_on(rig.host().install(plan, watane_host::Requester::App))
        .unwrap();
    let server = rig.serve("api.openai.com", |mut conn| async move {
        conn.head("200 OK", &[("content-length", "2")]).await;
        conn.write(b"ok").await;
        conn.finish().await;
    });
    let response = rig.call(
        Caller::Page,
        "accounts-v2",
        "api.send",
        json!({
            "account":"openai", "url":"https://api.openai.com/v1/responses",
            "method":"POST", "body":"hi"
        }),
    );
    assert_eq!(response, json!(r#"{"status":200,"body":"ok"}"#));
    let seen = server.requests();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].target, "/v1/responses");
    assert_eq!(seen[0].header("authorization"), ["Bearer tok-1"]);
    assert_eq!(seen[0].body, b"hi");
    assert_eq!(rig.app.asked.lock().unwrap().len(), 1);
}

#[test]
#[ignore = "slow: S457 TLS server and full host lifecycle"]
fn ac2_v2_judge_change_during_key_read_is_gone_without_connection() {
    let mut rig = Rig::new(Some(ConsentAnswer::Granted));
    let plan = rig
        .host()
        .plan(vec![watane_host::Source::Folder(fixture("accounts-v2"))])
        .unwrap();
    rig.rt
        .block_on(rig.host().install(plan, watane_host::Requester::App))
        .unwrap();
    enter_judge(&rig, "local/accounts-v2", "https://judge.test");
    let server = rig.serve("judge.test", |c| async move { c.finish().await });
    *rig.tokens.changed_on_judge.lock().unwrap() = Some(Arc::downgrade(rig.host()));
    let outcome = rig.call(
        Caller::Page,
        "accounts-v2",
        "api.send",
        json!({
            "account":"judge", "url":"https://judge.test/path", "method":"POST", "body":""
        }),
    );
    assert_eq!(outcome, json!("Error::Gone"));
    assert_eq!(server.connections.load(Ordering::SeqCst), 0);
}

#[test]
#[ignore = "slow: S574 TLS server and 0.2.0 account lifecycle"]
fn s574_v2_judge_sends_only_with_its_own_key() {
    let mut rig = Rig::new(Some(ConsentAnswer::Granted));
    let plan = rig
        .host()
        .plan(vec![watane_host::Source::Folder(fixture("accounts-v2"))])
        .unwrap();
    rig.rt
        .block_on(rig.host().install(plan, watane_host::Requester::App))
        .unwrap();
    enter_judge(&rig, "local/accounts-v2", "https://judge.test");
    let judge = rig.serve("judge.test", |mut conn| async move {
        conn.head("200 OK", &[("content-length", "2")]).await;
        conn.write(b"ok").await;
        conn.finish().await;
    });
    let response = rig.call(
        Caller::Page,
        "accounts-v2",
        "api.send",
        json!({
            "account":"judge", "url":"https://judge.test/verdict",
            "method":"POST", "body":"hi"
        }),
    );
    assert_eq!(response, json!(r#"{"status":200,"body":"ok"}"#));
    let requests = judge.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].header("authorization"),
        ["Bearer test-judge-key"]
    );
    assert_eq!(requests[0].body, b"hi");
}

#[test]
#[ignore = "slow: S457 TLS server and full host lifecycle"]
fn ac2_v2_send_returns_while_consent_is_pending() {
    let mut rig = Rig::new(None);
    let plan = rig
        .host()
        .plan(vec![watane_host::Source::Folder(fixture("accounts-v2"))])
        .unwrap();
    rig.rt
        .block_on(rig.host().install(plan, watane_host::Requester::App))
        .unwrap();
    let server = rig.serve("api.openai.com", |c| async move { c.finish().await });
    let started = rig.call(Caller::Page, "accounts-v2", "api.begin", json!({
        "account":"openai", "url":"https://api.openai.com/v1/responses", "method":"POST", "body":""
    }));
    assert_eq!(started, json!("started"));
    wait("one pending consent", Duration::from_secs(5), || {
        rig.app.asked.lock().unwrap().len() == 1
    });
    wait("one consent progress", Duration::from_secs(5), || {
        rig.call(Caller::Page, "accounts-v2", "api.progress-count", json!({})) == json!(1)
    });
    assert_eq!(server.connections.load(Ordering::SeqCst), 0);
    assert_eq!(rig.tokens.calls.load(Ordering::SeqCst), 0);
    rig.answer(0, ConsentAnswer::Granted);
    wait("progress stream completes", Duration::from_secs(5), || {
        rig.call(Caller::Page, "accounts-v2", "api.progress-done", json!({})) == json!(true)
    });
    assert_eq!(
        rig.call(Caller::Page, "accounts-v2", "api.progress-count", json!({})),
        json!(1)
    );
    assert_eq!(rig.app.asked.lock().unwrap().len(), 1);
}

#[test]
#[ignore = "slow: S457 TLS server and full host lifecycle"]
fn ac2_v2_signout_closes_unread_response_body() {
    let mut rig = Rig::new(Some(ConsentAnswer::Granted));
    let plan = rig
        .host()
        .plan(vec![watane_host::Source::Folder(fixture("accounts-v2"))])
        .unwrap();
    rig.rt
        .block_on(rig.host().install(plan, watane_host::Requester::App))
        .unwrap();
    let server = rig.serve("api.openai.com", |mut c| async move {
        c.head(
            "200 OK",
            &[("content-type", "text/plain"), ("content-length", "128")],
        )
        .await;
        c.write(b"a").await;
        c.until_closed().await;
    });
    assert_eq!(rig.call(Caller::Page, "accounts-v2", "api.begin", json!({
        "account":"openai", "url":"https://api.openai.com/v1/responses", "method":"POST", "body":""
    })), json!("started"));
    wait(
        "guest holds response headers",
        Duration::from_secs(5),
        || rig.call(Caller::Page, "accounts-v2", "api.response-ready", json!({})) == json!(true),
    );
    assert_eq!(server.requests().len(), 1);
    assert_eq!(
        rig.call(Caller::Page, "accounts-v2", "api.response-held", json!({})),
        json!(true)
    );
    assert_eq!(server.closed.load(Ordering::SeqCst), 0);
    rig.host().account_changed(&Account::OpenAi);
    wait(
        "unread response socket closed",
        Duration::from_secs(5),
        || server.closed.load(Ordering::SeqCst) == 1,
    );
    assert_eq!(
        rig.call(Caller::Page, "accounts-v2", "api.response-ready", json!({})),
        json!(true)
    );
}

#[test]
#[ignore = "slow: S457 TLS server and full host lifecycle"]
fn ac2_v2_reader_cap_closes_server_transfer() {
    let mut rig = Rig::new(Some(ConsentAnswer::Granted));
    let plan = rig
        .host()
        .plan(vec![watane_host::Source::Folder(fixture("accounts-v2"))])
        .unwrap();
    rig.rt
        .block_on(rig.host().install(plan, watane_host::Requester::App))
        .unwrap();
    let server = rig.serve("api.openai.com", |mut c| async move {
        c.head("200 OK", &[("content-type", "text/plain")]).await;
        c.write(b"abcdefgh").await;
        c.until_closed().await;
    });
    assert_eq!(
        rig.call(
            Caller::Page,
            "accounts-v2",
            "api.read-capped",
            json!({
                "account":"openai", "url":"https://api.openai.com/v1/responses", "limit":4
            })
        ),
        json!("read:4")
    );
    wait(
        "capped reader socket closed",
        Duration::from_secs(5),
        || server.closed.load(Ordering::SeqCst) == 1,
    );
    assert_eq!(
        rig.call(
            Caller::Page,
            "accounts-v2",
            "api.read-capped",
            json!({
                "account":"direct", "url":"https://api.openai.com/v1/responses", "limit":4
            })
        ),
        json!("read:4")
    );
    wait(
        "direct capped reader socket closed",
        Duration::from_secs(5),
        || server.closed.load(Ordering::SeqCst) == 2,
    );
}

#[test]
#[ignore = "slow: S457 TLS server and full host lifecycle"]
fn ac1_v2_wasi_http_client_reaches_only_its_granted_https_host() {
    let mut rig = Rig::new(Some(ConsentAnswer::Granted));
    let plan = rig
        .host()
        .plan(vec![watane_host::Source::Folder(fixture("accounts-v2"))])
        .unwrap();
    rig.rt
        .block_on(rig.host().install(plan, watane_host::Requester::App))
        .unwrap();
    let server = rig.serve("api.openai.com", |mut conn| async move {
        conn.head("200 OK", &[("content-length", "2")]).await;
        conn.write(b"ok").await;
        conn.finish().await;
    });
    let direct = |url: &str| {
        rig.call(
            Caller::Page,
            "accounts-v2",
            "api.direct",
            json!({
                "url":url, "method":"GET", "body":""
            }),
        )
    };
    assert_eq!(
        direct("https://api.openai.com/x"),
        json!(r#"{"status":200,"body":"ok"}"#)
    );
    for url in [
        "https://api.openai.com.evil/x",
        "https://sub.api.openai.com/x",
        "http://api.openai.com/x",
    ] {
        let refusal = direct(url);
        assert!(
            refusal.as_str().unwrap().contains("HttpRequestDenied")
                || refusal.as_str().unwrap().contains("HttpProtocolError"),
            "{url}: {refusal}"
        );
    }
    assert_eq!(server.requests().len(), 1);
}

#[test]
#[ignore = "slow: S525 two guest stores and TLS body exchange"]
fn s525_moved_request_sends_under_gateway_grant_and_returns_two_mib() {
    let mut rig = Rig::new(Some(ConsentAnswer::Granted));
    let plan = rig
        .host()
        .plan(vec![
            watane_host::Source::Folder(fixture("s525-gateway")),
            watane_host::Source::Folder(fixture("s525-client")),
        ])
        .unwrap();
    rig.rt
        .block_on(rig.host().install(plan, watane_host::Requester::App))
        .unwrap();
    let server = rig.serve("api.openai.com", |mut conn| async move {
        conn.head(
            "200 OK",
            &[("content-length", "2097152"), ("x-saw-gateway", "b")],
        )
        .await;
        for i in 0..256 {
            assert!(conn.write(&vec![i as u8; 8192]).await);
        }
        conn.finish().await;
    });
    assert_eq!(
        rig.call(Caller::Page, "s525-client", "api.direct", json!(null)),
        json!("denied"),
        "A has no grant to B's upstream"
    );
    assert_eq!(
        rig.call(Caller::Page, "s525-client", "api.run", json!(null)),
        json!("ok:2097152")
    );
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].method, "POST");
    assert_eq!(requests[0].target, "/echo");
    assert_eq!(requests[0].body.len(), 2 << 20);
    assert_eq!(requests[0].header("x-from"), ["a"]);
    assert_eq!(requests[0].header("x-gateway"), ["b"]);
    for (i, chunk) in requests[0].body.chunks(8192).enumerate() {
        assert!(chunk.iter().all(|byte| *byte == i as u8));
    }
}

#[test]
fn s491_direct_credential_headers_reach_named_grant_only_without_leaking_value() {
    let mut rig = Rig::new(Some(ConsentAnswer::Granted));
    let plan = rig
        .host()
        .plan(vec![watane_host::Source::Folder(fixture("accounts-v2"))])
        .unwrap();
    rig.rt
        .block_on(rig.host().install(plan, watane_host::Requester::App))
        .unwrap();
    let granted = rig.serve("api.openai.com", |mut conn| async move {
        // A server may echo a credential in a response header. The fixture's caller
        // response must still contain only the intended status and body.
        conn.head(
            "200 OK",
            &[
                ("content-length", "2"),
                ("authorization", "Bearer s491-fake-key"),
            ],
        )
        .await;
        conn.write(b"ok").await;
        conn.finish().await;
    });
    let ungranted = rig.serve("second.test", |mut conn| async move {
        conn.head("200 OK", &[("content-length", "2")]).await;
        conn.write(b"ok").await;
        conn.finish().await;
    });
    for (name, value) in [
        ("Authorization", "Bearer s491-fake-key"),
        ("Cookie", "session=s491-fake-key"),
        ("Proxy-Authorization", "Basic s491-fake-key"),
        ("Proxy-Test", "s491-fake-key"),
    ] {
        let call = |url| {
            rig.call(
                Caller::Page,
                "accounts-v2",
                "api.direct-with-header",
                json!({"url":url,"name":name,"value":value}),
            )
        };
        assert_eq!(
            call("https://api.openai.com/x"),
            json!(r#"{"status":200,"body":"ok"}"#)
        );
        let refused = call("https://second.test/x");
        assert!(
            refused.as_str().unwrap().contains("HttpRequestDenied"),
            "{refused}"
        );
        assert!(!refused.to_string().contains("s491-fake-key"));
    }
    let seen = granted.requests();
    assert_eq!(seen.len(), 4);
    assert_eq!(seen[0].header("authorization"), ["Bearer s491-fake-key"]);
    assert_eq!(seen[1].header("cookie"), ["session=s491-fake-key"]);
    assert_eq!(
        seen[2].header("proxy-authorization"),
        ["Basic s491-fake-key"]
    );
    assert_eq!(seen[3].header("proxy-test"), ["s491-fake-key"]);
    assert_eq!(ungranted.connections.load(Ordering::SeqCst), 0);
}

#[test]
fn s491_account_requests_refuse_guest_credentials_and_other_forbidden_names() {
    let mut rig = Rig::new(Some(ConsentAnswer::Granted));
    let plan = rig
        .host()
        .plan(vec![watane_host::Source::Folder(fixture("accounts-v2"))])
        .unwrap();
    rig.rt
        .block_on(rig.host().install(plan, watane_host::Requester::App))
        .unwrap();
    let server = rig.serve("api.openai.com", |mut conn| async move {
        conn.head("200 OK", &[("content-length", "2")]).await;
        conn.write(b"ok").await;
        conn.finish().await;
    });
    for name in [
        "Authorization",
        "Cookie",
        "Proxy-Authorization",
        "Proxy-Test",
    ] {
        let result = rig.call(Caller::Page, "accounts-v2", "api.send-with-header",
            json!({"account":"openai","url":"https://api.openai.com/v1/responses","name":name,"value":"s491-fake-key"}));
        assert!(
            result.as_str().unwrap().contains("ForbiddenHeader"),
            "{name}: {result}"
        );
        assert!(!result.to_string().contains("s491-fake-key"));
    }
    for name in [
        "Host",
        "Content-Length",
        "Transfer-Encoding",
        "Proxy-Connection",
        "OpenAI-Organization",
        "OpenAI-Project",
        "OpenAI-Test",
        "ChatGPT-Account-Id",
        "Bad Name",
    ] {
        let result = rig.call(
            Caller::Page,
            "accounts-v2",
            "api.direct-with-header",
            json!({"url":"https://api.openai.com/x","name":name,"value":"s491-fake-key"}),
        );
        assert!(
            result.as_str().unwrap().contains("HeaderError"),
            "{name}: {result}"
        );
        assert!(!result.to_string().contains("s491-fake-key"));
    }
    assert_eq!(server.connections.load(Ordering::SeqCst), 0);
}

// TECHNICAL 19.4: account request trailers cannot carry a second credential.
// S581 AC1: the same sensitive names are refused in trailers before any send.
#[test]
fn s581_account_request_trailers_screen_credentials_before_send() {
    let mut rig = Rig::new(Some(ConsentAnswer::Granted));
    let plan = rig
        .host()
        .plan(vec![watane_host::Source::Folder(fixture("accounts-v2"))])
        .unwrap();
    rig.rt
        .block_on(rig.host().install(plan, watane_host::Requester::App))
        .unwrap();
    let server = rig.serve("api.openai.com", |mut conn| async move {
        conn.head("200 OK", &[("content-length", "2")]).await;
        conn.write(b"ok").await;
        conn.finish().await;
    });
    for name in [
        "Authorization",
        "Cookie",
        "Proxy-Authorization",
        "Proxy-Test",
    ] {
        let response = rig.call(
            Caller::Page,
            "accounts-v2",
            "api.send-with-trailer",
            json!({"account":"openai", "url":"https://api.openai.com/v1/responses",
                   "name":name, "value":"guest-secret"}),
        );
        assert!(
            response.as_str().unwrap().contains("ForbiddenHeader"),
            "{name}: {response}"
        );
        assert!(!response.to_string().contains("guest-secret"));
        assert_eq!(server.connections.load(Ordering::SeqCst), 0, "{name}");
    }
}

// TECHNICAL 19.4: an ordinary trailer is accepted; this transport does not send it.
#[test]
fn s581_account_request_with_ordinary_trailer_still_sends() {
    let mut rig = Rig::new(Some(ConsentAnswer::Granted));
    let plan = rig
        .host()
        .plan(vec![watane_host::Source::Folder(fixture("accounts-v2"))])
        .unwrap();
    rig.rt
        .block_on(rig.host().install(plan, watane_host::Requester::App))
        .unwrap();
    let server = rig.serve("api.openai.com", |mut conn| async move {
        conn.head("200 OK", &[("content-length", "2")]).await;
        conn.write(b"ok").await;
        conn.finish().await;
    });
    let response = rig.call(
        Caller::Page,
        "accounts-v2",
        "api.send-with-trailer",
        json!({"account":"openai", "url":"https://api.openai.com/v1/responses",
               "name":"x-note", "value":"ordinary"}),
    );
    assert_eq!(response, json!(r#"{"status":200,"body":"ok"}"#));
    assert_eq!(server.requests().len(), 1);
    assert_eq!(
        server.requests()[0].header("authorization"),
        ["Bearer tok-1"]
    );
}

fn copy_fixture_tree(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_fixture_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}
fn any_host_fixture() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    copy_fixture_tree(&fixture("accounts-v2"), dir.path());
    let file = dir.path().join("mod.toml");
    let mut toml = std::fs::read_to_string(&file).unwrap();
    toml.push_str("any_host = true\n");
    std::fs::write(file, toml).unwrap();
    dir
}

#[test]
fn s491_direct_credential_headers_reach_public_http_any_host_but_not_local_address() {
    let mut rig = Rig::new(Some(ConsentAnswer::Granted));
    let mod_dir = any_host_fixture();
    let plan = rig
        .host()
        .plan(vec![watane_host::Source::Folder(
            mod_dir.path().to_path_buf(),
        )])
        .unwrap();
    rig.rt
        .block_on(rig.host().install(plan, watane_host::Requester::App))
        .unwrap();
    let server = rig.serve("second.test", |mut conn| async move {
        conn.head("200 OK", &[("content-length", "2")]).await;
        conn.write(b"ok").await;
        conn.finish().await;
    });
    rig.allow_broad_test_server("second.test");
    for (name, value) in [
        ("Authorization", "Bearer s491-fake-key"),
        ("Cookie", "session=s491-fake-key"),
        ("Proxy-Authorization", "Basic s491-fake-key"),
        ("Proxy-Test", "s491-fake-key"),
    ] {
        let result = rig.call(
            Caller::Page,
            "accounts-v2",
            "api.direct-with-header",
            json!({"url":"https://second.test/x","name":name,"value":value}),
        );
        assert_eq!(result, json!(r#"{"status":200,"body":"ok"}"#));
        assert!(!result.to_string().contains("s491-fake-key"));
        let refused = rig.call(
            Caller::Page,
            "accounts-v2",
            "api.direct-with-header",
            json!({"url":"https://127.0.0.1/x","name":name,"value":value}),
        );
        assert!(
            refused.as_str().unwrap().contains("HttpRequestDenied"),
            "{refused}"
        );
    }
    let seen = server.requests();
    assert_eq!(seen.len(), 4);
    assert_eq!(seen[0].header("authorization"), ["Bearer s491-fake-key"]);
    assert_eq!(seen[1].header("cookie"), ["session=s491-fake-key"]);
    assert_eq!(
        seen[2].header("proxy-authorization"),
        ["Basic s491-fake-key"]
    );
    assert_eq!(seen[3].header("proxy-test"), ["s491-fake-key"]);
}

#[test]
fn s481_any_host_needs_install_approval_and_withdrawal_cuts_off_next_send() {
    let mut rig = Rig::new(Some(ConsentAnswer::Granted));
    let mod_dir = any_host_fixture();
    *rig.app.install_withhold.lock().unwrap() = vec![(local("accounts-v2"), Grant::HttpAny)];
    let plan = rig
        .host()
        .plan(vec![watane_host::Source::Folder(
            mod_dir.path().to_path_buf(),
        )])
        .unwrap();
    rig.rt
        .block_on(rig.host().install(plan, watane_host::Requester::App))
        .unwrap();
    *rig.app.install_withhold.lock().unwrap() = vec![];
    let broad = rig.serve("second.test", |mut conn| async move {
        conn.head("200 OK", &[("content-length", "2")]).await;
        conn.write(b"ok").await;
        conn.finish().await;
    });
    let named = rig.serve("api.openai.com", |mut conn| async move {
        conn.head("200 OK", &[("content-length", "2")]).await;
        conn.write(b"ok").await;
        conn.finish().await;
    });
    rig.allow_broad_test_server("second.test");
    let direct = |url: &str| {
        rig.call(
            Caller::Page,
            "accounts-v2",
            "api.direct",
            json!({"url": url, "method": "GET", "body": ""}),
        )
    };
    assert!(
        direct("https://second.test/x")
            .as_str()
            .unwrap()
            .contains("HttpRequestDenied")
    );
    assert_eq!(broad.requests().len(), 0);
    rig.host()
        .grant(&local("accounts-v2"), &Grant::HttpAny)
        .unwrap();
    assert_eq!(
        direct("https://second.test/x"),
        json!(r#"{"status":200,"body":"ok"}"#)
    );
    assert_eq!(
        direct("https://api.openai.com/x"),
        json!(r#"{"status":200,"body":"ok"}"#)
    );
    assert_eq!(broad.requests().len(), 1);
    assert_eq!(named.requests().len(), 1);
    rig.host()
        .revoke(&local("accounts-v2"), &Grant::HttpAny)
        .unwrap();
    assert!(
        direct("https://second.test/x")
            .as_str()
            .unwrap()
            .contains("HttpRequestDenied")
    );
    assert_eq!(
        direct("https://api.openai.com/x"),
        json!(r#"{"status":200,"body":"ok"}"#)
    );
    assert_eq!(broad.requests().len(), 1);
}

// S481-3 AC3: HttpAny gives accounts.send no destination; it still needs the named grant.
#[test]
fn s481_any_host_does_not_stand_in_for_the_named_grant_of_accounts_send() {
    let mut rig = Rig::new(Some(ConsentAnswer::Granted));
    let mod_dir = any_host_fixture();
    *rig.app.install_withhold.lock().unwrap() =
        vec![(local("accounts-v2"), grant("api.openai.com"))];
    let plan = rig
        .host()
        .plan(vec![watane_host::Source::Folder(
            mod_dir.path().to_path_buf(),
        )])
        .unwrap();
    rig.rt
        .block_on(rig.host().install(plan, watane_host::Requester::App))
        .unwrap();
    let server = rig.serve("api.openai.com", |mut conn| async move {
        conn.head("200 OK", &[("content-length", "2")]).await;
        conn.write(b"ok").await;
        conn.finish().await;
    });
    let refusal = rig.call(
        Caller::Page,
        "accounts-v2",
        "api.send",
        json!({"account":"openai", "url":"https://api.openai.com/v1/responses", "method":"POST", "body":"hi"}),
    );
    assert!(
        refusal.as_str().unwrap().contains("Destination"),
        "{refusal}"
    );
    assert_eq!(server.connections.load(Ordering::SeqCst), 0);
    assert!(rig.app.asked.lock().unwrap().is_empty());
}

#[test]
fn s481_any_host_verifies_tls_against_the_original_name() {
    let mut rig = Rig::new(Some(ConsentAnswer::Granted));
    let mod_dir = any_host_fixture();
    let plan = rig
        .host()
        .plan(vec![watane_host::Source::Folder(
            mod_dir.path().to_path_buf(),
        )])
        .unwrap();
    rig.rt
        .block_on(rig.host().install(plan, watane_host::Requester::App))
        .unwrap();
    // The test root is trusted, but its leaf covers api.openai.com, not other.test.
    let server = rig.serve("other.test", |mut conn| async move {
        conn.head("200 OK", &[("content-length", "2")]).await;
        conn.write(b"ok").await;
        conn.finish().await;
    });
    rig.allow_broad_test_server("other.test");
    let refusal = rig.call(
        Caller::Page,
        "accounts-v2",
        "api.direct",
        json!({"url":"https://other.test/x", "method":"GET", "body":""}),
    );
    assert!(
        refusal.as_str().unwrap().contains("TlsCertificateError"),
        "{refusal}"
    );
    assert_eq!(server.connections.load(Ordering::SeqCst), 1);
    assert!(server.requests().is_empty());
}

#[test]
fn s481_any_host_refuses_a_local_dns_answer_without_a_connection() {
    let mut rig = Rig::new(Some(ConsentAnswer::Granted));
    let mod_dir = any_host_fixture();
    let plan = rig
        .host()
        .plan(vec![watane_host::Source::Folder(
            mod_dir.path().to_path_buf(),
        )])
        .unwrap();
    rig.rt
        .block_on(rig.host().install(plan, watane_host::Requester::App))
        .unwrap();
    let server = rig.serve("second.test", |mut conn| async move {
        conn.head("200 OK", &[("content-length", "2")]).await;
        conn.write(b"ok").await;
        conn.finish().await;
    });
    let result = rig.call(
        Caller::Page,
        "accounts-v2",
        "api.direct",
        json!({"url":"https://second.test/x","method":"GET","body":""}),
    );
    assert!(
        result.as_str().unwrap().contains("HttpRequestDenied"),
        "{result}"
    );
    assert_eq!(server.connections.load(Ordering::SeqCst), 0);
}

#[test]
fn s481_any_host_refuses_redirect_without_a_second_connection() {
    let mut rig = Rig::new(Some(ConsentAnswer::Granted));
    let mod_dir = any_host_fixture();
    let plan = rig
        .host()
        .plan(vec![watane_host::Source::Folder(
            mod_dir.path().to_path_buf(),
        )])
        .unwrap();
    rig.rt
        .block_on(rig.host().install(plan, watane_host::Requester::App))
        .unwrap();
    let source = rig.serve("second.test", |mut conn| async move {
        conn.head(
            "307 Temporary Redirect",
            &[
                ("location", "https://api.openai.com/x"),
                ("content-length", "0"),
            ],
        )
        .await;
        conn.finish().await;
    });
    let target = rig.serve("api.openai.com", |mut conn| async move {
        conn.head("200 OK", &[("content-length", "2")]).await;
        conn.write(b"ok").await;
        conn.finish().await;
    });
    rig.allow_broad_test_server("second.test");
    let result = rig.call(
        Caller::Page,
        "accounts-v2",
        "api.direct",
        json!({"url":"https://second.test/x","method":"GET","body":""}),
    );
    assert!(
        result.as_str().unwrap().contains("HttpRequestDenied"),
        "{result}"
    );
    assert_eq!(source.requests().len(), 1);
    assert_eq!(target.connections.load(Ordering::SeqCst), 0);
}

#[test]
fn s481_preview_with_both_grants_cannot_reach_a_test_home() {
    let mod_dir = any_host_fixture();
    let dir = tempfile::tempdir().unwrap();
    let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
    host.install_folders(&[mod_dir.path().to_path_buf()], 0)
        .unwrap();
    let server = Server::start(|mut conn| async move {
        conn.head("200 OK", &[("content-length", "2")]).await;
        conn.write(b"ok").await;
        conn.finish().await;
    });
    host.set_test_net(TestNet {
        routes: vec![
            ("api.openai.com".into(), server.addr),
            ("second.test".into(), server.addr),
            ("*broad-test-socket".into(), server.addr),
        ],
        root_pem: pki().root_pem.clone(),
    });
    for url in ["https://second.test/x", "https://api.openai.com/x"] {
        let result = call_as(
            &host,
            Caller::Page,
            "accounts-v2",
            "api.direct",
            json!({"url":url,"method":"GET","body":""}),
        )
        .unwrap();
        assert!(
            result.as_str().unwrap().contains("HttpRequestDenied"),
            "{result}"
        );
    }
    assert_eq!(server.stats.connections.load(Ordering::SeqCst), 0);
}

// HOST-F-69 (part): a routed hostname still needs its own Http grant. The test route makes
// transport success possible, so removing the grant check changes this refusal to a connection.
#[test]
fn ac1_v2_wasi_http_refuses_a_routed_host_without_a_grant() {
    let mut rig = Rig::new(Some(ConsentAnswer::Granted));
    let plan = rig
        .host()
        .plan(vec![watane_host::Source::Folder(fixture("accounts-v2"))])
        .unwrap();
    rig.rt
        .block_on(rig.host().install(plan, watane_host::Requester::App))
        .unwrap();
    let server = rig.serve("second.test", |mut conn| async move {
        conn.head("200 OK", &[("content-length", "2")]).await;
        conn.write(b"ok").await;
        conn.finish().await;
    });
    let refusal = rig.call(
        Caller::Page,
        "accounts-v2",
        "api.direct",
        json!({"url":"https://second.test/x", "method":"GET", "body":""}),
    );
    assert!(
        refusal.as_str().unwrap().contains("HttpRequestDenied"),
        "{refusal}"
    );
    assert_eq!(server.connections.load(Ordering::SeqCst), 0);
}

// HOST-F-69 (part): the 0.2.0 WASI HTTP client never follows a redirect, even when the
// location is another routed test host.
#[test]
fn ac1_v2_wasi_http_refuses_307_without_following_location() {
    let mut rig = Rig::new(Some(ConsentAnswer::Granted));
    let plan = rig
        .host()
        .plan(vec![watane_host::Source::Folder(fixture("accounts-v2"))])
        .unwrap();
    rig.rt
        .block_on(rig.host().install(plan, watane_host::Requester::App))
        .unwrap();
    let source = rig.serve("api.openai.com", |mut conn| async move {
        conn.head(
            "307 Temporary Redirect",
            &[
                ("location", "https://second.test/target"),
                ("content-length", "0"),
            ],
        )
        .await;
        conn.finish().await;
    });
    let target = rig.serve("second.test", |mut conn| async move {
        conn.head("200 OK", &[("content-length", "2")]).await;
        conn.write(b"ok").await;
        conn.finish().await;
    });
    let result = rig.call(
        Caller::Page,
        "accounts-v2",
        "api.direct",
        json!({"url":"https://api.openai.com/x", "method":"GET", "body":""}),
    );
    assert!(
        result.as_str().unwrap().contains("HttpRequestDenied"),
        "{result}"
    );
    assert_eq!(source.connections.load(Ordering::SeqCst), 1);
    assert_eq!(target.connections.load(Ordering::SeqCst), 0);
}

// ---- the app: accounts and consent ---------------------------------------------------------

/// The fake `AccountSource`: `tok-1`, `tok-2`, ..., one per call.
#[derive(Default)]
struct Tokens {
    calls: AtomicUsize,
    program: Mutex<Option<PathBuf>>,
    judge: Mutex<Option<(String, JudgeAccount)>>,
    judge_after_read: Mutex<Option<JudgeAccount>>,
    changed_on_judge: Mutex<Option<std::sync::Weak<Host>>>,
}
impl AccountSource for Tokens {
    fn openai_token(&self) -> Pin<Box<dyn Future<Output = Result<String, AccountError>> + Send>> {
        let n = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        let answer = Ok(format!("tok-{n}"));
        Box::pin(async move { answer })
    }
    fn judge(&self, provider: &str) -> Result<JudgeAccount, AccountError> {
        if let Some(host) = self
            .changed_on_judge
            .lock()
            .unwrap()
            .take()
            .and_then(|host| host.upgrade())
        {
            host.account_changed(&Account::Judge {
                provider: provider.to_owned(),
            });
        }
        let mut entry = self.judge.lock().unwrap();
        let (_, account) = entry
            .as_mut()
            .filter(|(stored_provider, _)| stored_provider == provider)
            .ok_or(AccountError::NoAccount)?;
        if let Some(replacement) = self.judge_after_read.lock().unwrap().take() {
            return Ok(std::mem::replace(account, replacement));
        }
        Ok(JudgeAccount {
            key: account.key.clone(),
            origin: account.origin.clone(),
        })
    }
    fn claude_binary(&self) -> Result<PathBuf, AccountError> {
        self.program
            .lock()
            .unwrap()
            .clone()
            .ok_or(AccountError::NoAccount)
    }
}
type Held = tokio::sync::oneshot::Sender<ConsentAnswer>;
struct App {
    /// `accounts()`: none for a home with an app that has no accounts.
    tokens: Mutex<Option<Arc<Tokens>>>,
    /// `Some`: every question is answered at once. `None`: the test answers.
    auto: Mutex<Option<ConsentAnswer>>,
    asked: Mutex<Vec<ConsentRequest>>,
    held: Mutex<Vec<Option<Held>>>,
    install_withhold: Mutex<Vec<(watane_host::LocalName, Grant)>>,
}
struct Asking(Arc<App>);
impl Confirm for Asking {
    fn install(
        &self,
        request: watane_host::InstallRequest,
    ) -> Pin<Box<dyn Future<Output = watane_host::Answer> + Send>> {
        let digest = request.digest;
        let withhold = self.0.install_withhold.lock().unwrap().clone();
        Box::pin(async move { watane_host::Answer::Approve { digest, withhold } })
    }
    fn accounts(&self) -> Option<Arc<dyn AccountSource>> {
        let tokens = self.0.tokens.lock().unwrap().clone()?;
        Some(tokens)
    }
    fn consent(
        &self,
        request: ConsentRequest,
    ) -> Pin<Box<dyn Future<Output = ConsentAnswer> + Send>> {
        if let Some(answer) = *self.0.auto.lock().unwrap() {
            self.0.asked.lock().unwrap().push(request);
            return Box::pin(async move { answer });
        }
        let (tx, rx) = tokio::sync::oneshot::channel();
        // `held` before `asked`: a test that sees a question may answer it at once (S118).
        self.0.held.lock().unwrap().push(Some(tx));
        self.0.asked.lock().unwrap().push(request);
        Box::pin(async move { rx.await.unwrap_or(ConsentAnswer::Refused) })
    }
}

// ---- the rig -------------------------------------------------------------------------------

struct Rig {
    _dir: TempDir,
    host: Option<Arc<Host>>,
    app: Arc<App>,
    tokens: Arc<Tokens>,
    /// Kept alive for the host's async work.
    rt: tokio::runtime::Runtime,
    servers: Vec<(String, Server)>,
}
fn grant(host: &str) -> Grant {
    Grant::Http {
        host: host.parse().unwrap(),
    }
}
impl Rig {
    /// A home with an app that has accounts. `auto` answers every consent question at once.
    fn new(auto: Option<ConsentAnswer>) -> Self {
        let tokens = Arc::new(Tokens::default());
        let app = Arc::new(App {
            tokens: Mutex::new(Some(Arc::clone(&tokens))),
            auto: Mutex::new(auto),
            asked: Mutex::default(),
            held: Mutex::default(),
            install_withhold: Mutex::default(),
        });
        let dir = tempfile::tempdir().unwrap();
        let confirm: Arc<dyn Confirm> = Arc::new(Asking(Arc::clone(&app)));
        let host = Host::open(
            dir.path(),
            Mode::Home { app: Some(confirm) },
            Limits::default(),
        )
        .unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        Self {
            _dir: dir,
            host: Some(host),
            app,
            tokens,
            rt,
            servers: vec![],
        }
    }
    fn host(&self) -> &Arc<Host> {
        self.host.as_ref().unwrap()
    }
    /// Starts a server for `name` and routes the name to it (19.9).
    fn serve<F, Fut>(&mut self, name: &str, handler: F) -> Arc<Stats>
    where
        F: Fn(Conn) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = ()> + Send + 'static,
    {
        let server = Server::start(handler);
        let stats = Arc::clone(&server.stats);
        self.servers.push((name.to_owned(), server));
        self.host().set_test_net(TestNet {
            routes: self
                .servers
                .iter()
                .map(|(n, s)| (n.clone(), s.addr))
                .collect(),
            root_pem: pki().root_pem.clone(),
        });
        stats
    }
    /// Allow one local TLS fixture socket only for the broad-grant test path.
    fn allow_broad_test_server(&self, name: &str) {
        let server = self.servers.iter().find(|(n, _)| n == name).unwrap();
        let mut routes: Vec<_> = self
            .servers
            .iter()
            .map(|(n, s)| (n.clone(), s.addr))
            .collect();
        routes.push(("*broad-test-socket".into(), server.1.addr));
        self.host().set_test_net(TestNet {
            routes,
            root_pem: pki().root_pem.clone(),
        });
    }
    fn call(&self, caller: Caller, target: &str, function: &str, args: Value) -> Value {
        call_as(self.host(), caller, target, function, args).unwrap()
    }
    fn wait_asked(&self, n: usize) {
        wait("a question", Duration::from_secs(20), || {
            self.app.asked.lock().unwrap().len() >= n
        });
    }
    fn answer(&self, i: usize, answer: ConsentAnswer) {
        let tx = self.app.held.lock().unwrap()[i].take().unwrap();
        let _ = tx.send(answer);
    }
}

// Current 0.2.0 accounts and WASI HTTP checks above; the retired 0.1.0
// https-stream and string-handle tests are removed in S574.

fn enter_judge(rig: &Rig, identity: &str, origin: &str) {
    *rig.tokens.judge.lock().unwrap() = Some((
        identity.into(),
        JudgeAccount {
            key: "test-judge-key".into(),
            origin: origin.into(),
        },
    ));
}

#[test]
#[ignore = "slow: S457 TLS server and full host lifecycle"]
fn adv_s449_revoked_http_grant_cancels_pending_account_request() {
    let mut rig = Rig::new(None);
    let plan = rig
        .host()
        .plan(vec![watane_host::Source::Folder(fixture("accounts-v2"))])
        .unwrap();
    rig.rt
        .block_on(rig.host().install(plan, watane_host::Requester::App))
        .unwrap();
    let server = rig.serve("api.openai.com", |mut conn| async move {
        conn.head("200 OK", &[("content-length", "2")]).await;
        conn.write(b"ok").await;
        conn.finish().await;
    });
    let host = Arc::clone(rig.host());
    let request = std::thread::spawn(move || {
        call_as(
            &host,
            Caller::Page,
            "accounts-v2",
            "api.send",
            json!({"account":"openai", "url":"https://api.openai.com/v1/responses",
                "method":"POST", "body":""}),
        )
        .unwrap()
    });
    rig.wait_asked(1);
    rig.host()
        .revoke(&local("accounts-v2"), &grant("api.openai.com"))
        .unwrap();
    rig.answer(0, ConsentAnswer::Granted);
    assert_eq!(request.join().unwrap(), json!("Error::Gone"));
    assert_eq!(
        server.requests().len(),
        0,
        "the request left with the token after its Http grant was revoked"
    );
}
fn regress_s525_rig(gateway: &str, client: &str) -> Rig {
    let rig = Rig::new(Some(ConsentAnswer::Granted));
    let plan = rig
        .host()
        .plan(vec![
            watane_host::Source::Folder(fixture(gateway)),
            watane_host::Source::Folder(fixture(client)),
        ])
        .unwrap();
    rig.rt
        .block_on(rig.host().install(plan, watane_host::Requester::App))
        .unwrap();
    rig
}

/// `api.run` of `client` on its own thread, bounded at 30 s; `None` is a hang.
fn regress_s525_run(
    host: &Arc<Host>,
    client: &'static str,
) -> std::thread::JoinHandle<Option<Result<Value, String>>> {
    let calling = Arc::clone(host);
    std::thread::spawn(move || {
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            tokio::time::timeout(
                Duration::from_secs(30),
                calling.call_async(Caller::Page, local(client), "api.run".into(), json!(null)),
            )
            .await
            .ok()
            .map(|r| r.map_err(|e| e.to_string()))
        })
    })
}

fn regress_s525_disable(host: &Arc<Host>, name: &'static str) {
    let disabling = Arc::clone(host);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || tx.send(disabling.disable(&local(name)).map_err(|e| e.to_string())));
    rx.recv_timeout(Duration::from_secs(30))
        .expect("disable hung")
        .unwrap();
}

#[test]
#[ignore = "slow: regress S525 gateway store stops while it pumps a response body"]
fn regress_s525_stopping_gateway_that_pumps_its_own_body_gives_client_an_error() {
    let rig = regress_s525_rig("regress-s525-stall-gateway", "s525-client");
    let call = regress_s525_run(rig.host(), "s525-client");
    std::thread::sleep(Duration::from_secs(3));
    if call.is_finished() {
        panic!("setup: client already ended: {:?}", call.join().unwrap());
    }
    regress_s525_disable(rig.host(), "s525-gateway");
    let result = call
        .join()
        .unwrap()
        .expect("client hung reading the body of a stopped gateway");
    assert_eq!(
        result.unwrap(),
        json!("response:ErrorCode::ConnectionTerminated")
    );
}

#[test]
#[ignore = "slow: regress S525 client store stops while the gateway sends its request body"]
fn regress_s525_stopping_client_while_gateway_sends_its_body_ends_the_upload() {
    let mut rig = regress_s525_rig("s525-gateway", "regress-s525-slow-client");
    // A raw upstream: reads until the client side ends, then reports what came.
    let rt = tokio::runtime::Runtime::new().unwrap();
    let listener = rt
        .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let (head_tx, head_rx) = std::sync::mpsc::channel();
    let (end_tx, end_rx) = std::sync::mpsc::channel::<(Vec<u8>, String)>();
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::clone(&pki().config));
    rt.spawn(async move {
        let (tcp, _) = listener.accept().await.unwrap();
        let mut tls = acceptor.accept(tcp).await.unwrap();
        let mut seen = Vec::new();
        let mut told = false;
        let how = loop {
            let mut chunk = [0_u8; 16384];
            match tls.read(&mut chunk).await {
                Ok(0) => break "eof".to_owned(),
                Ok(n) => seen.extend_from_slice(&chunk[..n]),
                Err(e) => break format!("error: {e}"),
            }
            if !told && seen.len() > 8192 {
                told = true;
                head_tx.send(()).unwrap();
            }
            if seen.ends_with(b"0\r\n\r\n") {
                break "complete chunked body".to_owned();
            }
        };
        end_tx.send((seen, how)).unwrap();
    });
    rig.host().set_test_net(TestNet {
        routes: vec![("api.openai.com".into(), addr)],
        root_pem: pki().root_pem.clone(),
    });
    rig.servers.clear();
    let call = regress_s525_run(rig.host(), "s525-client");
    if head_rx.recv_timeout(Duration::from_secs(30)).is_err() {
        panic!(
            "setup: no body reached upstream; client: {:?}",
            call.join().unwrap()
        );
    }
    std::thread::sleep(Duration::from_secs(2));
    if let Ok((seen, how)) = end_rx.try_recv() {
        panic!(
            "setup: upload ended before the stop: {how}, {} bytes",
            seen.len()
        );
    }
    regress_s525_disable(rig.host(), "s525-client");
    let (seen, how) = end_rx
        .recv_timeout(Duration::from_secs(20))
        .expect("the gateway's upload hung after the client stopped");
    let head_end = seen.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    let text = format!(
        "{} body bytes on the wire after the head, ending {:?}",
        seen.len() - head_end,
        String::from_utf8_lossy(&seen[seen.len().saturating_sub(12)..])
    );
    assert_ne!(
        how, "complete chunked body",
        "a stopped client's body must not reach upstream as complete: {text}"
    );
    let _ = call.join();
}
