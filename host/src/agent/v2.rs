//! Host-owned 0.2.0 Claude session handles and their component readers (TECHNICAL 19.1, 19.3).

use super::ModRef;
use crate::Host;
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::task::{Context, Poll};
use wasmtime::StoreContextMut;
use wasmtime::component::{Destination, FutureProducer, Resource, StreamProducer, StreamResult};

pub(crate) struct SessionMarker;
pub(crate) struct ToolsetMarker;
pub(crate) struct SessionToolsMarker;

/// A session identity is opaque caller data, never a resource or authority key.
pub(crate) fn session_identity() -> String {
    format!("agent:h{}", &super::streams::random_id()[..30])
}

#[derive(
    Clone,
    Copy,
    Debug,
    wasmtime::component::ComponentType,
    wasmtime::component::Lift,
    wasmtime::component::Lower,
)]
#[component(enum)]
#[repr(u8)]
#[allow(
    dead_code,
    reason = "the WIT refusal type includes cases returned by other host interfaces"
)]
pub(crate) enum RefusalCode {
    #[component(name = "bad-request")]
    BadRequest,
    #[component(name = "no-mod")]
    NoMod,
    #[component(name = "no-function")]
    NoFunction,
    #[component(name = "disabled")]
    Disabled,
    #[component(name = "not-granted")]
    NotGranted,
    #[component(name = "conflict")]
    Conflict,
    #[component(name = "cancelled")]
    Cancelled,
    #[component(name = "trap")]
    Trap,
    #[component(name = "internal")]
    Internal,
    #[component(name = "limit-memory")]
    LimitMemory,
    #[component(name = "limit-handles")]
    LimitHandles,
    #[component(name = "limit-inbound")]
    LimitInbound,
    #[component(name = "limit-depth")]
    LimitDepth,
    #[component(name = "limit-state-size")]
    LimitStateSize,
    #[component(name = "limit-state-quota")]
    LimitStateQuota,
    #[component(name = "limit-call-buffer")]
    LimitCallBuffer,
    #[component(name = "limit-tool-calls")]
    LimitToolCalls,
}

#[derive(
    Clone,
    Debug,
    wasmtime::component::ComponentType,
    wasmtime::component::Lift,
    wasmtime::component::Lower,
)]
#[component(record)]
pub(crate) struct BadLaunch {
    pub field: String,
    pub reason: String,
}
#[derive(
    Clone,
    Debug,
    wasmtime::component::ComponentType,
    wasmtime::component::Lift,
    wasmtime::component::Lower,
)]
#[component(record)]
pub(crate) struct VersionNeed {
    pub found: String,
    pub need: String,
}
#[derive(
    Clone,
    Debug,
    wasmtime::component::ComponentType,
    wasmtime::component::Lift,
    wasmtime::component::Lower,
)]
#[component(variant)]
pub(crate) enum StartError {
    #[component(name = "bad-launch")]
    BadLaunch(BadLaunch),
    #[component(name = "destination")]
    Destination,
    #[component(name = "forbidden-header")]
    ForbiddenHeader(String),
    #[component(name = "too-large")]
    TooLarge,
    #[component(name = "not-owner")]
    NotOwner,
    #[component(name = "not-direct")]
    NotDirect,
    #[component(name = "gone")]
    Gone,
    #[component(name = "mismatch")]
    Mismatch(String),
    #[component(name = "no-binary")]
    NoBinary,
    #[component(name = "version")]
    Version(VersionNeed),
    #[component(name = "consent-refused")]
    ConsentRefused(String),
    #[component(name = "failed")]
    Failed(String),
    #[component(name = "refused")]
    Refused(RefusalCode),
}
#[derive(
    Clone,
    Debug,
    wasmtime::component::ComponentType,
    wasmtime::component::Lift,
    wasmtime::component::Lower,
)]
#[component(variant)]
pub(crate) enum Progress {
    #[component(name = "consent-pending")]
    ConsentPending(String),
}
#[derive(
    Clone,
    Debug,
    wasmtime::component::ComponentType,
    wasmtime::component::Lift,
    wasmtime::component::Lower,
)]
#[component(variant)]
pub(crate) enum End {
    #[component(name = "closed")]
    Closed,
    #[component(name = "cancelled")]
    Cancelled,
    #[component(name = "gone")]
    Gone,
    #[component(name = "mismatch")]
    Mismatch(String),
    #[component(name = "no-binary")]
    NoBinary,
    #[component(name = "version")]
    Version(VersionNeed),
    #[component(name = "consent-refused")]
    ConsentRefused(String),
    #[component(name = "failed")]
    Failed(String),
}

#[derive(
    Clone,
    Debug,
    wasmtime::component::ComponentType,
    wasmtime::component::Lift,
    wasmtime::component::Lower,
)]
#[component(variant)]
pub(crate) enum ToolsError {
    #[component(name = "not-granted")]
    NotGranted,
    #[component(name = "unknown-tool")]
    UnknownTool,
    #[component(name = "not-yours")]
    NotYours,
    #[component(name = "consent-refused")]
    ConsentRefused(String),
    #[component(name = "cancelled")]
    Cancelled,
    #[component(name = "refused")]
    Refused(RefusalCode),
}

