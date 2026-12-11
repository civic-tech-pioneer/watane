//! H1: the stream table, FIFO delivery to consumers, batches, `taken`/`defer`, the lag
//! clock, the deferral backstop, byte budgets, ends and page connections
//! (TECHNICAL 19.2, 8.4, 9.3).

#![cfg_attr(
    not(feature = "test-streams"),
    allow(dead_code, reason = "the test streams of 19.9 use them")
)]

use super::{Effect, ModRef};
use crate::runtime::call::{Args, Start, Who, run_start};
use crate::{Caller, Host, LocalName};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::task::Waker;
use std::time::{Duration, Instant};
use wasmtime::component::Val;
use watane_pkg::InterfaceName;

pub(crate) const MAX_ITEMS: usize = 256;
pub(crate) const MAX_BYTES: usize = 4 << 20;
pub(crate) const MAX_ITEM: usize = 4 << 20;
const BATCH_ITEMS: usize = 256;
const BATCH_BYTES: usize = 1 << 20;
const ORIGIN_BUDGET: usize = 128 << 20;
const HOST_BUDGET: usize = 512 << 20;
/// The most a close item (`ask-resolved`) can take: a decimal `u64` id, `by` and `outcome` from
/// fixed sets.
pub(crate) const CLOSE_RESERVE: usize = 128;
const CONN_BUDGET: usize = 16 << 20;
pub(crate) const MAX_OPEN: usize = 32;
const LAG: Duration = Duration::from_secs(10);
const BACKSTOP: Duration = Duration::from_secs(300);
pub(crate) const STREAM_SINK: &str = "watane:host/stream-sink@0.1.0";
pub(crate) const STREAM_PRODUCER: &str = "watane:host/stream-producer@0.1.0";

