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
use watane_host::{
    Answer, Caller, Confirm, ConsentAnswer, ConsentRequest, DeliveryAnswer, Host, InstallRequest,
    Limits, LocalName, Mode, Requester, Source, StreamError, TestClock, TestConsumer, TestStream,
};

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
        .spawn(move || host.call(&caller, &target, &function, args))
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
pub(crate) fn test_stream(host: &Arc<Host>) -> TestStream {
    host.test_stream(TestConsumer::Mod(local("relay"))).unwrap()
}
fn deliveries(s: &TestStream) -> Vec<(Vec<u64>, DeliveryAnswer)> {
    s.deliveries()
        .into_iter()
        .map(|d| (d.seqs, d.answer))
        .collect()
}
fn wait_deliveries(s: &TestStream, n: usize) {
    wait("deliveries", Duration::from_secs(10), || {
        s.deliveries().len() >= n
    });
}
fn set_mode(host: &Arc<Host>, mode: &str) {
    relay(host, "api.mode", json!({"m": mode}));
}
/// The relay holds the batch `[1]`, deferred, so that later pushes join one batch (19.2).
fn defer_first(host: &Arc<Host>, s: &TestStream, first: &[u8]) {
    set_mode(host, "defer");
    s.push(first).unwrap();
    wait_deliveries(s, 1);
}
fn resume(host: &Arc<Host>, s: &TestStream) {
    assert_eq!(
        relay(host, "api.resume", json!({"s": s.id()})),
        json!({"ok":null})
    );
}

#[test]
// HOST-F-57 (part): checks items are numbered from 1 and delivered in order to the one consumer, as the batches [1] then [1,2]; not the 256-item or 1 MiB batch caps (siblings check them).
// HOST-F-58 (part): checks a failed batch is delivered once more with the same numbers and then taken; not the end `consumer-failed` after a second failure (a sibling checks it).
fn ac1_s48_a_failed_batch_is_redelivered_once_with_the_same_numbers_host_f_57_host_f_58() {
    let env = Env::relay();
    let s = test_stream(&env.host);
    assert_eq!(s.id().len(), 32);
    defer_first(&env.host, &s, b"a");
    s.push(b"b").unwrap();
    set_mode(&env.host, "trap-once");
    resume(&env.host, &s);
    wait_deliveries(&s, 3);
    settle();
    assert_eq!(
        deliveries(&s),
        vec![
            (vec![1], DeliveryAnswer::Deferred),
            (vec![1, 2], DeliveryAnswer::Failed),
            (vec![1, 2], DeliveryAnswer::Taken),
        ]
    );
    assert_eq!(lines(&env.host, "api.received"), ["a", "b"]);
    assert_eq!(s.ended(), None);
}

#[test]
// HOST-F-57 (part): checks 256 items queued behind a deferred first item go out as one batch numbered 1 to 256; not the 1 MiB cap, numbering across batches or a retry (siblings).
fn ac1_s48_a_batch_holds_at_most_256_items_host_f_57() {
    let env = Env::relay();
    let s = test_stream(&env.host);
    defer_first(&env.host, &s, b"x");
    for _ in 1..256 {
        s.push(b"x").unwrap();
    }
    assert_eq!(s.push(b"x"), Err(StreamError::Full));
    set_mode(&env.host, "taken");
    resume(&env.host, &s);
    wait_deliveries(&s, 2);
    settle();
    let all: Vec<u64> = (1..=256).collect();
    assert_eq!(
        deliveries(&s),
        vec![
            (vec![1], DeliveryAnswer::Deferred),
            (all, DeliveryAnswer::Taken),
        ]
    );
}

#[test]
// HOST-F-57 (part): checks a batch stops before 1 MiB and an item over 1 MiB goes alone, in order and numbered across batches; not the 256-item cap (a sibling checks it).
fn ac1_s48_a_batch_holds_at_most_1_mib_and_at_least_one_item_host_f_57() {
    let env = Env::relay();
    let s = test_stream(&env.host);
    defer_first(&env.host, &s, b"a");
    s.push(&vec![b'b'; 600_000]).unwrap();
    s.push(&vec![b'c'; 600_000]).unwrap();
    s.push(&vec![b'd'; 1_100_000]).unwrap();
    set_mode(&env.host, "taken");
    resume(&env.host, &s);
    wait_deliveries(&s, 4);
    settle();
    assert_eq!(
        deliveries(&s),
        vec![
            (vec![1], DeliveryAnswer::Deferred),
            (vec![1, 2], DeliveryAnswer::Taken),
            (vec![3], DeliveryAnswer::Taken),
            (vec![4], DeliveryAnswer::Taken),
        ]
    );
}

#[test]
// HOST-F-58
fn ac1_s48_a_second_failure_ends_the_stream_consumer_failed_host_f_58() {
    let env = Env::relay();
    let s = test_stream(&env.host);
    defer_first(&env.host, &s, b"a");
    s.push(b"b").unwrap();
    set_mode(&env.host, "trap");
    resume(&env.host, &s);
    wait("the end", Duration::from_secs(10), || s.ended().is_some());
    assert_eq!(s.ended(), Some(json!("consumer-failed")));
    assert_eq!(
        deliveries(&s),
        vec![
            (vec![1], DeliveryAnswer::Deferred),
            (vec![1, 2], DeliveryAnswer::Failed),
            (vec![1, 2], DeliveryAnswer::Failed),
        ]
    );
    wait("the line", Duration::from_secs(10), || {
        lines(&env.host, "api.ended") == [format!("{} consumer-failed", s.id())]
    });
}

#[test]
// HOST-F-59 (part): checks a deferral keeps the batch, delivers nothing more until `resume`, then redelivers the same batch with the same numbers, two defers in a row do not end the stream; not the 5-minute backstop, the end of a stream that is deferred, or dropped writes of the deferring call (siblings check them).
#[ignore = "slow: S457 real deferred stream and resume lifecycle"]
fn ac2_s49_a_deferred_batch_waits_for_resume_and_is_not_a_failure_host_f_59() {
    let env = Env::relay();
    let s = test_stream(&env.host);
    defer_first(&env.host, &s, b"a");
    assert_eq!(deliveries(&s), vec![(vec![1], DeliveryAnswer::Deferred)]);
    assert_eq!(lines(&env.host, "api.received"), Vec::<String>::new());
    assert!(s.paused());
    s.push(b"b").unwrap();
    settle();
    assert_eq!(s.deliveries().len(), 1);
    // Two defers in a row are no failure.
    resume(&env.host, &s);
    wait_deliveries(&s, 2);
    assert_eq!(s.deliveries()[1].seqs, [1, 2]);
    assert_eq!(s.deliveries()[1].answer, DeliveryAnswer::Deferred);
    settle();
    assert_eq!(s.ended(), None);
    set_mode(&env.host, "taken");
    resume(&env.host, &s);
    wait_deliveries(&s, 3);
    assert_eq!(
        s.deliveries()[2],
        watane_host::Delivery {
            seqs: vec![1, 2],
            answer: DeliveryAnswer::Taken
        }
    );
    assert_eq!(lines(&env.host, "api.received"), ["a", "b"]);
    settle();
    assert_eq!(s.ended(), None);
    assert!(!s.paused());
}