#[derive(Debug)]
pub(crate) struct ToolsetBridge {
    pub(crate) rep: u32,
    pub(crate) id: String,
    pub(crate) owner: ModRef,
    pub(crate) origin: String,
    pub(crate) calls: AtomicU32,
}
pub(crate) struct ToolsetCallSlot(pub(crate) Arc<ToolsetBridge>);
impl Drop for ToolsetCallSlot {
    fn drop(&mut self) {
        self.0.calls.fetch_sub(1, Ordering::AcqRel);
    }
}

#[derive(Debug, Default)]
pub(crate) struct Toolsets {
    next: AtomicU32,
    live: Mutex<HashMap<u32, Arc<ToolsetBridge>>>,
    sessions: Mutex<HashMap<u32, Arc<SessionToolsBridge>>>,
}
#[derive(Debug)]
pub(crate) struct SessionToolsBridge {
    pub(crate) rep: u32,
    pub(crate) toolset: Arc<ToolsetBridge>,
    pub(crate) identity: String,
}
impl Toolsets {
    pub(crate) fn open_session(
        &self,
        toolset: Arc<ToolsetBridge>,
    ) -> Option<Arc<SessionToolsBridge>> {
        let mut sessions = self.sessions.lock().expect("session tools lock");
        if sessions
            .values()
            .filter(|s| s.toolset.rep == toolset.rep)
            .count()
            >= 32
        {
            return None;
        }
        let rep = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        let identity = session_identity();
        let bridge = Arc::new(SessionToolsBridge {
            rep,
            toolset,
            identity,
        });
        sessions.insert(rep, Arc::clone(&bridge));
        Some(bridge)
    }
    pub(crate) fn get_session(&self, rep: u32) -> Option<Arc<SessionToolsBridge>> {
        self.sessions
            .lock()
            .expect("session tools lock")
            .get(&rep)
            .cloned()
    }
    pub(crate) fn remove_session(&self, rep: u32) {
        self.sessions
            .lock()
            .expect("session tools lock")
            .remove(&rep);
    }
    pub(crate) fn insert(&self, id: String, owner: ModRef, origin: String) -> Arc<ToolsetBridge> {
        let rep = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        let bridge = Arc::new(ToolsetBridge {
            rep,
            id,
            owner,
            origin,
            calls: AtomicU32::new(0),
        });
        self.live
            .lock()
            .expect("v2 toolsets lock")
            .insert(rep, Arc::clone(&bridge));
        bridge
    }
    pub(crate) fn get(&self, rep: u32) -> Option<Arc<ToolsetBridge>> {
        self.live
            .lock()
            .expect("v2 toolsets lock")
            .get(&rep)
            .cloned()
    }
    pub(crate) fn remove(&self, rep: u32) -> Option<Arc<ToolsetBridge>> {
        let removed = self.live.lock().expect("v2 toolsets lock").remove(&rep);
        if removed.is_some() {
            self.sessions
                .lock()
                .expect("session tools lock")
                .retain(|_, session| session.toolset.rep != rep);
        }
        removed
    }
    pub(crate) fn owned_by(&self, identity: &str) -> Vec<u32> {
        self.live
            .lock()
            .expect("v2 toolsets lock")
            .iter()
            .filter_map(|(&rep, bridge)| (bridge.owner.identity == identity).then_some(rep))
            .collect()
    }
}

pub(crate) struct ToolsetFuture {
    pub(crate) rx: tokio::sync::oneshot::Receiver<Result<u32, ToolsError>>,
    pub(crate) host: Weak<Host>,
    pub(crate) rep: u32,
    pub(crate) delivered: bool,
}
impl Drop for ToolsetFuture {
    fn drop(&mut self) {
        if !self.delivered
            && let Some(host) = self.host.upgrade()
            && let Some(bridge) = host.v2_toolsets.remove(self.rep)
        {
            host.close_handle(&bridge.id);
        }
    }
}
impl FutureProducer<crate::runtime::Ctx> for ToolsetFuture {
    type Item = Result<Resource<ToolsetMarker>, ToolsError>;
    fn poll_produce(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        _: StoreContextMut<'_, crate::runtime::Ctx>,
        finish: bool,
    ) -> Poll<wasmtime::Result<Option<Self::Item>>> {
        if finish {
            return Poll::Ready(Ok(None));
        }
        match Pin::new(&mut self.rx).poll(cx) {
            Poll::Ready(Ok(Ok(rep))) => {
                self.delivered = true;
                Poll::Ready(Ok(Some(Ok(Resource::new_own(rep)))))
            }
            Poll::Ready(Ok(Err(error))) => Poll::Ready(Ok(Some(Err(error)))),
            Poll::Ready(Err(_)) => Poll::Ready(Ok(Some(Err(ToolsError::Cancelled)))),
            Poll::Pending => Poll::Pending,
        }
    }
}

/// A ready toolset must outlive a guest that drops its progress stream as
/// soon as the resource future resolves.
pub(crate) fn deliver_toolset_ready(
    progress: tokio::sync::mpsc::UnboundedSender<Progress>,
    future: tokio::sync::oneshot::Sender<Result<u32, ToolsError>>,
    rep: u32,
) {
    drop(progress);
    let _ = future.send(Ok(rep));
}