/// The WIT `stream-error` (19.1).
#[derive(Debug, Clone, PartialEq)]
pub enum StreamError {
    NotYours,
    UnknownStream,
    Full,
    TooLarge,
}
impl StreamError {
    pub(crate) fn case(&self) -> &'static str {
        match self {
            Self::NotYours => "not-yours",
            Self::UnknownStream => "unknown-stream",
            Self::Full => "full",
            Self::TooLarge => "too-large",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Consumer {
    Mod(ModRef),
    /// A 0.2.0 component reader takes items directly from the bounded hub.
    V2(ModRef),
    Page {
        conn: String,
        local: LocalName,
    },
    /// Test only: takes a batch only when the test asks (19.9).
    Held {
        origin: String,
    },
}
impl Consumer {
    /// The key of the 32-streams limit; none for a held consumer.
    pub fn key(&self) -> Option<String> {
        match self {
            Self::Mod(m) | Self::V2(m) => Some(m.identity.clone()),
            Self::Page { conn, .. } => Some(format!("page:{conn}")),
            Self::Held { .. } => None,
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Producer {
    Host,
    Mod(ModRef),
}

#[derive(Clone, Debug)]
struct Item {
    seq: u64,
    body: Vec<u8>,
    hop: u8,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Idle,
    Queued,
    Running,
}
#[derive(Debug)]
struct Stream {
    consumer: Consumer,
    producer: Producer,
    origin: String,
    /// The install generation of the origin client when the stream opened (19, Terms).
    origin_gen: Option<u64>,
    next_seq: u64,
    queue: VecDeque<Item>,
    bytes: usize,
    /// Bytes held in the budgets for the closes of the asks and checks that are open (19.2).
    reserved: usize,
    state: State,
    retry_len: Option<usize>,
    failed_once: bool,
    deferred: Option<Instant>,
    full_since: Option<Instant>,
    /// The refused push or open: its item bytes, and the reserve it asked for (19.2, In flight).
    needs_ready: Option<(usize, usize)>,
    closing: Option<Value>,
    producer_told: bool,
    handed_off: bool,
    /// How many times the stream changed consumer: a `cancel` or `resume` recorded at another
    /// count is stale, even if the consumer is the same again (19.6, At apply).
    handoffs: u32,
    test: bool,
    /// The consumer's `Call` link interface that `open` ran through (19.2, Ends).
    via: Option<InterfaceName>,
}
impl Stream {
    fn new(
        consumer: Consumer,
        producer: Producer,
        (origin, origin_gen): (String, Option<u64>),
        test: bool,
        via: Option<InterfaceName>,
    ) -> Self {
        Self {
            consumer,
            producer,
            origin,
            origin_gen,
            next_seq: 1,
            queue: VecDeque::new(),
            bytes: 0,
            reserved: 0,
            state: State::Idle,
            retry_len: None,
            failed_once: false,
            deferred: None,
            full_since: None,
            needs_ready: None,
            closing: None,
            producer_told: false,
            handed_off: false,
            handoffs: 0,
            test,
            via,
        }
    }
}

/// What a call may know of a stream (19.2, checks of the call).
#[derive(Clone, Debug)]
pub(crate) struct Info {
    pub consumer: Consumer,
    pub producer: Producer,
    pub origin: String,
    pub handed_off: bool,
    pub handoffs: u32,
}

#[derive(Debug)]
struct Conn {
    local: LocalName,
    async_messages: VecDeque<String>,
    async_bytes: usize,
    streams: Vec<String>,
    ends: VecDeque<(String, Value)>,
    written: Option<(String, usize)>,
    waker: Option<Waker>,
    ended: bool,
    turn: usize,
}

#[derive(Debug)]
enum Notify {
    SinkEnded(Value),
    ProducerEnded(Value),
    Ready,
}
#[derive(Debug)]
enum Task {
    Items(String),
    Notify {
        sid: String,
        origin: String,
        origin_gen: Option<u64>,
        what: Notify,
    },
}

/// How an `items` call came back (19.9).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DeliveryAnswer {
    Taken,
    Deferred,
    Failed,
}
/// One `items` call of a test stream (19.9).
#[derive(Debug, Clone, PartialEq)]
pub struct Delivery {
    pub seqs: Vec<u64>,
    pub answer: DeliveryAnswer,
}

#[derive(Debug)]
struct ClockShared {
    now: Mutex<Instant>,
    hub: Mutex<Option<Weak<Hub>>>,
}
/// The clock of the lag clock and the deferral backstop (19.2). Real unless a test replaces it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Clock(Option<Arc<ClockShared>>);
impl Clock {
    fn now(&self) -> Instant {
        self.0.as_ref().map_or_else(Instant::now, |c| {
            *c.now
                .lock()
                .expect("lock poisoned: another thread panicked while holding it")
        })
    }
}
/// A clock that tests move (19.9).
#[derive(Clone, Debug)]
pub struct TestClock(Arc<ClockShared>);
impl Default for TestClock {
    fn default() -> Self {
        Self::new()
    }
}
impl TestClock {
    pub fn new() -> Self {
        Self(Arc::new(ClockShared {
            now: Mutex::new(Instant::now()),
            hub: Mutex::new(None),
        }))
    }
    pub fn advance(&self, by: Duration) {
        *self
            .0
            .now
            .lock()
            .expect("lock poisoned: another thread panicked while holding it") += by;
        let hub = self
            .0
            .hub
            .lock()
            .expect("lock poisoned: another thread panicked while holding it")
            .clone();
        if let Some(hub) = hub.and_then(|h| h.upgrade()) {
            let _guard = hub.lock();
            hub.cv.notify_all();
        }
    }
}

#[derive(Default)]
struct Inner {
    streams: HashMap<String, Stream>,
    /// A bridge takes this outcome after its final queued item.
    ended_v2: HashMap<String, Value>,
    open: HashMap<String, usize>,
    origin_bytes: HashMap<String, usize>,
    host_bytes: usize,
    conns: HashMap<String, Conn>,
    used_conn_ids: HashSet<String>,
    tasks: BTreeMap<LocalName, VecDeque<Task>>,
    busy: HashSet<LocalName>,
    waiting: BTreeSet<String>,
    /// A ready scan found the chains gate or a log busy: the worker owes it (19.2, In flight).
    scan_owed: bool,
    clock: Clock,
    ended_host: HashMap<String, Value>,
    deliveries: HashMap<String, Vec<Delivery>>,
    /// The host, once `start` ran: the chains in flight whose pending bytes a ready scan counts.
    host: Option<Weak<Host>>,
    /// Run when a host stream ends: the claude session kills its process group (19.3).
    on_end: HashMap<String, Box<dyn FnOnce() + Send>>,
}

pub(crate) struct Hub {
    inner: Mutex<Inner>,
    cv: Condvar,
    /// The host, once `start` ran: the chains in flight whose pending bytes an ask counts.
    host: std::sync::OnceLock<Weak<Host>>,
}
impl std::fmt::Debug for Hub {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Hub").finish_non_exhaustive()
    }
}

pub(crate) fn random_id() -> String {
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes).expect("the system random source works");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
/// The case name of an outcome in the JSON of 6.9.
pub(crate) fn case_of(outcome: &Value) -> String {
    match outcome {
        Value::String(s) => s.clone(),
        Value::Object(o) => o.keys().next().cloned().unwrap_or_default(),
        _ => String::new(),
    }
}
fn batch_len(queue: &VecDeque<Item>) -> usize {
    let mut bytes = 0;
    let mut n = 0;
    for item in queue {
        if n >= BATCH_ITEMS || (n > 0 && bytes + item.body.len() > BATCH_BYTES) {
            break;
        }
        bytes += item.body.len();
        n += 1;
    }
    n
}

impl Hub {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(Inner::default()),
            cv: Condvar::new(),
            host: std::sync::OnceLock::new(),
        })
    }
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .expect("lock poisoned: another thread panicked while holding it")
    }

    /// Starts the delivery worker. It holds a `Weak` of the host and stops with it (19.2, Driver).
    pub fn start(self: &Arc<Self>, host: &Arc<Host>) -> std::io::Result<()> {
        let hub = Arc::clone(self);
        let weak = Arc::downgrade(host);
        let _ = self.host.set(Weak::clone(&weak));
        self.lock().host = Some(Weak::clone(&weak));
        std::thread::Builder::new()
            .name("watane-streams".into())
            .spawn(move || hub.run(&weak))
            .map(|_| ())
    }
    fn run(self: &Arc<Self>, weak: &Weak<Host>) {
        let mut inner = self.lock();
        loop {
            if weak.strong_count() == 0 {
                return;
            }
            inner.check_clocks();
            if inner.scan_owed {
                drop(inner);
                if let Some(host) = weak.upgrade() {
                    host.chain_ended();
                }
                inner = self.lock();
                continue;
            }
            let next = inner.next_task();
            let Some((local, task)) = next else {
                inner = self
                    .cv
                    .wait_timeout(inner, Duration::from_millis(50))
                    .expect("lock poisoned: another thread panicked while holding it")
                    .0;
                continue;
            };
            drop(inner);
            if let Some(host) = weak.upgrade() {
                let hub = Arc::clone(self);
                let spawned = std::thread::Builder::new()
                    .name("watane-delivery".into())
                    .stack_size(16 << 20)
                    .spawn(move || {
                        hub.exec(&host, &local, task);
                        drop(host);
                        hub.lock().busy.remove(&local);
                        hub.cv.notify_all();
                    });
                if spawned.is_err() {
                    eprintln!("watane: cannot start a stream delivery thread");
                }
            }
            inner = self.lock();
        }
    }

    // ---- calls: checks at the call (19.2, Commit) -------------------------------------

    pub fn info(&self, id: &str) -> Option<Info> {
        self.info_of(id, false)
    }
    /// Like `info`, also for a stream that its producer ended and whose consumer has not taken
    /// every item yet: the consumer may still `resume` or `cancel` it (19.2, Deferred batch).
    pub fn info_closing(&self, id: &str) -> Option<Info> {
        self.info_of(id, true)
    }
    fn info_of(&self, id: &str, closing: bool) -> Option<Info> {
        let inner = self.lock();
        let s = inner
            .streams
            .get(id)
            .filter(|s| closing || s.closing.is_none())?;
        Some(Info {
            consumer: s.consumer.clone(),
            producer: s.producer.clone(),
            origin: s.origin.clone(),
            handed_off: s.handed_off,
            handoffs: s.handoffs,
        })
    }
    pub fn open_count(&self, key: &str) -> usize {
        self.lock().open.get(key).copied().unwrap_or(0)
    }
    pub fn conn_live(&self, id: &str, local: &LocalName) -> bool {
        self.lock()
            .conns
            .get(id)
            .is_some_and(|c| &c.local == local && !c.ended)
    }
    /// The push check of a call: counts what the chain has queued already (`queued`: items and
    /// bytes of this stream in the chain, `origin_pending`, `host_pending`: bytes in the chain).
    /// A `full` is remembered for the lag clock and `ready` (19.2).
    pub fn check_push(
        &self,
        id: &str,
        len: usize,
        chain: (usize, usize),
        origin_pending: usize,
        host_pending: usize,
    ) -> Result<(), StreamError> {
        self.lock()
            .check_in(id, len, chain, (origin_pending, host_pending), 0)
    }

    // ---- applying effects (after the chain's commit) ------------------------------------

    pub fn apply(&self, host: &Host, effect: Effect, valid: bool) {
        let mut inner = self.lock();
        let hops = host.limits.hops;
        match effect {
            Effect::Open {
                id,
                consumer,
                producer,
                origin,
                origin_gen,
                via,
                ..
            } => {
                inner.create(
                    id.clone(),
                    consumer,
                    (Producer::Mod(producer), (origin, origin_gen), via),
                    false,
                );
                if !valid {
                    inner.end(&id, json!("gone"), false);
                }
            }
            Effect::Push {
                id, body, hop, by, ..
            } => {
                if hop >= hops {
                    eprintln!("watane: stream item hop limit reached");
                } else if inner
                    .streams
                    .get(&id)
                    .is_some_and(|s| s.producer == Producer::Mod(by.clone()))
                {
                    inner.commit_push(&id, body, hop);
                }
            }
            Effect::Close { id, outcome, by } => {
                if inner
                    .streams
                    .get(&id)
                    .is_some_and(|s| s.producer == Producer::Mod(by.clone()))
                {
                    let outcome = producer_outcome(outcome);
                    inner.end(&id, outcome, true);
                }
            }
            Effect::Cancel { id, by, handoffs } => {
                if inner
                    .streams
                    .get(&id)
                    .is_some_and(|s| s.consumer == by && s.handoffs == handoffs)
                {
                    inner.end(&id, json!("cancelled"), false);
                }
            }
            Effect::HandOff { id, .. } if !valid => {
                inner.end(&id, json!("gone"), false);
            }
            Effect::HandOff { id, to, .. } => {
                if let Some(s) = inner.streams.get_mut(&id) {
                    let old = s.consumer.key();
                    s.consumer = Consumer::Mod(to.clone());
                    s.handed_off = true;
                    s.handoffs += 1;
                    if let Some(old) = old {
                        inner.dec_open(&old);
                    }
                    *inner.open.entry(to.identity.clone()).or_default() += 1;
                    inner.schedule(&id);
                }
            }
            Effect::Resume { id, by, handoffs } => {
                if let Some(s) = inner.streams.get_mut(&id)
                    && s.consumer == by
                    && s.handoffs == handoffs
                    && s.deferred.take().is_some()
                {
                    inner.schedule(&id);
                }
            }
            Effect::TimerAfter { .. }
            | Effect::TimerCancel { .. }
            | Effect::ClaudeStart { .. }
            | Effect::HttpsStart { .. }
            | Effect::AccessStart { .. }
            | Effect::ClaudeWrite { .. }
            | Effect::AgentOpen { .. }
            | Effect::AgentCall { .. }
            | Effect::Fake { .. } => {}
        }
        drop(inner);
        self.cv.notify_all();
    }

    /// The mod streams that depend on a grant: (id, consumer, producer's local name, the
    /// consumer's link interface) (19.2, Ends).
    pub fn vias(&self) -> Vec<(String, ModRef, LocalName, InterfaceName)> {
        self.lock()
            .streams
            .iter()
            .filter_map(|(id, s)| match (&s.consumer, &s.producer, &s.via) {
                (Consumer::Mod(c), Producer::Mod(p), Some(via)) if s.closing.is_none() => {
                    Some((id.clone(), c.clone(), p.local.clone(), via.clone()))
                }
                _ => None,
            })
            .collect()
    }
    /// Ends these streams `gone` for both sides, at once.
    pub fn end_gone(&self, ids: &[String]) {
        if ids.is_empty() {
            return;
        }
        let mut inner = self.lock();
        for id in ids {
            inner.end(id, json!("gone"), false);
        }
        drop(inner);
        self.cv.notify_all();
    }
    /// Disable, removal or update of a mod: every stream it is a side or the origin client of
    /// ends `gone` (19.2, Ends).
    pub fn end_mod(&self, identity: &str) {
        let mut inner = self.lock();
        let ids: Vec<String> = inner
            .streams
            .iter()
            .filter(|(_, s)| {
                s.origin == identity
                    || matches!(&s.producer, Producer::Mod(p) if p.identity == identity)
                    || matches!(&s.consumer, Consumer::Mod(m) | Consumer::V2(m) if m.identity == identity)
            })
            .map(|(id, _)| id.clone())
            .collect();
        for id in ids {
            inner.end(&id, json!("gone"), false);
        }
        drop(inner);
        self.cv.notify_all();
    }

    // ---- page connections (8.4, 9.3) ----------------------------------------------------

    pub fn open_conn(self: &Arc<Self>, local: &LocalName) -> ConnGuard {
        let mut inner = self.lock();
        let id = loop {
            let candidate = random_id();
            if inner.used_conn_ids.insert(candidate.clone()) {
                break candidate;
            }
        };
        inner.conns.insert(
            id.clone(),
            Conn {
                local: local.clone(),
                async_messages: VecDeque::new(),
                async_bytes: 0,
                streams: vec![],
                ends: VecDeque::new(),
                written: None,
                waker: None,
                ended: false,
                turn: 0,
            },
        );
        drop(inner);
        ConnGuard {
            hub: Arc::clone(self),
            id,
        }
    }
    fn close_conn(&self, id: &str) {
        let mut inner = self.lock();
        let Some(conn) = inner.conns.remove(id) else {
            return;
        };
        for sid in conn.streams {
            inner.end(&sid, json!("gone"), false);
        }
        drop(inner);
        self.cv.notify_all();
    }
    /// Queue a component-model async result for exactly this page connection.
    pub(crate) fn push_async_message(&self, id: &str, message: String) -> bool {
        let mut inner = self.lock();
        let Some(conn) = inner.conns.get_mut(id) else {
            return false;
        };
        if conn.ended {
            return false;
        }
        if conn.async_bytes.saturating_add(message.len()) > CONN_BUDGET {
            conn.ended = true;
            inner.wake(id);
            return false;
        }
        conn.async_bytes += message.len();
        conn.async_messages.push_back(message);
        inner.wake(id);
        true
    }
    /// The next message of a connection: a batch of items, or the end of a stream.
    pub fn poll_conn(&self, id: &str, waker: &Waker) -> ConnPoll {
        let mut inner = self.lock();
        let Some(conn) = inner.conns.get_mut(id) else {
            return ConnPoll::Closed;
        };
        if conn.ended {
            return ConnPoll::Closed;
        }
        if let Some(message) = conn.async_messages.pop_front() {
            conn.async_bytes -= message.len();
            return ConnPoll::Message(message);
        }
        // The previous batch's write completed: it is taken.
        if let Some((sid, n)) = conn.written.take() {
            inner.pop(&sid, n);
        }
        let conn = inner.conns.get_mut(id).expect("checked above");
        let count = conn.streams.len();
        let order: Vec<String> = (0..count)
            .map(|i| conn.streams[(conn.turn + i) % count].clone())
            .collect();
        for (i, sid) in order.into_iter().enumerate() {
            let Some(s) = inner.streams.get(&sid) else {
                continue;
            };
            if s.queue.is_empty() {
                continue;
            }
            let n = batch_len(&s.queue);
            let items: Vec<String> = s
                .queue
                .iter()
                .take(n)
                .map(|it| {
                    let body = Value::from(String::from_utf8_lossy(&it.body).into_owned());
                    format!(r#"{{"seq":{},"body":{body}}}"#, it.seq)
                })
                .collect();
            let message = format!(
                r#"{{"type":"stream","stream":"{sid}","items":[{}]}}"#,
                items.join(",")
            );
            let conn = inner.conns.get_mut(id).expect("checked above");
            conn.turn = (conn.turn + i + 1) % count.max(1);
            conn.written = Some((sid, n));
            return ConnPoll::Message(message);
        }
        let conn = inner.conns.get_mut(id).expect("checked above");
        if let Some((sid, outcome)) = conn.ends.pop_front() {
            return ConnPoll::Message(format!(
                r#"{{"type":"stream-end","stream":"{sid}","outcome":{outcome}}}"#
            ));
        }
        conn.waker = Some(waker.clone());
        ConnPoll::Pending
    }

    // ---- execution of deliveries --------------------------------------------------------

    fn exec(self: &Arc<Self>, host: &Arc<Host>, local: &LocalName, task: Task) {
        match task {
            Task::Items(sid) => self.exec_items(host, local, &sid),
            Task::Notify {
                sid,
                origin,
                origin_gen,
                what,
            } => {
                let (function, args) = match what {
                    Notify::SinkEnded(outcome) => (
                        format!("{STREAM_SINK}.ended"),
                        json!({"s": sid, "outcome": outcome}),
                    ),
                    Notify::ProducerEnded(outcome) => (
                        format!("{STREAM_PRODUCER}.ended"),
                        json!({"s": sid, "outcome": outcome}),
                    ),
                    Notify::Ready => (format!("{STREAM_PRODUCER}.ready"), json!({"s": sid})),
                };
                let mut start =
                    Start::internal(Who::Host, local.clone(), function, Args::Json(args), origin);
                start.origin_gen = origin_gen;
                let done = run_start(host, start);
                if let Err(error) = done.result {
                    eprintln!(
                        "watane: stream {sid} notification to {local} failed: {:?}: {}",
                        error.code, error.message
                    );
                }
            }
        }
    }
    fn exec_items(self: &Arc<Self>, host: &Arc<Host>, local: &LocalName, sid: &str) {
        let prepared = {
            let mut inner = self.lock();
            let Some(s) = inner.streams.get_mut(sid) else {
                return;
            };
            match &s.consumer {
                Consumer::Mod(m) if &m.local == local => {}
                Consumer::Mod(m) => {
                    // Handed off while queued: go to the new consumer's queue.
                    let to = m.local.clone();
                    inner
                        .tasks
                        .entry(to)
                        .or_default()
                        .push_back(Task::Items(sid.to_owned()));
                    return;
                }
                _ => {
                    s.state = State::Idle;
                    return;
                }
            }
            if s.deferred.is_some() || s.queue.is_empty() {
                s.state = State::Idle;
                return;
            }
            let n = s
                .retry_len
                .unwrap_or_else(|| batch_len(&s.queue))
                .min(s.queue.len());
            s.state = State::Running;
            let items: Vec<Item> = s.queue.iter().take(n).cloned().collect();
            (
                n,
                items,
                s.producer.clone(),
                (s.origin.clone(), s.origin_gen),
            )
        };
        let (n, items, producer, (origin, origin_gen)) = prepared;
        let hop = items
            .iter()
            .map(|i| i.hop)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        let who = match &producer {
            Producer::Host => Who::Host,
            Producer::Mod(p) => Who::Caller(Caller::Mod(p.local.clone())),
        };
        let seqs: Vec<u64> = items.iter().map(|i| i.seq).collect();
        let vals = Val::List(
            items
                .iter()
                .map(|i| {
                    Val::Record(vec![
                        ("seq".into(), Val::U64(i.seq)),
                        (
                            "body".into(),
                            Val::List(i.body.iter().map(|b| Val::U8(*b)).collect()),
                        ),
                    ])
                })
                .collect(),
        );
        let mut start = Start::internal(
            who,
            local.clone(),
            format!("{STREAM_SINK}.items"),
            Args::Vals(vec![Val::String(sid.to_owned()), vals]),
            origin,
        );
        start.hop = hop;
        start.origin_gen = origin_gen;
        start.defers = true;
        let done = run_start(host, start);
        let taken = matches!(&done.result, Ok(Value::String(v)) if v == "taken");
        let mut inner = self.lock();
        let now = inner.clock.now();
        let Some(s) = inner.streams.get_mut(sid) else {
            return;
        };
        let record = |answer| Delivery {
            seqs: seqs.clone(),
            answer,
        };
        let test = s.test;
        if taken {
            s.failed_once = false;
            s.retry_len = None;
            s.state = State::Idle;
            if test {
                inner
                    .deliveries
                    .entry(sid.to_owned())
                    .or_default()
                    .push(record(DeliveryAnswer::Taken));
            }
            inner.pop(sid, n);
            inner.schedule(sid);
        } else if done.deferred {
            s.deferred = Some(now);
            s.full_since = None;
            s.failed_once = false;
            s.retry_len = None;
            s.state = State::Idle;
            if test {
                inner
                    .deliveries
                    .entry(sid.to_owned())
                    .or_default()
                    .push(record(DeliveryAnswer::Deferred));
            }
        } else {
            if let Err(error) = &done.result {
                eprintln!(
                    "watane: items of stream {sid} to {local} failed: {:?}: {}",
                    error.code, error.message
                );
            }
            let first_failure = !s.failed_once;
            if test {
                inner
                    .deliveries
                    .entry(sid.to_owned())
                    .or_default()
                    .push(record(DeliveryAnswer::Failed));
            }
            if first_failure {
                if let Some(s) = inner.streams.get_mut(sid) {
                    s.failed_once = true;
                    s.retry_len = Some(n);
                    s.state = State::Queued;
                }
                inner
                    .tasks
                    .entry(local.clone())
                    .or_default()
                    .push_front(Task::Items(sid.to_owned()));
            } else {
                inner.end(sid, json!("consumer-failed"), false);
            }
        }
        drop(inner);
        self.cv.notify_all();
    }

    // ---- host streams of `claude` (19.3) -----------------------------------------------

    /// Opens a host stream whose consumer is a mod; `on_end` runs once when it ends.
    pub fn open_host(
        &self,
        id: String,
        consumer: ModRef,
        origin: (String, Option<u64>),
        on_end: Box<dyn FnOnce() + Send>,
    ) {
        let mut inner = self.lock();
        inner.create(
            id.clone(),
            Consumer::Mod(consumer),
            (Producer::Host, origin, None),
            false,
        );
        inner.on_end.insert(id, on_end);
    }
    /// Opens a host source for a 0.2.0 component stream without the legacy sink.
    pub fn open_host_v2(
        &self,
        id: String,
        consumer: ModRef,
        origin: (String, Option<u64>),
        on_end: Box<dyn FnOnce() + Send>,
    ) {
        let mut inner = self.lock();
        inner.create(
            id.clone(),
            Consumer::V2(consumer),
            (Producer::Host, origin, None),
            false,
        );
        inner.on_end.insert(id, on_end);
    }
    /// Takes exactly one item. The old stream budget remains charged until this
    /// read, so a paused component reader backpressures the Claude process.
    #[cfg(test)]
    pub fn next_v2(&self, id: &str) -> Option<Result<Vec<u8>, Value>> {
        let mut inner = self.lock();
        loop {
            if let Some(s) = inner.streams.get(id) {
                if !matches!(s.consumer, Consumer::V2(_)) {
                    return None;
                }
                if let Some(item) = s.queue.front() {
                    let body = item.body.clone();
                    inner.pop(id, 1);
                    drop(inner);
                    self.cv.notify_all();
                    return Some(Ok(body));
                }
            } else {
                return inner.ended_v2.remove(id).map(Err);
            }
            inner = self.cv.wait(inner).expect("stream bridge lock poisoned");
        }
    }
    /// Move the consumer of a host-owned 0.2.0 session to one linked mod.
    pub(crate) fn hand_off_v2(&self, id: &str, to: ModRef) -> bool {
        let mut inner = self.lock();
        let Some(stream) = inner.streams.get_mut(id) else {
            return false;
        };
        let Consumer::V2(_) = &stream.consumer else {
            return false;
        };
        if stream.handed_off {
            return false;
        }
        let old = stream.consumer.key();
        stream.consumer = Consumer::V2(to.clone());
        stream.handed_off = true;
        stream.handoffs += 1;
        if let Some(old) = old {
            inner.dec_open(&old);
        }
        *inner.open.entry(to.identity.clone()).or_default() += 1;
        self.cv.notify_all();
        true
    }
    /// The hub's clock: real, or the one a test moves (19.9).
    pub(crate) fn now(&self) -> Instant {
        self.lock().clock.now()
    }
    /// A push by the host as producer (19.2): `full` when the stream, the origin client or the
    /// host is at its limit, so that the source waits.
    pub fn host_push(&self, id: &str, body: &[u8]) -> Result<(), StreamError> {
        self.push_as_host(id, body, 0, false)
    }
    /// A push of the item that opens an ask or check (19.3, step 5): the budgets must hold the
    /// item, `CLOSE_RESERVE` bytes and the `retained` input of the ask, which stay reserved
    /// until its close is pushed or the stream ends. The check, the enqueue and the reserve
    /// are one step under one lock.
    #[cfg(test)]
    pub fn host_open_keeping(
        &self,
        id: &str,
        body: &[u8],
        retained: usize,
    ) -> Result<(), StreamError> {
        self.push_as_host(id, body, CLOSE_RESERVE + retained, false)
    }
    /// `host_open_keeping` for an ask that keeps no input.
    #[cfg(test)]
    pub fn host_open_push(&self, id: &str, body: &[u8]) -> Result<(), StreamError> {
        self.host_open_keeping(id, body, 0)
    }
    /// A push of an item that closes an ask or check: it takes the bytes reserved when the ask
    /// opened (`CLOSE_RESERVE` and its `retained` input) and goes past the stream's in-flight
    /// limit, so it waits on neither the stream nor a budget and the end of a run never waits
    /// on a consumer (19.2, In flight).
    pub fn host_close_keeping(
        &self,
        id: &str,
        body: &[u8],
        retained: usize,
    ) -> Result<(), StreamError> {
        self.push_as_host(id, body, CLOSE_RESERVE + retained, true)
    }
    /// `host_close_keeping` for an ask that kept no input.
    #[cfg(test)]
    pub fn host_close_push(&self, id: &str, body: &[u8]) -> Result<(), StreamError> {
        self.host_close_keeping(id, body, 0)
    }
    /// `reserve` is what an open adds to the budgets, or what a `close` takes back.
    fn push_as_host(
        &self,
        id: &str,
        body: &[u8],
        reserve: usize,
        close: bool,
    ) -> Result<(), StreamError> {
        if body.len() > MAX_ITEM {
            return Err(StreamError::TooLarge);
        }
        if close {
            return self.push_as_host_in(id, body, reserve, close, (0, 0));
        }
        self.with_pending(id, |pending| {
            self.push_as_host_in(id, body, reserve, close, pending)
        })
    }
    /// Runs `f` with the bytes that chains in flight have queued for the stream's origin and in
    /// all, holding their gate (19.2, Commit): a host admission counts them as a mod's push does.
    /// The gate comes before any lock of a session, as at an apply: take it here first, then
    /// admit with `host_push_in` or `host_open_keeping_in`.
    pub fn with_pending<R>(&self, id: &str, f: impl FnOnce((usize, usize)) -> R) -> R {
        let origin = self.lock().streams.get(id).map(|s| s.origin.clone());
        match (origin, self.host.get().and_then(Weak::upgrade)) {
            (Some(origin), Some(host)) => host.with_pending(&origin, f),
            _ => f((0, 0)),
        }
    }
    /// `host_push` under a `with_pending` of the caller.
    pub fn host_push_in(
        &self,
        id: &str,
        body: &[u8],
        pending: (usize, usize),
    ) -> Result<(), StreamError> {
        if body.len() > MAX_ITEM {
            return Err(StreamError::TooLarge);
        }
        self.push_as_host_in(id, body, 0, false, pending)
    }
    /// `host_open_keeping` under a `with_pending` of the caller.
    pub fn host_open_keeping_in(
        &self,
        id: &str,
        body: &[u8],
        retained: usize,
        pending: (usize, usize),
    ) -> Result<(), StreamError> {
        if body.len() > MAX_ITEM {
            return Err(StreamError::TooLarge);
        }
        self.push_as_host_in(id, body, CLOSE_RESERVE + retained, false, pending)
    }
    /// The ready scan with the pending bytes counted under the chains gate, which the caller holds
    /// (19.2, In flight).
    pub(crate) fn scan_ready_with(&self, pending: crate::agent::Pending) {
        let mut inner = self.lock();
        inner.scan_ready_in(&pending);
        drop(inner);
        self.cv.notify_all();
    }
    /// `push_as_host` with the bytes (`origin`, `host`) that chains in flight have queued.
    fn push_as_host_in(
        &self,
        id: &str,
        body: &[u8],
        reserve: usize,
        close: bool,
        (origin_pending, host_pending): (usize, usize),
    ) -> Result<(), StreamError> {
        let mut inner = self.lock();
        let origin = match inner.streams.get(id) {
            Some(s) if s.closing.is_none() && s.producer == Producer::Host => s.origin.clone(),
            _ => return Err(StreamError::UnknownStream),
        };
        if close {
            let taken = inner
                .streams
                .get_mut(id)
                .filter(|s| s.reserved >= reserve)
                .map(|s| s.reserved -= reserve);
            if taken.is_some() {
                inner.free(&origin, reserve);
                inner.enqueue(id, body.to_vec(), 0);
                // The close turned its reserve into one item: the net charge went down.
                inner.scan_ready();
                drop(inner);
                self.cv.notify_all();
                return Ok(());
            }
        }
        let reserve = if close { 0 } else { reserve };
        inner.check_in(
            id,
            body.len(),
            (0, 0),
            (origin_pending, host_pending),
            reserve,
        )?;
        if close {
            // A close item is no producer push: the refusal and the lag clock stay (19.3 step 5).
            inner.enqueue(id, body.to_vec(), 0);
        } else {
            inner.commit_push(id, body.to_vec(), 0);
        }
        if reserve > 0 {
            if let Some(s) = inner.streams.get_mut(id) {
                s.reserved += reserve;
            }
            *inner.origin_bytes.entry(origin).or_default() += reserve;
            inner.host_bytes += reserve;
        }
        drop(inner);
        self.cv.notify_all();
        Ok(())
    }
    /// The source of a host stream ended with `outcome`: the consumer takes what is queued,
    /// also after a deferral, and then gets `ended` (19.2, Deferred batch).
    pub fn finish(&self, id: &str, outcome: Value) {
        let mut inner = self.lock();
        if let Some(stream) = inner.streams.get(id) {
            // A gone v2 consumer has no reader left to drain queued items or
            // collect ended_v2. Closing it at once also drops that terminal
            // marker; its component future observes Gone on sender drop.
            let unread_v2 =
                matches!(stream.consumer, Consumer::V2(_)) && outcome == serde_json::json!("gone");
            if stream.closing.is_none() {
                inner.end(id, outcome, !unread_v2);
            } else if unread_v2 {
                inner.remove(id);
            }
            if unread_v2 {
                inner.ended_v2.remove(id);
            }
        }
        drop(inner);
        self.cv.notify_all();
    }

    // ---- test streams (19.9) -----------------------------------------------------------

    pub fn set_clock(self: &Arc<Self>, clock: &TestClock) {
        *clock
            .0
            .hub
            .lock()
            .expect("lock poisoned: another thread panicked while holding it") =
            Some(Arc::downgrade(self));
        self.lock().clock = Clock(Some(Arc::clone(&clock.0)));
        self.cv.notify_all();
    }
    pub fn test_open(&self, consumer: Consumer, origin: String) -> Result<String, StreamError> {
        let mut inner = self.lock();
        if let Some(key) = consumer.key()
            && inner.open.get(&key).copied().unwrap_or(0) >= MAX_OPEN
        {
            return Err(StreamError::Full);
        }
        let id = random_id();
        inner.create(
            id.clone(),
            consumer,
            (Producer::Host, (origin, None), None),
            true,
        );
        Ok(id)
    }
    /// A push by the host as producer, applied at once.
    pub fn test_push(&self, id: &str, body: &[u8]) -> Result<(), StreamError> {
        self.host_push(id, body)
    }
    /// Puts the host budget at its limit (19.2), for the tests of the close reserve.
    #[cfg(test)]
    pub(crate) fn test_fill_host_budget(&self) {
        self.lock().host_bytes = HOST_BUDGET;
    }
    /// Fills the host's budget but for `room` bytes.
    #[cfg(test)]
    pub(crate) fn test_fill_host_budget_but(&self, room: usize) {
        self.lock().host_bytes = HOST_BUDGET - room;
    }
    /// The host and origin bytes held now for the stream's origin client.
    #[cfg(test)]
    pub(crate) fn test_budget(&self, id: &str) -> (usize, usize) {
        let inner = self.lock();
        let origin = inner.streams.get(id).map(|s| s.origin.clone());
        (
            inner.host_bytes,
            origin.map_or(0, |o| inner.origin_bytes.get(&o).copied().unwrap_or(0)),
        )
    }
    #[cfg(feature = "test-streams")]
    pub fn test_deferred_and_full(&self, id: &str) -> bool {
        self.lock()
            .streams
            .get(id)
            .is_some_and(|s| s.deferred.is_some() && s.needs_ready.is_some())
    }
    pub fn test_paused(&self, id: &str) -> bool {
        self.lock().streams.get(id).is_some_and(|s| {
            s.deferred.is_some()
                || s.needs_ready.is_some()
                || s.queue.len() >= MAX_ITEMS
                || s.bytes >= MAX_BYTES
        })
    }
    pub fn test_close(&self, id: &str, outcome: Value) {
        let mut inner = self.lock();
        if inner
            .streams
            .get(id)
            .is_some_and(|s| s.producer == Producer::Host)
        {
            let outcome = producer_outcome(outcome);
            inner.end(id, outcome, true);
        }
        drop(inner);
        self.cv.notify_all();
    }
    pub fn test_ended(&self, id: &str) -> Option<Value> {
        self.lock().ended_host.get(id).cloned()
    }
    pub fn test_take(&self, id: &str) -> Vec<(u64, Vec<u8>)> {
        let mut inner = self.lock();
        let Some(s) = inner.streams.get(id) else {
            return vec![];
        };
        if !matches!(s.consumer, Consumer::Held { .. }) {
            return vec![];
        }
        let taken: Vec<(u64, Vec<u8>)> = s.queue.iter().map(|i| (i.seq, i.body.clone())).collect();
        let n = taken.len();
        inner.pop(id, n);
        taken
    }
    pub fn test_deliveries(&self, id: &str) -> Vec<Delivery> {
        self.lock().deliveries.get(id).cloned().unwrap_or_default()
    }
}

