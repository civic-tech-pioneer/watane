#![allow(clippy::unwrap_used, reason = "tests may panic")]
//! Stage A1 streams (TECHNICAL 19.2, 19.9; FUNCTIONAL S48 to S52): `relay`, `latch` and the
//! test streams, with a `reqwest` reader for a page consumer.

use futures_util::{SinkExt, StreamExt};
use reqwest::Client;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tempfile::TempDir;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use watane_host::{Caller, Host, Limits, LocalName, Mode};

pub(crate) fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mods")
        .join(name)
}

// Host 6.6: the unmodified page script learns a stream ID from the call reply.
// Check the real /channel's frame order and the page's dispatch order without
// buffering early stream IDs.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn s487_watane_js_reads_fifty_streams_after_their_replies() {
    if !node_available() {
        return;
    }
    let node = Command::new("node")
        .args(["-p", "typeof WebSocket"])
        .output()
        .expect("Node is required for the watane.js channel regression");
    assert!(node.status.success(), "Node WebSocket probe failed");
    if String::from_utf8_lossy(&node.stdout).trim() != "function" {
        eprintln!("skipped: Node has no global WebSocket");
        return;
    }
    let env = Env::new(&["async-provider", "async-page"]);
    let served = env.host.serve(0, axum::Router::new()).await.unwrap();
    let origin = format!("http://async-page.localhost:{}", served.port);
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/watane.js");
    let script = r#"
const fs = require('fs');
const dns = require('dns');
const source = process.argv[1];
const origin = process.argv[2];
// Node does not resolve *.localhost on every CI image. Preserve the Host and
// Origin headers while routing this test connection to the local listener.
const lookup = dns.lookup;
dns.lookup = (host, ...args) => lookup(host === 'async-page.localhost' ? '127.0.0.1' : host, ...args);
globalThis.window = globalThis;
globalThis.location = { href: origin + '/', reload() { throw Error('unexpected reload'); } };
const NativeWebSocket = WebSocket;
const wire = [];
globalThis.WebSocket = class extends NativeWebSocket {
  constructor(url) { super(url, { headers: { origin } }); }
  set onmessage(handler) {
    super.onmessage = event => {
      const message = JSON.parse(event.data);
      if (message.value && typeof message.value.stream === 'string')
        wire.push({ kind: 'reply', id: message.value.stream });
      else if (message.type === 'stream' || message.type === 'stream-end')
        wire.push({ kind: message.type, id: message.stream });
      // Browser message callbacks are separate tasks. Give the Promise
      // microtasks from a reply their turn before the next frame callback.
      setImmediate(() => handler(event));
    };
  }
};
(0, eval)(fs.readFileSync(source, 'utf8'));
(async () => {
  for (let call = 0; call < 50; call++) {
    let id = null, early = false, fault = null, chunks = [];
    const delivered = [];
    let finish;
    const ended = new Promise(resolve => { finish = resolve; });
    const off = watane.on(message => {
      if (message.type !== 'stream' && message.type !== 'stream-end') return;
      if (id === null) { early = true; return; }
      if (message.stream !== id) { fault = 'wrong stream ID'; finish(); return; }
      delivered.push(message.type);
      if (message.type === 'stream') chunks.push(message.value);
      else finish();
    });
    const reply = await watane.call('api.read', null);
    id = reply.stream;
    if (typeof id !== 'string') throw Error('missing stream handle: ' + JSON.stringify(reply));
    delivered.push('reply');
    await Promise.race([ended, new Promise((_, reject) =>
      setTimeout(() => reject(Error('stream end timed out')), 10000))]);
    off();
    if (early || fault) throw Error(`call ${call}: ${fault || 'stream before reply'}`);
    const expected = ['reply', 'stream', 'stream', 'stream-end'];
    const onWire = wire.filter(event => event.id === id).map(event => event.kind);
    if (JSON.stringify(onWire) !== JSON.stringify(expected))
      throw Error(`call ${call}: wire order ${JSON.stringify(onWire)}`);
    if (JSON.stringify(delivered) !== JSON.stringify(expected))
      throw Error(`call ${call}: page order ${JSON.stringify(delivered)}`);
    const bytes = chunks.map(chunk => Buffer.from(chunk).toString('utf8'));
    if (JSON.stringify(bytes) !== JSON.stringify(['first', 'second']))
      throw Error(`call ${call}: bad items ${JSON.stringify(bytes)}`);
  }
  console.log('50 streams received after their replies');
})().then(() => process.exit(0), error => { console.error(error); process.exit(1); });
"#;
    let node = tokio::task::spawn_blocking(move || {
        Command::new("node")
            .arg("-e")
            .arg(script)
            .arg(source)
            .arg(origin)
            .output()
    });
    let output = tokio::time::timeout(Duration::from_secs(60), node)
        .await
        .expect("watane.js stream test timed out")
        .expect("watane.js stream test panicked")
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, b"50 streams received after their replies\n");
    served.shutdown().await;
}