fn end(outcome: &Value) -> End {
    match outcome {
        Value::String(value) if value == "closed" => End::Closed,
        Value::String(value) if value == "cancelled" => End::Cancelled,
        Value::String(value) if value == "gone" => End::Gone,
        Value::String(value) if value == "no-binary" => End::NoBinary,
        Value::Object(map) => {
            if let Some(value) = map.get("consent-refused").and_then(Value::as_str) {
                End::ConsentRefused(value.to_owned())
            } else if let Some(value) = map.get("mismatch").and_then(Value::as_str) {
                End::Mismatch(value.to_owned())
            } else if let Some(value) = map.get("version") {
                End::Version(VersionNeed {
                    found: value["found"].as_str().unwrap_or_default().to_owned(),
                    need: value["need"].as_str().unwrap_or_default().to_owned(),
                })
            } else {
                End::Failed(
                    map.get("failed")
                        .and_then(Value::as_str)
                        .unwrap_or("Claude ended")
                        .to_owned(),
                )
            }
        }
        _ => End::Failed("Claude ended".into()),
    }
}
fn start_error(outcome: End) -> StartError {
    match outcome {
        End::Closed | End::Cancelled | End::Gone => StartError::Gone,
        End::Mismatch(value) => StartError::Mismatch(value),
        End::NoBinary => StartError::NoBinary,
        End::Version(value) => StartError::Version(value),
        End::ConsentRefused(value) => StartError::ConsentRefused(value),
        End::Failed(value) => StartError::Failed(value),
    }
}

#[derive(Debug, Default)]
pub(crate) struct Sessions {
    next: AtomicU32,
    live: Mutex<HashMap<u32, Arc<SessionBridge>>>,
}
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum HandoffError {
    Missing,
    Invalid,
}
impl Sessions {
    pub(crate) fn next(&self) -> u32 {
        self.next.fetch_add(1, Ordering::Relaxed) + 1
    }
    pub(crate) fn insert(&self, bridge: Arc<SessionBridge>) {
        self.live
            .lock()
            .expect("v2 sessions lock")
            .insert(bridge.rep, bridge);
    }
    pub(crate) fn get(&self, rep: u32) -> Option<Arc<SessionBridge>> {
        self.live
            .lock()
            .expect("v2 sessions lock")
            .get(&rep)
            .cloned()
    }
    /// The one check used by every session method. A rep is not authority: it
    /// may have been moved to another mod while an old caller still has it.
    pub(crate) fn get_owned(
        &self,
        rep: u32,
        owner: &ModRef,
        origin: &str,
    ) -> Result<Arc<SessionBridge>, &'static str> {
        let bridge = self.get(rep).ok_or("not-yours")?;
        if *bridge.owner.lock().expect("session owner lock") != *owner || bridge.origin != origin {
            return Err("not-yours");
        }
        Ok(bridge)
    }
    pub(crate) fn remove(&self, rep: u32) -> Option<Arc<SessionBridge>> {
        self.live.lock().expect("v2 sessions lock").remove(&rep)
    }
    pub(crate) fn by_id(&self, id: &str) -> Option<Arc<SessionBridge>> {
        self.live
            .lock()
            .expect("v2 sessions lock")
            .values()
            .find(|bridge| bridge.id == id)
            .cloned()
    }
    pub(crate) fn open_count(&self, owner: &str) -> usize {
        self.live
            .lock()
            .expect("v2 sessions lock")
            .values()
            .filter(|bridge| bridge.owner.lock().expect("session owner lock").identity == owner)
            .count()
    }
    /// Handoff and owner teardown share the live-table lock. A successful
    /// transfer cannot be selected by the old owner's teardown afterward.
    pub(crate) fn handoff(&self, rep: u32, from: &str, target: ModRef) -> Result<(), HandoffError> {
        let live = self.live.lock().expect("v2 sessions lock");
        let bridge = live.get(&rep).ok_or(HandoffError::Missing)?;
        let mut owner = bridge.owner.lock().expect("session owner lock");
        if bridge.handed_off.swap(true, Ordering::AcqRel)
            || bridge.events_taken.load(Ordering::Acquire)
            || owner.identity != from
        {
            return Err(HandoffError::Invalid);
        }
        *owner = target;
        Ok(())
    }
    pub(crate) fn take_if_owned(&self, rep: u32, identity: &str) -> Option<Arc<SessionBridge>> {
        let mut live = self.live.lock().expect("v2 sessions lock");
        let owned = live.get(&rep).is_some_and(|bridge| {
            bridge.owner.lock().expect("session owner lock").identity == identity
        });
        if owned { live.remove(&rep) } else { None }
    }
    pub(crate) fn take_owned(&self, identity: &str) -> Vec<Arc<SessionBridge>> {
        let mut live = self.live.lock().expect("v2 sessions lock");
        let mut taken = Vec::new();
        live.retain(|_, bridge| {
            if bridge.owner.lock().expect("session owner lock").identity == identity {
                taken.push(Arc::clone(bridge));
                false
            } else {
                true
            }
        });
        taken
    }
}