/// A producer's `close` may pass only `closed`, `replaced`, `lagging` or `failed` (19.1).
fn producer_outcome(outcome: Value) -> Value {
    let case = case_of(&outcome);
    if matches!(case.as_str(), "closed" | "replaced" | "lagging" | "failed") {
        outcome
    } else {
        json!({"failed": format!("{case} is the host's outcome")})
    }
}

impl Inner {
    fn create(
        &mut self,
        id: String,
        consumer: Consumer,
        (producer, origin, via): (Producer, (String, Option<u64>), Option<InterfaceName>),
        test: bool,
    ) {
        if let Some(key) = consumer.key() {
            *self.open.entry(key).or_default() += 1;
        }
        if let Consumer::Page { conn, .. } = &consumer {
            match self.conns.get_mut(conn) {
                Some(c) => c.streams.push(id.clone()),
                None => {
                    // The connection closed already: the stream is created and ends `gone`.
                    self.streams.insert(
                        id.clone(),
                        Stream::new(consumer, producer, origin, test, via),
                    );
                    self.end(&id, json!("gone"), false);
                    return;
                }
            }
        }
        self.streams
            .insert(id, Stream::new(consumer, producer, origin, test, via));
    }
    fn dec_open(&mut self, key: &str) {
        if let Some(n) = self.open.get_mut(key) {
            *n = n.saturating_sub(1);
            if *n == 0 {
                self.open.remove(key);
            }
        }
    }
    fn next_task(&mut self) -> Option<(LocalName, Task)> {
        let local = self
            .tasks
            .iter()
            .find(|(local, q)| !q.is_empty() && !self.busy.contains(*local))
            .map(|(local, _)| local.clone())?;
        let task = self.tasks.get_mut(&local)?.pop_front()?;
        self.busy.insert(local.clone());
        Some((local, task))
    }
    fn wake(&mut self, conn: &str) {
        if let Some(waker) = self.conns.get_mut(conn).and_then(|c| c.waker.take()) {
            waker.wake();
        }
    }
    /// Queues a batch delivery for a consumer mod, or wakes a page connection.
    fn schedule(&mut self, id: &str) {
        let Some(s) = self.streams.get_mut(id) else {
            return;
        };
        if s.queue.is_empty() {
            return;
        }
        match &s.consumer {
            Consumer::Mod(m) => {
                if s.state != State::Idle || s.deferred.is_some() {
                    return;
                }
                s.state = State::Queued;
                let local = m.local.clone();
                self.tasks
                    .entry(local)
                    .or_default()
                    .push_back(Task::Items(id.to_owned()));
            }
            Consumer::Page { conn, .. } => {
                let conn = conn.clone();
                self.wake(&conn);
            }
            Consumer::Held { .. } | Consumer::V2(_) => {}
        }
    }
    /// The one admission check, on the stream `s`: `len` item bytes and `reserve` more must fit
    /// the stream's limits beside what `chain` has queued in it, and the origin's and host's
    /// budgets beside `pending` (origin, host), the bytes of the chains in flight (19.2).
    fn admits(
        &self,
        s: &Stream,
        (len, reserve): (usize, usize),
        chain: (usize, usize),
        pending: (usize, usize),
    ) -> bool {
        let origin_now = self.origin_bytes.get(&s.origin).copied().unwrap_or(0);
        s.queue.len() + chain.0 < MAX_ITEMS
            && s.bytes + chain.1 + len <= MAX_BYTES
            && origin_now + pending.0 + len + reserve <= ORIGIN_BUDGET
            && self.host_bytes + pending.1 + len + reserve <= HOST_BUDGET
    }
    /// The push check under the caller's lock; `reserve` more bytes must fit the origin and host
    /// budgets (not the stream's limit), for what an ask that this push opens keeps (19.3). An
    /// admission changes nothing: the refusal ends when the push commits (`enqueue`). A refusal is
    /// remembered for the lag clock and `ready`.
    fn check_in(
        &mut self,
        id: &str,
        len: usize,
        chain: (usize, usize),
        (origin_pending, host_pending): (usize, usize),
        reserve: usize,
    ) -> Result<(), StreamError> {
        let now = self.clock.now();
        let Some(s) = self.streams.get(id) else {
            return Ok(());
        };
        if self.admits(s, (len, reserve), chain, (origin_pending, host_pending)) {
            return Ok(());
        }
        let s = self.streams.get_mut(id).expect("checked above");
        if s.deferred.is_none() && s.full_since.is_none() {
            s.full_since = Some(now);
        }
        s.needs_ready = Some((len, reserve));
        self.waiting.insert(id.to_owned());
        Err(StreamError::Full)
    }
    /// A producer's push committed: the refusal before it ends, and its lag timer (19.2, Lag
    /// clock). A close item and a rollback end nothing.
    fn commit_push(&mut self, id: &str, body: Vec<u8>, hop: u8) {
        self.enqueue(id, body, hop);
        if let Some(s) = self.streams.get_mut(id) {
            s.needs_ready = None;
            s.full_since = None;
        }
        self.waiting.remove(id);
    }
    fn enqueue(&mut self, id: &str, body: Vec<u8>, hop: u8) {
        let Some(s) = self.streams.get_mut(id) else {
            return;
        };
        if s.closing.is_some() {
            return;
        }
        let len = body.len();
        let seq = s.next_seq;
        s.next_seq += 1;
        s.bytes += len;
        s.queue.push_back(Item { seq, body, hop });
        let origin = s.origin.clone();
        let consumer = s.consumer.clone();
        *self.origin_bytes.entry(origin).or_default() += len;
        self.host_bytes += len;
        self.schedule(id);
        if let Consumer::Page { conn, .. } = consumer {
            self.check_conn_budget(&conn);
        }
    }
    /// A page connection past 16 MiB of queued items ends; its streams end `lagging` (9.3).
    fn check_conn_budget(&mut self, conn: &str) {
        let Some(c) = self.conns.get(conn) else {
            return;
        };
        let bytes: usize = c
            .streams
            .iter()
            .filter_map(|id| self.streams.get(id))
            .map(|s| s.bytes)
            .sum();
        if bytes <= CONN_BUDGET {
            return;
        }
        let ids = c.streams.clone();
        if let Some(c) = self.conns.get_mut(conn) {
            c.ended = true;
        }
        for id in ids {
            self.end(&id, json!("lagging"), false);
        }
        if let Some(c) = self.conns.get_mut(conn) {
            c.ends.clear();
        }
        self.wake(conn);
    }
    /// The consumer took the first `n` items.
    fn pop(&mut self, id: &str, n: usize) {
        let Some(s) = self.streams.get_mut(id) else {
            return;
        };
        let mut freed = 0;
        for _ in 0..n {
            if let Some(item) = s.queue.pop_front() {
                freed += item.body.len();
            }
        }
        s.bytes -= freed;
        let origin = s.origin.clone();
        let drained = s.queue.is_empty() && s.closing.is_some();
        self.free(&origin, freed);
        if drained {
            self.remove(id);
        }
        self.scan_ready();
    }
    fn free(&mut self, origin: &str, bytes: usize) {
        if let Some(b) = self.origin_bytes.get_mut(origin) {
            *b = b.saturating_sub(bytes);
            if *b == 0 {
                self.origin_bytes.remove(origin);
            }
        }
        self.host_bytes = self.host_bytes.saturating_sub(bytes);
    }
    /// `ready` for each producer whose refused push the admission check now admits, on the
    /// current pending bytes of the chains in flight (19.2, In flight).
    fn scan_ready(&mut self) {
        if self.waiting.is_empty() {
            return;
        }
        // The hub lock is held, so the chains gate is only tried: a gate that is busy wakes no
        // one now; the holder scans again when it lets go (19.2, In flight).
        let pending = match self.host.as_ref().and_then(Weak::upgrade) {
            Some(host) => host.try_pending(),
            None => Some(Default::default()),
        };
        match pending {
            Some(pending) => self.scan_ready_in(&pending),
            // The worker takes the gate and the logs without the hub lock, and scans.
            None => self.scan_owed = true,
        }
    }
    /// The admission that a retry of the refused push `need` on stream `id` gets: `admits` with the
    /// arguments a retry's `check_in` passes (the mod push path, agent/mod.rs), taken from the
    /// pending of the chains in flight (19.3 step 5, review r7, F7.1).
    fn ready_admits(
        &self,
        id: &str,
        s: &Stream,
        need: (usize, usize),
        pending: &crate::agent::Pending,
    ) -> bool {
        let held = (pending.0.get(&s.origin).copied().unwrap_or(0), pending.1);
        let chain = pending.2.get(id).copied().unwrap_or((0, 0));
        self.admits(s, need, chain, held)
    }
    /// `scan_ready` with the pending bytes of the chains in flight.
    fn scan_ready_in(&mut self, pending: &crate::agent::Pending) {
        self.scan_owed = false;
        let waiting: Vec<String> = self.waiting.iter().cloned().collect();
        for id in waiting {
            let Some(s) = self.streams.get(&id) else {
                self.waiting.remove(&id);
                continue;
            };
            let Some(need) = s.needs_ready else {
                self.waiting.remove(&id);
                continue;
            };
            if s.deferred.is_some() || s.queue.len() * 2 >= MAX_ITEMS || s.bytes * 2 >= MAX_BYTES {
                continue;
            }
            if !self.ready_admits(&id, s, need, pending) {
                continue;
            }
            let (origin, origin_gen, producer) =
                (s.origin.clone(), s.origin_gen, s.producer.clone());
            let s = self.streams.get_mut(&id).expect("checked above");
            s.needs_ready = None;
            s.full_since = None;
            self.waiting.remove(&id);
            if let Producer::Mod(p) = producer {
                self.tasks
                    .entry(p.local)
                    .or_default()
                    .push_back(Task::Notify {
                        sid: id,
                        origin,
                        origin_gen,
                        what: Notify::Ready,
                    });
            }
        }
    }
    fn check_clocks(&mut self) {
        let now = self.clock.now();
        let due: Vec<(String, &'static str)> = self
            .streams
            .iter()
            .filter_map(|(id, s)| {
                if s.deferred
                    .is_some_and(|d| now.saturating_duration_since(d) >= BACKSTOP)
                {
                    Some((id.clone(), "consumer-failed"))
                } else if s.deferred.is_none()
                    && s.full_since
                        .is_some_and(|f| now.saturating_duration_since(f) >= LAG)
                {
                    Some((id.clone(), "lagging"))
                } else {
                    None
                }
            })
            .collect();
        for (id, outcome) in due {
            self.end(&id, json!(outcome), false);
        }
    }
    /// Ends a stream: both sides get `ended`. With `drain`, a consumer first takes the items
    /// that are queued (a producer's `close`); every other end drops them.
    fn end(&mut self, id: &str, outcome: Value, drain: bool) {
        let Some(s) = self.streams.get_mut(id) else {
            return;
        };
        if !s.producer_told {
            s.producer_told = true;
            let (producer, origin, origin_gen, test) =
                (s.producer.clone(), s.origin.clone(), s.origin_gen, s.test);
            match producer {
                Producer::Mod(p) => {
                    self.tasks
                        .entry(p.local)
                        .or_default()
                        .push_back(Task::Notify {
                            sid: id.to_owned(),
                            origin,
                            origin_gen,
                            what: Notify::ProducerEnded(outcome.clone()),
                        });
                }
                Producer::Host => {
                    if test {
                        self.ended_host.insert(id.to_owned(), outcome.clone());
                    }
                    if let Some(hook) = self.on_end.remove(id) {
                        hook();
                    }
                }
            }
        }
        let s = self.streams.get_mut(id).expect("checked above");
        if drain && !s.queue.is_empty() && !matches!(s.consumer, Consumer::Held { .. }) {
            if s.closing.is_none() {
                s.closing = Some(outcome);
                if let Consumer::Page { conn, .. } = s.consumer.clone() {
                    self.wake(&conn);
                }
            }
            return;
        }
        s.closing = Some(outcome);
        self.remove(id);
    }
    /// Removes an ended stream whose queue is dropped or drained and tells its consumer.
    fn remove(&mut self, id: &str) {
        let Some(s) = self.streams.remove(id) else {
            return;
        };
        let outcome = s.closing.clone().unwrap_or(Value::Null);
        self.free(&s.origin, s.bytes + s.reserved);
        self.waiting.remove(id);
        if let Some(key) = s.consumer.key() {
            self.dec_open(&key);
        }
        match s.consumer {
            Consumer::Mod(m) => {
                self.tasks
                    .entry(m.local)
                    .or_default()
                    .push_back(Task::Notify {
                        sid: id.to_owned(),
                        origin: s.origin,
                        origin_gen: s.origin_gen,
                        what: Notify::SinkEnded(outcome),
                    });
            }
            Consumer::Page { conn, .. } => {
                if let Some(c) = self.conns.get_mut(&conn) {
                    c.streams.retain(|x| x != id);
                    c.ends.push_back((id.to_owned(), outcome));
                }
                self.wake(&conn);
            }
            Consumer::V2(_) => {
                self.ended_v2.insert(id.to_owned(), outcome);
            }
            Consumer::Held { .. } => {}
        }
        self.scan_ready();
    }
}

pub(crate) enum ConnPoll {
    Message(String),
    Pending,
    Closed,
}
/// A page's `/events` connection; dropping it closes the connection (9.3).
pub(crate) struct ConnGuard {
    hub: Arc<Hub>,
    id: String,
}
impl ConnGuard {
    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn poll(&self, waker: &Waker) -> ConnPoll {
        self.hub.poll_conn(&self.id, waker)
    }
}
impl Drop for ConnGuard {
    fn drop(&mut self) {
        self.hub.close_conn(&self.id);
    }
}
impl std::fmt::Debug for ConnGuard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnGuard").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    // HOST-F-68 (part): a component reader gets queued bytes before a normal
    // end, while a withdrawal drops queued bytes and reports gone.
    #[test]
    fn s448_v2_reader_drains_and_withdrawal_fences_items() {
        let hub = Hub::new();
        let owner = modref("relay");
        let id = random_id();
        hub.open_host_v2(
            id.clone(),
            owner.clone(),
            (owner.identity.clone(), None),
            Box::new(|| {}),
        );
        hub.host_push(&id, b"one").unwrap();
        hub.finish(&id, json!("closed"));
        assert_eq!(hub.next_v2(&id), Some(Ok(b"one".to_vec())));
        assert_eq!(hub.next_v2(&id), Some(Err(json!("closed"))));

        let withdrawn = random_id();
        hub.open_host_v2(
            withdrawn.clone(),
            owner.clone(),
            (owner.identity.clone(), None),
            Box::new(|| {}),
        );
        hub.host_push(&withdrawn, b"secret").unwrap();
        hub.end_mod(&owner.identity);
        assert_eq!(hub.next_v2(&withdrawn), Some(Err(json!("gone"))));
    }