#[test]
// HOST-F-59 (part): checks on the test clock that a stream deferred 299 s is not ended and at 301 s ends `consumer-failed` for both sides; not a real 5 minutes, or the end of a stream that is deferred (siblings in r7.rs).
fn ac2_s49_a_stream_deferred_for_five_minutes_ends_consumer_failed_host_f_59() {
    let env = Env::relay();
    let clock = TestClock::new();
    env.host.set_test_clock(clock.clone());
    let s = test_stream(&env.host);
    defer_first(&env.host, &s, b"a");
    clock.advance(Duration::from_secs(299));
    settle();
    assert_eq!(s.ended(), None);
    clock.advance(Duration::from_secs(2));
    wait("the backstop", Duration::from_secs(10), || {
        s.ended().is_some()
    });
    assert_eq!(s.ended(), Some(json!("consumer-failed")));
    wait("the line", Duration::from_secs(10), || {
        lines(&env.host, "api.ended") == [format!("{} consumer-failed", s.id())]
    });
}

#[test]
// HOST-F-59 (part): checks the writes and pushes of a call that defers are dropped and the batch goes through whole after `resume`; not the 5-minute backstop or the end of a stream that is deferred (siblings check them).
// HOST-F-63 (part): checks the stream pushes of a call that defers are dropped; not a failed call, timers, `claude` starts or the durable commit (siblings check the first three).
fn ac2_s49_a_deferred_calls_pushes_and_writes_are_gone_host_f_59_host_f_63() {
    let env = Env::relay();
    let up = test_stream(&env.host);
    // `down`: relay is its producer and, as the top-level caller, its consumer.
    let down = call_as(
        &env.host,
        Caller::Mod(local("relay")),
        "relay",
        "api.open",
        json!(null),
    )
    .unwrap()["ok"]
        .as_str()
        .unwrap()
        .to_owned();
    // The consumer defers whatever it gets: `down` keeps its items.
    defer_first(&env.host, &up, b"u1");
    assert_eq!(
        relay(&env.host, "api.push", json!({"s": down, "text": "seed"})),
        json!({"ok":null})
    );
    settle();
    for i in 2..=256 {
        up.push(format!("u{i}").as_bytes()).unwrap();
    }
    assert_eq!(up.push(b"over"), Err(StreamError::Full));
    relay(
        &env.host,
        "api.forward",
        json!({"up": up.id(), "down": down, "write": false}),
    );
    resume(&env.host, &up);
    // 256 pushes do not fit beside the seed: the call defers and its pushes are dropped.
    wait_deliveries(&up, 2);
    assert_eq!(up.deliveries()[1].answer, DeliveryAnswer::Deferred);
    assert_eq!(up.deliveries()[1].seqs.len(), 256);
    set_mode(&env.host, "taken");
    assert_eq!(
        relay(&env.host, "api.resume", json!({"s": down})),
        json!({"ok":null})
    );
    // The rolled-back pushes left nothing in `down`; `ready` then resumes `up`, whose batch
    // goes through whole: `down` holds the seed and each `u<n>` once.
    let mut expected = vec!["seed".to_owned()];
    expected.extend((1..=256).map(|i| format!("u{i}")));
    wait("the whole batch", Duration::from_secs(20), || {
        lines(&env.host, "api.received").len() >= 257
    });
    settle();
    assert_eq!(lines(&env.host, "api.received"), expected);
}

#[test]
// HOST-F-60 (part): checks the 257th one-byte push fails `full`, the stream is not ended at 9 s on the test clock and ends `lagging` at 11 s as the source reads it; not the 4 MiB limit or a deferring consumer (siblings), a real 10 s, or that the consumer side is told.
fn ac3_s50_the_257th_push_is_full_and_the_lag_clock_ends_the_stream_host_f_60() {
    let env = Env::relay();
    let clock = TestClock::new();
    env.host.set_test_clock(clock.clone());
    let s = env
        .host
        .test_stream(TestConsumer::Held { origin: "o".into() })
        .unwrap();
    for _ in 0..256 {
        s.push(b"x").unwrap();
    }
    assert_eq!(s.push(b"x"), Err(StreamError::Full));
    assert!(s.paused());
    clock.advance(Duration::from_secs(9));
    settle();
    assert_eq!(s.ended(), None);
    clock.advance(Duration::from_secs(2));
    wait("lagging", Duration::from_secs(10), || s.ended().is_some());
    assert_eq!(s.ended(), Some(json!("lagging")));
}

#[test]
// HOST-F-60 (part): checks a consumer that defers is never ended `lagging` while the stream is full, also after `resume`; not the 256-item limit's lagging end (a sibling checks it).
fn ac3_s50_a_consumer_that_defers_is_never_lagging_host_f_60() {
    let env = Env::relay();
    let clock = TestClock::new();
    env.host.set_test_clock(clock.clone());
    let s = test_stream(&env.host);
    defer_first(&env.host, &s, b"a");
    for _ in 1..256 {
        s.push(b"x").unwrap();
    }
    assert_eq!(s.push(b"x"), Err(StreamError::Full));
    clock.advance(Duration::from_secs(60));
    settle();
    assert_eq!(s.ended(), None);
    // After `resume`, a new clock starts only at a failed push.
    set_mode(&env.host, "defer");
    resume(&env.host, &s);
    wait_deliveries(&s, 2);
    clock.advance(Duration::from_secs(60));
    settle();
    assert_eq!(s.ended(), None);
}