#[derive(Debug)]
pub(crate) struct SessionBridge {
    pub(crate) rep: u32,
    pub(crate) id: String,
    pub(crate) owner: Mutex<ModRef>,
    pub(crate) origin: String,
    /// Session identity is only returned to the starter and exposed as caller data.
    pub(crate) identity: Mutex<Option<String>>,
    pub(crate) mcp_token: Mutex<Option<crate::TokenId>>,
    pub(crate) handed_off: AtomicBool,
    pub(crate) events_taken: AtomicBool,
    progress: Mutex<Option<tokio::sync::mpsc::UnboundedSender<Progress>>>,
    session: Mutex<Option<tokio::sync::oneshot::Sender<Result<u32, StartError>>>>,
    events: Mutex<Option<tokio::sync::mpsc::Sender<Vec<u8>>>>,
    events_rx: Mutex<Option<tokio::sync::mpsc::Receiver<Vec<u8>>>>,
    ended: Mutex<Option<tokio::sync::oneshot::Sender<Result<(), End>>>>,
    ended_rx: Mutex<Option<tokio::sync::oneshot::Receiver<Result<(), End>>>>,
    direct: Mutex<DirectQueue>,
    ready: Condvar,
}
#[derive(Debug, Default)]
struct DirectQueue {
    items: VecDeque<(Vec<u8>, bool)>,
    normal_bytes: usize,
    total_bytes: usize,
    outcome: Option<Value>,
}
impl SessionBridge {
    pub(crate) fn new(
        rep: u32,
        id: String,
        owner: ModRef,
        origin: String,
    ) -> (
        Arc<Self>,
        tokio::sync::mpsc::UnboundedReceiver<Progress>,
        tokio::sync::oneshot::Receiver<Result<u32, StartError>>,
    ) {
        let (progress, progress_rx) = tokio::sync::mpsc::unbounded_channel();
        let (session, session_rx) = tokio::sync::oneshot::channel();
        let (events, events_rx) = tokio::sync::mpsc::channel(1);
        let (ended, ended_rx) = tokio::sync::oneshot::channel();
        (
            Arc::new(Self {
                rep,
                id,
                owner: Mutex::new(owner),
                origin,
                identity: Mutex::new(None),
                mcp_token: Mutex::new(None),
                handed_off: AtomicBool::new(false),
                events_taken: AtomicBool::new(false),
                progress: Mutex::new(Some(progress)),
                session: Mutex::new(Some(session)),
                events: Mutex::new(Some(events)),
                events_rx: Mutex::new(Some(events_rx)),
                ended: Mutex::new(Some(ended)),
                ended_rx: Mutex::new(Some(ended_rx)),
                direct: Mutex::new(DirectQueue::default()),
                ready: Condvar::new(),
            }),
            progress_rx,
            session_rx,
        )
    }
    pub(crate) fn push(&self, bytes: &[u8]) -> Result<(), super::streams::StreamError> {
        self.push_kind(bytes, false)
    }
    pub(crate) fn push_close(&self, bytes: &[u8]) -> Result<(), super::streams::StreamError> {
        self.push_kind(bytes, true)
    }
    fn push_kind(&self, bytes: &[u8], close: bool) -> Result<(), super::streams::StreamError> {
        use super::streams::{MAX_ITEM, StreamError};
        if bytes.len() > MAX_ITEM {
            return Err(StreamError::TooLarge);
        }
        let mut direct = self.direct.lock().expect("v2 direct lock");
        if direct.outcome.is_some() {
            return Err(StreamError::UnknownStream);
        }
        // Two ordinary in-flight items bound backpressure. Sixty-four small
        // ask closes have reserved room even if the reader pauses at that point.
        if (!close
            && (direct.items.iter().filter(|(_, c)| !c).count() >= 2
                || direct.normal_bytes + bytes.len() > MAX_ITEM))
            || direct.total_bytes + bytes.len() > MAX_ITEM + (64 * 4096)
        {
            return Err(StreamError::Full);
        }
        direct.items.push_back((bytes.to_vec(), close));
        direct.total_bytes += bytes.len();
        if !close {
            direct.normal_bytes += bytes.len();
        }
        self.ready.notify_one();
        Ok(())
    }
    pub(crate) fn finish(&self, value: Value) {
        self.direct
            .lock()
            .expect("v2 direct lock")
            .outcome
            .get_or_insert(value);
        self.ready.notify_all();
    }
    fn next_direct(&self) -> Result<Vec<u8>, Value> {
        let mut direct = self.direct.lock().expect("v2 direct lock");
        loop {
            if let Some((bytes, close)) = direct.items.pop_front() {
                direct.total_bytes -= bytes.len();
                if !close {
                    direct.normal_bytes -= bytes.len();
                }
                return Ok(bytes);
            }
            if let Some(outcome) = &direct.outcome {
                return Err(outcome.clone());
            }
            direct = self.ready.wait(direct).expect("v2 direct wait lock");
        }
    }
    #[expect(
        clippy::type_complexity,
        reason = "the two component readers have distinct end types"
    )]
    pub(crate) fn take_events(
        &self,
    ) -> Option<(
        tokio::sync::mpsc::Receiver<Vec<u8>>,
        tokio::sync::oneshot::Receiver<Result<(), End>>,
    )> {
        if self.events_taken.swap(true, Ordering::AcqRel) {
            return None;
        }
        Some((
            self.events_rx.lock().expect("v2 events lock").take()?,
            self.ended_rx.lock().expect("v2 end lock").take()?,
        ))
    }
    /// Close progress before making the session observable through its future.
    pub(crate) fn deliver_ready(&self) {
        self.progress.lock().expect("v2 progress lock").take();
        if let Some(sender) = self.session.lock().expect("v2 session lock").take() {
            let _ = sender.send(Ok(self.rep));
        }
    }
    /// Bounded direct delivery; the legacy hub carries no 0.2.0 event items.
    pub(crate) fn drive(self: Arc<Self>, host: Weak<Host>) {
        let id = self.id.clone();
        let _ = std::thread::Builder::new()
            .name("watane-session-v2".into())
            .spawn(move || {
                let mut ready = false;
                let mut reported = HashSet::new();
                loop {
                    let next = self.next_direct();
                    match next {
                        Ok(bytes) => {
                            let pending =
                                serde_json::from_slice::<Value>(&bytes).ok().and_then(|v| {
                                    (v["type"] == "consent-pending")
                                        .then(|| v["what"].as_str().unwrap_or_default().to_owned())
                                });
                            if let Some(what) = pending {
                                if reported.insert(what.clone())
                                    && let Some(sender) =
                                        self.progress.lock().expect("v2 progress lock").as_ref()
                                {
                                    let _ = sender.send(Progress::ConsentPending(what));
                                }
                                continue;
                            }
                            if !ready {
                                ready = true;
                                self.deliver_ready();
                            }
                            let sender = self.events.lock().expect("v2 events lock").clone();
                            if sender.is_none_or(|sender| sender.blocking_send(bytes).is_err()) {
                                if let Some(host) = host.upgrade() {
                                    host.stop_v2_session(&id, serde_json::json!("gone"));
                                }
                                break;
                            }
                        }
                        Err(outcome) => {
                            let ended = end(&outcome);
                            if !ready
                                && let Some(sender) =
                                    self.session.lock().expect("v2 session lock").take()
                            {
                                let _ = sender.send(Err(start_error(ended.clone())));
                            }
                            self.progress.lock().expect("v2 progress lock").take();
                            if let Some(sender) = self.ended.lock().expect("v2 end lock").take() {
                                let value = if matches!(ended, End::Closed) {
                                    Ok(())
                                } else {
                                    Err(ended)
                                };
                                let _ = sender.send(value);
                            }
                            self.events.lock().expect("v2 events lock").take();
                            break;
                        }
                    }
                }
                self.progress.lock().expect("v2 progress lock").take();
                self.events.lock().expect("v2 events lock").take();
            });
    }
}