    #[test]
    fn s448_r1_gone_v2_reader_leaves_no_terminal_marker() {
        let hub = Hub::new();
        let owner = modref("relay");
        let id = random_id();
        hub.open_host_v2(
            id.clone(),
            owner.clone(),
            (owner.identity.clone(), None),
            Box::new(|| {}),
        );
        hub.host_push(&id, b"unread").unwrap();
        hub.finish(&id, json!("gone"));
        let inner = hub.lock();
        assert!(!inner.streams.contains_key(&id));
        assert!(!inner.ended_v2.contains_key(&id));
    }

    use super::*;
    use crate::{Limits, Mode};

    fn modref(name: &str) -> ModRef {
        ModRef {
            local: LocalName::parse(name).unwrap(),
            identity: format!("local/{name}"),
        }
    }

    #[test]
    fn adv_r2_hand_off_to_a_target_disabled_before_apply_ends_the_stream() {
        let dir = tempfile::tempdir().unwrap();
        let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
        let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        host.install_folders(
            &["latch", "relay", "advo", "advo-front"].map(|n| fixtures.join(n)),
            0,
        )
        .unwrap();
        let front = LocalName::parse("advo-front").unwrap();
        let to_gen = host.catalog.lock().unwrap().install_of(&front);
        for disabled in [false, true] {
            let id = host
                .hub
                .test_open(Consumer::Mod(modref("relay")), "local/relay".into())
                .unwrap();
            if disabled {
                host.disable(&front).unwrap();
            }
            let _gate = host.chains.lock().unwrap();
            host.apply_effects(vec![crate::agent::Effect::HandOff {
                id: id.clone(),
                to: modref("advo-front"),
                to_gen,
            }]);
            let consumer = host.hub.info(&id).map(|i| i.consumer);
            if disabled {
                assert_eq!(consumer, None, "a hand-off to a disabled target applied");
            } else {
                assert_eq!(consumer, Some(Consumer::Mod(modref("advo-front"))));
            }
        }
    }