fn node_available() -> bool {
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("skipped: node is not installed");
        false
    } else {
        true
    }
}

// Host 6.6: a later call's reply must not overtake the first stream's items
// in watane.js. The stand-in channel supplies that exact wire sequence.
#[test]
fn regress_s487_watane_js_keeps_wire_order_of_stream_and_reply() {
    if !node_available() {
        return;
    }
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/watane.js");
    let script = r#"
const fs = require('fs');
globalThis.window = globalThis;
globalThis.location = { href: 'http://demo.localhost:47341/', reload() {} };
const sent = [];
const frames = [
  { id: '1', value: { stream: 'stream-one' } },
  { type: 'stream', stream: 'stream-one', seq: 0, value: [1] },
  { type: 'stream-end', stream: 'stream-one' },
  { id: '2', value: 42 },
];
globalThis.WebSocket = class {
  static OPEN = 1;
  constructor() {
    this.readyState = 0;
    setImmediate(() => { this.readyState = 1; this.onopen(); });
  }
  set onmessage(handler) {
    this.deliver = event => setImmediate(() => handler(event));
  }
  send(text) {
    sent.push(JSON.parse(text));
    if (sent.length === 2)
      for (const frame of frames) this.deliver({ data: JSON.stringify(frame) });
  }
  close() { this.readyState = 3; this.onclose(); }
};
(0, eval)(fs.readFileSync(process.argv[1], 'utf8'));
const page = [];
const timeout = setTimeout(() => { console.error('timed out'); process.exit(2); }, 3000);
const ended = new Promise(resolve => {
  watane.on(message => {
    if (message.type === 'stream' || message.type === 'stream-end') {
      page.push(message.type);
      if (message.type === 'stream-end') resolve();
    }
  });
});
Promise.all([
  watane.call('first', null).then(value => {
    if (value.stream !== 'stream-one') throw Error('first reply changed');
    page.push('reply1');
  }),
  watane.call('second', null).then(value => {
    if (value !== 42) throw Error('second reply changed');
    page.push('reply2');
  }),
  ended,
]).then(() => {
  clearTimeout(timeout);
  const expected = ['reply1', 'stream', 'stream-end', 'reply2'];
  if (JSON.stringify(page) !== JSON.stringify(expected))
    throw Error('page order ' + JSON.stringify(page));
  console.log('page order matches wire order');
  process.exit(0);
}, error => { console.error(error); process.exit(1); });
"#;
    let output = Command::new("node")
        .arg("-e")
        .arg(script)
        .arg(source)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, b"page order matches wire order\n");
}
pub(crate) fn local(name: &str) -> LocalName {
    LocalName::parse(name).unwrap()
}
/// A preview home with fixtures installed.
pub(crate) struct Env {
    pub dir: TempDir,
    pub host: Arc<Host>,
}
impl Env {
    pub fn new(names: &[&str]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
        install(&host, names);
        Self { dir, host }
    }
    pub fn relay() -> Self {
        Self::new(&["latch", "relay", "relay-front"])
    }
}
pub(crate) fn install(host: &Arc<Host>, names: &[&str]) {
    host.install_folders(&names.iter().map(|n| fixture(n)).collect::<Vec<_>>(), 0)
        .unwrap();
}
pub(crate) fn call_as(
    host: &Arc<Host>,
    caller: Caller,
    target: &str,
    function: &str,
    args: Value,
) -> Result<Value, watane_host::CallError> {
    let host = Arc::clone(host);
    let target = local(target);
    let function = function.to_owned();
    std::thread::Builder::new()
        .stack_size(16 << 20)
        .spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(host.call_async(caller, target, function, args))
        })
        .unwrap()
        .join()
        .unwrap()
}
/// A call of `relay` as the page.
pub(crate) fn relay(host: &Arc<Host>, function: &str, args: Value) -> Value {
    call_as(host, Caller::Page, "relay", function, args).unwrap()
}
pub(crate) fn lines(host: &Arc<Host>, function: &str) -> Vec<String> {
    serde_json::from_value(relay(host, function, Value::Null)).unwrap()
}
pub(crate) fn wait(what: &str, timeout: Duration, check: impl Fn() -> bool) {
    let start = Instant::now();
    while !check() {
        assert!(start.elapsed() < timeout, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}
pub(crate) fn settle() {
    std::thread::sleep(Duration::from_millis(300));
}
// Retired 0.1.0 host-stream batching tests are removed in S574.

// ---- a page as the consumer ------------------------------------------------------------

pub(crate) struct Served {
    pub _env: Env,
    pub served: watane_host::Served,
    pub client: Client,
    pub origin: String,
}
async fn serve_agent_fixture(name: &str) -> Served {
    let env = Env::new(&[name]);
    let served = env.host.serve(0, axum::Router::new()).await.unwrap();
    let client = Client::builder()
        .no_proxy()
        .resolve("agent.localhost", ([127, 0, 0, 1], served.port).into())
        .build()
        .unwrap();
    let origin = format!("http://agent.localhost:{}", served.port);
    Served {
        _env: env,
        served,
        client,
        origin,
    }
}
async fn serve_s448_agent() -> Served {
    serve_agent_fixture("s448-agent").await
}
#[cfg(unix)] // Its only caller is the Unix agent-tools integration test.
pub(crate) async fn serve_s580_skill() -> Served {
    serve_agent_fixture("s580-skill").await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "slow: S457 full WASM stream lifecycle"]
async fn s448_agent_access_stream_holds_and_releases_manage_lease() {
    let w = serve_s448_agent().await;
    w.host()
        .set_fake_agent_access("profile-manager", watane_host::ConsentAnswer::Granted);
    let mut page = Channel::open(&w).await;
    assert_eq!(w.host().test_legacy_page_connection_count(), 0);
    page.send_call("api.ask-manage", Value::Null).await;
    // The stream's first items may reach the channel before the call reply.
    // Keep them while learning its handle rather than discarding them in call().
    let mut stream = None;
    let mut item_ids = Vec::new();
    let mut pending = false;
    let mut granted = false;
    tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            let next = page.next().await;
            if next["id"] == "1" {
                stream = Some(
                    next["value"]["stream"]
                        .as_str()
                        .expect("page stream handle")
                        .to_owned(),
                );
            }
            if let Some(id) = next["stream"].as_str() {
                item_ids.push(id.to_owned());
                let bytes = next["value"]
                    .as_array()
                    .expect("byte list")
                    .iter()
                    .map(|v| v.as_u64().unwrap() as u8)
                    .collect::<Vec<_>>();
                let text = String::from_utf8(bytes).unwrap();
                pending |= text.contains("consent-pending");
                granted |= text.contains("granted");
            }
            if stream.is_some() && pending && granted {
                break;
            }
        }
    })
    .await
    .unwrap();
    let stream = stream.unwrap();
    assert!(item_ids.iter().all(|id| id == &stream));
    assert_eq!(w.host().profile_manager_leases().len(), 1);
    drop(page);
    wait("0.2 manage lease to close", Duration::from_secs(5), || {
        w.host().profile_manager_leases().is_empty()
    });
    w.served.shutdown().await;
}
// S574 F1.4: the 0.2.0 counterpart of the removed 0.1.0 pending-ask count. A mod holds at most
// four open `agent-access` asks; the fifth is refused `too-many` before any consent question.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn s574_v2_agent_access_refuses_a_fifth_open_ask() {
    let w = serve_s448_agent().await;
    w.host()
        .set_fake_agent_access("profile-manager", watane_host::ConsentAnswer::Granted);
    let mut page = Channel::open(&w).await;
    for n in 1..=4 {
        let reply = tokio::time::timeout(
            Duration::from_secs(20),
            page.call("api.ask-manage", Value::Null),
        )
        .await
        .unwrap();
        assert!(reply["value"]["stream"].is_string(), "ask {n}: {reply}");
        wait("the manage lease", Duration::from_secs(10), || {
            w.host().profile_manager_leases().len() == n
        });
    }
    let fifth = tokio::time::timeout(
        Duration::from_secs(20),
        page.call("api.ask-manage", Value::Null),
    )
    .await
    .unwrap();
    // The fixture's guest unwraps the answer, so the refusal surfaces as its trap.
    assert_eq!(fifth["error"]["code"], "trap", "{fifth}");
    let message = fifth["error"]["message"].as_str().unwrap_or_default();
    assert!(
        message.contains("manage ask: AccessError::TooMany"),
        "{fifth}"
    );
    drop(page);
    wait("0.2 manage leases to close", Duration::from_secs(5), || {
        w.host().profile_manager_leases().is_empty()
    });
    w.served.shutdown().await;
}
impl Served {
    pub async fn call(&self, function: &str, args: Value, connection: Option<&str>) -> Value {
        let mut body = json!({"fn": function, "args": args});
        if let Some(c) = connection {
            body["connection"] = json!(c);
        }
        let response = self
            .client
            .post(format!("{}/call", self.origin))
            .header("Origin", &self.origin)
            .json(&body)
            .send()
            .await
            .unwrap();
        response.json::<Value>().await.unwrap()
    }
    pub fn host(&self) -> &Arc<Host> {
        &self._env.host
    }
}