pub(crate) struct ChannelStream<T>(pub tokio::sync::mpsc::Receiver<T>);
impl<T> StreamProducer<crate::runtime::Ctx> for ChannelStream<T>
where
    T: wasmtime::component::Lower + wasmtime::component::Lift + Send + Sync + 'static,
{
    type Item = T;
    type Buffer = Option<T>;
    fn poll_produce(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        _: StoreContextMut<'_, crate::runtime::Ctx>,
        mut destination: Destination<'_, T, Option<T>>,
        finish: bool,
    ) -> Poll<wasmtime::Result<StreamResult>> {
        if finish {
            return Poll::Ready(Ok(StreamResult::Cancelled));
        }
        match self.0.poll_recv(cx) {
            Poll::Ready(Some(value)) => {
                destination.set_buffer(Some(value));
                Poll::Ready(Ok(StreamResult::Completed))
            }
            Poll::Ready(None) => Poll::Ready(Ok(StreamResult::Dropped)),
            Poll::Pending => Poll::Pending,
        }
    }
}

/// Consent progress is finite per start/open and must not block a guest that
/// awaits the resource future before it reads the progress stream.
pub(crate) struct ProgressStream {
    pub(crate) rx: tokio::sync::mpsc::UnboundedReceiver<Progress>,
    pub(crate) host: Weak<Host>,
    pub(crate) id: String,
    pub(crate) session_rep: Option<u32>,
}
impl Drop for ProgressStream {
    fn drop(&mut self) {
        if !self.rx.is_closed()
            && let Some(host) = self.host.upgrade()
        {
            if let Some(rep) = self.session_rep {
                host.stop_v2_session(&self.id, serde_json::json!("gone"));
                host.v2_sessions.remove(rep);
            } else {
                host.close_handle(&self.id);
            }
        }
    }
}
impl StreamProducer<crate::runtime::Ctx> for ProgressStream {
    type Item = Progress;
    type Buffer = Option<Progress>;
    fn poll_produce(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        _: StoreContextMut<'_, crate::runtime::Ctx>,
        mut destination: Destination<'_, Progress, Option<Progress>>,
        finish: bool,
    ) -> Poll<wasmtime::Result<StreamResult>> {
        if finish {
            return Poll::Ready(Ok(StreamResult::Cancelled));
        }
        match self.rx.poll_recv(cx) {
            Poll::Ready(Some(value)) => {
                destination.set_buffer(Some(value));
                Poll::Ready(Ok(StreamResult::Completed))
            }
            Poll::Ready(None) => Poll::Ready(Ok(StreamResult::Dropped)),
            Poll::Pending => Poll::Pending,
        }
    }
}