    fn budgets(hub: &Hub) -> (usize, Option<usize>) {
        let inner = hub.lock();
        (inner.host_bytes, inner.origin_bytes.get("o").copied())
    }

    /// 19.2 (In flight): a close that turns its ask's reserve into one queued item frees bytes,
    /// so a producer refused `full` that now fits is told `ready`.
    #[test]
    fn s100_fix15_ac2_a_close_that_frees_budget_wakes_a_waiting_producer() {
        let hub = Hub::new();
        let ask = hub
            .test_open(Consumer::Held { origin: "o".into() }, "o".into())
            .unwrap();
        let other = hub
            .test_open(Consumer::Held { origin: "o".into() }, "o".into())
            .unwrap();
        hub.host_open_keeping(&ask, b"ask", 1000).unwrap();
        hub.lock()
            .origin_bytes
            .insert("o".into(), ORIGIN_BUDGET - 100);
        assert_eq!(hub.host_push(&other, &[0; 512]), Err(StreamError::Full));
        assert!(hub.lock().streams[&other].needs_ready.is_some());
        hub.host_close_keeping(&ask, b"close", 1000).unwrap();
        assert!(hub.lock().streams[&other].needs_ready.is_none());
    }

    fn pending_push(len: usize) -> Effect {
        Effect::Push {
            id: "mod-stream".into(),
            body: vec![0; len],
            hop: 0,
            by: modref("m"),
            origin: "o".into(),
        }
    }