#[test]
// HOST-F-60 (part): checks a stream with 4 MiB in flight refuses a push `full`, an item over 4 MiB is `too-large` and a take makes room; not the 256-item limit or the lag clock (siblings).
fn ac4_s51_one_held_stream_holds_4_mib_less_one_and_the_stream_limit_is_full_host_f_60() {
    let env = Env::relay();
    let s = env
        .host
        .test_stream(TestConsumer::Held {
            origin: "o1".into(),
        })
        .unwrap();
    s.push(&vec![0; 4 << 20]).unwrap();
    assert_eq!(s.push(b"x"), Err(StreamError::Full));
    assert_eq!(s.push(&vec![0; (4 << 20) + 1]), Err(StreamError::TooLarge));
    assert_eq!(s.take().len(), 1);
    s.push(b"x").unwrap();
}

#[test]
#[ignore = "slow: queues 128 MiB for one origin client"]
// HOST-F-61 (part): checks the 128 MiB cap of one origin client refuses a push of 64 bytes with `full` that the 33rd stream's own 4 MiB would take, and a take makes room; not the 512 MiB host cap or the 16 MiB page connection (siblings).
fn ac4_s51_the_origin_clients_128_mib_refuses_a_push_the_stream_would_take_host_f_61() {
    let env = Env::relay();
    let held: Vec<TestStream> = (0..33)
        .map(|_| {
            env.host
                .test_stream(TestConsumer::Held {
                    origin: "o1".into(),
                })
                .unwrap()
        })
        .collect();
    for s in &held[..32] {
        s.push(&vec![0; (4 << 20) - 1]).unwrap();
    }
    assert_eq!(held[32].push(&[0; 64]), Err(StreamError::Full));
    // The consumer takes; the push fits again.
    assert_eq!(held[0].take().len(), 1);
    held[32].push(&[0; 64]).unwrap();
}

#[test]
#[ignore = "slow: queues 512 MiB for the host"]
// HOST-F-61 (part): checks the 512 MiB cap of the host refuses a push of 4 KiB with `full` for a fifth origin client while 64 bytes still fit; not the 128 MiB origin cap or the 16 MiB page connection (siblings).
fn ac4_s51_the_hosts_512_mib_refuses_a_push_host_f_61() {
    let env = Env::relay();
    let mut streams = vec![];
    for origin in ["o1", "o2", "o3", "o4"] {
        for _ in 0..32 {
            let s = env
                .host
                .test_stream(TestConsumer::Held {
                    origin: origin.into(),
                })
                .unwrap();
            s.push(&vec![0; (4 << 20) - 2]).unwrap();
            streams.push(s);
        }
        // 128 MiB less 64 bytes in all: 32 x (4 MiB - 2) is 128 MiB - 64.
    }
    let fifth = env
        .host
        .test_stream(TestConsumer::Held {
            origin: "o5".into(),
        })
        .unwrap();
    assert_eq!(fifth.push(&[0; 4096]), Err(StreamError::Full));
    fifth.push(&[0; 64]).unwrap();
}

// ---- a page as the consumer ------------------------------------------------------------