pub(crate) struct AccessStream {
    pub(crate) rx: tokio::sync::mpsc::Receiver<Vec<u8>>,
    pub(crate) host: Weak<Host>,
    pub(crate) id: String,
}
impl Drop for AccessStream {
    fn drop(&mut self) {
        if let Some(host) = self.host.upgrade() {
            host.finish_access_v2(&self.id);
        }
    }
}
impl StreamProducer<crate::runtime::Ctx> for AccessStream {
    type Item = Vec<u8>;
    type Buffer = Option<Vec<u8>>;
    fn poll_produce(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        _: StoreContextMut<'_, crate::runtime::Ctx>,
        mut destination: Destination<'_, Vec<u8>, Option<Vec<u8>>>,
        finish: bool,
    ) -> Poll<wasmtime::Result<StreamResult>> {
        if finish {
            if let Some(host) = self.host.upgrade() {
                host.finish_access_v2(&self.id);
            }
            return Poll::Ready(Ok(StreamResult::Cancelled));
        }
        match self.rx.poll_recv(cx) {
            Poll::Ready(Some(value)) => {
                destination.set_buffer(Some(value));
                Poll::Ready(Ok(StreamResult::Completed))
            }
            Poll::Ready(None) => Poll::Ready(Ok(StreamResult::Dropped)),
            Poll::Pending => Poll::Pending,
        }
    }
}

pub(crate) struct SessionFuture {
    pub(crate) rx: tokio::sync::oneshot::Receiver<Result<u32, StartError>>,
    pub(crate) host: Weak<Host>,
    pub(crate) rep: u32,
    pub(crate) delivered: bool,
}
#[derive(
    wasmtime::component::ComponentType, wasmtime::component::Lift, wasmtime::component::Lower,
)]
#[component(record)]
pub(crate) struct IdentifiedSession {
    pub(crate) session: Resource<SessionMarker>,
    pub(crate) identity: String,
}
pub(crate) struct IdentifiedSessionFuture {
    pub(crate) inner: SessionFuture,
    pub(crate) identity: String,
}
impl FutureProducer<crate::runtime::Ctx> for IdentifiedSessionFuture {
    type Item = Result<IdentifiedSession, StartError>;
    fn poll_produce(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        store: StoreContextMut<'_, crate::runtime::Ctx>,
        finish: bool,
    ) -> Poll<wasmtime::Result<Option<Self::Item>>> {
        match Pin::new(&mut self.inner).poll_produce(cx, store, finish) {
            Poll::Ready(Ok(Some(Ok(session)))) => Poll::Ready(Ok(Some(Ok(IdentifiedSession {
                session,
                identity: self.identity.clone(),
            })))),
            Poll::Ready(Ok(Some(Err(error)))) => Poll::Ready(Ok(Some(Err(error)))),
            Poll::Ready(Ok(None)) => Poll::Ready(Ok(None)),
            Poll::Ready(Err(error)) => Poll::Ready(Err(error)),
            Poll::Pending => Poll::Pending,
        }
    }
}
impl Drop for SessionFuture {
    fn drop(&mut self) {
        if !self.delivered
            && let Some(host) = self.host.upgrade()
            && let Some(bridge) = host.v2_sessions.get(self.rep)
        {
            host.stop_v2_session(&bridge.id, serde_json::json!("gone"));
            host.v2_sessions.remove(self.rep);
        }
    }
}
impl FutureProducer<crate::runtime::Ctx> for SessionFuture {
    type Item = Result<Resource<SessionMarker>, StartError>;
    fn poll_produce(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        _: StoreContextMut<'_, crate::runtime::Ctx>,
        finish: bool,
    ) -> Poll<wasmtime::Result<Option<Self::Item>>> {
        if finish {
            return Poll::Ready(Ok(None));
        }
        match Pin::new(&mut self.rx).poll(cx) {
            Poll::Ready(Ok(Ok(rep))) => {
                self.delivered = true;
                Poll::Ready(Ok(Some(Ok(Resource::new_own(rep)))))
            }
            Poll::Ready(Ok(Err(error))) => Poll::Ready(Ok(Some(Err(error)))),
            Poll::Ready(Err(_)) => Poll::Ready(Ok(Some(Err(StartError::Gone)))),
            Poll::Pending => Poll::Pending,
        }
    }
}