    /// 19.3 step 5 (review r5, F5.1): a close wakes a waiting producer only when its refused push
    /// fits with the pending bytes of the chains in flight counted.
    #[test]
    fn s100_fix16_ac1_a_close_wakes_a_producer_only_when_its_push_fits_with_pending_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
        let hub = &host.hub;
        let open = || {
            hub.test_open(Consumer::Held { origin: "o".into() }, "o".into())
                .unwrap()
        };
        let (ask1, ask2, other) = (open(), open(), open());
        hub.host_open_keeping(&ask1, b"ask", 1000).unwrap();
        hub.host_open_keeping(&ask2, b"ask", 1000).unwrap();
        let chain =
            crate::runtime::call::test_chain(&host, vec![pending_push(ORIGIN_BUDGET - 100)]);
        assert_eq!(hub.host_push(&other, &[0; 512]), Err(StreamError::Full));
        // The close frees bytes, but the push still does not fit beside the pending chain.
        hub.host_close_keeping(&ask1, b"close", 1000).unwrap();
        assert!(hub.lock().streams[&other].needs_ready.is_some());
        assert_eq!(hub.host_push(&other, &[0; 512]), Err(StreamError::Full));
        // The chain rolls back: the next close that frees bytes finds the room there.
        drop(chain);
        hub.host_close_keeping(&ask2, b"close", 1000).unwrap();
        assert!(hub.lock().streams[&other].needs_ready.is_none());
        hub.host_push(&other, &[0; 512]).unwrap();
    }

    /// 19.3 step 5 (review r5, F5.1): a chain that rolls back frees the room it held, and the
    /// producer it kept waiting gets `ready` with no close after it.
    #[test]
    fn s100_fix16_ac1_a_rolled_back_chain_wakes_the_producer_it_kept_waiting() {
        let dir = tempfile::tempdir().unwrap();
        let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
        let hub = &host.hub;
        let other = hub
            .test_open(Consumer::Held { origin: "o".into() }, "o".into())
            .unwrap();
        let chain =
            crate::runtime::call::test_chain(&host, vec![pending_push(ORIGIN_BUDGET - 100)]);
        assert_eq!(hub.host_push(&other, &[0; 512]), Err(StreamError::Full));
        assert!(hub.lock().streams[&other].needs_ready.is_some());
        crate::runtime::call::test_rollback(&host, &chain);
        assert!(hub.lock().streams[&other].needs_ready.is_none());
        assert!(hub.lock().streams[&other].full_since.is_none());
    }

    /// 19.3 step 5 (review r5, F5.1): a scan wakes a producer only when its whole refused push
    /// fits beside the pending bytes, in the origin budget and in the host budget.
    #[test]
    fn s100_fix16_ac1_a_scan_counts_the_refused_push_and_the_pending_bytes_of_both_budgets() {
        let dir = tempfile::tempdir().unwrap();
        let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
        let hub = &host.hub;
        for (origin, pending) in [("o", ORIGIN_BUDGET - 300), ("p", HOST_BUDGET - 300)] {
            let s = hub
                .test_open(Consumer::Held { origin: "o".into() }, "o".into())
                .unwrap();
            let mut push = pending_push(pending);
            if let Effect::Push { origin: o, .. } = &mut push {
                *o = origin.into();
            }
            let chain = crate::runtime::call::test_chain(&host, vec![push]);
            assert_eq!(hub.host_push(&s, &[0; 512]), Err(StreamError::Full));
            // A scan with nothing freed: 300 bytes are not room for 512.
            let idle = crate::runtime::call::test_chain(&host, vec![]);
            crate::runtime::call::test_rollback(&host, &idle);
            assert!(hub.lock().streams[&s].needs_ready.is_some(), "{origin}");
            crate::runtime::call::test_rollback(&host, &chain);
            assert!(hub.lock().streams[&s].needs_ready.is_none(), "{origin}");
            hub.host_push(&s, &[0; 512]).unwrap();
            hub.test_take(&s);
        }
    }

    /// 19.3 step 5 (review r5, F5.1): a push that fills a budget to the byte does not fit beside
    /// one pending byte, in the origin budget and in the host budget.
    #[test]
    fn s100_fix16_ac1_one_pending_byte_keeps_a_push_that_fills_the_budget_waiting() {
        for host_budget in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
            let hub = &host.hub;
            let open = |origin: &str| {
                hub.test_open(
                    Consumer::Held {
                        origin: origin.into(),
                    },
                    origin.into(),
                )
                .unwrap()
            };
            // Open asks keep all but about 2 MiB of the budget.
            let origins: &[&str] = if host_budget {
                &["q1", "q2", "q3", "q4"]
            } else {
                &["o"]
            };
            let keep = if host_budget {
                ORIGIN_BUDGET - (512 << 10)
            } else {
                ORIGIN_BUDGET - (2 << 20)
            };
            for o in origins {
                hub.host_open_keeping(&open(o), b"ask", keep).unwrap();
            }
            let s = open("o");
            let (host_now, origin_now) = hub.test_budget(&s);
            let n = if host_budget {
                HOST_BUDGET - host_now
            } else {
                ORIGIN_BUDGET - origin_now
            };
            let _chain = crate::runtime::call::test_chain(&host, vec![pending_push(1)]);
            assert_eq!(hub.host_push(&s, &vec![0; n]), Err(StreamError::Full));
            let idle = crate::runtime::call::test_chain(&host, vec![]);
            crate::runtime::call::test_rollback(&host, &idle);
            assert!(
                hub.lock().streams[&s].needs_ready.is_some(),
                "{host_budget}"
            );
        }
    }

    /// 19.3 step 5 (review r5, F5.2): an admission after a refusal clears the refusal and its lag
    /// timer, so the stream does not end `lagging`.
    #[test]
    fn s100_fix16_ac2_a_successful_admission_clears_the_refusal_and_its_lag_timer() {
        let dir = tempfile::tempdir().unwrap();
        let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
        let clock = TestClock::new();
        host.hub.set_clock(&clock);
        let s = host
            .hub
            .test_open(Consumer::Held { origin: "o".into() }, "o".into())
            .unwrap();
        let chain = crate::runtime::call::test_chain(&host, vec![pending_push(ORIGIN_BUDGET - 10)]);
        assert_eq!(
            host.hub.host_open_keeping(&s, b"ask", 1000),
            Err(StreamError::Full)
        );
        assert!(host.hub.lock().streams[&s].full_since.is_some());
        drop(chain);
        host.hub.host_open_keeping(&s, b"ask", 1000).unwrap();
        assert!(host.hub.lock().streams[&s].needs_ready.is_none());
        assert!(host.hub.lock().streams[&s].full_since.is_none());
        clock.advance(LAG + Duration::from_secs(1));
        assert_eq!(host.hub.test_ended(&s), None);
    }

    /// 19.3 step 5 (review r6, F6.1a): a close does not wake a producer while the chains gate is
    /// held, even though the pending bytes seen at its refusal would leave room: a chain admitted
    /// a new reservation since, and the retry would return `full`.
    #[test]
    fn s100_fix18_ac1_a_close_does_not_wake_with_the_gate_held_after_a_new_reservation() {
        let dir = tempfile::tempdir().unwrap();
        let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
        let hub = &host.hub;
        let open = || {
            hub.test_open(Consumer::Held { origin: "o".into() }, "o".into())
                .unwrap()
        };
        let (ask, other) = (open(), open());
        hub.host_open_keeping(&ask, b"ask", 1000).unwrap();
        hub.lock()
            .origin_bytes
            .insert("o".into(), ORIGIN_BUDGET - 100);
        assert_eq!(hub.host_push(&other, &[0; 512]), Err(StreamError::Full));
        // A chain admits a new reservation after the refusal and keeps the gate.
        let _chain = crate::runtime::call::test_chain(&host, vec![pending_push(ORIGIN_BUDGET)]);
        let _gate = host.chains.lock().unwrap();
        hub.host_close_keeping(&ask, b"close", 1000).unwrap();
        assert!(hub.lock().streams[&other].needs_ready.is_some());
    }

    /// 19.3 step 5 (review r7, F7.1): the reviewer's case. A valid pending push of `MAX_ITEM - 512`
    /// bytes and a refused 1 024-byte push share a stream: the scan keeps the waiter, as retry
    /// is `full` still.
    #[test]
    fn s100_fix19_ac1_a_scan_counts_the_streams_own_pending_bytes() {
        let hub = Hub::new();
        let id = hub
            .test_open(Consumer::Held { origin: "o".into() }, "o".into())
            .unwrap();
        let pend = |n: usize| {
            let mut by_stream = std::collections::HashMap::new();
            by_stream.insert(id.clone(), (1, n));
            (
                std::collections::HashMap::from([("o".to_owned(), n)]),
                n,
                by_stream,
            )
        };
        hub.lock().streams.get_mut(&id).unwrap().bytes = MAX_BYTES - MAX_ITEM;
        let n = MAX_ITEM - 512;
        assert_eq!(
            hub.check_push(&id, 1024, (1, n), n, n),
            Err(StreamError::Full)
        );
        assert!(hub.lock().streams[&id].needs_ready.is_some());
        hub.scan_ready_with(pend(n));
        assert!(hub.lock().streams[&id].needs_ready.is_some());
        assert_eq!(
            hub.check_push(&id, 1024, (1, n), n, n),
            Err(StreamError::Full)
        );
        // With the pending push gone, the scan wakes it and retry admits.
        hub.scan_ready_with(Default::default());
        assert!(hub.lock().streams[&id].needs_ready.is_none());
        hub.check_push(&id, 1024, (0, 0), 0, 0).unwrap();
    }

    /// 19.3 step 5 (review r7, F7.1): for every state of a seeded table, the scan's admission
    /// answer equals retry's `check_in` answer, and the scan wakes the waiter exactly when that
    /// answer admits and the stream is below half and not deferred (19.2, In flight).
    #[test]
    fn s100_fix19_ac1_the_scan_wakes_exactly_when_retry_admits() {
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        let mut next = move |n: usize| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            usize::try_from(seed >> 33).unwrap() % n
        };
        let near = |limit: usize, r: usize| match r % 8 {
            0..=2 => 0,
            3 => limit / 2,
            4 => limit.saturating_sub(1500),
            5 => limit.saturating_sub(1024),
            6 => limit,
            _ => limit + 1,
        };
        let (mut woke, mut refused, mut held_by_half) = (0, 0, 0);
        for _ in 0..1000 {
            let len = [1usize, 512, 1024, MAX_ITEM / 4][next(4)];
            let reserve = [0usize, 1000][next(2)];
            let chain = (next(3) * (MAX_ITEMS / 2), near(MAX_BYTES, next(8)));
            let origin_pending = near(ORIGIN_BUDGET, next(8));
            let host_pending = near(HOST_BUDGET, next(8)).max(origin_pending);
            let (origin_now, host_now) = (
                near(ORIGIN_BUDGET, next(8)) / 2,
                near(HOST_BUDGET, next(8)) / 2,
            );
            let items = [0, 0, 1, MAX_ITEMS / 2 - 1, MAX_ITEMS / 2, MAX_ITEMS - 1][next(6)];
            let bytes = [0, 0, 1, MAX_BYTES / 2 - 1, MAX_BYTES / 2, MAX_BYTES - 1024][next(6)];
            let deferred = next(8) == 0;
            let below_half = !deferred && items < MAX_ITEMS / 2 && bytes < MAX_BYTES / 2;
            let make = || {
                let hub = Hub::new();
                let id = hub
                    .test_open(Consumer::Held { origin: "o".into() }, "o".into())
                    .unwrap();
                let mut inner = hub.lock();
                let s = inner.streams.get_mut(&id).unwrap();
                for seq in 0..items {
                    s.queue.push_back(Item {
                        seq: seq as u64,
                        body: vec![],
                        hop: 0,
                    });
                }
                s.bytes = bytes;
                s.deferred = deferred.then(Instant::now);
                inner.origin_bytes.insert("o".into(), origin_now);
                inner.host_bytes = host_now;
                drop(inner);
                (hub, id)
            };
            let (hub, id) = make();
            let admitted = hub
                .lock()
                .check_in(&id, len, chain, (origin_pending, host_pending), reserve)
                .is_ok();
            let (hub, id) = make();
            let mut inner = hub.lock();
            inner.streams.get_mut(&id).unwrap().needs_ready = Some((len, reserve));
            inner.waiting.insert(id.clone());
            let pending = (
                std::collections::HashMap::from([("o".to_owned(), origin_pending)]),
                host_pending,
                std::collections::HashMap::from([(id.clone(), chain)]),
            );
            let state = format!(
                "len {len} reserve {reserve} chain {chain:?} pending {origin_pending}/{host_pending} now {origin_now}/{host_now} queue {items}/{bytes} deferred {deferred}"
            );
            let answer = inner.ready_admits(&id, &inner.streams[&id], (len, reserve), &pending);
            assert_eq!(answer, admitted, "{state}");
            drop(inner);
            hub.scan_ready_with(pending);
            let cleared = hub.lock().streams[&id].needs_ready.is_none();
            assert_eq!(cleared, below_half && admitted, "{state}");
            match (below_half, admitted) {
                (true, true) => woke += 1,
                (true, false) => refused += 1,
                (false, true) => held_by_half += 1,
                (false, false) => {}
            }
        }
        assert!(
            woke > 20 && refused > 20 && held_by_half > 20,
            "{woke} woke, {refused} refused, {held_by_half} held by the half rule"
        );
    }

    /// 19.3 step 5 (review r6, F6.1b): the origin has room but the host budget is still full: a
    /// scan does not wake the producer the origin budget refused, as its retry would be `full`.
    #[test]
    fn s100_fix18_ac1_a_scan_checks_both_budgets_for_a_push_the_origin_refused() {
        let dir = tempfile::tempdir().unwrap();
        let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
        let hub = &host.hub;
        let s = hub
            .test_open(Consumer::Held { origin: "o".into() }, "o".into())
            .unwrap();
        hub.lock()
            .origin_bytes
            .insert("o".into(), ORIGIN_BUDGET - 100);
        assert_eq!(hub.host_push(&s, &[0; 512]), Err(StreamError::Full));
        {
            let mut inner = hub.lock();
            inner.origin_bytes.clear();
            inner.host_bytes = HOST_BUDGET - 100
        };
        let idle = crate::runtime::call::test_chain(&host, vec![]);
        crate::runtime::call::test_rollback(&host, &idle);
        assert!(hub.lock().streams[&s].needs_ready.is_some());
        assert_eq!(hub.host_push(&s, &[0; 512]), Err(StreamError::Full));
    }

    /// 19.3 step 5 (review r6 round 1): a close item that an ask turns its reserve into is not a
    /// producer's push: the refusal and the lag clock stay, and the stream ends `lagging`.
    #[test]
    fn s100_fix18_ac6_a_close_item_clears_no_refusal_and_no_lag_clock() {
        let dir = tempfile::tempdir().unwrap();
        let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
        let clock = TestClock::new();
        host.hub.set_clock(&clock);
        let hub = &host.hub;
        let s = hub
            .test_open(Consumer::Held { origin: "o".into() }, "o".into())
            .unwrap();
        hub.host_open_keeping(&s, b"ask", 1000).unwrap();
        hub.lock()
            .origin_bytes
            .insert("o".into(), ORIGIN_BUDGET - 100);
        assert_eq!(hub.host_push(&s, &[0; 100_000]), Err(StreamError::Full));
        let refused_at = hub.lock().streams[&s].full_since;
        hub.host_close_keeping(&s, b"close", 1000).unwrap();
        assert!(hub.lock().streams[&s].needs_ready.is_some());
        assert_eq!(hub.lock().streams[&s].full_since, refused_at);
        // A close whose reserve is not held is admitted as an item: still no producer push.
        hub.host_close_keeping(&s, b"close", 0).unwrap();
        assert!(hub.lock().streams[&s].needs_ready.is_some());
        assert_eq!(hub.lock().streams[&s].full_since, refused_at);
        clock.advance(LAG + Duration::from_secs(1));
        hub.lock().check_clocks();
        assert_eq!(hub.test_ended(&s), Some(json!("lagging")));
    }

    /// 19.2 (In flight, review r6 round 1): a close that finds the chains gate or a chain's log
    /// busy owes the wake: the hub's worker runs it once the holder lets go, long before the
    /// chain ends.
    #[test]
    fn s100_fix18_ac7_an_owed_wake_runs_when_the_gate_or_a_log_is_let_go() {
        for log_only in [false, true] {
            let dir = tempfile::tempdir().unwrap();
            let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
            let hub = &host.hub;
            let open = || {
                hub.test_open(Consumer::Held { origin: "o".into() }, "o".into())
                    .unwrap()
            };
            let (ask, other) = (open(), open());
            hub.host_open_keeping(&ask, b"ask", 1000).unwrap();
            hub.lock()
                .origin_bytes
                .insert("o".into(), ORIGIN_BUDGET - 100);
            assert_eq!(hub.host_push(&other, &[0; 512]), Err(StreamError::Full));
            let chain = crate::runtime::call::test_chain(&host, vec![]);
            let gate = host.chains.lock().unwrap();
            let log = if log_only {
                drop(gate);
                (None, Some(chain.log.lock().unwrap()))
            } else {
                (Some(gate), None)
            };
            hub.host_close_keeping(&ask, b"close", 1000).unwrap();
            assert!(hub.lock().streams[&other].needs_ready.is_some());
            drop(log);
            let released = Instant::now();
            while hub.lock().streams[&other].needs_ready.is_some() {
                assert!(
                    released.elapsed() < Duration::from_millis(200),
                    "no wake after the release (log only: {log_only})"
                );
                std::thread::sleep(Duration::from_millis(5));
            }
            drop(chain);
        }
    }

    /// 19.3 step 5 (review r6, F6.2): a refusal and its lag timer survive a smaller tentative push
    /// that was admitted in a chain that rolled back.
    #[test]
    fn s100_fix18_ac2_a_rolled_back_tentative_push_leaves_the_refusal_and_the_lag_timer() {
        let dir = tempfile::tempdir().unwrap();
        let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
        let clock = TestClock::new();
        host.hub.set_clock(&clock);
        let hub = &host.hub;
        let s = hub
            .test_open(Consumer::Held { origin: "o".into() }, "o".into())
            .unwrap();
        hub.lock()
            .origin_bytes
            .insert("o".into(), ORIGIN_BUDGET - 100);
        assert_eq!(hub.host_push(&s, &[0; 512]), Err(StreamError::Full));
        let refused_at = hub.lock().streams[&s].full_since;
        assert!(refused_at.is_some());
        // The smaller push is admitted tentatively; its chain rolls back.
        hub.check_push(&s, 10, (0, 0), 0, 0).unwrap();
        let chain = crate::runtime::call::test_chain(&host, vec![pending_push(10)]);
        crate::runtime::call::test_rollback(&host, &chain);
        assert!(hub.lock().streams[&s].needs_ready.is_some());
        assert_eq!(hub.lock().streams[&s].full_since, refused_at);
        clock.advance(LAG + Duration::from_secs(1));
        hub.lock().check_clocks();
        assert_eq!(hub.test_ended(&s), Some(json!("lagging")));
    }

    /// 19.2 (Commit, Byte budgets): a host ask counts the bytes that admitted mod pushes still
    /// have queued in their chains, so it cannot take capacity promised to one of them.
    #[test]
    fn s100_fix15_ac3_a_host_ask_counts_the_pending_bytes_of_mod_pushes() {
        let dir = tempfile::tempdir().unwrap();
        let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
        let s = host
            .hub
            .test_open(Consumer::Held { origin: "o".into() }, "o".into())
            .unwrap();
        let by = ModRef {
            local: LocalName::parse("m").unwrap(),
            identity: "local/m".into(),
        };
        let push = |len| Effect::Push {
            id: "mod-stream".into(),
            body: vec![0; len],
            hop: 0,
            by: by.clone(),
            origin: "o".into(),
        };
        host.hub.lock().create(
            "mod-stream".into(),
            Consumer::Held { origin: "o".into() },
            (Producer::Mod(by.clone()), ("o".into(), None), None),
            false,
        );
        let chain = crate::runtime::call::test_chain(&host, vec![push(ORIGIN_BUDGET - 10)]);
        assert_eq!(
            host.hub.host_open_keeping(&s, b"ask", 1000),
            Err(StreamError::Full)
        );
        assert_eq!(budgets(&host.hub), (0, None));
        // The chain commits, as `take_and_apply` does: its push lands within the budget.
        {
            let _gate = host.chains.lock().unwrap();
            host.apply_effects(std::mem::take(&mut *chain.log.lock().unwrap()))
        };
        assert_eq!(budgets(&host.hub).1, Some(ORIGIN_BUDGET - 10));
        drop(chain);
        assert_eq!(
            host.hub.host_open_keeping(&s, b"ask", 1000),
            Err(StreamError::Full)
        );
        assert!(budgets(&host.hub).1.unwrap() <= ORIGIN_BUDGET);
    }

    /// 19.2 (Commit, Byte budgets): the bytes a chain has queued for another origin count in
    /// the host budget of an ask.
    #[test]
    fn s100_fix15_ac3_a_host_ask_counts_pending_bytes_of_other_origins_in_the_host_budget() {
        let dir = tempfile::tempdir().unwrap();
        let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
        let s = host
            .hub
            .test_open(Consumer::Held { origin: "o".into() }, "o".into())
            .unwrap();
        let push = Effect::Push {
            id: "mod-stream".into(),
            body: vec![0; HOST_BUDGET - 10],
            hop: 0,
            by: modref("m"),
            origin: "p".into(),
        };
        let chain = crate::runtime::call::test_chain(&host, vec![push]);
        assert_eq!(
            host.hub.host_open_keeping(&s, b"ask", 1000),
            Err(StreamError::Full)
        );
        drop(chain);
        host.hub.host_open_keeping(&s, b"ask", 1000).unwrap();
    }

    /// 19.2 (Byte budgets): a host push or ask admitted under the gate is `too-large` past one
    /// item's limit, and an item at the limit is not.
    #[test]
    fn s100_fix15_a_host_push_or_ask_under_the_gate_is_too_large_past_max_item() {
        let hub = Hub::new();
        let open = || {
            hub.test_open(Consumer::Held { origin: "o".into() }, "o".into())
                .unwrap()
        };
        let (s, t) = (open(), open());
        let big = vec![0; MAX_ITEM + 1];
        assert_eq!(
            hub.host_push_in(&s, &big, (0, 0)),
            Err(StreamError::TooLarge)
        );
        assert_eq!(
            hub.host_open_keeping_in(&s, &big, 0, (0, 0)),
            Err(StreamError::TooLarge)
        );
        assert_ne!(
            hub.host_open_keeping_in(&t, &vec![0; MAX_ITEM], 0, (0, 0)),
            Err(StreamError::TooLarge)
        );
        hub.host_push_in(&s, &vec![0; MAX_ITEM], (0, 0)).unwrap();
    }

    /// 19.2 (In flight): a close takes its ask's reserve once; the stream's end frees the rest.
    #[test]
    fn s100_fix12_a_close_reserve_is_freed_once_by_its_close_or_the_end() {
        let hub = Hub::new();
        let s = hub
            .test_open(Consumer::Held { origin: "o".into() }, "o".into())
            .unwrap();
        for _ in 0..3 {
            hub.host_open_push(&s, b"ask").unwrap();
        }
        hub.test_take(&s);
        assert_eq!(budgets(&hub), (3 * CLOSE_RESERVE, Some(3 * CLOSE_RESERVE)));
        hub.host_close_push(&s, b"close").unwrap();
        assert_eq!(
            budgets(&hub),
            (2 * CLOSE_RESERVE + 5, Some(2 * CLOSE_RESERVE + 5))
        );
        hub.test_take(&s);
        assert_eq!(budgets(&hub), (2 * CLOSE_RESERVE, Some(2 * CLOSE_RESERVE)));
        // A second stream of the origin keeps its reserve when the first one ends.
        let other = hub
            .test_open(Consumer::Held { origin: "o".into() }, "o".into())
            .unwrap();
        hub.host_open_push(&other, b"ask").unwrap();
        hub.test_take(&other);
        hub.test_close(&s, json!("cancelled"));
        hub.test_take(&s);
        assert_eq!(budgets(&hub), (CLOSE_RESERVE, Some(CLOSE_RESERVE)));
        hub.test_close(&other, json!("cancelled"));
        hub.test_take(&other);
        assert_eq!(budgets(&hub), (0, None));
    }

    /// 19.3 step 5: an open that finds its stream gone changes no budget; the input an ask
    /// keeps counts while it is open and is freed once, by its close or the end.
    #[test]
    fn s100_fix14_kept_input_counts_while_open_and_is_freed_once() {
        let hub = Hub::new();
        let s = hub
            .test_open(Consumer::Held { origin: "o".into() }, "o".into())
            .unwrap();
        hub.host_open_keeping(&s, b"ask", 1000).unwrap();
        let b = 3 + CLOSE_RESERVE + 1000;
        assert_eq!(budgets(&hub), (b, Some(b)));
        hub.host_close_keeping(&s, b"close", 1000).unwrap();
        assert_eq!(budgets(&hub), (8, Some(8)));
        hub.test_close(&s, serde_json::json!("cancelled"));
        hub.test_take(&s);
        assert_eq!(budgets(&hub), (0, None));
        // The stream is gone: nothing is charged.
        assert_eq!(
            hub.host_open_keeping(&s, b"ask", 1000),
            Err(StreamError::UnknownStream)
        );
        assert_eq!(budgets(&hub), (0, None));
        // An ask whose kept input would pass the origin budget is refused, with no item.
        let s = hub
            .test_open(Consumer::Held { origin: "o".into() }, "o".into())
            .unwrap();
        assert_eq!(
            hub.host_open_keeping(&s, b"ask", ORIGIN_BUDGET),
            Err(StreamError::Full)
        );
        assert_eq!(budgets(&hub), (0, None));
        assert!(hub.test_take(&s).is_empty());
    }

    /// 19.3 step 5: an ask opens only when its item and its close's reserve fit the budget.
    #[test]
    fn s100_fix12_the_open_check_counts_the_item_and_the_reserve() {
        let hub = Hub::new();
        let s = hub
            .test_open(Consumer::Held { origin: "o".into() }, "o".into())
            .unwrap();
        hub.lock().host_bytes = HOST_BUDGET - 3 - CLOSE_RESERVE + 1;
        assert_eq!(hub.host_open_push(&s, b"ask"), Err(StreamError::Full));
        hub.lock().host_bytes -= 1;
        hub.host_open_push(&s, b"ask").unwrap();
        assert_eq!(hub.lock().host_bytes, HOST_BUDGET);
        // The same for the origin client's budget.
        let s = hub
            .test_open(Consumer::Held { origin: "p".into() }, "p".into())
            .unwrap();
        hub.lock().host_bytes = 0;
        hub.lock()
            .origin_bytes
            .insert("p".into(), ORIGIN_BUDGET - 3 - CLOSE_RESERVE + 1);
        assert_eq!(hub.host_open_push(&s, b"ask"), Err(StreamError::Full));
        *hub.lock().origin_bytes.get_mut("p").unwrap() -= 1;
        hub.host_open_push(&s, b"ask").unwrap();
        assert_eq!(hub.lock().origin_bytes["p"], ORIGIN_BUDGET);
    }

    /// 19.6 (At apply): a stream handed from A to X and back to A is A's again, but a `cancel`
    /// (or `resume`) that A's call recorded before the hand-offs is stale and does nothing.
    #[test]
    fn ac3_a_stale_cancel_or_resume_does_nothing_after_a_hand_off_and_back() {
        let dir = tempfile::tempdir().unwrap();
        let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
        let (a, x) = (modref("a"), modref("x"));
        let id = host
            .hub
            .test_open(Consumer::Mod(a.clone()), "local/a".into())
            .unwrap();
        let handoffs = host.hub.info(&id).unwrap().handoffs;
        assert_eq!(handoffs, 0);
        for to in [&x, &a] {
            host.hub.apply(
                &host,
                Effect::HandOff {
                    id: id.clone(),
                    to: to.clone(),
                    to_gen: None,
                },
                true,
            );
        }
        let info = host.hub.info(&id).unwrap();
        assert_eq!(
            (info.consumer.clone(), info.handoffs),
            (Consumer::Mod(a.clone()), 2)
        );
        let cancel = |handoffs| Effect::Cancel {
            id: id.clone(),
            by: Consumer::Mod(a.clone()),
            handoffs,
        };
        host.hub.apply(&host, cancel(0), true);
        assert!(
            host.hub.info(&id).is_some(),
            "a stale cancel ended the stream"
        );
        // The same for `resume`: a stale one leaves the stream deferred.
        let deferred = || host.hub.lock().streams[&id].deferred.is_some();
        host.hub.lock().streams.get_mut(&id).unwrap().deferred = Some(Instant::now());
        let resume = |handoffs| Effect::Resume {
            id: id.clone(),
            by: Consumer::Mod(a.clone()),
            handoffs,
        };
        host.hub.apply(&host, resume(0), true);
        assert!(deferred(), "a stale resume resumed the stream");
        host.hub.apply(&host, resume(2), true);
        assert!(!deferred(), "a current resume did nothing");
        host.hub.apply(&host, cancel(2), true);
        assert!(host.hub.info(&id).is_none(), "a current cancel did nothing");
    }
}