pub(crate) struct Served {
    pub _env: Env,
    pub served: watane_host::Served,
    pub client: Client,
    pub origin: String,
}
pub(crate) async fn serve_relay() -> Served {
    let env = Env::relay();
    let served = env.host.serve(0, axum::Router::new()).await.unwrap();
    let client = Client::builder()
        .no_proxy()
        .resolve("relay.localhost", ([127, 0, 0, 1], served.port).into())
        .build()
        .unwrap();
    let origin = format!("http://relay.localhost:{}", served.port);
    Served {
        _env: env,
        served,
        client,
        origin,
    }
}
async fn serve_agent() -> Served {
    let env = Env::new(&["latch", "relay", "agent"]);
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
    let env = Env::new(&["s448-agent"]);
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
struct PendingConsent;
impl Confirm for PendingConsent {
    fn install(
        &self,
        request: InstallRequest,
    ) -> std::pin::Pin<Box<dyn Future<Output = Answer> + Send>> {
        let digest = request.digest;
        Box::pin(async move {
            Answer::Approve {
                digest,
                withhold: vec![],
            }
        })
    }
    fn consent(
        &self,
        _: ConsentRequest,
    ) -> std::pin::Pin<Box<dyn Future<Output = ConsentAnswer> + Send>> {
        Box::pin(std::future::pending())
    }
}
async fn serve_pending_agent() -> Served {
    let dir = tempfile::tempdir().unwrap();
    let host = Host::open(
        dir.path(),
        Mode::Home {
            app: Some(Arc::new(PendingConsent)),
        },
        Limits::default(),
    )
    .unwrap();
    let plan = host
        .plan(
            ["latch", "relay", "agent"]
                .iter()
                .map(|name| Source::Folder(fixture(name)))
                .collect(),
        )
        .unwrap();
    host.install(plan, Requester::App).await.unwrap();
    let served = host.serve(0, axum::Router::new()).await.unwrap();
    let client = Client::builder()
        .no_proxy()
        .resolve("agent.localhost", ([127, 0, 0, 1], served.port).into())
        .build()
        .unwrap();
    let origin = format!("http://agent.localhost:{}", served.port);
    Served {
        _env: Env { dir, host },
        served,
        client,
        origin,
    }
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
    let served = serve_pending_agent().await;
    let mut first = Channel::open(&served).await;
    let second = Channel::open(&served).await;
    first
        .send_raw(r#"{"id":"x","fn":"api.connection","args":5}"#)
        .await;
    let x = tokio::time::timeout(Duration::from_secs(2), first.next())
        .await
        .expect("bad argument call must settle");
    assert_eq!(x["id"], "x");
    assert_eq!(x["error"]["code"], "bad_request");
    first
        .send_raw(
            &json!({"id":"y","fn":"api.connection","args":null,"connection":second.id}).to_string(),
        )
        .await;
    let y = tokio::time::timeout(Duration::from_secs(2), first.next())
        .await
        .expect("foreign connection field must settle");
    assert_eq!(y["id"], "y");
    assert_eq!(y["error"]["code"], "bad_request");
    first
        .send_raw(&json!({"id":"v".repeat(128),"fn":"api.connection","args":null}).to_string())
        .await;
    let valid = tokio::time::timeout(Duration::from_secs(2), first.next())
        .await
        .expect("a 128-character id must settle");
    assert_eq!(valid["id"], "v".repeat(128));
    assert_eq!(valid["value"], first.id);
    for (id, extra) in [("z".to_owned(), true), ("q".repeat(129), false)] {
        let mut call = json!({"id":id,"fn":"api.connection","args":null});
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
    let served = serve_pending_agent().await;
    let mut page = Channel::open(&served).await;
    let call = json!({"id":"b","fn":"api.connection","args":null}).to_string();
    page.socket
        .send(Message::Binary(call.into_bytes().into()))
        .await
        .unwrap();
    page.send_raw(&json!({"id":"t","fn":"api.connection","args":null}).to_string())
        .await;
    let reply = tokio::time::timeout(Duration::from_secs(2), page.next())
        .await
        .expect("the channel must stay open after a binary frame");
    assert_eq!(reply["id"], "t");
    assert_eq!(reply["value"], page.id);
}

async fn agent_result(w: &Served, stream: &str) -> String {
    for _ in 0..200 {
        let value = w.call("api.read-result", json!({"sid":stream}), None).await;
        if let Some(text) = value["value"].as_str() {
            return text.to_owned();
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("agent access stream had no result");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "slow: S457 full WASM stream lifecycle"]
async fn ac85_access_questions_are_bound_to_the_page_channel_and_ephemeral() {
    let w = serve_agent().await;
    let mut page = Channel::open(&w).await;
    assert_eq!(
        page.call("api.connection", Value::Null).await["value"],
        page.id
    );
    assert_eq!(
        w.call("api.connection", Value::Null, None).await["value"],
        Value::Null
    );
    assert_eq!(
        w.call("api.manage", Value::Null, None).await["value"],
        json!({"err":"not-page"})
    );
    assert_eq!(
        call_as(
            w.host(),
            Caller::Mod(local("agent")),
            "agent",
            "api.manage",
            Value::Null
        )
        .unwrap(),
        json!({"err":"not-page"})
    );
    page.call("api.after", Value::Null).await;
    assert_eq!(agent_result(&w, "timer-result").await, "not-page");
    let unknown = page
        .call(
            "api.allow",
            json!({"client":"local/missing","profile":"p","reach":"read"}),
        )
        .await;
    assert_eq!(unknown["value"], json!({"err":"no-mod"}));
    assert_eq!(
        page.call(
            "api.allow",
            json!({"client":"local/agent","profile":"p","reach":"read"})
        )
        .await["value"],
        json!({"err":"no-mod"})
    );
    assert_eq!(
        page.call("api.store", json!({"profile":"p","text":"x".repeat(4097)}))
            .await["value"],
        json!({"err":"too-large"})
    );
    assert_eq!(
        page.call(
            "api.store",
            json!({"profile":"p","text":"\u{e9}".repeat(2049)})
        )
        .await["value"],
        json!({"err":"too-large"})
    );
    for profile in ["p".repeat(65), "bad/profile".to_owned()] {
        assert_eq!(
            page.call("api.store", json!({"profile":profile,"text":"x"}))
                .await["value"],
            json!({"err":"too-large"})
        );
    }
    assert_eq!(
        page.call(
            "api.allow",
            json!({"client":"local/relay","profile":"p","reach":"x".repeat(4097)})
        )
        .await["value"],
        json!({"err":"too-large"})
    );
    let refused = page.call("api.manage", Value::Null).await["value"]["ok"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        agent_result(&w, &format!("ended/{refused}")).await,
        "consent-refused:manage"
    );
    w.host()
        .set_fake_agent_access("profile-manager", watane_host::ConsentAnswer::Granted);
    w.host()
        .set_fake_agent_access("profile-access", watane_host::ConsentAnswer::Granted);
    w.host()
        .set_fake_agent_access("profile-change", watane_host::ConsentAnswer::Refused);
    let exact = format!("{}\u{202e}\n", "x".repeat(4092));
    assert_eq!(exact.len(), 4096);
    assert!(
        page.call("api.store", json!({"profile":"p","text":exact}))
            .await["value"]["ok"]
            .is_string()
    );
    let manager = page.call("api.manage", Value::Null).await["value"]["ok"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(agent_result(&w, &manager).await, r#"{"type":"granted"}"#);
    assert_eq!(w.host().profile_manager_leases().len(), 1);
    let access = page
        .call(
            "api.allow",
            json!({"client":"local/relay","profile":"p","reach":"read"}),
        )
        .await["value"]["ok"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(agent_result(&w, &access).await, r#"{"type":"granted"}"#);
    let store = page
        .call("api.store", json!({"profile":"p","text":"read"}))
        .await["value"]["ok"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        agent_result(&w, &format!("ended/{store}")).await,
        "consent-refused:store:p"
    );
    w.host().end_profile_manager(&page.id);
    assert_eq!(
        agent_result(&w, &format!("ended/{manager}")).await,
        "closed"
    );
    let manager2 = page.call("api.manage", Value::Null).await["value"]["ok"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(agent_result(&w, &manager2).await, r#"{"type":"granted"}"#);
    drop(page);
    assert_eq!(
        agent_result(&w, &format!("ended/{manager2}")).await,
        "closed"
    );
    let installed = std::fs::read_to_string(crate::active_catalog(w._env.dir.path())).unwrap();
    assert!(
        !installed.contains("profilemanager")
            && !installed.contains("profileaccess")
            && !installed.contains("profilechange")
    );
    w.served.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "slow: S457 full WASM stream lifecycle"]
async fn ac85_pending_questions_end_when_client_install_or_page_channel_ends() {
    let w = serve_pending_agent().await;
    let mut page = Channel::open(&w).await;
    let access = page
        .call(
            "api.allow",
            json!({"client":"local/relay","profile":"p","reach":"read"}),
        )
        .await["value"]["ok"]
        .as_str()
        .unwrap()
        .to_owned();
    w.host().remove(&local("relay"), false).unwrap();
    assert_eq!(
        agent_result(&w, &format!("ended/{access}")).await,
        "consent-refused:profile:local/relay:p"
    );
    let manager = page.call("api.manage", Value::Null).await["value"]["ok"]
        .as_str()
        .unwrap()
        .to_owned();
    drop(page);
    assert_eq!(
        agent_result(&w, &format!("ended/{manager}")).await,
        "consent-refused:manage"
    );
    w.served.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "slow: S457 full WASM stream lifecycle"]
async fn ac85_a_fifth_open_question_on_one_page_channel_is_refused() {
    let w = serve_pending_agent().await;
    let mut page = Channel::open(&w).await;
    for _ in 0..4 {
        let asked = page.call("api.manage", Value::Null).await;
        assert!(asked["value"]["ok"].is_string(), "{asked}");
    }
    assert_eq!(
        page.call("api.manage", Value::Null).await["value"],
        json!({"err":"too-many"})
    );
    w.served.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "slow: S457 full WASM stream lifecycle"]
async fn ac85_a_question_for_a_disabled_origin_client_is_refused() {
    let w = serve_pending_agent().await;
    let mut page = Channel::open(&w).await;
    w.host().disable(&local("relay")).unwrap();
    assert_eq!(
        page.call(
            "api.allow",
            json!({"client":"local/relay","profile":"p","reach":"read"})
        )
        .await["value"],
        json!({"err":"no-mod"})
    );
    w.served.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "slow: S457 full WASM stream lifecycle"]
async fn ac85_the_profile_manager_lease_ends_after_30_minutes() {
    let w = serve_agent().await;
    let clock = TestClock::new();
    w.host().set_test_clock(clock.clone());
    w.host()
        .set_fake_agent_access("profile-manager", watane_host::ConsentAnswer::Granted);
    let mut page = Channel::open(&w).await;
    let manager = page.call("api.manage", Value::Null).await["value"]["ok"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(agent_result(&w, &manager).await, r#"{"type":"granted"}"#);
    assert_eq!(w.host().profile_manager_leases().len(), 1);
    clock.advance(Duration::from_secs(1799));
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(w.host().profile_manager_leases().len(), 1);
    clock.advance(Duration::from_secs(1));
    assert_eq!(
        agent_result(&w, &format!("ended/{manager}")).await,
        "closed"
    );
    assert!(w.host().profile_manager_leases().is_empty());
    w.served.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
// HOST-F-62 (part): checks the first message gives a 32 hex connection id, a stream opened on the socket delivers its items and end to that page, an ordinary `/call` gets `not-yours` and a `connection` field in it is `bad_request` (also another connection's id), and a closed channel ends its streams `gone`; not the lossless queue under load or a channel message naming another connection (siblings).
// HOST-F-65 (part): checks an ordinary `/call` body with a field `caller` is refused 400; not the identities themselves (siblings in requests.rs).
async fn ac5_s52_a_page_is_a_consumer_through_its_connection_id_host_f_62_host_f_65() {
    let w = serve_relay().await;
    let mut page = Channel::open(&w).await;
    let opened = page.call("api.open", json!(null)).await;
    let s = opened["value"]["ok"].as_str().unwrap().to_owned();
    assert_eq!(s.len(), 32);
    let pushed = w.call("api.push", json!({"s": s, "text": "x"}), None).await;
    assert_eq!(pushed, json!({"value": {"ok": null}}));
    assert_eq!(
        page.next().await,
        json!({"type":"stream","stream":s,"items":[{"seq":1,"body":"x"}]})
    );
    w.call("api.close", json!({"s": s}), None).await;
    assert_eq!(
        page.next().await,
        json!({"type":"stream-end","stream":s,"outcome":"closed"})
    );
    // No id: the stream is not the page's.
    let no_id = w.call("api.open", json!(null), None).await;
    assert_eq!(no_id, json!({"value": {"err": "not-yours"}}));
    // An ordinary call cannot claim even a live connection id.
    let claimed = w.call("api.open", json!(null), Some(&page.id)).await;
    assert_eq!(claimed["error"]["code"], "bad_request");
    // Another connection cannot be selected by naming its id in an ordinary call.
    let other = Channel::open(&w).await;
    let claimed = w.call("api.open", json!(null), Some(&other.id)).await;
    assert_eq!(claimed["error"]["code"], "bad_request");
    let wrong = w.call("api.open", json!(null), Some(&"0".repeat(32))).await;
    assert_eq!(wrong["error"]["code"], "bad_request");
    // A field `caller` is still refused.
    let response = w
        .client
        .post(format!("{}/call", w.origin))
        .header("Origin", &w.origin)
        .json(&json!({"fn":"api.who","args":null,"caller":"mod:x"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 400);
    // A `connection` that is not 32 hex characters is refused (8.2).
    for bad in [json!("0".repeat(31)), json!("g".repeat(32)), json!(1)] {
        let response = w
            .client
            .post(format!("{}/call", w.origin))
            .header("Origin", &w.origin)
            .json(&json!({"fn":"api.who","args":null,"connection":bad}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 400, "{bad}");
    }
    // A closed connection ends its streams `gone`.
    let opened = page.call("api.open", json!(null)).await;
    let s2 = opened["value"]["ok"].as_str().unwrap().to_owned();
    drop(page);
    let host = Arc::clone(w.host());
    let expected = format!("{s2} gone");
    wait_async("gone", move || {
        lines(&host, "api.ended").contains(&expected)
    })
    .await;
    let ended = lines(w.host(), "api.ended");
    assert_eq!(ended, [format!("{s} closed"), format!("{s2} gone")]);
    w.served.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
// HOST-F-62 (part): checks the queue of one connection keeps 20 items pushed while the page reads nothing, in order and numbered from 1; not the 16 MiB end of a queue that is not read (a sibling checks it).
async fn ac5_s52_a_connections_queue_keeps_every_item_in_order_host_f_62() {
    let w = serve_relay().await;
    let mut page = Channel::open(&w).await;
    let opened = page.call("api.open", json!(null)).await;
    let s = opened["value"]["ok"].as_str().unwrap().to_owned();
    for i in 1..=20 {
        let pushed = w
            .call("api.push", json!({"s": s, "text": format!("m{i}")}), None)
            .await;
        assert_eq!(pushed, json!({"value": {"ok": null}}));
    }
    let mut got: Vec<(u64, String)> = vec![];
    while got.len() < 20 {
        let m = tokio::time::timeout(Duration::from_secs(10), page.next())
            .await
            .expect("an item of the queue never arrived");
        assert_eq!(m["type"], "stream");
        assert_eq!(m["stream"], s);
        for item in m["items"].as_array().unwrap() {
            got.push((
                item["seq"].as_u64().unwrap(),
                item["body"].as_str().unwrap().to_owned(),
            ));
        }
    }
    let expected: Vec<(u64, String)> = (1..=20).map(|i| (i, format!("m{i}"))).collect();
    assert_eq!(got, expected);
    drop(page);
    w.served.shutdown().await;
}

pub(crate) async fn wait_async(what: &'static str, check: impl Fn() -> bool + Send + 'static) {
    tokio::task::spawn_blocking(move || wait(what, Duration::from_secs(15), check))
        .await
        .unwrap();
}

// A stalled host call must fail this test even when the Tokio runtime is shutting down.
// A timed-out std thread is detached; unlike spawn_blocking it cannot hold runtime drop.
async fn page_call_bounded<T: Send + 'static>(
    what: &'static str,
    call: impl FnOnce() -> T + Send + 'static,
) -> T {
    let (done, result) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let _ = done.send(call());
    });
    tokio::time::timeout(Duration::from_secs(20), result)
        .await
        .unwrap_or_else(|_| panic!("timed out waiting for {what}"))
        .unwrap_or_else(|_| panic!("{what} thread ended without a result"))
}

#[tokio::test]
// HOST-F-60 (part): checks a page consumer that stops reading gets `full` pushes and its stream ends `lagging` at 11 s on the test clock as the producer reads it; not the 256-item or 4 MiB limit, a real 10 s, or that the page is told.
async fn ac3_s50_a_page_that_takes_a_few_items_and_stops_ends_lagging_host_f_60() {
    let w = serve_relay().await;
    let clock = TestClock::new();
    w.host().set_test_clock(clock.clone());
    let mut page = tokio::time::timeout(Duration::from_secs(20), Channel::open(&w))
        .await
        .expect("page connection timed out");
    let opened = tokio::time::timeout(Duration::from_secs(20), page.call("api.open", json!(null)))
        .await
        .expect("page open timed out");
    let s = opened["value"]["ok"].as_str().unwrap().to_owned();
    let body = "x".repeat(64 << 10);
    let host = Arc::clone(w.host());
    let stream = s.clone();
    let text = body.clone();
    // Queue both items while the single-threaded server is paused here. When
    // it resumes, the page receives one batch containing both items. This
    // forced the old two-message wait to hang.
    let (done, result) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let push = |host: &Arc<Host>| relay(host, "api.push", json!({"s": stream, "text": text}));
        assert_eq!(push(&host), json!({"ok":null}));
        assert_eq!(push(&host), json!({"ok":null}));
        let _ = done.send(host);
    });
    let pushed = result
        .recv_timeout(Duration::from_secs(20))
        .expect("the first two pushes stalled");
    let m = tokio::time::timeout(Duration::from_secs(20), page.next())
        .await
        .expect("page did not receive its initial stream items");
    assert_eq!(m["type"], "stream");
    assert_eq!(m["stream"], s);
    assert_eq!(m["items"].as_array().expect("stream items").len(), 2);
    let host = pushed;
    let stream = s.clone();
    let full = page_call_bounded("page backpressure", move || {
        let body = "x".repeat(1 << 20);
        // A socket may absorb several sends before it backs up. Bound both the
        // count and each host call, so a broken page transport fails promptly.
        for attempt in 1..=64 {
            let r = relay(&host, "api.push", json!({"s": stream, "text": body}));
            if r["err"] == "full" {
                return true;
            }
            assert!(r["err"].is_null(), "push {attempt} ended without full: {r}");
        }
        false
    })
    .await;
    assert!(full, "the page accepted 64 MiB without stream backpressure");
    clock.advance(Duration::from_secs(11));
    let host = Arc::clone(w.host());
    let expected = format!("{s} lagging");
    page_call_bounded("lagging", move || {
        wait("lagging", Duration::from_secs(19), || {
            lines(&host, "api.ended").contains(&expected)
        });
    })
    .await;
    drop(page);
    tokio::time::timeout(Duration::from_secs(20), w.served.shutdown())
        .await
        .expect("server shutdown timed out");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
// HOST-F-61 (part): checks a page connection that reads nothing past 16 MiB ends and each of its 8 streams ends `lagging` as the producer reads it; not the 128 MiB origin or 512 MiB host cap (siblings).
async fn ac4_s51_a_page_connection_past_16_mib_ends_and_its_streams_end_lagging_host_f_61() {
    let w = serve_relay().await;
    let mut page = Channel::open(&w).await;
    let mut ids = vec![];
    for _ in 0..8 {
        let opened = page.call("api.open", json!(null)).await;
        ids.push(opened["value"]["ok"].as_str().unwrap().to_owned());
    }
    let host = Arc::clone(w.host());
    let streams = ids.clone();
    // The page reads nothing: 1 MiB items into 8 streams pass 16 MiB and the socket buffers.
    tokio::task::spawn_blocking(move || {
        let text = "x".repeat(1 << 20);
        let start = Instant::now();
        'outer: loop {
            for s in &streams {
                let r = relay(&host, "api.push", json!({"s": s, "text": text}));
                if r["err"] == "unknown-stream" {
                    break 'outer;
                }
            }
            assert!(start.elapsed() < Duration::from_secs(60), "never ended");
        }
    })
    .await
    .unwrap();
    let host = Arc::clone(w.host());
    let expected: Vec<String> = ids.iter().map(|s| format!("{s} lagging")).collect();
    wait_async("lagging", move || {
        let ended = lines(&host, "api.ended");
        expected.iter().all(|e| ended.contains(e))
    })
    .await;
    drop(page);
    w.served.shutdown().await;
}

// ---- the other rules of 19.2 ---------------------------------------------------------

#[test]
#[ignore = "slow: S457 full WASM stream lifecycle"]
fn ac10_hand_off_moves_a_host_stream_to_a_mod_that_exports_stream_sink() {
    let env = Env::relay();
    for round in 0..20 {
        let s = test_stream(&env.host);
        let payloads = ["a", "b", "c"].map(|item| format!("{round}:{item}"));
        defer_first(&env.host, &s, payloads[0].as_bytes());
        s.push(payloads[1].as_bytes()).unwrap();
        let hand_off = |caller: Caller| {
            call_as(
                &env.host,
                caller,
                "relay",
                "api.hand-off",
                json!({"s": s.id()}),
            )
            .unwrap()
        };
        // The page, and a mod without `stream-sink`, are `not-yours`; the stream stays.
        assert_eq!(hand_off(Caller::Page), json!({"err":"not-yours"}));
        assert_eq!(
            hand_off(Caller::Mod(local("relay-front"))),
            json!({"err":"not-yours"})
        );
        assert_eq!(hand_off(Caller::Mod(local("relay"))), json!({"ok":null}));
        // Once only.
        assert_eq!(
            hand_off(Caller::Mod(local("relay"))),
            json!({"err":"not-yours"})
        );
        // The queued items go with it and the numbering goes on.
        set_mode(&env.host, "taken");
        resume(&env.host, &s);
        s.push(payloads[2].as_bytes()).unwrap();
        let prefix = format!("{round}:");
        wait("all three", Duration::from_secs(10), || {
            lines(&env.host, "api.received")
                .into_iter()
                .filter(|item| item.starts_with(&prefix))
                .eq(payloads.iter().cloned())
        });
        // The callback commits its state before the stream driver records the delivery.
        wait("delivery of sequence 3", Duration::from_secs(10), || {
            s.deliveries()
                .last()
                .and_then(|delivery| delivery.seqs.last())
                == Some(&3)
        });
        s.close("closed");
        wait("stream closed", Duration::from_secs(10), || {
            s.ended().is_some()
        });
    }
    // A mod stream cannot be handed off.
    let own = call_as(
        &env.host,
        Caller::Mod(local("relay")),
        "relay",
        "api.open",
        json!(null),
    )
    .unwrap()["ok"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        call_as(
            &env.host,
            Caller::Mod(local("relay")),
            "relay",
            "api.hand-off",
            json!({"s": own})
        )
        .unwrap(),
        json!({"err":"not-yours"})
    );
}

#[test]
#[ignore = "slow: S457 full WASM stream lifecycle"]
fn ac10_ready_runs_once_when_a_full_stream_drops_below_half() {
    let env = Env::relay();
    set_mode(&env.host, "defer");
    let call = |function: &str, args: Value| {
        call_as(
            &env.host,
            Caller::Mod(local("relay")),
            "relay",
            function,
            args,
        )
        .unwrap()
    };
    let own = call("api.open", json!(null))["ok"]
        .as_str()
        .unwrap()
        .to_owned();
    let quiet = call("api.open", json!(null))["ok"]
        .as_str()
        .unwrap()
        .to_owned();
    for i in 0..256 {
        assert_eq!(
            call("api.push", json!({"s": own, "text": format!("{i}")})),
            json!({"ok":null}),
            "{i}"
        );
    }
    assert_eq!(
        call("api.push", json!({"s": own, "text": "x"})),
        json!({"err":"full"})
    );
    settle();
    assert!(lines(&env.host, "api.ended").is_empty());
    set_mode(&env.host, "taken");
    assert_eq!(call("api.resume", json!({"s": own})), json!({"ok":null}));
    wait("ready", Duration::from_secs(10), || {
        lines(&env.host, "api.ended").contains(&format!("{own} ready"))
    });
    settle();
    // Once, and only for the stream whose push failed.
    assert_eq!(lines(&env.host, "api.ended"), [format!("{own} ready")]);
    let _ = quiet;
}

#[test]
#[ignore = "slow: S457 full WASM stream lifecycle"]
fn ac10_a_forwarding_mod_defers_on_full_and_resumes_on_ready_in_order() {
    let env = Env::relay();
    let up = test_stream(&env.host);
    set_mode(&env.host, "defer");
    let down = call_as(
        &env.host,
        Caller::Mod(local("relay")),
        "relay",
        "api.open",
        json!(null),
    )
    .unwrap()["ok"]
        .as_str()
        .unwrap()
        .to_owned();
    relay(
        &env.host,
        "api.forward",
        json!({"up": up.id(), "down": down, "write": false}),
    );
    let mut sent = 0;
    let resend_deadline = Instant::now() + Duration::from_secs(20);
    while sent < 300 {
        match up.push(format!("{sent:03}").as_bytes()) {
            Ok(()) => sent += 1,
            // Full can precede the relay's deferral. Retry this item until
            // the relay defers, then send it after the downstream resumes.
            Err(watane_host::StreamError::Full) => {
                if up
                    .deliveries()
                    .iter()
                    .any(|d| d.answer == DeliveryAnswer::Deferred)
                {
                    break;
                }
                assert!(Instant::now() < resend_deadline, "upstream stayed full");
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => panic!("upstream push failed: {error:?}"),
        }
    }
    wait("a deferral", Duration::from_secs(10), || {
        up.deliveries()
            .iter()
            .any(|d| d.answer == DeliveryAnswer::Deferred)
    });
    set_mode(&env.host, "taken");
    assert_eq!(
        relay(&env.host, "api.resume", json!({"s": down})),
        json!({"ok":null})
    );
    while sent < 300 {
        match up.push(format!("{sent:03}").as_bytes()) {
            Ok(()) => sent += 1,
            Err(watane_host::StreamError::Full) => {
                assert!(Instant::now() < resend_deadline, "upstream stayed full");
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => panic!("upstream push failed after resume: {error:?}"),
        }
    }
    let expected: Vec<String> = (0..300).map(|i| format!("{i:03}")).collect();
    wait("all items", Duration::from_secs(20), || {
        lines(&env.host, "api.received").len() == 300
    });
    assert_eq!(lines(&env.host, "api.received"), expected);
    // When the downstream ends, the mod resumes the deferred upstream.
    set_mode(&env.host, "defer");
    let down2 = call_as(
        &env.host,
        Caller::Mod(local("relay")),
        "relay",
        "api.open",
        json!(null),
    )
    .unwrap()["ok"]
        .as_str()
        .unwrap()
        .to_owned();
    let up2 = test_stream(&env.host);
    relay(
        &env.host,
        "api.forward",
        json!({"up": up2.id(), "down": down2, "write": false}),
    );
    for i in 0..257 {
        let _ = up2.push(format!("{i}").as_bytes());
    }
    // Fill `down2` through the forward, then close it.
    wait("the second deferral", Duration::from_secs(10), || {
        up2.paused()
    });
    relay(&env.host, "api.close", json!({"s": down2}));
    wait("resumed", Duration::from_secs(10), || {
        up2.deliveries()
            .iter()
            .any(|d| d.answer == DeliveryAnswer::Taken)
    });
}

#[test]
fn ac10_a_consumer_has_at_most_32_open_streams() {
    let env = Env::relay();
    for _ in 0..31 {
        let r = call_as(
            &env.host,
            Caller::Mod(local("relay")),
            "relay",
            "api.open",
            json!(null),
        )
        .unwrap();
        assert!(r["ok"].is_string());
    }
    let last = test_stream(&env.host);
    let r = call_as(
        &env.host,
        Caller::Mod(local("relay")),
        "relay",
        "api.open",
        json!(null),
    )
    .unwrap();
    assert_eq!(r, json!({"err":"full"}));
    drop(last);
    assert_eq!(
        env.host
            .test_stream(TestConsumer::Mod(local("relay")))
            .unwrap_err(),
        StreamError::Full
    );
}

#[test]
#[ignore = "slow: S457 full WASM stream lifecycle"]
fn ac10_an_item_past_4_mib_is_too_large() {
    let env = Env::relay();
    let s = call_as(
        &env.host,
        Caller::Mod(local("relay")),
        "relay",
        "api.open",
        json!(null),
    )
    .unwrap()["ok"]
        .as_str()
        .unwrap()
        .to_owned();
    set_mode(&env.host, "defer");
    let push = |n: usize| {
        relay(
            &env.host,
            "api.push",
            json!({"s": s, "text": "x".repeat(n)}),
        )
    };
    assert_eq!(push((4 << 20) + 1), json!({"err":"too-large"}));
    assert_eq!(push(4 << 20), json!({"ok":null}));
}

#[test]
#[ignore = "slow: S457 full WASM stream lifecycle"]
fn ac10_opening_needs_a_call_link_a_mod_caller_or_the_pages_connection() {
    let env = Env::relay();
    // A page call without a live connection, and an agent, are `not-yours`.
    assert_eq!(
        relay(&env.host, "api.open", json!(null)),
        json!({"err":"not-yours"})
    );
    let agent = call_as(
        &env.host,
        Caller::Agent(watane_host::Handle::parse("h1").unwrap()),
        "relay",
        "api.open",
        json!(null),
    )
    .unwrap();
    assert_eq!(agent, json!({"err":"not-yours"}));
    // A mod caller without `stream-sink` opens nothing for itself.
    let front = call_as(
        &env.host,
        Caller::Mod(local("relay-front")),
        "relay",
        "api.open",
        json!(null),
    )
    .unwrap();
    assert_eq!(front, json!({"err":"not-yours"}));
}

#[test]
#[ignore = "slow: S457 full WASM stream lifecycle"]
fn ac10_the_hop_limit_drops_an_item_that_has_been_forwarded_eight_times() {
    let env = Env::relay();
    let open = || {
        call_as(
            &env.host,
            Caller::Mod(local("relay")),
            "relay",
            "api.open",
            json!(null),
        )
        .unwrap()["ok"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let source = test_stream(&env.host);
    let chain: Vec<String> = (0..8).map(|_| open()).collect();
    let forward = |up: &str, down: &str| {
        relay(
            &env.host,
            "api.forward",
            json!({"up": up, "down": down, "write": false}),
        );
    };
    forward(source.id(), &chain[0]);
    // The push to chain[k] has hop k + 1; chain[6] is the last that is under the limit of 8.
    for k in 0..6 {
        forward(&chain[k], &chain[k + 1]);
    }
    source.push(b"hop").unwrap();
    wait("the item at chain[6]", Duration::from_secs(10), || {
        lines(&env.host, "api.received") == ["hop"]
    });
    // One hop more: chain[6] forwards to chain[7], and the item is dropped there.
    forward(&chain[6], &chain[7]);
    source.push(b"late").unwrap();
    settle();
    settle();
    assert_eq!(lines(&env.host, "api.received"), ["hop"]);
}

#[test]
#[ignore = "slow: S457 full WASM stream lifecycle"]
fn ac10_disabling_or_removing_the_consumer_ends_the_stream_gone() {
    let env = Env::relay();
    let a = test_stream(&env.host);
    env.host.disable(&local("relay")).unwrap();
    assert_eq!(a.ended(), Some(json!("gone")));
    env.host.enable(&local("relay")).unwrap();
    let b = test_stream(&env.host);
    env.host.remove(&local("relay"), false).unwrap();
    assert_eq!(b.ended(), Some(json!("gone")));
}

#[test]
#[ignore = "slow: S457 full WASM stream lifecycle"]
fn ac10_close_with_a_host_only_outcome_ends_failed() {
    let env = Env::relay();
    let s = test_stream(&env.host);
    s.close("gone");
    assert_eq!(
        s.ended(),
        Some(json!({"failed": "gone is the host's outcome"}))
    );
    let t = test_stream(&env.host);
    t.close("closed");
    assert_eq!(t.ended(), Some(json!("closed")));
    // A mod's `close` the same way.
    let own = call_as(
        &env.host,
        Caller::Mod(local("relay")),
        "relay",
        "api.open",
        json!(null),
    )
    .unwrap()["ok"]
        .as_str()
        .unwrap()
        .to_owned();
    set_mode(&env.host, "close-gone");
    relay(&env.host, "api.close", json!({"s": own}));
    wait("the line", Duration::from_secs(10), || {
        lines(&env.host, "api.ended").contains(&format!("{own} failed"))
    });
}

#[test]
// HOST-F-63 (part): checks a push made by a nested call of a chain whose top-level call fails reaches no consumer; not timers, `claude` starts, stream opens, defer or the durable commit (siblings check the first three).
fn ac10_a_pushed_item_is_dropped_with_its_chain_when_the_front_mod_fails_host_f_63() {
    let env = Env::relay();
    set_mode(&env.host, "taken");
    let s = call_as(
        &env.host,
        Caller::Mod(local("relay")),
        "relay",
        "api.open",
        json!(null),
    )
    .unwrap()["ok"]
        .as_str()
        .unwrap()
        .to_owned();
    let err = call_as(
        &env.host,
        Caller::Page,
        "relay-front",
        "api.push-then-fail",
        json!({"s": s, "text": "x"}),
    )
    .unwrap_err();
    assert_eq!(err.code, watane_host::CallCode::Trap);
    settle();
    assert_eq!(lines(&env.host, "api.received"), Vec::<String>::new());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ac5_disabling_the_pages_mod_writes_stream_end_gone_before_the_connection_closes() {
    let w = serve_relay().await;
    let mut page = Channel::open(&w).await;
    let mut ids = vec![];
    for _ in 0..2 {
        let opened = page.call("api.open", json!(null)).await;
        ids.push(opened["value"]["ok"].as_str().unwrap().to_owned());
    }
    let host = Arc::clone(w.host());
    tokio::task::spawn_blocking(move || host.disable(&local("relay")).unwrap())
        .await
        .unwrap();
    let mut ended = vec![];
    for _ in 0..2 {
        let m = page.next().await;
        assert_eq!(m["type"], "stream-end", "{m}");
        assert_eq!(m["outcome"], "gone");
        ended.push(m["stream"].as_str().unwrap().to_owned());
    }
    ended.sort();
    ids.sort();
    assert_eq!(ended, ids);
    // Then the connection ends.
    let rest = tokio::time::timeout(Duration::from_secs(5), page.socket.next())
        .await
        .unwrap();
    assert!(matches!(
        rest,
        None | Some(Err(_)) | Some(Ok(Message::Close(_)))
    ));
    w.served.shutdown().await;
}