pub(crate) struct EndFuture(pub tokio::sync::oneshot::Receiver<Result<(), End>>);
impl FutureProducer<crate::runtime::Ctx> for EndFuture {
    type Item = Result<(), End>;
    fn poll_produce(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        _: StoreContextMut<'_, crate::runtime::Ctx>,
        finish: bool,
    ) -> Poll<wasmtime::Result<Option<Self::Item>>> {
        if finish {
            return Poll::Ready(Ok(None));
        }
        match Pin::new(&mut self.0).poll(cx) {
            Poll::Ready(Ok(value)) => Poll::Ready(Ok(Some(value))),
            Poll::Ready(Err(_)) => Poll::Ready(Ok(Some(Err(End::Gone)))),
            Poll::Pending => Poll::Pending,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // HOST-F-76 (part): host-generated OpenAI session identities are distinct while
    // each resource retains the same authority bridge; WIT delivery is checked separately.
    #[test]
    fn s596_two_session_tools_have_distinct_opaque_identities() {
        let owner = ModRef {
            local: crate::LocalName::parse("kernel").unwrap(),
            identity: "local/kernel".into(),
        };
        let toolsets = Toolsets::default();
        let parent = toolsets.insert("authority-handle".into(), owner, "origin".into());
        let one = toolsets.open_session(Arc::clone(&parent)).unwrap();
        let two = toolsets.open_session(Arc::clone(&parent)).unwrap();
        assert_ne!(one.identity, two.identity);
        assert_eq!(one.identity.len(), 37);
        assert!(one.identity.starts_with("agent:h"));
        assert_eq!(one.toolset.id, parent.id);
        assert_eq!(two.toolset.id, parent.id);
        toolsets.remove_session(one.rep);
        assert!(toolsets.get_session(one.rep).is_none());
        assert!(toolsets.get_session(two.rep).is_some());
    }

    // HOST-F-76 (part): opening session resources is bounded per parent toolset.
    #[test]
    fn s596_session_tools_refuse_thirty_third_live_resource() {
        let owner = ModRef {
            local: crate::LocalName::parse("kernel").unwrap(),
            identity: "local/kernel".into(),
        };
        let toolsets = Toolsets::default();
        let parent = toolsets.insert("authority-handle".into(), owner, "origin".into());
        let opened: Vec<_> = (0..32)
            .map(|_| toolsets.open_session(Arc::clone(&parent)).unwrap())
            .collect();
        assert!(toolsets.open_session(Arc::clone(&parent)).is_none());
        toolsets.remove_session(opened[0].rep);
        assert!(toolsets.open_session(Arc::clone(&parent)).is_some());
        toolsets.remove(parent.rep);
        assert!(toolsets.get_session(opened[1].rep).is_none());
    }
    use crate::LocalName;

    #[test]
    fn teardown_and_handoff_choose_one_owner_atomically() {
        for _ in 0..64 {
            let sessions = Arc::new(Sessions::default());
            let old = ModRef {
                local: LocalName::parse("old").unwrap(),
                identity: "old-id".into(),
            };
            let new = ModRef {
                local: LocalName::parse("new").unwrap(),
                identity: "new-id".into(),
            };
            let (bridge, _, _) =
                SessionBridge::new(sessions.next(), "id".into(), old, "origin".into());
            let rep = bridge.rep;
            sessions.insert(bridge);
            let barrier = Arc::new(std::sync::Barrier::new(3));
            let transfer = {
                let sessions = Arc::clone(&sessions);
                let barrier = Arc::clone(&barrier);
                let new = new.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    sessions.handoff(rep, "old-id", new)
                })
            };
            let teardown = {
                let sessions = Arc::clone(&sessions);
                let barrier = Arc::clone(&barrier);
                std::thread::spawn(move || {
                    barrier.wait();
                    sessions.take_owned("old-id")
                })
            };
            barrier.wait();
            let transfer = transfer.join().unwrap();
            let taken = teardown.join().unwrap();
            match transfer {
                Ok(()) => {
                    assert!(taken.is_empty(), "old owner took a handed-off session");
                    sessions.get_owned(rep, &new, "origin").unwrap();
                }
                Err(HandoffError::Missing) => {
                    assert_eq!(taken.len(), 1);
                    assert!(sessions.get(rep).is_none());
                }
                Err(HandoffError::Invalid) => panic!("a first handoff cannot be invalid"),
            }
        }
    }

    #[test]
    fn direct_claude_events_keep_order_and_end_without_hub() {
        let owner = ModRef {
            local: LocalName::parse("owner").unwrap(),
            identity: "owner-id".into(),
        };
        let (bridge, _, _) = SessionBridge::new(1, "id".into(), owner, "origin".into());
        bridge.push(b"event").unwrap();
        bridge.push_close(b"ask-resolved").unwrap();
        bridge.finish(serde_json::json!("closed"));
        assert_eq!(bridge.next_direct(), Ok(b"event".to_vec()));
        assert_eq!(bridge.next_direct(), Ok(b"ask-resolved".to_vec()));
        assert_eq!(bridge.next_direct(), Err(serde_json::json!("closed")));
    }