/// Adversary step of S100, sixth pass (red): `push_as_host` checks the budgets under one lock
/// and adds the close reserve under a second. When the stream ends and is removed between the
/// two, the reserve is added to the origin and host budgets but to no stream, so nothing frees
/// it: each such race leaks `CLOSE_RESERVE` bytes of the owner's and the host's budget for
/// good. A `claude` that floods asks while its stream ends wins the race now and then.
#[cfg(test)]
mod adv_s100_reserve {
    use super::*;

    #[test]
    fn adv_s100_reserve_leaks_when_the_stream_ends_between_check_and_reserve() {
        let hub = Hub::new();
        for _ in 0..20_000 {
            let s = hub
                .test_open(Consumer::Held { origin: "o".into() }, "o".into())
                .unwrap();
            let pusher = {
                let (hub, s) = (Arc::clone(&hub), s.clone());
                std::thread::spawn(move || while hub.host_open_push(&s, b"a").is_ok() {})
            };
            std::thread::yield_now();
            hub.test_close(&s, serde_json::json!("cancelled"));
            hub.test_take(&s);
            pusher.join().unwrap();
            hub.test_take(&s);
        }
        let inner = hub.lock();
        assert!(inner.streams.is_empty());
        assert_eq!(
            (inner.host_bytes, inner.origin_bytes.get("o").copied()),
            (0, None),
            "reserves left in the budgets after every stream ended"
        );
    }
}
