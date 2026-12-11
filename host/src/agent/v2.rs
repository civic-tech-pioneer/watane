//! Host-owned 0.2.0 Claude session handles and their component readers (TECHNICAL 19.1, 19.3).

use super::ModRef;
use crate::Host;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use wasmtime::StoreContextMut;
use wasmtime::component::{Destination, FutureProducer, Resource, StreamProducer, StreamResult};

pub(crate) struct SessionMarker;
pub(crate) struct ToolsetMarker;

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
}
impl Toolsets {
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
        self.live.lock().expect("v2 toolsets lock").remove(&rep)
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
    pub(crate) host: Arc<Host>,
    pub(crate) rep: u32,
    pub(crate) delivered: bool,
}
impl Drop for ToolsetFuture {
    fn drop(&mut self) {
        if !self.delivered
            && let Some(bridge) = self.host.v2_toolsets.remove(self.rep)
        {
            self.host.close_handle(&bridge.id);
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
    pub(crate) fn owned_by(&self, identity: &str) -> Vec<u32> {
        self.live
            .lock()
            .expect("v2 sessions lock")
            .iter()
            .filter_map(|(&rep, bridge)| {
                (bridge.owner.lock().expect("session owner lock").identity == identity)
                    .then_some(rep)
            })
            .collect()
    }
}

#[derive(Debug)]
pub(crate) struct SessionBridge {
    pub(crate) rep: u32,
    pub(crate) id: String,
    pub(crate) owner: Mutex<ModRef>,
    pub(crate) origin: String,
    pub(crate) handed_off: AtomicBool,
    pub(crate) events_taken: AtomicBool,
    progress: Mutex<Option<tokio::sync::mpsc::UnboundedSender<Progress>>>,
    session: Mutex<Option<tokio::sync::oneshot::Sender<Result<u32, StartError>>>>,
    events: Mutex<Option<tokio::sync::mpsc::Sender<Vec<u8>>>>,
    events_rx: Mutex<Option<tokio::sync::mpsc::Receiver<Vec<u8>>>>,
    ended: Mutex<Option<tokio::sync::oneshot::Sender<Result<(), End>>>>,
    ended_rx: Mutex<Option<tokio::sync::oneshot::Receiver<Result<(), End>>>>,
    direct_tx: std::sync::mpsc::SyncSender<Vec<u8>>,
    direct_rx: Mutex<Option<std::sync::mpsc::Receiver<Vec<u8>>>>,
    outcome: Mutex<Option<Value>>,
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
        let (direct_tx, direct_rx) = std::sync::mpsc::sync_channel(1);
        (
            Arc::new(Self {
                rep,
                id,
                owner: Mutex::new(owner),
                origin,
                handed_off: AtomicBool::new(false),
                events_taken: AtomicBool::new(false),
                progress: Mutex::new(Some(progress)),
                session: Mutex::new(Some(session)),
                events: Mutex::new(Some(events)),
                events_rx: Mutex::new(Some(events_rx)),
                ended: Mutex::new(Some(ended)),
                ended_rx: Mutex::new(Some(ended_rx)),
                direct_tx,
                direct_rx: Mutex::new(Some(direct_rx)),
                outcome: Mutex::new(None),
            }),
            progress_rx,
            session_rx,
        )
    }
    pub(crate) fn push(&self, bytes: &[u8]) -> Result<(), super::streams::StreamError> {
        use super::streams::{MAX_ITEM, StreamError};
        if bytes.len() > MAX_ITEM {
            return Err(StreamError::TooLarge);
        }
        if self.outcome.lock().expect("v2 outcome lock").is_some() {
            return Err(StreamError::UnknownStream);
        }
        match self.direct_tx.try_send(bytes.to_vec()) {
            Ok(()) => Ok(()),
            Err(std::sync::mpsc::TrySendError::Full(_)) => Err(StreamError::Full),
            Err(std::sync::mpsc::TrySendError::Disconnected(_)) => Err(StreamError::UnknownStream),
        }
    }
    pub(crate) fn finish(&self, value: Value) {
        self.outcome
            .lock()
            .expect("v2 outcome lock")
            .get_or_insert(value);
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
    pub(crate) fn drive(self: Arc<Self>, host: Arc<Host>) {
        let id = self.id.clone();
        let Some(rx) = self.direct_rx.lock().expect("v2 direct receiver").take() else {
            return;
        };
        let _ = std::thread::Builder::new()
            .name("watane-session-v2".into())
            .spawn(move || {
                let mut ready = false;
                let mut reported = HashSet::new();
                loop {
                    let next = match rx.recv_timeout(std::time::Duration::from_millis(10)) {
                        Ok(bytes) => Ok(bytes),
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                            let outcome = self.outcome.lock().expect("v2 outcome lock").clone();
                            if let Some(outcome) = outcome {
                                Err(outcome)
                            } else if host.hub.info(&id).is_none() {
                                Err(serde_json::json!("gone"))
                            } else {
                                continue;
                            }
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => Err(self
                            .outcome
                            .lock()
                            .expect("v2 outcome lock")
                            .clone()
                            .unwrap_or_else(|| serde_json::json!("gone"))),
                    };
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
                                host.hub.finish(&id, serde_json::json!("gone"));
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
    pub(crate) host: Arc<Host>,
    pub(crate) id: String,
    pub(crate) session_rep: Option<u32>,
}
impl Drop for ProgressStream {
    fn drop(&mut self) {
        if !self.rx.is_closed() {
            if let Some(rep) = self.session_rep {
                self.host.v2_sessions.remove(rep);
                self.host.hub.finish(&self.id, serde_json::json!("gone"));
            } else {
                self.host.close_handle(&self.id);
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
    pub(crate) host: Arc<Host>,
    pub(crate) id: String,
}
impl Drop for AccessStream {
    fn drop(&mut self) {
        self.host.finish_access_v2(&self.id);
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
            self.host.finish_access_v2(&self.id);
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
    pub(crate) host: Arc<Host>,
    pub(crate) rep: u32,
    pub(crate) delivered: bool,
}
impl Drop for SessionFuture {
    fn drop(&mut self) {
        if !self.delivered
            && let Some(bridge) = self.host.v2_sessions.remove(self.rep)
        {
            self.host.hub.finish(&bridge.id, serde_json::json!("gone"));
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
    use crate::LocalName;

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