    #[test]
    fn direct_claude_events_enforce_item_and_normal_queue_limits() {
        use super::super::streams::{MAX_ITEM, StreamError};
        let owner = ModRef {
            local: LocalName::parse("owner").unwrap(),
            identity: "owner-id".into(),
        };
        let (bridge, _, _) = SessionBridge::new(1, "id".into(), owner, "origin".into());
        assert_eq!(
            bridge.push(&vec![0; MAX_ITEM + 1]),
            Err(StreamError::TooLarge)
        );
        bridge.push(b"first").unwrap();
        bridge.push(b"second").unwrap();
        assert_eq!(bridge.push(b"third"), Err(StreamError::Full));
        assert_eq!(bridge.next_direct(), Ok(b"first".to_vec()));
        bridge.push(b"third").unwrap();
        assert_eq!(bridge.next_direct(), Ok(b"second".to_vec()));
        assert_eq!(bridge.next_direct(), Ok(b"third".to_vec()));

        bridge.push(&vec![0; MAX_ITEM]).unwrap();
        assert_eq!(bridge.push(b"excess"), Err(StreamError::Full));
        assert_eq!(bridge.next_direct().unwrap().len(), MAX_ITEM);
        bridge.push(b"after drain").unwrap();
        assert_eq!(bridge.next_direct(), Ok(b"after drain".to_vec()));
    }

    #[test]
    fn direct_claude_close_reserve_survives_full_normal_queue() {
        use super::super::streams::{MAX_ITEM, StreamError};
        let owner = ModRef {
            local: LocalName::parse("owner").unwrap(),
            identity: "owner-id".into(),
        };
        let (bridge, _, _) = SessionBridge::new(1, "id".into(), owner, "origin".into());
        bridge.push(&vec![0; MAX_ITEM]).unwrap();
        for _ in 0..64 {
            bridge.push_close(&vec![1; 4096]).unwrap();
        }
        assert_eq!(bridge.push_close(b"overflow"), Err(StreamError::Full));
        assert_eq!(bridge.next_direct().unwrap().len(), MAX_ITEM);
        assert_eq!(bridge.next_direct().unwrap().len(), 4096);
        bridge.push_close(b"after drain").unwrap();
    }

    #[test]
    fn session_rep_handoff_changes_owner_once_and_removal_denies_both() {
        let old = ModRef {
            local: LocalName::parse("old").unwrap(),
            identity: "old-id".into(),
        };
        let new = ModRef {
            local: LocalName::parse("new").unwrap(),
            identity: "new-id".into(),
        };
        let sessions = Sessions::default();
        let (bridge, _, _) =
            SessionBridge::new(sessions.next(), "id".into(), old.clone(), "origin".into());
        let rep = bridge.rep;
        sessions.insert(bridge);
        sessions.get_owned(rep, &old, "origin").unwrap();
        assert_eq!(
            sessions.get_owned(rep, &new, "origin").err(),
            Some("not-yours")
        );
        sessions.handoff(rep, "old-id", new.clone()).unwrap();
        assert_eq!(
            sessions.get_owned(rep, &old, "origin").err(),
            Some("not-yours")
        );
        sessions.get_owned(rep, &new, "origin").unwrap();
        assert_eq!(
            sessions.handoff(rep, "new-id", old.clone()),
            Err(HandoffError::Invalid)
        );
        sessions.remove(rep).unwrap();
        assert_eq!(
            sessions.get_owned(rep, &new, "origin").err(),
            Some("not-yours")
        );
        assert_eq!(
            sessions.get_owned(rep, &old, "origin").err(),
            Some("not-yours")
        );
    }

    #[test]
    fn foreign_mod_and_origin_cannot_use_a_session_rep() {
        let owner = ModRef {
            local: LocalName::parse("owner").unwrap(),
            identity: "owner-id".into(),
        };
        let foreign = ModRef {
            local: LocalName::parse("foreign").unwrap(),
            identity: "foreign-id".into(),
        };
        let sessions = Sessions::default();
        let (bridge, _, _) =
            SessionBridge::new(sessions.next(), "id".into(), owner.clone(), "origin".into());
        let rep = bridge.rep;
        sessions.insert(bridge);
        sessions.get_owned(rep, &owner, "origin").unwrap();
        assert_eq!(
            sessions.get_owned(rep, &foreign, "origin").err(),
            Some("not-yours")
        );
        assert_eq!(
            sessions.get_owned(rep, &owner, "other-origin").err(),
            Some("not-yours")
        );
    }

    #[test]
    fn deliver_ready_closes_progress_before_session_arrives() {
        let owner = ModRef {
            local: LocalName::parse("owner").unwrap(),
            identity: "owner-id".into(),
        };
        let (bridge, progress_rx, mut session_rx) =
            SessionBridge::new(1, "id".into(), owner, "origin".into());
        bridge.deliver_ready();
        assert!(progress_rx.is_closed());
        assert!(matches!(session_rx.try_recv(), Ok(Ok(1))));
    }

    #[test]
    fn toolset_ready_closes_progress_before_resource_arrives() {
        let (progress_tx, progress_rx) = tokio::sync::mpsc::unbounded_channel();
        let (future_tx, mut future_rx) = tokio::sync::oneshot::channel();
        deliver_toolset_ready(progress_tx, future_tx, 7);
        assert!(progress_rx.is_closed());
        assert!(matches!(future_rx.try_recv(), Ok(Ok(7))));
    }
}
