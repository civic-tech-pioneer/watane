#![allow(clippy::unwrap_used, reason = "tests may panic")]

use super::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
// HOST-F-10 (part): checks that a `caller` field of the body is refused with 400 and never used; not the values `page`, `agent:<handle>` or `mod:<local name>`, which siblings check.
// HOST-F-12 (part): checks that each Origin other than the mod's is refused with 403; not that only an export of that mod is called, which a sibling checks.
async fn ac3_call_refuses_wrong_method_origin_type_and_body_host_f_10_host_f_12() {
    let home = tempfile::tempdir().unwrap();
    let preview = Preview::start(home.path());
    installed(preview.install(&fixture("counter")).await);
    installed(preview.install(&fixture("hello")).await);
    let origin = format!("http://counter.localhost:{}", preview.ready.port);
    let url = format!("{origin}/call");
    let client = preview.client("counter.localhost", "127.0.0.1");
    let response = client.get(&url).send().await.unwrap();
    assert_eq!(
        response
            .headers()
            .get("allow")
            .and_then(|v| v.to_str().ok()),
        Some("POST")
    );
    call_error(response, 405, "bad_request").await;
    for wrong_origin in [
        None,
        Some(format!("http://hello.localhost:{}", preview.ready.port)),
        Some(format!("http://localhost:{}", preview.ready.port)),
        Some(format!("{origin}/")),
        Some(origin.replace("http:", "https:")),
        Some("null".into()),
        Some(format!("{origin}.evil.example")),
    ] {
        let mut request = client.post(&url).json(&json!({"fn":"api.add","args":null}));
        if let Some(wrong_origin) = wrong_origin {
            request = request.header("Origin", wrong_origin);
        }
        call_error(request.send().await.unwrap(), 403, "forbidden").await;
    }
    for content_type in [None, Some("text/plain")] {
        let mut request = client
            .post(&url)
            .header("Origin", &origin)
            .body(r#"{"fn":"api.add","args":null}"#);
        if let Some(content_type) = content_type {
            request = request.header("Content-Type", content_type);
        }
        call_error(request.send().await.unwrap(), 415, "bad_request").await;
    }
    let response = client
        .post(&url)
        .header("Origin", &origin)
        .header(
            "Origin",
            format!("http://hello.localhost:{}", preview.ready.port),
        )
        .json(&json!({"fn":"api.add","args":null}))
        .send()
        .await
        .unwrap();
    call_error(response, 403, "forbidden").await;
    for body in [
        r#"{"fn":"api.add","args":null,"caller":"agent:evil"}"#,
        r#"{"fn":42,"args":null}"#,
        r#"{"fn":"api.add","args":42}"#,
        r#"{"fn":"api.add","args":true}"#,
        r#"{"fn":"api.add","args":"bad"}"#,
        r#"{"fn":"api.add"}"#,
        r#"{"args":null}"#,
        "broken",
        "[]",
        "null",
        r#"["api.add",null]"#,
    ] {
        let response = client
            .post(&url)
            .header("Origin", &origin)
            .header("Content-Type", "application/json")
            .body(body)
            .send()
            .await
            .unwrap();
        call_error(response, 400, "bad_request").await;
    }
    // Refused requests must not run the function or change its state.
    let response = client
        .post(&url)
        .header("Origin", &origin)
        .header("Content-Type", "application/json; charset=utf-8")
        .body(r#"{"fn":"api.get","args":null}"#)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    no_cors(response.headers());
    pages::headers(&response);
    assert_eq!(response.json::<Value>().await.unwrap(), json!({"value":0}));
}

use std::io::{ErrorKind, Write};
use std::net::TcpStream;

fn no_cors(headers: &reqwest::header::HeaderMap) {
    assert!(!headers.contains_key("access-control-allow-origin"));
}

fn installed(response: reqwest::Response) {
    no_cors(response.headers());
    assert_eq!(response.status(), 200);
}

async fn call_error(response: reqwest::Response, status: u16, code: &str) {
    no_cors(response.headers());
    pages::call_error(response, status, code).await;
}

fn setup() -> (TempDir, Preview) {
    let home = tempfile::tempdir().unwrap();
    let counter = fixture("counter");
    let hello = fixture("hello");
    let preview = Preview::start_with(
        home.path(),
        &[
            "--install".as_ref(),
            counter.as_os_str(),
            "--install".as_ref(),
            hello.as_os_str(),
        ],
    );
    (home, preview)
}

struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Reply {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    fn plain(&self, status: u16, body: &str) {
        assert_eq!(self.status, status);
        assert_eq!(
            self.header("content-type"),
            Some("text/plain; charset=utf-8")
        );
        assert_eq!(self.body, body.as_bytes());
    }

    fn error(&self, status: u16, code: &str) {
        assert_eq!(self.status, status);
        assert_eq!(self.header("content-type"), Some("application/json"));
        let body: Value = serde_json::from_slice(&self.body).unwrap();
        assert_eq!(body["error"]["code"], code);
    }
}

// HTTP/1.1 bytes bypass URL and header normalization. Connection: close gives
// a bounded response; SSE uses reqwest separately so its body stays open.
fn raw(preview: &Preview, ip: &str, request: &[u8]) -> Option<Reply> {
    let mut stream = TcpStream::connect((ip, preview.ready.port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    if let Err(error) = stream.write_all(request) {
        assert!(
            matches!(
                error.kind(),
                std::io::ErrorKind::BrokenPipe | std::io::ErrorKind::ConnectionReset
            ),
            "{error}"
        );
    }
    let mut bytes = Vec::new();
    if let Err(error) = stream.read_to_end(&mut bytes) {
        assert!(
            matches!(
                error.kind(),
                std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::ConnectionAborted
            ),
            "{error}"
        );
    }
    if bytes.is_empty() {
        return None;
    }
    let end = bytes
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .unwrap_or_else(|| {
            panic!(
                "reply cut short (reset?): {:?}",
                String::from_utf8_lossy(&bytes)
            )
        });
    let head = std::str::from_utf8(&bytes[..end]).unwrap();
    let mut lines = head.split("\r\n");
    let status = lines
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    let headers: Vec<_> = lines
        .map(|line| {
            let (name, value) = line.split_once(':').unwrap();
            (name.to_ascii_lowercase(), value.trim().to_owned())
        })
        .collect();
    assert!(
        !headers
            .iter()
            .any(|(key, _)| key == "access-control-allow-origin"),
        "{head}"
    );
    let mut body = bytes[end + 4..].to_vec();
    if headers
        .iter()
        .any(|(key, value)| key == "transfer-encoding" && value == "chunked")
    {
        let mut input = body.as_slice();
        let mut decoded = Vec::new();
        loop {
            let end = input.windows(2).position(|w| w == b"\r\n").unwrap();
            let size =
                usize::from_str_radix(std::str::from_utf8(&input[..end]).unwrap(), 16).unwrap();
            if size == 0 {
                break;
            }
            input = &input[end + 2..];
            decoded.extend_from_slice(&input[..size]);
            input = &input[size + 2..];
        }
        body = decoded;
    }
    Some(Reply {
        status,
        headers,
        body,
    })
}

fn request(
    preview: &Preview,
    method: &str,
    host: &str,
    path: &str,
    extra: &str,
    body: &str,
) -> Reply {
    raw(preview, "127.0.0.1", format!(
        "{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n{extra}Content-Length: {}\r\n\r\n{body}", body.len()
    ).as_bytes()).expect("response")
}

fn origin(preview: &Preview, local: &str) -> String {
    format!("http://{local}.localhost:{}", preview.ready.port)
}

fn counter_call(preview: &Preview, function: &str, value: u32) {
    let reply = request(
        preview,
        "POST",
        &format!("counter.localhost:{}", preview.ready.port),
        "/call",
        &format!(
            "Origin: {}\r\nContent-Type: application/json\r\n",
            origin(preview, "counter")
        ),
        &format!(r#"{{"fn":"{function}","args":null}}"#),
    );
    assert_eq!(reply.status, 200);
    assert_eq!(
        serde_json::from_slice::<Value>(&reply.body).unwrap(),
        json!({"value":value})
    );
}

#[test]
#[ignore = "slow: S457 real watane subprocess and HTTP lifecycle"]
fn ac1_host_is_exact_on_both_loopbacks_and_unknown_mod_is_missing() {
    let (_home, preview) = setup();
    let port = preview.ready.port;
    for ip in ["127.0.0.1"]
        .into_iter()
        .chain(super::has_v6().then_some("::1"))
    {
        for host in [
            format!("Host: COUNTER.localhost:{port}\r\n"),
            "Host: counter.localhost\r\n".into(),
            format!("Host: counter.localhost.:{port}\r\n"),
            format!("Host: counter.localhost:{port}.evil\r\n"),
            format!("Host: evil.example:{port}\r\n"),
            format!("Host: counter.localhost:{port}\r\nHost: hello.localhost:{port}\r\n"),
            String::new(),
        ] {
            let reply = raw(
                &preview,
                ip,
                format!("GET / HTTP/1.1\r\n{host}Connection: close\r\n\r\n").as_bytes(),
            )
            .unwrap();
            reply.plain(421, "unknown host");
        }
        for path in ["/", "/call", "/events"] {
            raw(&preview, ip, format!("GET {path} HTTP/1.1\r\nHost: ghost.localhost:{port}\r\nConnection: close\r\n\r\n").as_bytes()).unwrap().plain(404, "not found");
        }
    }
}

#[test]
#[ignore = "slow: S457 real watane subprocess and HTTP lifecycle"]
fn ac2_cross_mod_calls_are_forbidden_and_leave_counter_unchanged() {
    let (_home, preview) = setup();
    for (target, source) in [("counter", "hello"), ("hello", "counter")] {
        request(
            &preview,
            "POST",
            &format!("{target}.localhost:{}", preview.ready.port),
            "/call",
            &format!(
                "Origin: {}\r\nContent-Type: application/json\r\n",
                origin(&preview, source)
            ),
            r#"{"fn":"api.add","args":null}"#,
        )
        .error(403, "forbidden");
        counter_call(&preview, "api.get", 0);
    }
}

#[test]
#[ignore = "slow: S457 real watane subprocess and HTTP lifecycle"]
fn ac3_preflight_refuses_post_without_cors_headers() {
    let (_home, preview) = setup();
    let reply = request(
        &preview,
        "OPTIONS",
        &format!("counter.localhost:{}", preview.ready.port),
        "/call",
        &format!(
            "Origin: {}\r\nAccess-Control-Request-Method: POST\r\n",
            origin(&preview, "hello")
        ),
        "",
    );
    reply.error(405, "bad_request");
    assert_eq!(reply.header("allow"), Some("POST"));
    assert!(
        !reply
            .headers
            .iter()
            .any(|(key, _)| key.starts_with("access-control-allow-"))
    );
}

#[test]
fn ac4_chunked_and_declared_oversized_bodies_never_change_state() {
    let (_home, preview) = setup();
    let prefix = format!(
        "POST /call HTTP/1.1\r\nHost: counter.localhost:{}\r\nOrigin: {}\r\nContent-Type: application/json\r\n",
        preview.ready.port,
        origin(&preview, "counter")
    );
    let mut chunked = format!("{prefix}Transfer-Encoding: chunked\r\n\r\n").into_bytes();
    // Cross the 1 MiB limit by one byte. Sending another MiB races the
    // server's close on Windows and can discard the 413 before it is read.
    let mut body = br#"{"fn":"api.add","args":null}"#.to_vec();
    body.resize((1 << 20) + 1, b' ');
    for chunk in body.chunks(16 << 10) {
        chunked.extend_from_slice(format!("{:x}\r\n", chunk.len()).as_bytes());
        chunked.extend_from_slice(chunk);
        chunked.extend_from_slice(b"\r\n");
    }
    chunked.extend_from_slice(b"0\r\n\r\n");
    let reply = raw(&preview, "127.0.0.1", &chunked).expect("413 response");
    assert_eq!(reply.header("connection"), Some("close"));
    reply.error(413, "bad_request");
    counter_call(&preview, "api.get", 0);
    // Leave the request's write side open without sending any body bytes.
    // The response must close the connection even though the client did not ask for it.
    let headers_only = format!("{prefix}Content-Length: 1048577\r\n\r\n");
    let reply = raw(&preview, "127.0.0.1", headers_only.as_bytes()).expect("prompt 413 response");
    assert_eq!(reply.header("connection"), Some("close"));
    reply.error(413, "bad_request");
    counter_call(&preview, "api.get", 0);
}

// A POST to `path` with a chunked body of `size` bytes and no `Connection:
// close` from the client.
fn chunked_oversize(port: u16, path: &str, extra: &str, size: usize) -> Vec<u8> {
    let mut bytes = format!(
        "POST {path} HTTP/1.1\r\nHost: localhost:{port}\r\n{extra}Content-Type: application/json\r\nTransfer-Encoding: chunked\r\n\r\n"
    )
    .into_bytes();
    for chunk in vec![b' '; size].chunks(16 << 10) {
        bytes.extend_from_slice(format!("{:x}\r\n", chunk.len()).as_bytes());
        bytes.extend_from_slice(chunk);
        bytes.extend_from_slice(b"\r\n");
    }
    bytes.extend_from_slice(b"0\r\n\r\n");
    bytes
}

// The oversize request alone, nothing after it: the host must answer 413 with
// `connection: close`. host TECHNICAL 8.1 allows a reset before the 413
// reaches a client still writing; cross the limit by only one byte here.
fn assert_chunked_oversize_gets_413_close(preview: &Preview, path: &str, extra: &str, size: usize) {
    let request = chunked_oversize(preview.ready.port, path, extra, size);
    let reply = raw(preview, "127.0.0.1", &request).expect("a 413 response");
    reply.error(413, "bad_request");
    assert_eq!(reply.header("connection"), Some("close"));
}

// The oversize request, then a second one on the same connection. The write
// either completes, the trailing request included, or is reset by the host
// closing after its 413 (macOS does this while the trailing bytes are still
// going out); any other write error panics. The host must then close the
// connection (EOF or reset, not a read timeout) without a second response. It
// may send nothing at all: the 413 itself is checked alone above.
fn assert_pipelined_request_not_served(preview: &Preview, path: &str, extra: &str, size: usize) {
    let port = preview.ready.port;
    let mut bytes = chunked_oversize(port, path, extra, size);
    bytes.extend_from_slice(
        format!("GET /api/status HTTP/1.1\r\nHost: localhost:{port}\r\n\r\n").as_bytes(),
    );
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    match stream.write_all(&bytes) {
        Ok(()) => {}
        // A reset (EPIPE is how a later write reports one; Windows may say
        // aborted) means the host closed after its 413; it can serve nothing
        // more on this connection.
        Err(e)
            if matches!(
                e.kind(),
                ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted | ErrorKind::BrokenPipe
            ) => {}
        Err(e) => panic!("the pipelined request could not be written: {e}"),
    }
    let mut reply = Vec::new();
    let mut buf = [0u8; 16 << 10];
    loop {
        match stream.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => reply.extend_from_slice(&buf[..n]),
            // Windows reports the host's reset after its 413 as aborted (10053).
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted
                ) =>
            {
                break;
            }
            Err(e) => panic!("the host did not close the connection: {e} after {reply:?}"),
        }
    }
    let reply = String::from_utf8_lossy(&reply);
    assert!(reply.matches("HTTP/1.1 ").count() <= 1, "{reply:?}");
}

#[test]
fn ac1_chunked_oversize_api_body_gets_413_close_and_pipelined_request_is_not_served() {
    let (_home, preview) = setup();
    assert_chunked_oversize_gets_413_close(&preview, "/api/plan", "", (64 << 10) + 1);
    assert_pipelined_request_not_served(&preview, "/api/plan", "", 128 << 10);
    counter_call(&preview, "api.get", 0);
}

#[test]
fn ac2_chunked_oversize_mcp_body_gets_413_close_and_pipelined_request_is_not_served() {
    let (_home, preview) = setup();
    let extra = format!(
        "Authorization: Bearer {}\r\n",
        preview.ready.token.as_ref().unwrap()
    );
    assert_chunked_oversize_gets_413_close(&preview, "/mcp/preview", &extra, (1 << 20) + 1);
    assert_pipelined_request_not_served(&preview, "/mcp/preview", &extra, 2 << 20);
}

#[test]
#[ignore = "slow: S457 real watane subprocess and HTTP lifecycle"]
fn ac5_mod_and_api_routes_do_not_cross_origins() {
    let (home, preview) = setup();
    let catalog = fs::read(crate::active_catalog(home.path())).unwrap();
    let host = format!("counter.localhost:{}", preview.ready.port);
    for (method, path, headers, body) in [
        ("GET", "/api/status", String::new(), String::new()),
        (
            "POST",
            "/api/install",
            "Content-Type: application/json\r\n".into(),
            json!({"folders":[fixture("echo")]}).to_string(),
        ),
        (
            "POST",
            "/mcp/preview",
            format!(
                "Authorization: Bearer {}\r\nContent-Type: application/json\r\n",
                preview.ready.token.as_ref().unwrap()
            ),
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#.into(),
        ),
    ] {
        request(&preview, method, &host, path, &headers, &body).plain(404, "not found");
    }
    assert_eq!(
        fs::read(crate::active_catalog(home.path())).unwrap(),
        catalog
    );
    assert!(!crate::active_mods(home.path()).join("echo").exists());
    let api = format!("localhost:{}", preview.ready.port);
    for (method, path) in [("POST", "/call"), ("GET", "/events")] {
        request(
            &preview,
            method,
            &api,
            path,
            "Content-Type: application/json\r\n",
            r#"{"fn":"api.add","args":null}"#,
        )
        .error(404, "not_found");
    }
    counter_call(&preview, "api.get", 0);
}

#[test]
// HOST-F-11 (part): checks that the origin of `counter` serves its own page at `/`, not the page of `hello`, and answers 404 to raw paths toward other files; not the content policy, which a sibling checks.
fn ac6_raw_paths_cannot_escape_counter_page_host_f_11() {
    let (_home, preview) = setup();
    let host = format!("counter.localhost:{}", preview.ready.port);
    for path in [
        "/..%2fmods/hello/ui/index.html",
        "/%2e%2e%2f%2e%2e%2fhome.json",
        "/%5c..%5cinstalled.json",
        "/./index.html",
        "/index.html%00",
        "/%2fetc/passwd",
        "//etc/passwd",
        "/.%2e/lock",
    ] {
        request(&preview, "GET", &host, path, "", "").plain(404, "not found");
    }
    let reply = request(&preview, "GET", &host, "/", "", "");
    assert_eq!(reply.status, 200);
    assert_eq!(
        reply.body,
        fs::read(fixture("counter").join("ui/index.html")).unwrap()
    );
    assert_ne!(
        reply.body,
        fs::read(fixture("hello").join("ui/index.html")).unwrap()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ac7_events_refuse_foreign_origins_and_do_not_leak_changes() {
    let (_home, preview) = setup();
    let counter = format!("counter.localhost:{}", preview.ready.port);
    for supplied in [origin(&preview, "hello"), "null".into()] {
        request(
            &preview,
            "GET",
            &counter,
            "/events",
            &format!("Origin: {supplied}\r\n"),
            "",
        )
        .error(403, "forbidden");
    }
    let hello = origin(&preview, "hello");
    let mut stream = preview
        .client("hello.localhost", "127.0.0.1")
        .get(format!("{hello}/events"))
        .header("Origin", &hello)
        .send()
        .await
        .unwrap();
    assert_eq!(stream.status(), 200);
    no_cors(stream.headers());
    assert_eq!(stream.headers()["content-type"], "text/event-stream");
    // Step 11 (8.4): the first message of a connection carries its id.
    let first = stream.chunk().await.unwrap().unwrap();
    assert!(
        String::from_utf8_lossy(&first).starts_with("data: {\"type\":\"connection\",\"id\":\""),
        "{first:?}"
    );
    counter_call(&preview, "api.add", 1);
    tokio::time::timeout(Duration::from_millis(500), stream.chunk())
        .await
        .unwrap_err();
}

#[test]
// HOST-F-16 (part): checks the local API; not MCP, which a sibling checks.
fn ac8_api_refuses_every_origin_before_any_route_runs_host_f_16() {
    let (home, preview) = setup();
    let catalog = fs::read(crate::active_catalog(home.path())).unwrap();
    for host in [
        format!("localhost:{}", preview.ready.port),
        format!("127.0.0.1:{}", preview.ready.port),
        format!("[::1]:{}", preview.ready.port),
    ] {
        for supplied in [
            origin(&preview, "counter"),
            origin(&preview, "hello"),
            format!("http://{host}"),
            "https://evil.example".into(),
            "null".into(),
            String::new(),
        ] {
            for (method, path, body) in [
                ("GET", "/api/status", String::new()),
                (
                    "POST",
                    "/api/install",
                    json!({"folders":[fixture("echo")]}).to_string(),
                ),
                ("GET", "/api/mods", String::new()),
                (
                    "POST",
                    "/api/plan",
                    json!({"folders":[fixture("echo")]}).to_string(),
                ),
                ("GET", "/api/missing", String::new()),
            ] {
                request(
                    &preview,
                    method,
                    &host,
                    path,
                    &format!("Origin: {supplied}\r\nContent-Type: application/json\r\n"),
                    &body,
                )
                .error(403, "forbidden");
            }
        }
    }
    assert_eq!(
        fs::read(crate::active_catalog(home.path())).unwrap(),
        catalog
    );
    counter_call(&preview, "api.get", 0);
}

#[test]
#[ignore = "slow: S457 real watane subprocess and HTTP lifecycle"]
fn ac3_preview_token_cannot_authorize_another_toolset() {
    let (_home, preview) = setup();
    request(
        &preview,
        "POST",
        &format!("localhost:{}", preview.ready.port),
        "/mcp/other",
        &format!(
            "Authorization: Bearer {}\r\nContent-Type: application/json\r\n",
            preview.ready.token.as_ref().unwrap()
        ),
        r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
    )
    .error(403, "forbidden");
}

struct PageStream {
    response: reqwest::Response,
    buffered: Vec<u8>,
}

impl PageStream {
    async fn open(preview: &Preview) -> Self {
        let response = preview
            .stream_client("counter.localhost", "127.0.0.1")
            .get(format!("{}/events", origin(preview, "counter")))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        no_cors(response.headers());
        pages::headers(&response);
        let mut stream = Self {
            response,
            buffered: Vec::new(),
        };
        // Step 11 (8.4): the first message of a connection carries its id.
        let first = tokio::time::timeout(Duration::from_secs(3), stream.frame())
            .await
            .unwrap();
        assert!(
            first.starts_with("data: {\"type\":\"connection\",\"id\":\""),
            "{first:?}"
        );
        stream
    }

    async fn frame(&mut self) -> String {
        loop {
            if let Some(end) = self.buffered.windows(2).position(|w| w == b"\n\n") {
                let frame = String::from_utf8(self.buffered.drain(..end + 2).collect()).unwrap();
                if !frame.starts_with(':') {
                    return frame;
                }
                continue;
            }
            self.buffered
                .extend(self.response.chunk().await.unwrap().expect("stream ended"));
        }
    }

    async fn expect(&mut self, frame: &str) {
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(3), self.frame())
                .await
                .unwrap(),
            frame
        );
    }

    async fn quiet(&mut self) {
        tokio::time::timeout(Duration::from_millis(500), self.frame())
            .await
            .unwrap_err();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
// HOST-F-13
async fn ac7_s12_s13_program_serves_policy_and_changed_quiet_reload_events_host_f_13() {
    let (_home, preview) = setup();
    let response = preview
        .client("counter.localhost", "127.0.0.1")
        .get(format!("{}/", origin(&preview, "counter")))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    no_cors(response.headers());
    pages::headers(&response); // Includes the byte-for-byte CSP of S12.
    assert_eq!(
        response.bytes().await.unwrap().as_ref(),
        fs::read(fixture("counter").join("ui/index.html")).unwrap()
    );
    let mut stream = PageStream::open(&preview).await;
    counter_call(&preview, "api.add", 1);
    let frame = tokio::time::timeout(Duration::from_secs(3), stream.frame())
        .await
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(frame.strip_prefix("data: ").unwrap().trim_end()).unwrap(),
        json!({"type":"event","from":"counter","interface":"mods:counter/changes@0.1.0","function":"counted","args":{"count":1}})
    );
    stream.expect("data: {\"type\":\"changed\"}\n\n").await;
    counter_call(&preview, "api.get", 1);
    stream.quiet().await;
    let folder = tempfile::tempdir().unwrap();
    for file in [
        "mod.toml",
        "logic.wasm",
        "wit/world.wit",
        "wit/deps/watane-host/host.wit",
        "ui/index.html",
        "ui/app.js",
    ] {
        let dest = folder.path().join(file);
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::copy(fixture("counter").join(file), dest).unwrap();
    }
    fs::write(folder.path().join("ui/index.html"), "<p>S9 update</p>\n").unwrap();
    installed(preview.install(folder.path()).await);
    stream.expect("data: {\"type\":\"reload\"}\n\n").await;
    counter_call(&preview, "api.get", 1);
}

#[test]
fn ac9_test_plan_marks_subscription_and_revoke_as_tested() {
    let spec =
        fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("TECHNICAL.md")).unwrap();
    let row = spec
        .lines()
        .find(|line| line.starts_with("| `tests/it/program/hostile.rs` |"))
        .unwrap();
    assert!(row.contains("`/call` with a subscription function → 404 (`ac12_s11_page_cannot_call_a_subscription_function_host_f_12`)"));
    assert!(row.contains(
        "`counter` without storage grant cannot read state that it wrote before the revoke (`ac8_s12a_storage_after_revoke_cannot_read_old_state_host_f_9_host_f_35_host_f_36`)"
    ));
}

#[test]
fn ac5_page_files_refuse_other_methods_only_when_they_exist() {
    let (_home, preview) = setup();
    let host = format!("counter.localhost:{}", preview.ready.port);
    for path in ["/", "/index.html", "/watane.js"] {
        let reply = request(&preview, "POST", &host, path, "", "");
        assert_eq!(reply.status, 405, "{path}");
        assert_eq!(reply.header("allow"), Some("GET, HEAD"), "{path}");
    }
    request(&preview, "POST", &host, "/missing.html", "", "").plain(404, "not found");
}

#[tokio::test]
// HOST-F-12 (part): checks that a page cannot call a subscription export of its mod; not the Origin rule, which siblings check.
async fn ac12_s11_page_cannot_call_a_subscription_function_host_f_12() {
    let home = tempfile::tempdir().unwrap();
    let host = watane_host::Host::open(
        home.path(),
        watane_host::Mode::Preview,
        watane_host::Limits::default(),
    )
    .unwrap();
    host.install_folders(&[fixture("recs"), fixture("shelf")], 0)
        .unwrap();
    let served = host.serve(0, axum::Router::new()).await.unwrap();
    let client = Client::builder()
        .no_proxy()
        .resolve("recs.localhost", ([127, 0, 0, 1], served.port).into())
        .build()
        .unwrap();
    let origin = format!("http://recs.localhost:{}", served.port);
    let response = client
        .post(format!("{origin}/call"))
        .header("Origin", &origin)
        .json(&json!({"fn":"events.added","args":{"title":"forged"}}))
        .send()
        .await
        .unwrap();
    call_error(response, 404, "no_function").await;
    assert_eq!(
        host.call_async(
            watane_host::Caller::Page,
            watane_host::LocalName::parse("recs").unwrap(),
            "api.received".into(),
            Value::Null
        )
        .await
        .unwrap(),
        json!([])
    );
    served.shutdown().await;
}

#[tokio::test]
// HOST-F-9 (part): checks that a read, and a call that reads before it writes, without the storage grant fail `not_granted`; not a write or a delete alone, which a sibling checks.
// HOST-F-35 (part): checks that the storage grant is withdrawn and given back; not a call or subscribe grant, which a sibling checks.
// HOST-F-36 (part): checks the storage grant; not a call grant, which a sibling checks.
async fn ac8_s12a_storage_after_revoke_cannot_read_old_state_host_f_9_host_f_35_host_f_36() {
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::Arc;
    use watane_host::{
        Answer, Caller, Confirm, Host, InstallRequest, Limits, LocalName, Mode, Requester, Source,
    };
    struct App {
        requests: std::sync::Mutex<Vec<InstallRequest>>,
        answers: std::sync::Mutex<std::collections::VecDeque<Answer>>,
    }
    impl Confirm for App {
        fn install(&self, request: InstallRequest) -> Pin<Box<dyn Future<Output = Answer> + Send>> {
            let digest = request.digest;
            self.requests.lock().unwrap().push(request);
            let mut answer = self
                .answers
                .lock()
                .unwrap()
                .pop_front()
                .expect("unexpected confirmation");
            if let Answer::Approve {
                digest: approved, ..
            } = &mut answer
            {
                *approved = digest;
            }
            Box::pin(async move { answer })
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let app = Arc::new(App {
        requests: std::sync::Mutex::new(vec![]),
        answers: std::sync::Mutex::new(
            [Answer::Approve {
                digest: [0; 32],
                withhold: vec![],
            }]
            .into(),
        ),
    });
    let host = Host::open(
        dir.path(),
        Mode::Home {
            app: Some(Arc::<App>::clone(&app)),
        },
        Limits::default(),
    )
    .unwrap();
    host.install(
        host.plan(vec![Source::Folder(fixture("counter"))]).unwrap(),
        Requester::App,
    )
    .await
    .unwrap();
    assert_eq!(app.requests.lock().unwrap().len(), 1);
    assert!(matches!(
        app.requests.lock().unwrap()[0].requester,
        Requester::App
    ));
    let local = LocalName::parse("counter").unwrap();
    for expected in 1..=3 {
        assert_eq!(
            host.call_async(Caller::Page, local.clone(), "api.add".into(), Value::Null)
                .await
                .unwrap(),
            expected
        );
    }
    host.revoke(&local, &watane_host::watane_pkg::Grant::Storage)
        .unwrap();
    let error = host
        .call_async(Caller::Page, local.clone(), "api.get".into(), Value::Null)
        .await
        .unwrap_err();
    assert_eq!(serde_json::to_value(error).unwrap()["code"], "not_granted");
    let error = host
        .call_async(Caller::Page, local.clone(), "api.add".into(), Value::Null)
        .await
        .unwrap_err();
    assert_eq!(serde_json::to_value(error).unwrap()["code"], "not_granted");
    host.grant(&local, &watane_host::watane_pkg::Grant::Storage)
        .unwrap();
    assert_eq!(
        host.call_async(Caller::Page, local, "api.get".into(), Value::Null)
            .await
            .unwrap(),
        3
    );
}

/// host TECHNICAL 8.1: h2c is accepted by `axum::serve`, but the host check
/// reads only the `Host` header, never `:authority`, so an h2c request that
/// sends `:authority` alone is answered 421. Sends an h2c prior-knowledge GET and returns the
/// bytes of the `:status` header of the response (an HPACK block).
fn h2c_status_literal(port: u16, authority: &str, path: &str) -> Vec<u8> {
    // HPACK without Huffman: :method GET (0x82), :scheme http (0x86),
    // :path and :authority as literals with an indexed name (4 and 1).
    let mut block = vec![0x82, 0x86, 0x04, path.len() as u8];
    block.extend_from_slice(path.as_bytes());
    block.extend_from_slice(&[0x01, authority.len() as u8]);
    block.extend_from_slice(authority.as_bytes());
    let mut bytes = b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n".to_vec();
    bytes.extend_from_slice(&[0, 0, 0, 0x04, 0, 0, 0, 0, 0]); // empty SETTINGS
    let len = block.len();
    // HEADERS, END_STREAM | END_HEADERS, stream 1.
    bytes.extend_from_slice(&[0, (len >> 8) as u8, len as u8, 0x01, 0x05, 0, 0, 0, 1]);
    bytes.extend_from_slice(&block);
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    stream.write_all(&bytes).unwrap();
    let mut header = [0u8; 9];
    loop {
        stream.read_exact(&mut header).unwrap();
        let len =
            (usize::from(header[0]) << 16) | (usize::from(header[1]) << 8) | usize::from(header[2]);
        let mut payload = vec![0u8; len];
        stream.read_exact(&mut payload).unwrap();
        if header[3] == 0x01 && header[5..9] == [0, 0, 0, 1] {
            return payload;
        }
    }
}

/// True when the HPACK block starts with the literal `:status 421` (indexed
/// name 8), its value raw or Huffman coded ("421" is 0x68 0x41 in Huffman).
fn is_status_421(block: &[u8]) -> bool {
    matches!(
        block,
        [0x48, 0x03, b'4', b'2', b'1', ..] | [0x48, 0x82, 0x68, 0x41, ..]
    )
}

#[test]
#[ignore = "slow: S457 real watane subprocess and HTTP lifecycle"]
fn regress_s149_h2c_with_authority_only_is_answered_421() {
    let (_home, preview) = setup();
    let port = preview.ready.port;
    for (authority, path) in [
        (format!("localhost:{port}"), "/api/status"),
        (format!("counter.localhost:{port}"), "/"),
    ] {
        let block = h2c_status_literal(port, &authority, path);
        assert!(
            is_status_421(&block),
            "h2c GET {path} on {authority} was not answered 421: {block:02x?}"
        );
    }
}