pub(crate) struct Channel {
    socket: tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    id: String,
}
impl Channel {
    pub(crate) async fn open(w: &Served) -> Self {
        let url = format!("ws://127.0.0.1:{}/channel", w.served.port);
        let mut request = url.into_client_request().unwrap();
        request.headers_mut().insert(
            "Host",
            w.origin.trim_start_matches("http://").parse().unwrap(),
        );
        request
            .headers_mut()
            .insert("Origin", w.origin.parse().unwrap());
        let (mut socket, _) = connect_async(request).await.unwrap();
        let first = socket.next().await.unwrap().unwrap().into_text().unwrap();
        let first: Value = serde_json::from_str(&first).unwrap();
        assert_eq!(first["type"], "connection");
        let id = first["id"].as_str().unwrap();
        assert_eq!(id.len(), 32);
        assert!(id.bytes().all(|b| b.is_ascii_hexdigit()));
        Self {
            socket,
            id: id.into(),
        }
    }
    pub(crate) async fn next(&mut self) -> Value {
        loop {
            let value = self.next_any().await;
            if value["type"] != "changed" {
                return value;
            }
        }
    }
    pub(crate) async fn next_any(&mut self) -> Value {
        let item = self
            .socket
            .next()
            .await
            .unwrap()
            .unwrap()
            .into_text()
            .unwrap();
        serde_json::from_str(&item).unwrap()
    }
    pub(crate) async fn send_raw(&mut self, text: &str) {
        self.socket.send(Message::Text(text.into())).await.unwrap();
    }
    pub(crate) async fn send_call(&mut self, function: &str, args: Value) {
        self.socket
            .send(Message::Text(
                json!({"id":"1","fn":function,"args":args})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
    }
    pub(crate) async fn call(&mut self, function: &str, args: Value) -> Value {
        self.send_call(function, args).await;
        loop {
            let value = self.next().await;
            if value["id"] == "1" {
                return value;
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
// HOST-F-62 (part): checks a channel message that names another connection's id is answered `bad_request`; not the delivery of streams, the queue or the close (siblings).
async fn ac85_bad_channel_calls_receive_bad_request_for_their_ids_host_f_62() {
    let served = serve_s448_agent().await;
    let mut first = Channel::open(&served).await;
    let second = Channel::open(&served).await;
    first
        .send_raw(r#"{"id":"x","fn":"api.post-cancel-started","args":5}"#)
        .await;
    let x = tokio::time::timeout(Duration::from_secs(2), first.next())
        .await
        .expect("bad argument call must settle");
    assert_eq!(x["id"], "x");
    assert_eq!(x["error"]["code"], "bad_request");
    first
        .send_raw(
            &json!({"id":"y","fn":"api.post-cancel-started","args":null,"connection":second.id})
                .to_string(),
        )
        .await;
    let y = tokio::time::timeout(Duration::from_secs(2), first.next())
        .await
        .expect("foreign connection field must settle");
    assert_eq!(y["id"], "y");
    assert_eq!(y["error"]["code"], "bad_request");
    first
        .send_raw(
            &json!({"id":"v".repeat(128),"fn":"api.post-cancel-started","args":null}).to_string(),
        )
        .await;
    let valid = tokio::time::timeout(Duration::from_secs(2), first.next())
        .await
        .expect("a 128-character id must settle");
    assert_eq!(valid["id"], "v".repeat(128));
    assert_eq!(valid["value"], false);
    for (id, extra) in [("z".to_owned(), true), ("q".repeat(129), false)] {
        let mut call = json!({"id":id,"fn":"api.post-cancel-started","args":null});
        if extra {
            call["unexpected"] = json!(true);
        }
        first.send_raw(&call.to_string()).await;
        let reply = tokio::time::timeout(Duration::from_secs(2), first.next())
            .await
            .expect("unknown field call must settle");
        assert_eq!(reply["id"], id);
        assert_eq!(reply["error"]["code"], "bad_request");
    }
    first.send_raw("{").await;
    tokio::time::timeout(Duration::from_secs(2), async {
        loop {
            match first.socket.next().await {
                None | Some(Ok(Message::Close(_))) | Some(Err(_)) => break,
                Some(Ok(_)) => continue,
            }
        }
    })
    .await
    .expect("a call without a readable id must close the channel");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ac85_a_binary_frame_is_ignored_and_the_channel_stays_open() {
    let served = serve_s448_agent().await;
    let mut page = Channel::open(&served).await;
    let call = json!({"id":"b","fn":"api.post-cancel-started","args":null}).to_string();
    page.socket
        .send(Message::Binary(call.into_bytes().into()))
        .await
        .unwrap();
    page.send_raw(&json!({"id":"t","fn":"api.post-cancel-started","args":null}).to_string())
        .await;
    let reply = tokio::time::timeout(Duration::from_secs(2), page.next())
        .await
        .expect("the channel must stay open after a binary frame");
    assert_eq!(reply["id"], "t");
    assert_eq!(reply["value"], false);
}

// Current 0.2.0 agent-access stream coverage is above and in s448_session.

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
// HOST-F-62, HOST-F-65 (part): a 0.2.0 returned stream uses the page connection;
// forged caller and connection fields on the ordinary route are refused.
async fn ac5_s52_a_page_is_a_consumer_through_its_connection_id_host_f_62_host_f_65() {
    let env = Env::new(&["async-provider", "async-page"]);
    let served = env.host.serve(0, axum::Router::new()).await.unwrap();
    let origin = format!("http://async-page.localhost:{}", served.port);
    let client = Client::builder()
        .no_proxy()
        .resolve("async-page.localhost", ([127, 0, 0, 1], served.port).into())
        .build()
        .unwrap();
    let w = Served {
        _env: env,
        served,
        client,
        origin,
    };
    let mut page = Channel::open(&w).await;
    let reply = page.call("api.read", Value::Null).await;
    let stream = reply["value"]["stream"]
        .as_str()
        .expect("stream handle")
        .to_owned();
    let mut items = Vec::new();
    for _ in 0..3 {
        let frame = page.next().await;
        assert_eq!(frame["stream"], stream);
        if frame["type"] == "stream" {
            let bytes = frame["value"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_u64().unwrap() as u8)
                .collect::<Vec<_>>();
            items.push(String::from_utf8(bytes).unwrap());
        } else {
            assert_eq!(frame["type"], "stream-end");
        }
    }
    assert_eq!(items, ["first", "second"]);
    let claimed = w.call("api.read", Value::Null, Some(&page.id)).await;
    assert_eq!(claimed["error"]["code"], "bad_request");
    let response = w
        .client
        .post(format!("{}/call", w.origin))
        .header("Origin", &w.origin)
        .json(&json!({"fn":"api.read","args":null,"caller":"mod:x"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 400);
    drop(page);
    w.served.shutdown().await;
}
