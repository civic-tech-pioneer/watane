//! The call algorithm (TECHNICAL 6.6) and event delivery (TECHNICAL 9.2): runs
//! a top-level call and its chain, then delivers the events it emitted.

use super::{json, limits};
use crate::agent::Effect;
use crate::agent::tools::{AgentFailure, AgentRun, Denied};
use crate::{CallCode, CallError, Caller, EventRecord, Host, Limit, LinkKind, LocalName, Outcome};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
#[cfg(test)]
use std::time::Instant;
use watane_pkg::{Grant, InterfaceName};

/// A live Call grant must authorize the selected provider, including a participant's binding.
pub(super) fn call_granted_for(
    consumer: &crate::catalog::InstalledMod,
    interface: &InterfaceName,
    selected_identity: &str,
    preview: bool,
) -> bool {
    consumer.grants.iter().any(|state| {
        if !state.granted {
            return false;
        }
        let Grant::Call {
            interface: granted,
            provider,
        } = &state.grant
        else {
            return false;
        };
        granted == interface
            && (crate::catalog::parse_identity(selected_identity).as_ref() == Some(provider)
                || (preview
                    && crate::catalog::parse_identity(selected_identity)
                        .is_some_and(|selected| selected.slug == provider.slug))
                || consumer
                    .binds
                    .iter()
                    .any(|bind| bind.provider == *provider && bind.to == selected_identity))
    })
}

mod harness_value;

#[derive(Default)]
struct Effects {
    events: Vec<(LocalName, EventRecord, u8)>,
    manages: Vec<crate::manage::Effect>,
}
#[derive(Default)]
struct InvokeControl {
    cancel: Option<Arc<crate::CallInterrupt>>,
    completion_token: Option<Arc<AtomicBool>>,
}

pub(crate) struct Chain {
    pub(crate) host: Arc<Host>,
    pub(crate) snapshot: Arc<crate::catalog::Catalog>,
    pub(crate) fakes: Option<crate::Fakes>,
    effects: Mutex<Effects>,
    publish: bool,
    ready: AtomicBool,
    job: Arc<Job>,
    /// The requests and stream effects of the chain in call order (19.6). An invoke that fails
    /// cuts the log back to where it was when the invoke began.
    pub(crate) log: Mutex<Vec<Effect>>,
    immediate: Mutex<Vec<Immediate>>,
    log_bytes: AtomicUsize,
    log_overflow: AtomicBool,
    /// The live `/events` connection that a page call named (8.2).
    pub(crate) connection: Option<String>,
    /// The top-level call is an `items` call: a `defer` answer rolls it back (19.2).
    defers: bool,
    deferred: AtomicBool,
    /// The top-level call is the firing of this timer row (19.6).
    timer: Option<(String, u64)>,
    /// An async firing consumed its original row in a committed segment.
    firing_consumed: AtomicBool,
    /// The top-level call failed because its own mod is disabled, removed or updated.
    unavailable: AtomicBool,
    /// The top-level call is an agent's tool: its authority is decided at the run (19.5), and the
    /// chain runs on borrowed authority (19.5, Borrowed authority).
    pub(crate) agent: Option<AgentRun>,
    /// Why the host did not start that tool.
    denied: Mutex<Option<Denied>>,
}
#[derive(Clone, Debug)]
pub(crate) enum Immediate {
    Session { rep: u32, id: String },
    Toolset { rep: u32, id: String },
    Access { id: String },
}
impl Chain {
    pub(crate) fn immediate(&self, effect: Immediate) {
        self.immediate
            .lock()
            .expect("immediate effects lock")
            .push(effect);
    }
    fn rollback_immediate(&self, from: usize) {
        let removed = self
            .immediate
            .lock()
            .expect("immediate effects lock")
            .split_off(from);
        for effect in removed {
            match effect {
                Immediate::Session { rep, id } => {
                    self.host.stop_v2_session(&id, serde_json::json!("gone"));
                    self.host.v2_sessions.remove(rep);
                }
                Immediate::Toolset { rep, id } => {
                    self.host.v2_toolsets.remove(rep);
                    self.host.close_handle(&id);
                }
                Immediate::Access { id } => {
                    self.host.finish_access_v2(&id);
                }
            }
        }
    }
}
pub(crate) struct LogGuard<'a> {
    chain: &'a Chain,
    entries: MutexGuard<'a, Vec<Effect>>,
}
impl LogGuard<'_> {
    pub(crate) fn push(&mut self, effect: Effect) {
        // Debug form includes the owned strings, payloads and shared launch/request data.
        // Charge at least the inline enum size as well as that representation.
        let bytes = format!("{effect:?}")
            .len()
            .max(std::mem::size_of::<Effect>());
        let limits = &self.chain.host.limits;
        let used = self.chain.log_bytes.load(Ordering::Relaxed);
        if self.entries.len() >= limits.effect_entries
            || used.saturating_add(bytes) > limits.effect_bytes
        {
            self.chain.log_overflow.store(true, Ordering::Release);
        } else {
            self.chain.log_bytes.store(used + bytes, Ordering::Relaxed);
            self.entries.push(effect);
        }
    }
}
impl std::ops::Deref for LogGuard<'_> {
    type Target = Vec<Effect>;
    fn deref(&self) -> &Self::Target {
        &self.entries
    }
}
impl Chain {
    pub(crate) fn log_guard(&self) -> LogGuard<'_> {
        LogGuard {
            chain: self,
            entries: self.log.lock().expect("chain log lock poisoned"),
        }
    }
}
#[derive(Clone)]
pub(crate) struct Invocation {
    pub(crate) chain: Arc<Chain>,
    ready_token: Arc<AtomicBool>,
    pub(crate) local: LocalName,
    pub(crate) identity: String,
    pub(crate) depth: u32,
    pub(crate) hop: u8,
    /// The call came through a call link, a top-level `Host::call` of a mod, or a page (19.2).
    pub(crate) link: bool,
    /// The origin client of the call (19, Terms): an identity.
    pub(crate) origin: String,
    /// The install generation of the origin client (19, Terms): an identity alone does not tell
    /// two installs apart. `None` only for a firing, which takes the current one at its call.
    pub(crate) origin_gen: Option<u64>,
    /// The consumer's `Call` link interface that this call came through, if it came through one
    /// (19.2, Ends: the grant a mod stream depends on).
    pub(crate) via: Option<InterfaceName>,
}

/// The caller of a call: a `Caller`, or the host itself (19.1).
#[derive(Clone, Debug)]
pub(crate) enum Who {
    Caller(Caller),
    Host,
}
impl Who {
    pub(crate) fn who(&self) -> String {
        match self {
            Self::Caller(c) => c.who(),
            Self::Host => "host".into(),
        }
    }
}
/// The arguments of a call: JSON, or WIT values that the host built (items, 19.2).
pub(crate) enum Args {
    Json(Value),
    Vals(Vec<wasmtime::component::Val>),
}
enum InvokeValue {
    Json(Value),
    Async {
        identity: String,
        values: Vec<wasmtime::component::Val>,
        cancel: Arc<crate::CallInterrupt>,
        timer_requested: bool,
    },
}
/// A top-level call.
pub(crate) struct Start {
    pub who: Who,
    pub local: LocalName,
    pub function: String,
    pub args: Args,
    pub publish: bool,
    pub subscription: bool,
    /// A host-only export (`stream-sink`, `stream-producer`, `timer-sink`).
    pub internal: bool,
    pub origin: Option<String>,
    /// The install generation that the origin client had when the chain's first effect named it
    /// (a stream's): `None` takes the generation of the snapshot.
    pub origin_gen: Option<u64>,
    pub connection: Option<String>,
    pub hop: u8,
    pub defers: bool,
    pub timer: Option<(String, u64)>,
    /// An agent's tool (19.5, Authority at the run).
    pub agent: Option<AgentRun>,
}
impl Start {
    /// A call of the host's own: an item call, a notification or a firing.
    pub fn internal(
        who: Who,
        local: LocalName,
        function: String,
        args: Args,
        origin: String,
    ) -> Self {
        Self {
            who,
            local,
            function,
            args,
            publish: true,
            subscription: false,
            internal: true,
            origin: Some(origin),
            origin_gen: None,
            connection: None,
            hop: 0,
            defers: false,
            timer: None,
            agent: None,
        }
    }
}
pub(crate) struct Done {
    pub result: Result<Value, CallError>,
    pub deferred: bool,
    /// A committed segment already consumed the firing's original row.
    pub firing_consumed: bool,
    /// The call's own mod was disabled, removed or updated (a firing keeps its row, 19.6).
    pub unavailable: bool,
    pub outcome: Option<Outcome>,
    /// The host did not start an agent's tool (19.5).
    pub denied: Option<Denied>,
}
const DEFERRED: &str = "the consumer deferred the batch";
const IGNORED: &str = "the timer was cancelled or replaced while its firing waited";

fn timer_ops(catalog: &crate::catalog::Catalog, log: &[Effect]) -> Vec<crate::state::TimerOp> {
    crate::agent::timer_ops(log, |origin, generation| {
        catalog.mods.iter().any(|m| {
            m.identity == origin
                && m.enabled
                && m.error.is_none()
                && generation.is_some_and(|g| catalog.install_of(&m.local) == Some(g))
        })
    })
}

/// Commit one segment of an async task before its value or a `state.commit`
/// answer becomes visible. The frame stays in the instance for work that the
/// guest keeps running after an async export returns (TECHNICAL 6.6, 7).
pub(super) fn commit_async_frame(frame: &mut super::CallFrame) -> Result<bool, CallError> {
    frame.ensure_active()?;
    let inv = &frame.invocation;
    let chain = &inv.chain;
    let host = &chain.host;
    let events = std::mem::take(&mut frame.outbox)
        .into_iter()
        .map(|event| {
            Ok(EventRecord {
                interface: event.interface.parse().map_err(CallError::internal)?,
                function: event.function,
                args: event.args,
            })
        })
        .collect::<Result<Vec<_>, CallError>>()?;
    frame.outbox_bytes = 0;
    let manages = std::mem::take(&mut frame.manages);
    let effects = std::mem::take(&mut frame.timer_effects);
    // A Harness with an explicit firing-origin fake opts into running 0.2
    // timers. Other Harness calls continue recording timer requests without
    // scheduling them, as 19.6's fake contract requires.
    let run_harness_timers = chain.fakes.as_ref().is_none_or(|fakes| {
        fakes
            .get("watane:host/timers")
            .is_some_and(|functions| functions.contains_key("firing-origin"))
    });
    let consume_firing = inv.depth == 0 && chain.timer.is_some() && !frame.firing_consumed;
    let has_timers = run_harness_timers && (consume_firing || !effects.is_empty());
    let timer_changes = |catalog: &crate::catalog::Catalog| {
        if !has_timers {
            return Vec::new();
        }
        let mut ops: Vec<_> = chain
            .timer
            .iter()
            .filter(|_| consume_firing)
            .map(|(key, due)| crate::state::TimerOp::DeleteIfDue {
                key: key.clone(),
                due: *due,
            })
            .collect();
        ops.extend(timer_ops(catalog, &effects));
        ops
    };
    let next = frame.state.renew();
    let transaction = std::mem::replace(&mut frame.state, next);
    let changed = transaction.commit_fenced(
        &host.catalog,
        &|catalog| {
            inv.fence_catalog(catalog)?;
            if frame.cancel.load() {
                return Err(CallError::new(
                    crate::CallCode::Cancelled,
                    "call cancelled before commit",
                ));
            }
            Ok(())
        },
        &timer_changes,
        has_timers,
    )?;
    if consume_firing {
        frame.firing_consumed = true;
        chain.firing_consumed.store(true, Ordering::Release);
    }
    if has_timers {
        host.timers.reload(host);
    }
    let mut queued = chain.effects.lock().expect("chain effects lock poisoned");
    queued.manages.extend(manages);
    let (start_drainer, commit_token) = if chain.publish {
        let (start, token) = host.events.enqueue(inv, &events, changed, true);
        (start, Some(token))
    } else {
        (false, None)
    };
    queued.events.extend(
        events
            .into_iter()
            .map(|event| (inv.local.clone(), event, inv.hop)),
    );
    drop(queued);
    if let Some(token) = commit_token {
        host.events.ready_batch(&token);
    }
    // The root call may already have drained this job. One background worker
    // per emitter handles its later commits, away from the guest actor thread.
    if start_drainer {
        let worker_host = Arc::clone(host);
        let emitter = inv.local.clone();
        if let Err(error) = std::thread::Builder::new()
            .name("watane-detached-delivery".into())
            .spawn(move || {
                struct ResetOnDrop<'a> {
                    host: &'a Host,
                    emitter: &'a LocalName,
                    active: bool,
                }
                impl Drop for ResetOnDrop<'_> {
                    fn drop(&mut self) {
                        if self.active {
                            self.host.events.drainer_failed(self.emitter);
                        }
                    }
                }
                let mut reset = ResetOnDrop {
                    host: &worker_host,
                    emitter: &emitter,
                    active: true,
                };
                worker_host
                    .events
                    .drain_detached_emitter(&worker_host, &emitter);
                reset.active = false;
            })
        {
            eprintln!("watane: could not start detached event delivery: {error}");
            host.events.drainer_failed(&inv.local);
        }
    }
    Ok(changed)
}

/// A refused host import cannot leave its task's staged writes or effects
/// available to guest work that ignores the cancellation signal (6.7).
pub(super) fn abort_refused_frame(frame: &mut super::CallFrame) {
    let next = frame.state.renew();
    drop(std::mem::replace(&mut frame.state, next));
    frame.outbox.clear();
    frame.outbox_bytes = 0;
    frame.manages.clear();
    frame.timer_effects.clear();
    frame.cancel.stop();
}

impl Host {
    fn workflow_answer_json(answer: super::async_instance::WorkflowAnswer) -> Value {
        use super::async_instance::WorkflowFailure;
        match answer {
            Ok(bytes) => serde_json::json!({"ok": bytes}),
            Err(failure) => {
                let code = match failure {
                    WorkflowFailure::UnknownWorkflow => serde_json::json!("unknown-workflow"),
                    WorkflowFailure::BadInput(message) => serde_json::json!({"bad-input": message}),
                    WorkflowFailure::IdReused => serde_json::json!("id-reused"),
                    WorkflowFailure::NotYours => serde_json::json!("not-yours"),
                    WorkflowFailure::Failed(message) => serde_json::json!({"failed": message}),
                    WorkflowFailure::Cancelled => serde_json::json!("cancelled"),
                };
                serde_json::json!({"err": code})
            }
        }
    }

    fn tool_workflow_value(
        &self,
        identity: &str,
        value: wasmtime::component::Val,
    ) -> Result<Value, CallError> {
        let future = self.async_instances.take_workflow_future(identity, value)?;
        let answer = future
            .receiver
            .blocking_recv()
            .map_err(CallError::internal)?;
        Ok(Self::workflow_answer_json(answer))
    }

    fn tool_value(
        &self,
        identity: &str,
        value: wasmtime::component::Val,
    ) -> Result<Value, CallError> {
        use wasmtime::component::Val;
        match value {
            Val::Future(value) => {
                let future = self
                    .async_instances
                    .take_byte_future(identity, Val::Future(value))?;
                let bytes = future
                    .receiver
                    .blocking_recv()
                    .map_err(CallError::internal)?;
                Ok(serde_json::json!(bytes))
            }
            Val::Stream(_) => Err(CallError::new(
                CallCode::NoFunction,
                "stream result is not tool-callable",
            )),
            Val::List(values) | Val::Tuple(values) => Ok(Value::Array(
                values
                    .into_iter()
                    .map(|value| self.tool_value(identity, value))
                    .collect::<Result<_, _>>()?,
            )),
            Val::Record(values) => Ok(Value::Object(
                values
                    .into_iter()
                    .map(|(key, value)| Ok((key, self.tool_value(identity, value)?)))
                    .collect::<Result<_, CallError>>()?,
            )),
            Val::Option(None) => Ok(Value::Null),
            Val::Option(Some(value)) => self.tool_value(identity, *value),
            Val::Variant(name, None) => Ok(serde_json::json!(name)),
            Val::Variant(name, Some(value)) => {
                Ok(serde_json::json!({name:self.tool_value(identity, *value)?}))
            }
            Val::Result(result) => {
                let (name, value) = match result {
                    Ok(value) => ("ok", value),
                    Err(value) => ("err", value),
                };
                let payload = match value {
                    Some(value) => self.tool_value(identity, *value)?,
                    None => Value::Null,
                };
                Ok(serde_json::json!({name:payload}))
            }
            value => json::encode(&value),
        }
    }

    fn accept_page_attachment(
        &self,
        identity: &str,
        connection: &str,
        reader: Option<u64>,
        has_body: bool,
    ) {
        if has_body && let Some(reader) = reader {
            self.reader_streams
                .accept_page(identity, connection, reader);
        }
    }

    fn page_value(
        self: &Arc<Self>,
        connection: &str,
        identity: &str,
        value: wasmtime::component::Val,
        cancel: Arc<crate::CallInterrupt>,
    ) -> Result<Value, CallError> {
        use wasmtime::component::Val;
        match value {
            Val::Stream(value) => {
                self.page_stream_result(connection, identity, Val::Stream(value), cancel)
            }
            Val::Future(value) => {
                self.page_future_result(connection, identity, Val::Future(value), cancel, false)
            }
            Val::List(values) | Val::Tuple(values) => Ok(Value::Array(
                values
                    .into_iter()
                    .map(|value| self.page_value(connection, identity, value, Arc::clone(&cancel)))
                    .collect::<Result<_, _>>()?,
            )),
            Val::Record(values) => {
                // A tracked attachment becomes present only when a stream-shaped
                // body is accepted by this page adapter for this connection.
                let reader = values
                    .iter()
                    .find_map(|(name, value)| match (name.as_str(), value) {
                        ("reader", Val::U64(reader)) => Some(*reader),
                        _ => None,
                    });
                let has_body = values
                    .iter()
                    .any(|(name, value)| name == "body" && matches!(value, Val::Stream(_)));
                let answer = Value::Object(
                    values
                        .into_iter()
                        .map(|(key, value)| {
                            Ok((
                                key,
                                self.page_value(connection, identity, value, Arc::clone(&cancel))?,
                            ))
                        })
                        .collect::<Result<_, CallError>>()?,
                );
                self.accept_page_attachment(identity, connection, reader, has_body);
                Ok(answer)
            }
            Val::Option(None) => Ok(Value::Null),
            Val::Option(Some(value)) => self.page_value(connection, identity, *value, cancel),
            Val::Variant(name, None) => Ok(serde_json::json!(name)),
            Val::Variant(name, Some(value)) => {
                Ok(serde_json::json!({name:self.page_value(connection, identity, *value, cancel)?}))
            }
            Val::Result(result) => {
                let (name, value) = match result {
                    Ok(value) => ("ok", value),
                    Err(value) => ("err", value),
                };
                let payload = match value {
                    Some(value) => self.page_value(connection, identity, *value, cancel)?,
                    None => Value::Null,
                };
                Ok(serde_json::json!({name:payload}))
            }
            value => json::encode(&value),
        }
    }

    pub(crate) fn register_async_pipe(
        &self,
        consumer: LocalName,
        interface: InterfaceName,
        cancel: &Arc<crate::CallInterrupt>,
    ) {
        let mut pipes = self.async_pipes.lock().expect("async pipes lock poisoned");
        pipes.retain(|(_, _, signal)| signal.strong_count() > 0);
        pipes.push((consumer, interface, Arc::downgrade(cancel)));
    }

    pub(crate) fn fence_async_pipes(&self, consumer: &LocalName, interface: &InterfaceName) {
        let mut pipes = self.async_pipes.lock().expect("async pipes lock poisoned");
        pipes.retain(|(owner, link, signal)| {
            if let Some(cancel) = signal.upgrade() {
                if owner == consumer && link == interface {
                    cancel.stop();
                }
                true
            } else {
                false
            }
        });
    }

    pub(crate) fn close_page_handles(&self, connection: &str) {
        self.reader_streams.close_connection(connection);
        if let Some(handles) = self
            .page_handles
            .lock()
            .expect("page handles lock poisoned")
            .remove(connection)
        {
            for (_, signal) in handles {
                signal.stop();
            }
        }
    }

    fn register_page_handle(&self, connection: &str, id: &str, cancel: Arc<crate::CallInterrupt>) {
        self.page_handles
            .lock()
            .expect("page handles lock poisoned")
            .entry(connection.to_owned())
            .or_default()
            .insert(id.to_owned(), cancel);
    }

    fn finish_page_handle(&self, connection: &str, id: &str) {
        let mut pages = self
            .page_handles
            .lock()
            .expect("page handles lock poisoned");
        if let Some(handles) = pages.get_mut(connection) {
            handles.remove(id);
            if handles.is_empty() {
                pages.remove(connection);
            }
        }
    }

    fn page_stream_result(
        self: &Arc<Self>,
        connection: &str,
        identity: &str,
        value: wasmtime::component::Val,
        cancel: Arc<crate::CallInterrupt>,
    ) -> Result<Value, CallError> {
        let mut stream = self.async_instances.take_byte_stream(identity, value)?;
        let id = crate::agent::streams::random_id();
        self.register_page_handle(connection, &id, Arc::clone(&cancel));
        let connection = connection.to_owned();
        let weak = Arc::downgrade(self);
        let handle_id = id.clone();
        std::thread::Builder::new().name("watane-page-stream".into()).spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
            if let Ok(runtime) = runtime {
                runtime.block_on(async {
                    // The page learns this handle from its call reply. Hold both data and the
                    // terminal message until /channel has sent that reply (6.6).
                    let replied = tokio::select! {
                        _ = cancel.wait_for_reply() => true,
                        _ = cancel.cancelled() => { stream.close(); false },
                    };
                    if !replied {
                        if let Some(host) = weak.upgrade() {
                            host.finish_page_handle(&connection, &handle_id);
                        }
                        return;
                    }
                    let mut seq = 0_u64;
                    loop {
                        let chunk = tokio::select! {
                            chunk = stream.receiver.recv() => chunk,
                            _ = cancel.cancelled() => { stream.close(); None },
                        };
                        let Some(chunk) = chunk else { break; };
                        let Some(host) = weak.upgrade() else { break; };
                        let message = serde_json::json!({"type":"stream","stream":handle_id,"seq":seq,"value":chunk}).to_string();
                        if !host.push_page_message(&connection, message).await { cancel.stop(); break; }
                        seq += 1;
                    }
                    if let Some(host) = weak.upgrade() {
                        let message = serde_json::json!({"type":"stream-end","stream":handle_id}).to_string();
                        host.push_page_message(&connection, message).await;
                        host.finish_page_handle(&connection, &handle_id);
                    }
                });
            }
        }).map_err(CallError::internal)?;
        Ok(serde_json::json!({"stream":id}))
    }

    fn page_future_result(
        self: &Arc<Self>,
        connection: &str,
        identity: &str,
        value: wasmtime::component::Val,
        cancel: Arc<crate::CallInterrupt>,
        workflow_start: bool,
    ) -> Result<Value, CallError> {
        enum Future {
            Bytes(super::async_instance::ByteFuture),
            Workflow(super::async_instance::WorkflowFuture),
        }
        let future = if workflow_start {
            Future::Workflow(self.async_instances.take_workflow_future(identity, value)?)
        } else {
            Future::Bytes(self.async_instances.take_byte_future(identity, value)?)
        };
        let id = crate::agent::streams::random_id();
        self.register_page_handle(connection, &id, Arc::clone(&cancel));
        let connection = connection.to_owned();
        let weak = Arc::downgrade(self);
        let handle_id = id.clone();
        std::thread::Builder::new().name("watane-page-future".into()).spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
            if let Ok(runtime) = runtime {
                runtime.block_on(async {
                    let mut value = tokio::select! {
                        value = async {
                            match future {
                                Future::Bytes(future) => future.receiver.await.ok().map(|bytes| serde_json::json!(bytes)),
                                Future::Workflow(future) => future.receiver.await.ok().map(Self::workflow_answer_json),
                            }
                        } => value,
                        _ = cancel.cancelled() => None,
                    };
                    if value.is_some() {
                        tokio::select! {
                            _ = cancel.wait_for_reply() => {},
                            _ = cancel.cancelled() => value = None,
                        }
                    }
                    if let Some(host) = weak.upgrade() {
                        if let Some(value) = value {
                            let message = serde_json::json!({"type":"future","future":handle_id,"value":value}).to_string();
                            host.push_page_message(&connection, message).await;
                        }
                        host.finish_page_handle(&connection, &handle_id);
                    }
                });
            }
        }).map_err(CallError::internal)?;
        Ok(serde_json::json!({"future":id}))
    }
}

pub(crate) fn run(
    host: &Host,
    caller: &Caller,
    local: &LocalName,
    function: &str,
    args: Value,
    publish: bool,
    subscription: bool,
) -> Result<Outcome, CallError> {
    run_connection(
        host,
        caller,
        local,
        function,
        args,
        publish,
        subscription,
        None,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "one entry point for every top-level call"
)]
pub(crate) fn run_connection(
    host: &Host,
    caller: &Caller,
    local: &LocalName,
    function: &str,
    args: Value,
    publish: bool,
    subscription: bool,
    connection: Option<String>,
) -> Result<Outcome, CallError> {
    run_connection_cancel(
        host,
        caller,
        local,
        function,
        args,
        publish,
        subscription,
        connection,
        None,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "the page call carries its own cancellation signal"
)]
pub(crate) fn run_connection_cancel(
    host: &Host,
    caller: &Caller,
    local: &LocalName,
    function: &str,
    args: Value,
    publish: bool,
    subscription: bool,
    connection: Option<String>,
    cancel: Option<Arc<crate::CallInterrupt>>,
) -> Result<Outcome, CallError> {
    let done = run_start_cancel(
        host,
        Start {
            who: Who::Caller(caller.clone()),
            local: local.clone(),
            function: function.to_owned(),
            args: Args::Json(args),
            publish,
            subscription,
            internal: false,
            origin: None,
            origin_gen: None,
            connection,
            hop: 0,
            defers: false,
            timer: None,
            agent: None,
        },
        cancel,
    );
    done.result.map(|value| {
        let mut outcome = done.outcome.expect("a succeeded call has an outcome");
        outcome.value = value;
        outcome
    })
}

/// An agent's tool as a top-level call (19.5): the handle's origin client is its origin client,
/// and the host decides just before it starts whether it may run (Authority at the run).
pub(crate) fn run_agent(
    host: &Host,
    run: &AgentRun,
    handle: crate::Handle,
    local: &LocalName,
    function: &str,
    args: Value,
) -> Result<Value, AgentFailure> {
    let done = run_start(
        host,
        Start {
            who: Who::Caller(Caller::Agent(handle)),
            local: local.clone(),
            function: function.to_owned(),
            args: Args::Json(args),
            publish: true,
            subscription: false,
            internal: false,
            origin: None,
            origin_gen: None,
            connection: None,
            hop: 0,
            defers: false,
            timer: None,
            agent: Some(run.clone()),
        },
    );
    match (done.denied, done.result) {
        (Some(d), _) => Err(AgentFailure::Denied(d)),
        (None, Ok(v)) => Ok(v),
        // The tool's mod was removed, disabled or updated before the call started: the tool is
        // not in the handle's tools now (19.5, Authority at the run).
        (None, Err(_)) if done.unavailable => Err(AgentFailure::Denied(Denied::UnknownTool)),
        (None, Err(e)) => Err(AgentFailure::Call(e)),
    }
}

fn identity_of(snapshot: &crate::catalog::Catalog, local: &LocalName) -> String {
    snapshot
        .mods
        .iter()
        .find(|m| &m.local == local)
        .map_or_else(|| format!("local/{local}"), |m| m.identity.clone())
}

/// Puts a chain in flight: its queued effects count for the limits of every call (19.2, Commit).
fn register(host: &Host, chain: &Arc<Chain>) {
    let mut chains = host
        .chains
        .lock()
        .expect("lock poisoned: another thread panicked while holding it");
    chains.retain(|c| c.strong_count() > 0);
    chains.push(Arc::downgrade(chain));
}
/// Takes the chain's queued effects, under the gate of 19.2 (Commit), and applies them when the
/// chain succeeded; else they are given back (a harness) or dropped. Either way the chain's
/// reservation ends.
fn take_and_apply(host: &Host, chain: &Chain, apply: bool) -> Vec<Effect> {
    if !apply {
        chain.rollback_immediate(0);
    }
    let log = {
        let _gate = host
            .chains
            .lock()
            .expect("lock poisoned: another thread panicked while holding it");
        let log = std::mem::take(
            &mut *chain
                .log
                .lock()
                .expect("lock poisoned: another thread panicked while holding it"),
        );
        chain.log_bytes.store(0, Ordering::Relaxed);
        if apply {
            host.apply_effects(log);
            Vec::new()
        } else {
            log
        }
    };
    // Its pending bytes are no longer held: a producer refused for them may fit now.
    host.chain_ended();
    log
}

/// Ends a chain of `test_chain` as a failed call does: its effects are dropped.
#[cfg(test)]
pub(crate) fn test_rollback(host: &Host, chain: &Chain) {
    take_and_apply(host, chain, false);
}

/// A chain in flight that holds `effects` and commits nothing, for the tests of the budgets.
#[cfg(test)]
pub(crate) fn test_chain(host: &Host, effects: Vec<Effect>) -> Arc<Chain> {
    let chain = Arc::new(Chain {
        host: host.weak.upgrade().expect("host open"),
        snapshot: Arc::new(
            host.catalog
                .lock()
                .expect("lock poisoned: another thread panicked while holding it")
                .clone(),
        ),
        fakes: None,
        effects: Mutex::new(Effects::default()),
        publish: false,
        ready: AtomicBool::new(false),
        job: Arc::new(Job::new()),
        log: Mutex::new(effects),
        immediate: Mutex::new(Vec::new()),
        log_bytes: AtomicUsize::new(0),
        log_overflow: AtomicBool::new(false),
        connection: None,
        defers: false,
        deferred: AtomicBool::new(false),
        timer: None,
        firing_consumed: AtomicBool::new(false),
        unavailable: AtomicBool::new(false),
        agent: None,
        denied: Mutex::new(None),
    });
    register(host, &chain);
    chain
}

pub(crate) fn run_start(host: &Host, start: Start) -> Done {
    run_start_cancel(host, start, None)
}

fn run_start_cancel(host: &Host, start: Start, cancel: Option<Arc<crate::CallInterrupt>>) -> Done {
    let failed = |error: CallError| Done {
        result: Err(error),
        deferred: false,
        firing_consumed: false,
        unavailable: false,
        outcome: None,
        denied: None,
    };
    let snapshot = Arc::new(
        host.catalog
            .lock()
            .expect("lock poisoned: another thread panicked while holding it")
            .clone(),
    );
    let Some(strong) = host.weak.upgrade() else {
        return failed(CallError::internal("host closed"));
    };
    let Start {
        who,
        local,
        function,
        args,
        publish,
        subscription,
        internal,
        origin,
        origin_gen,
        connection,
        hop,
        defers,
        timer,
        agent,
    } = start;
    let origin = origin.unwrap_or_else(|| match &who {
        Who::Caller(Caller::Mod(m)) if !subscription => identity_of(&snapshot, m),
        _ => identity_of(&snapshot, &local),
    });
    // A firing takes the generation of its row's origin at its call, after the lock.
    let origin_gen = origin_gen.or_else(|| {
        if timer.is_some() {
            return None;
        }
        snapshot
            .mods
            .iter()
            .find(|m| m.identity == origin)
            .and_then(|m| snapshot.install_of(&m.local))
    });
    let connection = connection.filter(|c| {
        matches!(who, Who::Caller(Caller::Page)) && host.page_connection_live(c, &local)
    });
    let link =
        !subscription && !internal && matches!(who, Who::Caller(Caller::Mod(_) | Caller::Page));
    let chain = Arc::new(Chain {
        host: strong,
        snapshot: Arc::clone(&snapshot),
        fakes: host
            .fakes
            .lock()
            .expect("lock poisoned: another thread panicked while holding it")
            .clone(),
        effects: Mutex::new(Effects::default()),
        publish,
        ready: AtomicBool::new(false),
        job: Arc::new(Job::new()),
        log: Mutex::new(Vec::new()),
        immediate: Mutex::new(Vec::new()),
        log_bytes: AtomicUsize::new(0),
        log_overflow: AtomicBool::new(false),
        connection,
        defers,
        deferred: AtomicBool::new(false),
        timer,
        firing_consumed: AtomicBool::new(false),
        unavailable: AtomicBool::new(false),
        agent,
        denied: Mutex::new(None),
    });
    register(host, &chain);
    let invocation = Invocation {
        chain: Arc::clone(&chain),
        ready_token: Arc::new(AtomicBool::new(false)),
        identity: identity_of(&snapshot, &local),
        local,
        depth: 0,
        hop,
        link,
        origin,
        origin_gen,
        via: None,
    };
    let result = invocation.invoke_with_cancel(
        &who,
        &function,
        args,
        subscription,
        internal,
        InvokeControl {
            cancel,
            completion_token: None,
        },
    );
    let effects = std::mem::take(
        &mut *chain
            .effects
            .lock()
            .expect("lock poisoned: another thread panicked while holding it"),
    );
    let log = take_and_apply(host, &chain, chain.fakes.is_none() && result.is_ok());
    let deferred = chain.deferred.load(Ordering::Acquire);
    let events = effects
        .events
        .iter()
        .map(|(_, event, _)| event.clone())
        .collect();
    let manages = effects.manages;
    let mut requests = Vec::new();
    let records = if chain.fakes.is_some() {
        if result.is_ok() {
            let manage_requests = manages
                .iter()
                .filter(|e| matches!(e.action, crate::manage::Action::Fake { request: true }))
                .count();
            host.manage_serial
                .fetch_add(manage_requests, Ordering::AcqRel);
            requests = crate::agent::records(&log);
        }
        manages.iter().map(|e| e.record.clone()).collect()
    } else {
        host.apply_manage(manages);
        Vec::new()
    };
    if publish {
        host.events.finish(host, &chain);
    }
    #[cfg(feature = "test-streams")]
    if matches!(who, Who::Caller(Caller::Agent(_))) {
        host.agent_gate.finish();
    }
    match result {
        Ok(value) => Done {
            outcome: Some(Outcome {
                value: Value::Null,
                events,
                manages: records,
                requests,
            }),
            result: Ok(value),
            deferred: false,
            firing_consumed: chain.firing_consumed.load(Ordering::Acquire),
            unavailable: false,
            denied: None,
        },
        Err(error) => Done {
            result: Err(error),
            deferred,
            firing_consumed: chain.firing_consumed.load(Ordering::Acquire),
            unavailable: chain.unavailable.load(Ordering::Acquire),
            outcome: None,
            denied: *chain
                .denied
                .lock()
                .expect("lock poisoned: another thread panicked while holding it"),
        },
    }
}

impl Invocation {
    pub(super) fn fence_catalog(&self, catalog: &crate::catalog::Catalog) -> Result<(), CallError> {
        // The per-task generation fence belongs to persistent 0.2.0 instances.
        // Legacy host-only callbacks may finish after their mod is removed.
        if !self
            .chain
            .snapshot
            .components
            .get(&self.local)
            .is_some_and(|component| component.async_model)
        {
            return Ok(());
        }
        let callee_live = catalog.mods.iter().any(|m| {
            m.local == self.local
                && m.identity == self.identity
                && m.enabled
                && m.error.is_none()
                && catalog.install_of(&m.local) == self.chain.snapshot.install_of(&m.local)
        });
        let origin_live = (self.depth == 0 && self.chain.timer.is_some())
            || catalog.mods.iter().any(|m| {
                m.identity == self.origin
                    && m.enabled
                    && m.error.is_none()
                    && self
                        .origin_gen
                        .is_none_or(|generation| catalog.install_of(&m.local) == Some(generation))
            });
        if callee_live && origin_live {
            Ok(())
        } else {
            Err(CallError::new(
                CallCode::Cancelled,
                "call origin or mod install changed",
            ))
        }
    }
    /// The resolved origin is visible only in the timer owner's top-level firing (19.6).
    pub(crate) fn firing_origin(&self) -> Option<&str> {
        (self.depth == 0 && self.chain.timer.is_some()).then_some(self.origin.as_str())
    }
    /// The origin client that a P17 prompt names (6.12): only in a chain an agent's tool started
    /// (19.5); a page, a mod or a firing gives none.
    pub(crate) fn agent_origin_client(&self) -> Option<String> {
        self.chain.agent.as_ref().map(|_| self.origin.clone())
    }

    pub(super) fn storage(&self) -> Result<(), CallError> {
        let catalog = self
            .chain
            .host
            .catalog
            .lock()
            .expect("lock poisoned: another thread panicked while holding it");
        self.fence_catalog(&catalog)?;
        if catalog.mods.iter().any(|m| {
            m.local == self.local
                && m.grants
                    .iter()
                    .any(|g| g.granted && matches!(g.grant, Grant::Storage))
        }) {
            Ok(())
        } else {
            Err(CallError::new(
                CallCode::NotGranted,
                format!("{} has no grant for watane:host/state", self.local),
            ))
        }
    }
    /// The mod of this invocation holds the grant, else `not_granted` (the stub of W9).
    pub(super) fn granted(&self, grant: &Grant, interface: &str) -> Result<(), CallError> {
        let catalog = self
            .chain
            .host
            .catalog
            .lock()
            .expect("lock poisoned: another thread panicked while holding it");
        self.fence_catalog(&catalog)?;
        if catalog.mods.iter().any(|m| {
            m.local == self.local && m.grants.iter().any(|g| g.granted && &g.grant == grant)
        }) {
            Ok(())
        } else {
            Err(CallError::new(
                CallCode::NotGranted,
                format!("{} has no grant for watane:host/{interface}", self.local),
            ))
        }
    }
    /// A function of `watane:host/manage` called by this invocation's mod (6.10).
    pub(super) fn manage(
        &self,
        queued: &mut Vec<crate::manage::Effect>,
        function: &str,
        args: Value,
    ) -> Result<Value, CallError> {
        let serial = self.chain.host.manage_serial.load(Ordering::Acquire);
        let fake = self.chain.fakes.as_ref().map(|fakes| {
            (
                fakes.get("watane:host/manage").cloned().unwrap_or_default(),
                serial,
            )
        });
        let chain = self
            .chain
            .effects
            .lock()
            .expect("lock poisoned: another thread panicked while holding it")
            .manages
            .clone();
        self.chain.host.manage_call(
            &self.local,
            fake.as_ref().map(|(fakes, serial)| (fakes, *serial)),
            queued,
            &chain,
            function,
            args,
        )
    }
    pub(super) fn nested(
        &self,
        interface: &InterfaceName,
        function: &str,
        args: Value,
    ) -> Result<Value, CallError> {
        let fake_key = format!(
            "{}:{}/{}",
            interface.namespace(),
            interface.package(),
            interface.interface()
        );
        if let Some(fakes) = &self.chain.fakes {
            let value = fakes
                .get(&fake_key)
                .and_then(|functions| functions.get(function))
                .cloned()
                .ok_or_else(|| {
                    CallError::new(CallCode::Trap, format!("no fake for {fake_key}.{function}"))
                })?;
            return Ok(value);
        }
        let (nested, linked_interface) = self.nested_target(interface)?;
        let result = nested.invoke(
            &Who::Caller(Caller::Mod(self.local.clone())),
            &format!("{}.{function}", linked_interface.interface()),
            Args::Json(args),
            false,
            false,
        );
        self.chain.host.events.ready_invocation(&nested);
        result
    }

    pub(super) fn nested_values(
        &self,
        interface: &InterfaceName,
        function: &str,
        values: Vec<wasmtime::component::Val>,
        cancel: Arc<crate::CallInterrupt>,
    ) -> Result<(String, Vec<wasmtime::component::Val>), CallError> {
        let (nested, linked_interface) = self.nested_target(interface)?;
        let result = nested.invoke_values(
            &Who::Caller(Caller::Mod(self.local.clone())),
            &format!("{}.{function}", linked_interface.interface()),
            values,
            cancel,
        );
        self.chain.host.events.ready_invocation(&nested);
        result
    }
    fn nested_target(&self, interface: &InterfaceName) -> Result<(Self, InterfaceName), CallError> {
        let current = self
            .chain
            .host
            .catalog
            .lock()
            .expect("lock poisoned: another thread panicked while holding it")
            .clone();
        let consumer = current
            .mods
            .iter()
            .find(|m| m.local == self.local)
            .ok_or_else(|| CallError::new(CallCode::NotGranted, "consumer was removed"))?;
        let link = consumer
            .links
            .iter()
            .find(|l| matches!(l.kind, LinkKind::Call) && &l.interface == interface);
        let provider = link.and_then(|l| l.provider.as_ref());
        if provider.is_none() {
            return Err(CallError::new(
                CallCode::NotGranted,
                format!(
                    "{} may not call {interface}: not granted or no provider is linked",
                    self.local
                ),
            ));
        }
        let provider = provider.expect("provider.is_none() returned above");
        let target = current
            .mods
            .iter()
            .find(|m| &m.local == provider)
            .filter(|m| m.enabled && m.error.is_none());
        if target.is_none() {
            return Err(CallError::new(
                CallCode::NotGranted,
                format!("provider {provider} is disabled or unavailable"),
            ));
        }
        if !target.is_some_and(|target| {
            call_granted_for(
                consumer,
                interface,
                &target.identity,
                self.chain.host.is_preview(),
            )
        }) {
            return Err(CallError::new(
                CallCode::NotGranted,
                format!(
                    "{} may not call {interface}: selected provider is not granted",
                    self.local
                ),
            ));
        }
        let linked_interface = link
            .and_then(|l| l.provider_interface.as_ref())
            .ok_or_else(|| {
                CallError::new(CallCode::NotGranted, "no provider interface is linked")
            })?;
        let nested = Self {
            chain: Arc::clone(&self.chain),
            ready_token: Arc::new(AtomicBool::new(false)),
            local: provider.clone(),
            identity: target.map(|m| m.identity.clone()).unwrap_or_default(),
            depth: self.depth.saturating_add(1),
            hop: self.hop,
            link: true,
            origin: self.origin.clone(),
            origin_gen: self.origin_gen,
            via: Some(interface.clone()),
        };
        Ok((nested, linked_interface.clone()))
    }

    fn invoke_collect_responder<T>(&self, responder: &Self, invoke: impl FnOnce() -> T) -> T {
        let result = invoke();
        // The responder's task-return events must be ready even if the
        // collector's surrounding chain remains held.
        self.chain.host.events.ready_invocation(responder);
        result
    }

    /// A collect of the collector's own outlet (9.4): the joined answers.
    pub(super) fn collect(
        &self,
        interface: &InterfaceName,
        function: &str,
        args: Value,
        expected: Option<&wasmtime::component::Type>,
    ) -> Result<(Value, Vec<super::limits::InboundGuard>), CallError> {
        if let Some(fakes) = &self.chain.fakes {
            let key = format!(
                "{}:{}/{}",
                interface.namespace(),
                interface.package(),
                interface.interface()
            );
            let value = fakes
                .get(&key)
                .and_then(|functions| functions.get(function))
                .cloned()
                .unwrap_or_else(|| Value::Array(Vec::new()));
            return Ok((value, Vec::new()));
        }
        let current = self
            .chain
            .host
            .catalog
            .lock()
            .expect("lock poisoned: another thread panicked while holding it")
            .clone();
        let mut subscribers: Vec<_> = current
            .mods
            .iter()
            .filter(|m| m.enabled && m.error.is_none())
            .collect();
        subscribers.sort_by(|a, b| a.local.cmp(&b.local));
        let mut answers = Vec::new();
        // Keep reverse-direction charges until the linker has converted the
        // joined answer. The inbound meter checks both this pair and C's total.
        let mut answer_inbound = Vec::new();
        for m in subscribers {
            for link in m.links.iter().filter(|l| {
                matches!(l.kind, LinkKind::Subscribe)
                    && l.provider.as_ref() == Some(&self.local)
                    && l.provider_interface.as_ref() == Some(interface)
            }) {
                if !m.grants.iter().any(|g| g.granted && matches!(&g.grant, Grant::Subscribe { interface, .. } if interface == &link.interface)) {
                    continue;
                }
                let nested = Self {
                    chain: Arc::clone(&self.chain),
                    ready_token: Arc::new(AtomicBool::new(false)),
                    local: m.local.clone(),
                    identity: m.identity.clone(),
                    depth: self.depth.saturating_add(1),
                    hop: self.hop,
                    link: false,
                    origin: m.identity.clone(),
                    origin_gen: self.chain.snapshot.install_of(&m.local),
                    via: None,
                };
                let mut append = |list: Vec<Value>| -> Result<(), CallError> {
                    if let Some(expected) = expected {
                        let answer = match json::decode(
                            expected,
                            &serde_json::json!({"ok": list}),
                            "$",
                        ) {
                            Ok(answer) => answer,
                            Err(error) => {
                                eprintln!(
                                    "watane: collect {interface}.{function} of {} from {} failed: {}: {}",
                                    self.local,
                                    m.local,
                                    super::linker::refusal_case(error.code),
                                    error.message
                                );
                                return Ok(());
                            }
                        };
                        // A typed collect returns bytes from S to C. Reserve
                        // before those bytes are lowered into C's store.
                        answer_inbound.push(
                            self.chain
                                .host
                                .inbound
                                .reserve_value(
                                    m.identity.clone(),
                                    self.identity.clone(),
                                    &answer,
                                    expected,
                                    &self.chain.host.limits,
                                )
                                .map_err(|mut error| {
                                    error.message = format!(
                                        "collect {interface}.{function}: {}",
                                        error.message
                                    );
                                    error
                                })?,
                        );
                    }
                    answers.extend(list);
                    Ok(())
                };
                let result = self.invoke_collect_responder(&nested, || {
                    nested.invoke(
                        &Who::Caller(Caller::Mod(self.local.clone())),
                        &format!("{}.{function}", link.interface),
                        Args::Json(args.clone()),
                        true,
                        false,
                    )
                });
                match result {
                    Ok(Value::Array(list)) => append(list)?,
                    Ok(Value::Object(mut result)) if result.len() == 1 => {
                        match result.remove("ok") {
                            Some(Value::Array(list)) => append(list)?,
                            _ => eprintln!(
                                "watane: collect {interface}.{function} of {} from {} failed: not an ok list",
                                self.local, m.local
                            ),
                        }
                    }
                    Ok(_) => eprintln!(
                        "watane: collect {interface}.{function} of {} from {} failed: not a list",
                        self.local, m.local
                    ),
                    Err(error) => {
                        let code = if expected.is_some() {
                            super::linker::refusal_case(error.code).to_owned()
                        } else {
                            format!("{:?}", error.code)
                        };
                        eprintln!(
                            "watane: collect {interface}.{function} of {} from {} failed: {code}: {}",
                            self.local, m.local, error.message
                        );
                    }
                }
            }
        }
        Ok((Value::Array(answers), answer_inbound))
    }

    /// Runs one invoke; a failure cuts the chain's log back to where it began (19.6).
    pub(crate) fn invoke(
        &self,
        caller: &Who,
        name: &str,
        args: Args,
        subscription: bool,
        internal: bool,
    ) -> Result<Value, CallError> {
        self.invoke_with_cancel(
            caller,
            name,
            args,
            subscription,
            internal,
            InvokeControl::default(),
        )
    }

    fn invoke_with_cancel(
        &self,
        caller: &Who,
        name: &str,
        args: Args,
        subscription: bool,
        internal: bool,
        control: InvokeControl,
    ) -> Result<Value, CallError> {
        let mark = self
            .chain
            .log
            .lock()
            .expect("lock poisoned: another thread panicked while holding it")
            .len();
        let immediate_mark = self
            .chain
            .immediate
            .lock()
            .expect("immediate effects lock")
            .len();
        if control.cancel.as_ref().is_some_and(|cancel| cancel.load()) {
            return Err(CallError::new(
                CallCode::Cancelled,
                "page connection closed",
            ));
        }
        let result = self.invoke_inner(caller, name, args, subscription, internal, control);
        if result.is_err() {
            self.chain.rollback_immediate(immediate_mark);
            let mut log = self
                .chain
                .log
                .lock()
                .expect("lock poisoned: another thread panicked while holding it");
            log.truncate(mark);
            self.chain.log_bytes.store(
                log.iter()
                    .map(|e| format!("{e:?}").len().max(std::mem::size_of::<Effect>()))
                    .sum(),
                Ordering::Relaxed,
            );
        }
        match result? {
            InvokeValue::Json(value) => Ok(value),
            InvokeValue::Async {
                identity,
                mut values,
                cancel,
                timer_requested,
            } => {
                if self.chain.fakes.is_some() {
                    return match values.pop() {
                        Some(value) => harness_value::read(
                            &self.chain.host,
                            &identity,
                            value,
                            name == "workflow.start",
                            timer_requested,
                        ),
                        None => Ok(Value::Null),
                    };
                }
                match values.pop() {
                    None => Ok(Value::Null),
                    Some(wasmtime::component::Val::Stream(value)) => {
                        let Some(connection) = self.chain.connection.as_deref() else {
                            cancel.stop();
                            self.chain
                                .host
                                .async_instances
                                .close_value(&identity, wasmtime::component::Val::Stream(value))?;
                            return Err(CallError::new(
                                CallCode::NoFunction,
                                "stream result requires a page channel",
                            ));
                        };
                        self.chain.host.page_stream_result(
                            connection,
                            &identity,
                            wasmtime::component::Val::Stream(value),
                            cancel,
                        )
                    }
                    Some(wasmtime::component::Val::Future(value)) => {
                        if self.chain.connection.is_none()
                            && matches!(caller, Who::Caller(Caller::Agent(_)))
                        {
                            let value = wasmtime::component::Val::Future(value);
                            return if name == "workflow.start" {
                                self.chain.host.tool_workflow_value(&identity, value)
                            } else {
                                self.chain.host.tool_value(&identity, value)
                            };
                        }
                        let Some(connection) = self.chain.connection.as_deref() else {
                            cancel.stop();
                            self.chain
                                .host
                                .async_instances
                                .close_value(&identity, wasmtime::component::Val::Future(value))?;
                            return Err(CallError::new(
                                CallCode::NoFunction,
                                "future result requires a page channel",
                            ));
                        };
                        self.chain.host.page_future_result(
                            connection,
                            &identity,
                            wasmtime::component::Val::Future(value),
                            cancel,
                            name == "workflow.start",
                        )
                    }
                    Some(value) => match self.chain.connection.as_deref() {
                        Some(connection) => self
                            .chain
                            .host
                            .page_value(connection, &identity, value, cancel),
                        None if matches!(caller, Who::Caller(Caller::Agent(_))) => {
                            self.chain.host.tool_value(&identity, value)
                        }
                        None => json::encode(&value),
                    },
                }
            }
        }
    }
    fn invoke_values(
        &self,
        caller: &Who,
        name: &str,
        values: Vec<wasmtime::component::Val>,
        cancel: Arc<crate::CallInterrupt>,
    ) -> Result<(String, Vec<wasmtime::component::Val>), CallError> {
        match self.invoke_inner(
            caller,
            name,
            Args::Vals(values),
            false,
            false,
            InvokeControl {
                cancel: Some(cancel),
                completion_token: None,
            },
        )? {
            InvokeValue::Async {
                identity, values, ..
            } => Ok((identity, values)),
            InvokeValue::Json(_) => Err(CallError::new(
                CallCode::NoFunction,
                "nested async call requires an async provider",
            )),
        }
    }
    fn invoke_inner(
        &self,
        caller: &Who,
        name: &str,
        args: Args,
        subscription: bool,
        internal: bool,
        control: InvokeControl,
    ) -> Result<InvokeValue, CallError> {
        let chain = &self.chain;
        let host = &chain.host;
        if self.depth > host.limits.depth {
            return Err(CallError::limit(Limit::Depth, "nested call depth exceeded"));
        }
        let unavailable = |error: CallError| {
            if self.depth == 0 {
                chain.unavailable.store(true, Ordering::Release);
            }
            error
        };
        let m = chain
            .snapshot
            .mods
            .iter()
            .find(|m| m.local == self.local)
            .ok_or_else(|| {
                unavailable(CallError::new(
                    CallCode::NoMod,
                    format!("no mod {}", self.local),
                ))
            })?;
        if !m.enabled {
            return Err(unavailable(CallError::new(
                CallCode::Disabled,
                format!("mod {} is disabled", self.local),
            )));
        }
        if let Some(error) = &m.error {
            return Err(CallError::internal(error));
        }
        let compiled = chain
            .snapshot
            .components
            .get(&self.local)
            .ok_or_else(|| CallError::new(CallCode::NoFunction, "mod has no logic part"))?;
        let function = if internal {
            compiled.find_host(name)?
        } else {
            compiled.find(name, subscription)?
        };
        let workflow_status =
            function.interface == "watane:workflow/workflow@0.1.0" && function.name == "status";
        if self.depth > 0
            && matches!(&args, Args::Vals(_))
            && !function.ty.async_()
            && !workflow_status
        {
            return Err(CallError::new(
                CallCode::NoFunction,
                "linked 0.2.0 provider function is not async",
            ));
        }
        // An own export may return a host resource to a linked mod. The page
        // protocol cannot hold that resource, so do not run it from a page.
        if self.depth == 0
            && !internal
            && matches!(caller, Who::Caller(Caller::Page))
            && (!function.ty.params().all(|(_, ty)| json::callable(&ty))
                || !function.ty.results().all(|ty| json::page_result(&ty)))
        {
            return Err(CallError::new(
                CallCode::NoFunction,
                "function shape is unavailable to a page",
            ));
        }
        if self.depth == 0
            && !internal
            && chain.connection.is_none()
            && chain.fakes.is_none()
            && function.ty.results().any(|ty| json::has_async_result(&ty))
            && (!matches!(caller, Who::Caller(Caller::Agent(_)))
                || function.ty.results().any(|ty| json::has_stream_result(&ty)))
        {
            return Err(CallError::new(
                CallCode::NoFunction,
                "async result is unavailable on this call surface",
            ));
        }
        let params = match args {
            Args::Json(args) => json::arguments(&function.ty, args)?,
            Args::Vals(values) => values,
        };
        #[cfg(feature = "test-streams")]
        if self.depth == 0 && matches!(caller, Who::Caller(Caller::Agent(_))) {
            host.agent_gate.pass();
        }
        let interrupt = host.call_token(&m.identity);
        let lock = Arc::clone(
            host.call_locks
                .lock()
                .expect("lock poisoned: another thread panicked while holding it")
                .entry(m.identity.clone())
                .or_default(),
        );
        let _guard = if compiled.async_model {
            None
        } else {
            Some(lock.lock(&interrupt).map_err(unavailable)?)
        };
        let (origin, origin_gen);
        {
            let current = host
                .catalog
                .lock()
                .expect("lock poisoned: another thread panicked while holding it");
            let active = current
                .mods
                .iter()
                .find(|current| {
                    current.local == m.local
                        && current.identity == m.identity
                        && current.package == m.package
                })
                .ok_or_else(|| {
                    unavailable(CallError::new(
                        CallCode::NoMod,
                        "mod was removed or updated",
                    ))
                })?;
            self.fence_catalog(&current).map_err(unavailable)?;
            if !active.enabled {
                return Err(unavailable(CallError::new(
                    CallCode::Disabled,
                    "mod is disabled",
                )));
            }
            // The origin client must still be there when the call starts, after the lock
            // (19, Terms): else the call carries the called mod's own identity. A firing also
            // reads its row again: one cancelled or replaced meanwhile is ignored (19.6).
            let (mut wanted, mut wanted_gen) = (self.origin.clone(), self.origin_gen);
            if self.depth == 0
                && let Some((key, due)) = &chain.timer
            {
                match host.state.timer_row(key) {
                    Ok(Some((row_due, origin))) if row_due == *due => {
                        (wanted, wanted_gen) = (origin, None);
                    }
                    _ => {
                        chain.deferred.store(true, Ordering::Release);
                        return Err(CallError::internal(IGNORED));
                    }
                }
            }
            if let (0, Some(run)) = (self.depth, &chain.agent) {
                // An agent's tool runs as the handle's origin client, or not at all: never as
                // the tool's mod (19, Terms; 19.5, Authority at the run).
                (origin, origin_gen) =
                    host.agent_authority(&current, run, &self.local, name)
                        .map_err(|denied| {
                            *chain.denied.lock().expect(
                                "lock poisoned: another thread panicked while holding it",
                            ) = Some(denied);
                            CallError::new(CallCode::NotGranted, "the agent's tool may not run now")
                        })?;
            } else {
                // The identity and the install generation (a reinstall is another install).
                let still = current.mods.iter().find(|o| {
                    o.identity == wanted
                        && o.enabled
                        && o.error.is_none()
                        && wanted_gen.is_none_or(|g| current.install_of(&o.local) == Some(g))
                });
                let who = still.unwrap_or(active);
                origin = who.identity.clone();
                origin_gen = current.install_of(&who.local);
            }
            if let Who::Caller(Caller::Mod(other)) = caller {
                // Selection can precede a wait for this mod's lock. Check
                // authority again before invoking the selected export.
                let authorized = if subscription && (chain.publish || self.depth > 0) {
                    current.mods.iter().any(|p| &p.local == other && p.enabled)
                        && active.links.iter().any(|link| {
                            matches!(link.kind, LinkKind::Subscribe)
                                && link.provider.as_ref() == Some(other)
                                && link.interface.to_string() == function.interface
                                && active.grants.iter().any(|g| g.granted && matches!(&g.grant, Grant::Subscribe { interface, .. } if interface == &link.interface))
                        })
                } else if self.depth > 0 {
                    current
                        .mods
                        .iter()
                        .filter(|m| &m.local == other && m.enabled)
                        .any(|consumer| {
                            consumer.links.iter().any(|link| {
                                matches!(link.kind, LinkKind::Call)
                                    && link.provider.as_ref() == Some(&self.local)
                                    && link
                                        .provider_interface
                                        .as_ref()
                                        .is_some_and(|i| i.to_string() == function.interface)
                                    && call_granted_for(
                                        consumer,
                                        &link.interface,
                                        &active.identity,
                                        self.chain.host.is_preview(),
                                    )
                            })
                        })
                } else {
                    true
                };
                if !authorized {
                    return Err(CallError::new(
                        CallCode::NotGranted,
                        "grant or provider was withdrawn while waiting for the mod",
                    ));
                }
            }
        }

        let transaction = host.state.transaction(&m.identity, &host.limits)?;
        let identity = match caller {
            Who::Caller(Caller::Page) => "page".to_owned(),
            Who::Caller(Caller::Agent(handle)) => format!("agent:{handle}"),
            Who::Caller(Caller::Mod(l)) => identity_of(&chain.snapshot, l),
            Who::Host => "host".to_owned(),
        };
        let invocation = Self {
            origin: origin.clone(),
            origin_gen,
            ..self.clone()
        };
        if compiled.async_model {
            let frame_cancel = control
                .cancel
                .unwrap_or_else(|| Arc::new(crate::CallInterrupt::new()));
            let param_types: Vec<_> = function.ty.params().map(|(_, ty)| ty).collect();
            let inbound = match caller {
                Who::Caller(Caller::Mod(local)) => Some(host.inbound.reserve(
                    identity_of(&chain.snapshot, local),
                    m.identity.clone(),
                    &params,
                    &param_types,
                    &host.limits,
                )?),
                _ => None,
            };
            let frame = super::CallFrame {
                _inbound: inbound,
                state: transaction,
                caller: caller.who(),
                who: caller.clone(),
                identity,
                outbox: Vec::new(),
                outbox_bytes: 0,
                manages: Vec::new(),
                timer_effects: Vec::new(),
                timer_requested: false,
                firing_consumed: false,
                invocation,
                completion_token: control.completion_token,
                folder_budget: crate::picked_folder::OperationBudget::default(),
                cancel: Arc::clone(&frame_cancel),
                refusal: super::Refusal::new(Arc::clone(&frame_cancel)),
            };
            let result = host.async_instances.invoke(
                host.engine.as_ref().clone(),
                Arc::clone(compiled),
                host.limits.clone(),
                m.identity.clone(),
                Arc::clone(&interrupt),
                function.clone(),
                params,
                frame,
                commit_async_frame,
            )?;
            return Ok(InvokeValue::Async {
                identity: m.identity.clone(),
                values: result.values,
                cancel: frame_cancel,
                timer_requested: result.timer_requested,
            });
        }
        let mut store = super::linker::store(
            &host.engine,
            transaction,
            (caller.clone(), identity),
            &host.limits,
            invocation,
            Arc::clone(&interrupt),
        )?;
        if interrupt.load() {
            return Err(CallError::new(
                CallCode::Trap,
                "mod disabled or removed during call",
            ));
        }
        let stderr = store.data().stderr.clone();
        let result = (|| -> wasmtime::Result<Value> {
            let instance = compiled.pre.instantiate(&mut store)?;
            let (_, interface) = instance
                .get_export(&mut store, None, &function.interface)
                .ok_or_else(|| CallError::internal("compiled interface disappeared"))?;
            let (_, export) = instance
                .get_export(&mut store, Some(&interface), &function.name)
                .ok_or_else(|| CallError::internal("compiled function disappeared"))?;
            let func = instance
                .get_func(&mut store, export)
                .ok_or_else(|| CallError::internal("compiled export is not a function"))?;
            let mut results =
                vec![wasmtime::component::Val::Bool(false); function.ty.results().len()];
            func.call(&mut store, &params, &mut results)?;
            if interrupt.load() {
                return Err(
                    CallError::new(CallCode::Trap, "mod disabled or removed during call").into(),
                );
            }
            if chain.log_overflow.load(Ordering::Acquire) {
                return Err(
                    CallError::limit(Limit::CallBuffer, "call effect log limit exceeded").into(),
                );
            }
            Ok(match results.first() {
                Some(value) => json::encode(value)?,
                None => Value::Null,
            })
        })();
        let value = result.map_err(|e| limits::classify(e, &stderr))?;
        if self.depth == 0 && chain.defers && value == Value::String("defer".into()) {
            // A deferred call is rolled back like a failed one, but it is no failure (19.2).
            chain.deferred.store(true, Ordering::Release);
            return Err(CallError::internal(DEFERRED));
        }
        let ctx = store.into_data();
        let frame = ctx.legacy.expect("a 0.1.0 call has its own frame");
        let events = frame
            .outbox
            .into_iter()
            .map(|event| {
                Ok(EventRecord {
                    interface: event.interface.parse().map_err(CallError::internal)?,
                    function: event.function,
                    args: event.args,
                })
            })
            .collect::<Result<Vec<_>, CallError>>()?;
        let manages = frame.manages;
        // The rows are built inside the write transaction (`State::commit`): the catalog is
        // read for a moment there. Removal changes the catalog before it opens the timer
        // rewrite transaction (19.6, Timers).
        let has_timers = self.depth == 0
            && chain.fakes.is_none()
            && (chain.timer.is_some()
                || chain
                    .log
                    .lock()
                    .expect("lock poisoned: another thread panicked while holding it")
                    .iter()
                    .any(|e| matches!(e, Effect::TimerAfter { .. } | Effect::TimerCancel { .. })));
        let timers = || {
            if !has_timers {
                return Vec::new();
            }
            let log = chain
                .log
                .lock()
                .expect("lock poisoned: another thread panicked while holding it");
            let mut ops: Vec<_> = chain
                .timer
                .iter()
                .map(|(key, due)| crate::state::TimerOp::DeleteIfDue {
                    key: key.clone(),
                    due: *due,
                })
                .collect();
            let catalog = host
                .catalog
                .lock()
                .expect("lock poisoned: another thread panicked while holding it");
            ops.extend(timer_ops(&catalog, &log));
            ops
        };
        if interrupt.load() {
            return Err(CallError::new(
                CallCode::Trap,
                "mod disabled or removed during call",
            ));
        }
        let changed = frame.state.commit(&timers, has_timers)?;
        let mut effects = chain
            .effects
            .lock()
            .expect("lock poisoned: another thread panicked while holding it");
        effects.manages.extend(manages);
        if chain.publish {
            // Enqueue before releasing the mod lock; no invocation waits here.
            let _ = host.events.enqueue(self, &events, changed, false);
        }
        effects.events.extend(
            events
                .into_iter()
                .map(|e| (self.local.clone(), e, self.hop)),
        );
        Ok(InvokeValue::Json(value))
    }
}

// Queue coordination never covers a Wasm call or a wait for a mod lock.
#[derive(Default)]
pub(crate) struct Deliveries {
    pending: Arc<Mutex<Pending>>,
    wake: Arc<Condvar>,
}
impl std::fmt::Debug for Deliveries {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Deliveries").finish_non_exhaustive()
    }
}
#[derive(Default)]
struct Pending {
    emitters: BTreeMap<LocalName, Emitter>,
    dispatch_active: bool,
    subscribers: BTreeMap<LocalName, SubscriberQueue>,
    subscriber_workers: usize,
    next_delivery_sequence: u128,
    #[cfg(test)]
    after_invoke: Option<SubscriberInvokeHook>,
}
#[cfg(test)]
struct SubscriberInvokeHook {
    local: LocalName,
    arrived: Arc<std::sync::Barrier>,
    resume: Arc<std::sync::Barrier>,
}
const SUBSCRIBER_QUEUE_LIMIT: usize = 256;
const SUBSCRIBER_WORKER_LIMIT: usize = 256;
#[derive(Default)]
struct SubscriberQueue {
    work: VecDeque<SubscriberWork>,
    active_job: Option<Arc<Job>>,
    completion_token: Option<Arc<AtomicBool>>,
}
struct SubscriberWork {
    invocation: Invocation,
    function: String,
    emitter: LocalName,
    event: EventRecord,
    sequence: u128,
    counted: bool,
}
#[derive(Default)]
struct Emitter {
    events: VecDeque<Delivery>,
    active: bool,
    pages: VecDeque<Publication>,
    detached: VecDeque<Arc<Chain>>,
    background_running: bool,
}
struct Job {
    pending: AtomicUsize,
    publications: AtomicUsize,
    deliveries: AtomicUsize,
    changed: Mutex<BTreeSet<LocalName>>,
}
impl Job {
    fn new() -> Self {
        Self {
            // The root invoke holds one count until it releases its mod locks.
            pending: AtomicUsize::new(1),
            publications: AtomicUsize::new(0),
            deliveries: AtomicUsize::new(0),
            changed: Mutex::new(BTreeSet::new()),
        }
    }
    fn complete(&self) -> bool {
        self.pending.load(Ordering::Acquire) == 0
    }
    fn published(&self) -> bool {
        self.complete() && self.publications.load(Ordering::Acquire) == 0
    }
}
struct Delivery {
    chain: Arc<Chain>,
    sequence: u128,
    emitter: LocalName,
    event: EventRecord,
    hop: u8,
    accepted: Arc<AtomicBool>,
    // Link candidates at commit, including disabled or ungranted subscribers.
    // Live enabled/grant/link state is checked again at dispatch.
    recipients: BTreeMap<LocalName, u64>,
    ready_token: Arc<AtomicBool>,
    // `state.commit` events must wait for the effects lock to be released,
    // even when a detached chain's root is already ready.
    commit_ready_token: Arc<AtomicBool>,
    requires_commit_ready: bool,
}
impl Pending {
    fn accept_subscriber(&mut self, mut work: SubscriberWork) -> Result<bool, Box<SubscriberWork>> {
        let local = work.invocation.local.clone();
        let job = Arc::clone(&work.invocation.chain.job);
        let can_start = self.subscriber_workers < SUBSCRIBER_WORKER_LIMIT;
        let lane = self.subscribers.entry(local).or_default();
        if lane.work.len() >= SUBSCRIBER_QUEUE_LIMIT || (lane.active_job.is_none() && !can_start) {
            return Err(Box::new(work));
        }
        let start = lane.active_job.is_none();
        work.counted = start
            || lane
                .active_job
                .as_ref()
                .is_some_and(|active| Arc::ptr_eq(active, &job))
            || (lane
                .completion_token
                .as_ref()
                .is_some_and(|token| token.load(Ordering::Acquire))
                && lane.work.is_empty());
        if work.counted {
            job.pending.fetch_add(1, Ordering::Release);
        }
        if start {
            lane.active_job = Some(job);
            self.subscriber_workers += 1;
        }
        lane.work.push_back(work);
        Ok(start)
    }

    fn take_ready(&mut self) -> Option<Delivery> {
        if self.dispatch_active {
            return None;
        }
        let mut heads: Vec<_> = self
            .emitters
            .iter()
            .filter_map(|(local, emitter)| {
                if emitter.active {
                    return None;
                }
                let head = emitter.events.front()?;
                Some((local.clone(), head.sequence))
            })
            .collect();
        heads.sort_by_key(|(_, sequence)| *sequence);
        let mut blocked: BTreeMap<LocalName, u128> = BTreeMap::new();
        let mut selected = None;
        for (local, _) in heads {
            let head = self
                .emitters
                .get(&local)
                .and_then(|emitter| emitter.events.front())
                .expect("a selected emitter has a head");
            let ready = if head.requires_commit_ready {
                head.commit_ready_token.load(Ordering::Acquire)
            } else {
                head.chain.ready.load(Ordering::Acquire) || head.ready_token.load(Ordering::Acquire)
            };
            if !ready
                || head.recipients.keys().any(|name| {
                    blocked
                        .get(name)
                        .is_some_and(|sequence| *sequence < head.sequence)
                })
            {
                for queued in &self.emitters[&local].events {
                    for name in queued.recipients.keys() {
                        blocked
                            .entry(name.clone())
                            .and_modify(|sequence: &mut u128| {
                                *sequence = (*sequence).min(queued.sequence)
                            })
                            .or_insert(queued.sequence);
                    }
                }
                continue;
            }
            selected = Some(local);
            break;
        }
        let local = selected?;
        let emitter = self
            .emitters
            .get_mut(&local)
            .expect("selected emitter is registered");
        self.dispatch_active = true;
        emitter.active = true;
        emitter.events.pop_front()
    }
}
struct Publication {
    job: Arc<Job>,
    // Emitted event messages are included only if they survive the limits.
    messages: Vec<(Arc<AtomicBool>, String)>,
}
impl Deliveries {
    fn enqueue_subscriber(&self, work: SubscriberWork) {
        let local = work.invocation.local.clone();
        let mut pending = self
            .pending
            .lock()
            .expect("lock poisoned: another thread panicked while holding it");
        let start = match pending.accept_subscriber(work) {
            Ok(start) => start,
            Err(work) => {
                drop(pending);
                eprintln!(
                    "watane: event {}.{} sequence {} from {} to {} failed: limit: subscriber delivery queue full",
                    work.event.interface, work.event.function, work.sequence, work.emitter, local
                );
                return;
            }
        };
        drop(pending);
        if start {
            let worker_local = local.clone();
            let worker_pending = Arc::clone(&self.pending);
            let worker_wake = Arc::clone(&self.wake);
            if let Err(error) = std::thread::Builder::new()
                .name("watane-subscriber".into())
                .spawn(move || {
                    Self::run_subscriber(worker_pending, worker_wake, &worker_local);
                })
            {
                eprintln!(
                    "watane: could not start subscriber delivery worker for {local}: {error}"
                );
                let mut pending = self
                    .pending
                    .lock()
                    .expect("lock poisoned: another thread panicked while holding it");
                if let Some(lane) = pending.subscribers.get_mut(&local) {
                    for dropped in lane.work.drain(..) {
                        if dropped.counted {
                            dropped
                                .invocation
                                .chain
                                .job
                                .pending
                                .fetch_sub(1, Ordering::Release);
                        }
                    }
                    lane.active_job = None;
                }
                pending.subscriber_workers -= 1;
                self.wake.notify_all();
            }
        }
    }

    fn run_subscriber(pending_queue: Arc<Mutex<Pending>>, wake: Arc<Condvar>, local: &LocalName) {
        loop {
            let completion = Arc::new(AtomicBool::new(false));
            let work = {
                let mut pending = pending_queue
                    .lock()
                    .expect("lock poisoned: another thread panicked while holding it");
                let lane = pending
                    .subscribers
                    .get_mut(local)
                    .expect("worker lane registered");
                match lane.work.pop_front() {
                    Some(work) => {
                        lane.active_job = Some(Arc::clone(&work.invocation.chain.job));
                        lane.completion_token = Some(Arc::clone(&completion));
                        work
                    }
                    None => {
                        lane.active_job = None;
                        lane.completion_token = None;
                        pending.subscriber_workers -= 1;
                        return;
                    }
                }
            };
            let subscriber = Arc::clone(&work.invocation.chain);
            let host = Arc::clone(&subscriber.host);
            let result = work.invocation.invoke_with_cancel(
                &Who::Caller(Caller::Mod(work.emitter.clone())),
                &work.function,
                Args::Json(work.event.args.clone()),
                true,
                false,
                InvokeControl {
                    cancel: None,
                    completion_token: Some(Arc::clone(&completion)),
                },
            );
            #[cfg(test)]
            {
                let hook = {
                    let mut pending = pending_queue
                        .lock()
                        .expect("lock poisoned: another thread panicked while holding it");
                    if pending
                        .after_invoke
                        .as_ref()
                        .is_some_and(|hook| hook.local == *local)
                    {
                        pending.after_invoke.take()
                    } else {
                        None
                    }
                };
                if let Some(hook) = hook {
                    hook.arrived.wait();
                    hook.resume.wait();
                }
            }
            // Sync exports and refusals that exit before actor admission have
            // no actor reply to mark the token.
            completion.store(true, Ordering::Release);
            take_and_apply(&host, &subscriber, result.is_ok());
            let manages = std::mem::take(
                &mut subscriber
                    .effects
                    .lock()
                    .expect("lock poisoned: another thread panicked while holding it")
                    .manages,
            );
            host.apply_manage(manages);
            host.events.ready(&subscriber);
            if let Err(error) = result {
                let code = if error.message.starts_with("subscription returned ") {
                    super::linker::refusal_case(error.code).to_owned()
                } else {
                    format!("{:?}", error.code)
                };
                eprintln!(
                    "watane: event {}.{} from {} to {} failed: {code}: {}",
                    work.event.interface, work.event.function, work.emitter, local, error.message
                );
            }
            let job = Arc::clone(&subscriber.job);
            let counted = work.counted;
            // Dispatch follow-on events while the task still holds Host,
            // then release every worker Host reference before waking its caller.
            host.events
                .drain(&host, &subscriber, Some(&work.emitter), false);
            drop(work);
            drop(subscriber);
            drop(host);
            let _pending = pending_queue
                .lock()
                .expect("lock poisoned: another thread panicked while holding it");
            if counted {
                job.pending.fetch_sub(1, Ordering::Release);
            }
            wake.notify_all();
        }
    }

    fn enqueue(
        &self,
        invocation: &Invocation,
        events: &[EventRecord],
        changed: bool,
        commit_batch: bool,
    ) -> (bool, Arc<AtomicBool>) {
        let chain = &invocation.chain;
        let recipients: Vec<_> = {
            let catalog = chain
                .host
                .catalog
                .lock()
                .expect("lock poisoned: another thread panicked while holding it");
            events
                .iter()
                .map(|event| {
                    catalog
                        .mods
                        .iter()
                        .filter(|m| {
                            m.links.iter().any(|link| {
                                matches!(link.kind, LinkKind::Subscribe)
                                    && link.provider.as_ref() == Some(&invocation.local)
                                    && link.provider_interface.as_ref() == Some(&event.interface)
                            })
                        })
                        .filter_map(|m| catalog.install_of(&m.local).map(|g| (m.local.clone(), g)))
                        .collect::<BTreeMap<_, _>>()
                })
                .collect()
        };
        let mut pending = self
            .pending
            .lock()
            .expect("lock poisoned: another thread panicked while holding it");
        // `finish` sets ready under this same lock. A detached commit cannot
        // miss the root drain by racing its last check of the queue.
        let detached = chain.ready.load(Ordering::Acquire);
        let first_sequence = pending.next_delivery_sequence;
        pending.next_delivery_sequence += events.len() as u128;
        let commit_ready_token = Arc::new(AtomicBool::new(false));
        let emitter = pending
            .emitters
            .entry(invocation.local.clone())
            .or_default();
        let mut messages = Vec::new();
        chain.job.pending.fetch_add(events.len(), Ordering::Release);
        for ((index, event), recipients) in events.iter().enumerate().zip(recipients) {
            let accepted = Arc::new(AtomicBool::new(false));
            messages.push((
                Arc::clone(&accepted),
                crate::bus::event_message(&invocation.local, event),
            ));
            emitter.events.push_back(Delivery {
                chain: Arc::clone(chain),
                sequence: first_sequence + index as u128,
                emitter: invocation.local.clone(),
                event: event.clone(),
                hop: invocation.hop,
                accepted,
                recipients,
                ready_token: Arc::clone(&invocation.ready_token),
                commit_ready_token: Arc::clone(&commit_ready_token),
                requires_commit_ready: commit_batch,
            });
        }
        if changed {
            chain
                .job
                .changed
                .lock()
                .expect("lock poisoned: another thread panicked while holding it")
                .insert(invocation.local.clone());
        }
        if changed || !messages.is_empty() {
            chain.job.publications.fetch_add(1, Ordering::Release);
            emitter.pages.push_back(Publication {
                job: Arc::clone(&chain.job),
                messages,
            });
        }
        let start_drainer = if detached && (changed || !events.is_empty()) {
            emitter.detached.push_back(Arc::clone(chain));
            let start = !emitter.background_running;
            emitter.background_running = true;
            start
        } else {
            false
        };
        self.wake.notify_all();
        (start_drainer, commit_ready_token)
    }

    fn ready_batch(&self, token: &Arc<AtomicBool>) {
        let _pending = self
            .pending
            .lock()
            .expect("lock poisoned: another thread panicked while holding it");
        token.store(true, Ordering::Release);
        self.wake.notify_all();
    }

    fn drainer_failed(&self, local: &LocalName) {
        if let Ok(mut pending) = self.pending.lock()
            && let Some(emitter) = pending.emitters.get_mut(local)
        {
            emitter.background_running = false;
        }
    }

    fn drain_detached_emitter(&self, host: &Host, local: &LocalName) {
        loop {
            let chain = {
                let mut pending = self
                    .pending
                    .lock()
                    .expect("lock poisoned: another thread panicked while holding it");
                let emitter = pending
                    .emitters
                    .get_mut(local)
                    .expect("a detached drainer names a registered emitter");
                match emitter.detached.pop_front() {
                    Some(chain) => chain,
                    None => {
                        emitter.background_running = false;
                        return;
                    }
                }
            };
            self.drain(host, &chain, Some(local), true);
        }
    }

    fn ready(&self, chain: &Chain) {
        let _pending = self
            .pending
            .lock()
            .expect("lock poisoned: another thread panicked while holding it");
        chain.ready.store(true, Ordering::Release);
        self.wake.notify_all();
    }

    fn ready_invocation(&self, invocation: &Invocation) {
        let _pending = self
            .pending
            .lock()
            .expect("lock poisoned: another thread panicked while holding it");
        invocation.ready_token.store(true, Ordering::Release);
        self.wake.notify_all();
    }

    fn finish(&self, host: &Host, chain: &Arc<Chain>) {
        let pending = self
            .pending
            .lock()
            .expect("lock poisoned: another thread panicked while holding it");
        chain.ready.store(true, Ordering::Release);
        chain.job.pending.fetch_sub(1, Ordering::Release);
        self.wake.notify_all();
        drop(pending);
        self.drain(host, chain, None, false);
    }

    fn drain(
        &self,
        host: &Host,
        chain: &Arc<Chain>,
        background_emitter: Option<&LocalName>,
        detached: bool,
    ) {
        let mut pending = self
            .pending
            .lock()
            .expect("lock poisoned: another thread panicked while holding it");
        loop {
            // Event batches keep commit order; changed-only batches can pass an
            // unfinished changed-only batch. Read-only calls need not wait.
            for (local, emitter) in &mut pending.emitters {
                while let Some(index) = emitter
                    .pages
                    .front()
                    .is_some_and(|p| p.job.complete())
                    .then_some(0)
                    .or_else(|| {
                        emitter
                            .pages
                            .iter()
                            .take_while(|p| p.messages.is_empty())
                            .position(|p| p.job.complete())
                    })
                {
                    let publication = emitter
                        .pages
                        .remove(index)
                        .expect("the loop found a completed page batch");
                    // Coalesce changed at the last commit of this mod in the
                    // original call's completed event chain (9.2 step 6).
                    let changed = !emitter
                        .pages
                        .iter()
                        .any(|p| Arc::ptr_eq(&p.job, &publication.job))
                        && publication
                            .job
                            .changed
                            .lock()
                            .expect("lock poisoned: another thread panicked while holding it")
                            .remove(local);
                    let sender = host.bus.publication();
                    for (accepted, message) in publication.messages {
                        if accepted.load(Ordering::Acquire) {
                            let _ = sender.send((local.clone(), message.into()));
                        }
                    }
                    if changed {
                        let _ = sender.send((local.clone(), crate::bus::CHANGED.into()));
                    }
                    publication.job.publications.fetch_sub(1, Ordering::Release);
                }
            }
            self.wake.notify_all();
            if !detached && chain.job.published() {
                return;
            }
            // This chain's deliveries are done, but an earlier call of the same mod
            // still owns the queue head. Its unfinished event batch must not hold
            // this call's reply; a changed-only batch can publish out of order.
            if !detached && chain.job.complete() {
                return;
            }
            if detached
                && pending
                    .emitters
                    .values()
                    .all(|emitter| emitter.events.is_empty())
            {
                return;
            }
            let next = pending.take_ready();
            let Some(delivery) = next else {
                if background_emitter.is_some() && !detached {
                    return;
                }
                pending = self
                    .wake
                    .wait(pending)
                    .expect("lock poisoned: another thread panicked while holding it");
                continue;
            };
            drop(pending);
            process(&delivery);
            pending = self
                .pending
                .lock()
                .expect("lock poisoned: another thread panicked while holding it");
            pending
                .emitters
                .get_mut(&delivery.emitter)
                .expect("a delivery names a registered emitter")
                .active = false;
            pending.dispatch_active = false;
            delivery.chain.job.pending.fetch_sub(1, Ordering::Release);
            self.wake.notify_all();
        }
    }
}

fn process(delivery: &Delivery) {
    let chain = &delivery.chain;
    let host = &chain.host;
    let job = &chain.job;
    let emitter = &delivery.emitter;
    let event = &delivery.event;
    if delivery.hop >= host.limits.hops {
        eprintln!("watane: event hop limit reached");
        return;
    }
    if job.deliveries.load(Ordering::Acquire) >= host.limits.deliveries {
        eprintln!("watane: event delivery limit reached");
        return;
    }
    delivery.accepted.store(true, Ordering::Release);
    let current = Arc::new(
        host.catalog
            .lock()
            .expect("lock poisoned: another thread panicked while holding it")
            .clone(),
    );
    let mut subscribers: Vec<_> = current
        .mods
        .iter()
        .filter(|m| m.enabled && m.error.is_none())
        .collect();
    subscribers.sort_by(|a, b| a.local.cmp(&b.local));
    for m in subscribers {
        let Some(&generation) = delivery.recipients.get(&m.local) else {
            continue;
        };
        if current.install_of(&m.local) != Some(generation) {
            continue;
        }
        for link in m.links.iter().filter(|l| {
            matches!(l.kind, LinkKind::Subscribe)
                && l.provider.as_ref() == Some(emitter)
                && l.provider_interface.as_ref() == Some(&event.interface)
        }) {
            if !m.grants.iter().any(|g| g.granted && matches!(&g.grant, Grant::Subscribe { interface,.. } if interface == &link.interface)) { continue; }
            // The original caller or this job's detached drainer counts its deliveries.
            let count = job.deliveries.load(Ordering::Relaxed);
            if count >= host.limits.deliveries {
                return;
            }
            job.deliveries.store(count + 1, Ordering::Relaxed);
            let subscriber = Arc::new(Chain {
                host: Arc::clone(host),
                snapshot: Arc::clone(&current),
                fakes: None,
                effects: Mutex::new(Effects::default()),
                publish: true,
                ready: AtomicBool::new(false),
                job: Arc::clone(job),
                log: Mutex::new(Vec::new()),
                immediate: Mutex::new(Vec::new()),
                log_bytes: AtomicUsize::new(0),
                log_overflow: AtomicBool::new(false),
                connection: None,
                defers: false,
                deferred: AtomicBool::new(false),
                timer: None,
                firing_consumed: AtomicBool::new(false),
                unavailable: AtomicBool::new(false),
                agent: None,
                denied: Mutex::new(None),
            });
            register(host, &subscriber);
            let invocation = Invocation {
                chain: Arc::clone(&subscriber),
                ready_token: Arc::new(AtomicBool::new(false)),
                local: m.local.clone(),
                identity: m.identity.clone(),
                depth: 0,
                hop: delivery.hop + 1,
                link: false,
                origin: m.identity.clone(),
                origin_gen: current.install_of(&m.local),
                via: None,
            };
            host.events.enqueue_subscriber(SubscriberWork {
                invocation,
                function: format!("{}.{}", link.interface, event.function),
                emitter: emitter.clone(),
                event: event.clone(),
                sequence: delivery.sequence,
                counted: false,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Limits, Mode};
    use std::path::Path;
    use std::time::Duration;

    #[test]
    fn adv_s521_first_successor_after_invoke_keeps_page_job_pending() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let previous = test_chain(&host, Vec::new());
        let page = test_chain(&host, Vec::new());
        let listener = LocalName::parse("listener").unwrap();
        let work = SubscriberWork {
            invocation: Invocation {
                chain: Arc::clone(&page),
                ready_token: Arc::new(AtomicBool::new(false)),
                local: listener.clone(),
                identity: "local/listener".into(),
                depth: 0,
                hop: 0,
                link: false,
                origin: "local/listener".into(),
                origin_gen: None,
                via: None,
            },
            function: "changes.ping".into(),
            emitter: LocalName::parse("source").unwrap(),
            event: EventRecord {
                interface: "mods:emitter/changes@0.1.0".parse().unwrap(),
                function: "ping".into(),
                args: Value::Null,
            },
            sequence: 1,
            counted: false,
        };
        let mut pending = Pending {
            subscriber_workers: 1,
            ..Pending::default()
        };
        pending.subscribers.insert(
            listener.clone(),
            SubscriberQueue {
                work: VecDeque::new(),
                active_job: Some(Arc::clone(&previous.job)),
                completion_token: Some(Arc::new(AtomicBool::new(true))),
            },
        );
        assert_eq!(pending.accept_subscriber(work).ok(), Some(false));
        let admitted = pending
            .subscribers
            .get(&listener)
            .unwrap()
            .work
            .front()
            .unwrap();
        assert!(
            admitted.counted,
            "first successor was uncounted after the old invoke ended"
        );
        assert_eq!(page.job.pending.load(Ordering::Acquire), 2);
        page.job.pending.fetch_sub(1, Ordering::Release);
        assert!(
            !page.job.complete(),
            "page job returned before its first delivery"
        );
    }

    #[tokio::test]
    async fn s521_actor_completion_counts_delivery_before_worker_wakes() {
        use serde_json::json;
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        host.install_folders(
            &[fixtures.join("s466-source"), fixtures.join("s466-listener")],
            0,
        )
        .unwrap();
        let source = LocalName::parse("s466-source").unwrap();
        let listener = LocalName::parse("s466-listener").unwrap();
        let arrived = Arc::new(std::sync::Barrier::new(2));
        let resume = Arc::new(std::sync::Barrier::new(2));
        host.events.pending.lock().unwrap().after_invoke = Some(SubscriberInvokeHook {
            local: listener.clone(),
            arrived: Arc::clone(&arrived),
            resume: Arc::clone(&resume),
        });
        let first_host = Arc::clone(&host);
        let first_source = source.clone();
        let first = tokio::spawn(async move {
            first_host
                .call_async(
                    crate::Caller::Page,
                    first_source,
                    "api.emit".into(),
                    json!({"value": 11}),
                )
                .await
        });
        tokio::time::timeout(
            Duration::from_secs(5),
            tokio::task::spawn_blocking(move || arrived.wait()),
        )
        .await
        .expect("subscriber invoke did not complete")
        .unwrap();
        let later_host = Arc::clone(&host);
        let later_source = source.clone();
        let mut later = tokio::spawn(async move {
            later_host
                .call_async(
                    crate::Caller::Page,
                    later_source,
                    "api.emit".into(),
                    json!({"value": 12}),
                )
                .await
        });
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let queued = host
                    .events
                    .pending
                    .lock()
                    .unwrap()
                    .subscribers
                    .get(&listener)
                    .is_some_and(|lane| !lane.work.is_empty());
                if queued {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        })
        .await
        .expect("later event did not reach subscriber lane");
        let early = tokio::time::timeout(Duration::from_millis(200), &mut later).await;
        tokio::task::spawn_blocking(move || resume.wait())
            .await
            .unwrap();
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(10), first)
                .await
                .unwrap()
                .unwrap()
                .unwrap(),
            json!(11)
        );
        let returned_early = early.is_ok();
        let later_result = match early {
            Ok(result) => result,
            Err(_) => tokio::time::timeout(Duration::from_secs(10), later)
                .await
                .unwrap(),
        };
        assert_eq!(later_result.unwrap().unwrap(), json!(12));
        assert!(
            !returned_early,
            "page returned before its first queued delivery"
        );
        assert_eq!(
            host.call_async(
                crate::Caller::Page,
                listener,
                "api.heard".into(),
                Value::Null
            )
            .await
            .unwrap(),
            json!([11, 12])
        );
    }

    #[tokio::test]
    async fn s521_subscriber_linked_after_commit_gets_no_old_event() {
        use serde_json::json;
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        host.install_folders(&[fixtures.join("s466-source")], 0)
            .unwrap();
        let source = LocalName::parse("s466-source").unwrap();
        let listener = LocalName::parse("s466-listener").unwrap();
        let chain = test_chain(&host, Vec::new());
        let invocation = Invocation {
            chain: Arc::clone(&chain),
            ready_token: Arc::new(AtomicBool::new(false)),
            local: source.clone(),
            identity: "local/s466-source".into(),
            depth: 0,
            hop: 0,
            link: false,
            origin: "local/s466-source".into(),
            origin_gen: None,
            via: None,
        };
        let event = EventRecord {
            interface: "mods:s466-source/changes@0.1.0".parse().unwrap(),
            function: "counted".into(),
            args: json!({"value": 11}),
        };
        host.events.enqueue(&invocation, &[event], false, false);
        assert!(
            host.events.pending.lock().unwrap().emitters[&source].events[0]
                .recipients
                .is_empty()
        );
        host.install_folders(&[fixtures.join("s466-listener")], 0)
            .unwrap();
        host.events.finish(&host, &chain);
        assert_eq!(
            host.call_async(
                crate::Caller::Page,
                listener.clone(),
                "api.heard".into(),
                Value::Null
            )
            .await
            .unwrap(),
            json!([])
        );
        host.call_async(
            crate::Caller::Page,
            source,
            "api.emit".into(),
            json!({"value": 12}),
        )
        .await
        .unwrap();
        assert_eq!(
            host.call_async(
                crate::Caller::Page,
                listener,
                "api.heard".into(),
                Value::Null
            )
            .await
            .unwrap(),
            json!([12])
        );
    }

    #[tokio::test]
    async fn s521_reinstalled_subscriber_does_not_inherit_old_event() {
        use serde_json::json;
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        host.install_folders(
            &[fixtures.join("s466-source"), fixtures.join("s466-listener")],
            0,
        )
        .unwrap();
        let source = LocalName::parse("s466-source").unwrap();
        let listener = LocalName::parse("s466-listener").unwrap();
        let old_generation = host.catalog.lock().unwrap().install_of(&listener).unwrap();
        let chain = test_chain(&host, Vec::new());
        let invocation = Invocation {
            chain: Arc::clone(&chain),
            ready_token: Arc::new(AtomicBool::new(false)),
            local: source.clone(),
            identity: "local/s466-source".into(),
            depth: 0,
            hop: 0,
            link: false,
            origin: "local/s466-source".into(),
            origin_gen: None,
            via: None,
        };
        let event = EventRecord {
            interface: "mods:s466-source/changes@0.1.0".parse().unwrap(),
            function: "counted".into(),
            args: json!({"value": 11}),
        };
        host.events.enqueue(&invocation, &[event], false, false);
        assert_eq!(
            host.events.pending.lock().unwrap().emitters[&source].events[0].recipients[&listener],
            old_generation
        );
        host.remove(&listener, false).unwrap();
        host.install_folders(&[fixtures.join("s466-listener")], 0)
            .unwrap();
        assert_ne!(
            host.catalog.lock().unwrap().install_of(&listener),
            Some(old_generation)
        );
        host.events.finish(&host, &chain);
        assert_eq!(
            host.call_async(
                crate::Caller::Page,
                listener.clone(),
                "api.heard".into(),
                Value::Null
            )
            .await
            .unwrap(),
            json!([])
        );
        host.call_async(
            crate::Caller::Page,
            source,
            "api.emit".into(),
            json!({"value": 12}),
        )
        .await
        .unwrap();
        assert_eq!(
            host.call_async(
                crate::Caller::Page,
                listener,
                "api.heard".into(),
                Value::Null
            )
            .await
            .unwrap(),
            json!([12])
        );
    }

    #[test]
    fn s521_subscriber_admission_bounds_workers_and_lanes() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let chain = test_chain(&host, Vec::new());
        let work = |subscriber: &str| SubscriberWork {
            invocation: Invocation {
                chain: Arc::clone(&chain),
                ready_token: Arc::new(AtomicBool::new(false)),
                local: LocalName::parse(subscriber).unwrap(),
                identity: format!("local/{subscriber}"),
                depth: 0,
                hop: 0,
                link: false,
                origin: format!("local/{subscriber}"),
                origin_gen: None,
                via: None,
            },
            function: "changes.ping".into(),
            emitter: LocalName::parse("source").unwrap(),
            event: EventRecord {
                interface: "mods:emitter/changes@0.1.0".parse().unwrap(),
                function: "ping".into(),
                args: Value::Null,
            },
            sequence: 0,
            counted: false,
        };
        let mut pending = Pending {
            subscriber_workers: SUBSCRIBER_WORKER_LIMIT - 1,
            ..Pending::default()
        };
        assert_eq!(
            pending.accept_subscriber(work("worker-256")).ok(),
            Some(true)
        );
        assert_eq!(pending.subscriber_workers, 256);
        drop(pending.accept_subscriber(work("worker-257")).unwrap_err());
        assert_eq!(pending.subscriber_workers, 256);

        let held = LocalName::parse("held").unwrap();
        pending.subscribers.insert(
            held.clone(),
            SubscriberQueue {
                work: std::iter::repeat_with(|| work("held"))
                    .take(SUBSCRIBER_QUEUE_LIMIT)
                    .collect(),
                active_job: Some(Arc::clone(&chain.job)),
                completion_token: None,
            },
        );
        let listener = LocalName::parse("listener").unwrap();
        pending.subscribers.insert(
            listener.clone(),
            SubscriberQueue {
                work: VecDeque::new(),
                active_job: Some(Arc::clone(&chain.job)),
                completion_token: None,
            },
        );
        drop(pending.accept_subscriber(work("held")).unwrap_err());
        assert_eq!(pending.subscribers.get(&held).unwrap().work.len(), 256);
        assert_eq!(
            pending.accept_subscriber(work("listener")).ok(),
            Some(false)
        );
        assert_eq!(pending.subscribers.get(&listener).unwrap().work.len(), 1);
        assert_eq!(pending.subscriber_workers, 256);
    }

    #[test]
    fn s521_nested_readiness_is_scoped_to_one_invocation() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let chain = test_chain(&host, Vec::new());
        let local = LocalName::parse("emitter").unwrap();
        let invocation = |token| Invocation {
            chain: Arc::clone(&chain),
            ready_token: token,
            local: local.clone(),
            identity: "local/emitter".into(),
            depth: 1,
            hop: 0,
            link: true,
            origin: "local/emitter".into(),
            origin_gen: None,
            via: None,
        };
        let first = invocation(Arc::new(AtomicBool::new(false)));
        let second = invocation(Arc::new(AtomicBool::new(false)));
        let delivery = |invocation: &Invocation| Delivery {
            chain: Arc::clone(&chain),
            sequence: 0,
            emitter: local.clone(),
            event: EventRecord {
                interface: "mods:emitter/changes@0.1.0".parse().unwrap(),
                function: "ping".into(),
                args: Value::Null,
            },
            hop: 0,
            accepted: Arc::new(AtomicBool::new(false)),
            recipients: BTreeMap::new(),
            ready_token: Arc::clone(&invocation.ready_token),
            commit_ready_token: Arc::new(AtomicBool::new(false)),
            requires_commit_ready: false,
        };
        {
            let mut pending = host.events.pending.lock().unwrap();
            let events = &mut pending.emitters.entry(local.clone()).or_default().events;
            events.push_back(delivery(&first));
            events.push_back(delivery(&second))
        };
        host.events.ready_invocation(&first);
        let mut pending = host.events.pending.lock().unwrap();
        assert!(pending.take_ready().is_some());
        pending.emitters.get_mut(&local).unwrap().active = false;
        pending.dispatch_active = false;
        assert!(pending.take_ready().is_none());
        assert!(!second.ready_token.load(Ordering::Acquire));
    }

    #[test]
    fn adv_s521_two_emitters_keep_one_subscribers_commit_order() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let chain = test_chain(&host, Vec::new());
        chain.ready.store(true, Ordering::Release);
        let earlier = LocalName::parse("z-emitter").unwrap();
        let later = LocalName::parse("a-emitter").unwrap();
        let delivery = |emitter: LocalName, sequence| Delivery {
            chain: Arc::clone(&chain),
            sequence,
            emitter,
            event: EventRecord {
                interface: "mods:emitter/changes@0.1.0".parse().unwrap(),
                function: "ping".into(),
                args: Value::Null,
            },
            hop: 0,
            accepted: Arc::new(AtomicBool::new(false)),
            recipients: BTreeMap::new(),
            ready_token: Arc::new(AtomicBool::new(true)),
            commit_ready_token: Arc::new(AtomicBool::new(false)),
            requires_commit_ready: false,
        };
        let mut pending = Pending::default();
        // Enqueue in commit order, then drain once both heads are ready.
        pending
            .emitters
            .entry(earlier.clone())
            .or_default()
            .events
            .push_back(delivery(earlier.clone(), 0));
        pending
            .emitters
            .entry(later.clone())
            .or_default()
            .events
            .push_back(delivery(later, 1));
        assert_eq!(
            pending.take_ready().unwrap().emitter,
            earlier,
            "one subscriber must see the earlier commit before the later one"
        );
    }

    #[test]
    fn s521_later_job_dispatches_earlier_foreign_emitter_first() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let earlier = test_chain(&host, Vec::new());
        let later = test_chain(&host, Vec::new());
        let make = |chain: Arc<Chain>, emitter: &str, sequence| Delivery {
            chain,
            sequence,
            emitter: LocalName::parse(emitter).unwrap(),
            event: EventRecord {
                interface: "mods:emitter/changes@0.1.0".parse().unwrap(),
                function: "ping".into(),
                args: Value::Null,
            },
            hop: 0,
            accepted: Arc::new(AtomicBool::new(false)),
            recipients: BTreeMap::from([(LocalName::parse("shared-listener").unwrap(), 1)]),
            ready_token: Arc::new(AtomicBool::new(true)),
            commit_ready_token: Arc::new(AtomicBool::new(false)),
            requires_commit_ready: false,
        };
        let mut pending = Pending::default();
        pending
            .emitters
            .entry(LocalName::parse("z-emitter").unwrap())
            .or_default()
            .events
            .push_back(make(Arc::clone(&earlier), "z-emitter", 0));
        pending
            .emitters
            .entry(LocalName::parse("a-emitter").unwrap())
            .or_default()
            .events
            .push_back(make(Arc::clone(&later), "a-emitter", 1));
        assert_eq!(
            pending.take_ready().unwrap().emitter,
            LocalName::parse("z-emitter").unwrap()
        );
        pending
            .emitters
            .get_mut(&LocalName::parse("z-emitter").unwrap())
            .unwrap()
            .active = false;
        pending.dispatch_active = false;
        assert_eq!(
            pending.take_ready().unwrap().emitter,
            LocalName::parse("a-emitter").unwrap()
        );
    }

    #[test]
    fn s521_unready_earlier_emitter_keeps_commit_order() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let chain = test_chain(&host, Vec::new());
        let earlier = LocalName::parse("z-emitter").unwrap();
        let later = LocalName::parse("a-emitter").unwrap();
        let delivery = |emitter: LocalName, sequence, ready| Delivery {
            chain: Arc::clone(&chain),
            sequence,
            emitter,
            event: EventRecord {
                interface: "mods:emitter/changes@0.1.0".parse().unwrap(),
                function: "ping".into(),
                args: Value::Null,
            },
            hop: 0,
            accepted: Arc::new(AtomicBool::new(false)),
            recipients: BTreeMap::from([(LocalName::parse("shared-listener").unwrap(), 1)]),
            ready_token: Arc::new(AtomicBool::new(ready)),
            commit_ready_token: Arc::new(AtomicBool::new(false)),
            requires_commit_ready: false,
        };
        let mut pending = Pending::default();
        pending
            .emitters
            .entry(earlier.clone())
            .or_default()
            .events
            .push_back(delivery(earlier, 0, false));
        pending
            .emitters
            .entry(later.clone())
            .or_default()
            .events
            .push_back(delivery(later.clone(), 1, true));
        assert!(pending.take_ready().is_none());
        assert_eq!(pending.emitters.get(&later).unwrap().events.len(), 1);
    }

    #[test]
    fn adv_s521_non_head_event_reordered_for_shared_subscriber() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let held = test_chain(&host, Vec::new());
        let later = test_chain(&host, Vec::new());
        later.ready.store(true, Ordering::Release);
        let held_token = Arc::new(AtomicBool::new(false));
        let make =
            |chain: Arc<Chain>, local: &str, sequence, subscriber: &str, token: Arc<AtomicBool>| {
                Delivery {
                    chain,
                    sequence,
                    emitter: LocalName::parse(local).unwrap(),
                    event: EventRecord {
                        interface: "mods:emitter/changes@0.1.0".parse().unwrap(),
                        function: "ping".into(),
                        args: Value::Null,
                    },
                    hop: 0,
                    accepted: Arc::new(AtomicBool::new(false)),
                    recipients: BTreeMap::from([(LocalName::parse(subscriber).unwrap(), 1)]),
                    ready_token: token,
                    commit_ready_token: Arc::new(AtomicBool::new(false)),
                    requires_commit_ready: false,
                }
            };
        let mut pending = Pending::default();
        let x = pending
            .emitters
            .entry(LocalName::parse("x-emitter").unwrap())
            .or_default();
        x.events.push_back(make(
            Arc::clone(&held),
            "x-emitter",
            0,
            "listener-b",
            Arc::clone(&held_token),
        ));
        x.events.push_back(make(
            Arc::clone(&held),
            "x-emitter",
            1,
            "listener-a",
            Arc::clone(&held_token),
        ));
        pending
            .emitters
            .entry(LocalName::parse("y-emitter").unwrap())
            .or_default()
            .events
            .push_back(make(
                later,
                "y-emitter",
                2,
                "listener-a",
                Arc::new(AtomicBool::new(false)),
            ));
        let taken = pending.take_ready().map(|d| (d.emitter, d.sequence));
        assert!(
            taken.is_none(),
            "listener-a would hear commit {taken:?} before x-emitter's commit 1"
        );
    }

    #[test]
    fn s521_later_queued_event_does_not_block_earlier_disjoint_commit() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let held = test_chain(&host, Vec::new());
        let later = test_chain(&host, Vec::new());
        later.ready.store(true, Ordering::Release);
        let make = |chain: Arc<Chain>, local: &str, sequence, subscriber: &str| Delivery {
            chain,
            sequence,
            emitter: LocalName::parse(local).unwrap(),
            event: EventRecord {
                interface: "mods:emitter/changes@0.1.0".parse().unwrap(),
                function: "ping".into(),
                args: Value::Null,
            },
            hop: 0,
            accepted: Arc::new(AtomicBool::new(false)),
            recipients: BTreeMap::from([(LocalName::parse(subscriber).unwrap(), 1)]),
            ready_token: Arc::new(AtomicBool::new(false)),
            commit_ready_token: Arc::new(AtomicBool::new(false)),
            requires_commit_ready: false,
        };
        let mut pending = Pending::default();
        let x = pending
            .emitters
            .entry(LocalName::parse("x-emitter").unwrap())
            .or_default();
        x.events
            .push_back(make(Arc::clone(&held), "x-emitter", 0, "listener-a"));
        x.events.push_back(make(held, "x-emitter", 2, "listener-b"));
        pending
            .emitters
            .entry(LocalName::parse("y-emitter").unwrap())
            .or_default()
            .events
            .push_back(make(later, "y-emitter", 1, "listener-b"));
        assert_eq!(
            pending.take_ready().map(|d| (d.emitter, d.sequence)),
            Some((LocalName::parse("y-emitter").unwrap(), 1)),
            "B's earlier commit was blocked by X's later queued event"
        );
    }

    #[test]
    fn adv_s521_disjoint_subscriber_progresses_past_unready_head() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let held = test_chain(&host, Vec::new());
        let later = test_chain(&host, Vec::new());
        later.ready.store(true, Ordering::Release);
        let make = |chain: Arc<Chain>, local: &str, sequence, subscriber: &str| Delivery {
            chain,
            sequence,
            emitter: LocalName::parse(local).unwrap(),
            event: EventRecord {
                interface: "mods:emitter/changes@0.1.0".parse().unwrap(),
                function: "ping".into(),
                args: Value::Null,
            },
            hop: 0,
            accepted: Arc::new(AtomicBool::new(false)),
            recipients: BTreeMap::from([(LocalName::parse(subscriber).unwrap(), 1)]),
            ready_token: Arc::new(AtomicBool::new(false)),
            commit_ready_token: Arc::new(AtomicBool::new(false)),
            requires_commit_ready: false,
        };
        let mut pending = Pending::default();
        pending
            .emitters
            .entry(LocalName::parse("x-emitter").unwrap())
            .or_default()
            .events
            .push_back(make(held, "x-emitter", 0, "listener-a"));
        pending
            .emitters
            .entry(LocalName::parse("y-emitter").unwrap())
            .or_default()
            .events
            .push_back(make(Arc::clone(&later), "y-emitter", 1, "listener-b"));
        assert_eq!(
            pending.take_ready().unwrap().emitter,
            LocalName::parse("y-emitter").unwrap(),
            "an unready event for A blocked an independent delivery to B"
        );
    }

    #[test]
    fn adv_s521_disjoint_subscriber_progresses_past_ready_foreign_head() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let earlier = test_chain(&host, Vec::new());
        let later = test_chain(&host, Vec::new());
        earlier.ready.store(true, Ordering::Release);
        later.ready.store(true, Ordering::Release);
        let make = |chain: Arc<Chain>, local: &str, sequence, subscriber: &str| Delivery {
            chain,
            sequence,
            emitter: LocalName::parse(local).unwrap(),
            event: EventRecord {
                interface: "mods:emitter/changes@0.1.0".parse().unwrap(),
                function: "ping".into(),
                args: Value::Null,
            },
            hop: 0,
            accepted: Arc::new(AtomicBool::new(false)),
            recipients: BTreeMap::from([(LocalName::parse(subscriber).unwrap(), 1)]),
            ready_token: Arc::new(AtomicBool::new(false)),
            commit_ready_token: Arc::new(AtomicBool::new(false)),
            requires_commit_ready: false,
        };
        let mut pending = Pending::default();
        pending
            .emitters
            .entry(LocalName::parse("x-emitter").unwrap())
            .or_default()
            .events
            .push_back(make(earlier, "x-emitter", 0, "listener-a"));
        pending
            .emitters
            .entry(LocalName::parse("y-emitter").unwrap())
            .or_default()
            .events
            .push_back(make(Arc::clone(&later), "y-emitter", 1, "listener-b"));
        assert_eq!(
            pending.take_ready().unwrap().emitter,
            LocalName::parse("x-emitter").unwrap()
        );
        pending
            .emitters
            .get_mut(&LocalName::parse("x-emitter").unwrap())
            .unwrap()
            .active = false;
        pending.dispatch_active = false;
        assert_eq!(
            pending.take_ready().unwrap().emitter,
            LocalName::parse("y-emitter").unwrap()
        );
    }

    #[test]
    fn s521_detached_commit_batch_waits_for_effects_release() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let earlier = test_chain(&host, Vec::new());
        let later = test_chain(&host, Vec::new());
        earlier.ready.store(true, Ordering::Release);
        let early_local = LocalName::parse("z-emitter").unwrap();
        let late_local = LocalName::parse("a-emitter").unwrap();
        let commit_token = Arc::new(AtomicBool::new(false));
        let make =
            |chain: Arc<Chain>, emitter: LocalName, sequence, token: Arc<AtomicBool>| Delivery {
                chain,
                sequence,
                emitter,
                event: EventRecord {
                    interface: "mods:emitter/changes@0.1.0".parse().unwrap(),
                    function: "ping".into(),
                    args: Value::Null,
                },
                hop: 0,
                accepted: Arc::new(AtomicBool::new(false)),
                recipients: BTreeMap::from([(LocalName::parse("shared-listener").unwrap(), 1)]),
                ready_token: Arc::new(AtomicBool::new(false)),
                commit_ready_token: token,
                requires_commit_ready: true,
            };
        {
            let mut pending = host.events.pending.lock().unwrap();
            pending
                .emitters
                .entry(early_local.clone())
                .or_default()
                .events
                .push_back(make(
                    Arc::clone(&earlier),
                    early_local.clone(),
                    0,
                    Arc::clone(&commit_token),
                ));
            pending
                .emitters
                .entry(late_local.clone())
                .or_default()
                .events
                .push_back(make(
                    Arc::clone(&later),
                    late_local.clone(),
                    1,
                    Arc::new(AtomicBool::new(true)),
                ));
            assert!(pending.take_ready().is_none())
        };
        host.events.ready_batch(&commit_token);
        let mut pending = host.events.pending.lock().unwrap();
        assert_eq!(pending.take_ready().unwrap().emitter, early_local);
        assert!(
            earlier.ready.load(Ordering::Acquire),
            "the root has already returned"
        );
        pending.emitters.get_mut(&early_local).unwrap().active = false;
        pending.dispatch_active = false;
        assert_eq!(pending.take_ready().unwrap().emitter, late_local);
    }

    #[test]
    fn s521_collect_responder_return_releases_held_chain_event() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let held = test_chain(&host, Vec::new());
        let later = test_chain(&host, Vec::new());
        let inv = |chain: &Arc<Chain>, name: &str| Invocation {
            chain: Arc::clone(chain),
            ready_token: Arc::new(AtomicBool::new(false)),
            local: LocalName::parse(name).unwrap(),
            identity: format!("local/{name}"),
            depth: 1,
            hop: 0,
            link: false,
            origin: format!("local/{name}"),
            origin_gen: None,
            via: None,
        };
        let collector = inv(&held, "collector");
        let responder = inv(&held, "responder");
        let event = EventRecord {
            interface: "mods:emitter/changes@0.1.0".parse().unwrap(),
            function: "ping".into(),
            args: Value::Null,
        };
        collector.invoke_collect_responder(&responder, || {
            host.events
                .enqueue(&responder, std::slice::from_ref(&event), false, false);
        });
        host.events
            .pending
            .lock()
            .unwrap()
            .emitters
            .get_mut(&responder.local)
            .unwrap()
            .events
            .front_mut()
            .unwrap()
            .recipients
            .insert(LocalName::parse("shared-listener").unwrap(), 1);
        assert!(!held.ready.load(Ordering::Acquire));
        let response_local = responder.local.clone();
        let background_host = Arc::clone(&host);
        let background_chain = Arc::clone(&held);
        let background = std::thread::spawn(move || {
            background_host.events.drain(
                &background_host,
                &background_chain,
                Some(&response_local),
                true,
            );
        });
        let _ = host.events.enqueue(
            &inv(&later, "later"),
            std::slice::from_ref(&event),
            false,
            false,
        );
        host.events
            .pending
            .lock()
            .unwrap()
            .emitters
            .get_mut(&LocalName::parse("later").unwrap())
            .unwrap()
            .events
            .front_mut()
            .unwrap()
            .recipients
            .insert(LocalName::parse("shared-listener").unwrap(), 1);
        let (sent, received) = std::sync::mpsc::channel();
        let later_host = Arc::clone(&host);
        let worker = std::thread::spawn(move || {
            later_host.events.finish(&later_host, &later);
            sent.send(()).unwrap();
        });
        let returned = received.recv_timeout(Duration::from_secs(1)).is_ok();
        // Release the synthetic responder even on the red implementation, so
        // this regression leaves no background thread in the test binary.
        host.events.ready_invocation(&responder);
        background.join().unwrap();
        worker.join().unwrap();
        assert!(
            returned,
            "a collect responder's unready event held a later emitting call"
        );
    }

    #[test]
    fn adv_s521_drainer_exit_strands_detached_events() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let x = test_chain(&host, Vec::new());
        let d = test_chain(&host, Vec::new());
        let y = test_chain(&host, Vec::new());
        let inv = |chain: &Arc<Chain>, name: &str| Invocation {
            chain: Arc::clone(chain),
            ready_token: Arc::new(AtomicBool::new(false)),
            local: LocalName::parse(name).unwrap(),
            identity: format!("local/{name}"),
            depth: 0,
            hop: 0,
            link: false,
            origin: format!("local/{name}"),
            origin_gen: None,
            via: None,
        };
        let event = EventRecord {
            interface: "mods:emitter/changes@0.1.0".parse().unwrap(),
            function: "ping".into(),
            args: Value::Null,
        };
        let d_local = LocalName::parse("d-emitter").unwrap();
        host.events.finish(&host, &d);
        let _ = host.events.enqueue(
            &inv(&x, "x-emitter"),
            std::slice::from_ref(&event),
            false,
            false,
        );
        let (start, token) = host.events.enqueue(
            &inv(&d, "d-emitter"),
            std::slice::from_ref(&event),
            false,
            true,
        );
        {
            let mut pending = host.events.pending.lock().unwrap();
            for local in [LocalName::parse("x-emitter").unwrap(), d_local.clone()] {
                pending
                    .emitters
                    .get_mut(&local)
                    .unwrap()
                    .events
                    .front_mut()
                    .unwrap()
                    .recipients
                    .insert(LocalName::parse("shared-listener").unwrap(), 1);
            }
        }
        host.events.ready_batch(&token);
        assert!(start);
        let detached_host = Arc::clone(&host);
        let detached_local = d_local.clone();
        let detached = std::thread::spawn(move || {
            detached_host
                .events
                .drain_detached_emitter(&detached_host, &detached_local);
        });
        let started_by = Instant::now() + Duration::from_secs(1);
        loop {
            if host
                .events
                .pending
                .lock()
                .unwrap()
                .emitters
                .get(&d_local)
                .unwrap()
                .detached
                .is_empty()
            {
                break;
            }
            assert!(
                Instant::now() < started_by,
                "detached drainer did not start"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        // On the old implementation the drainer exits at X's unready head.
        let checked_by = Instant::now() + Duration::from_millis(100);
        while !detached.is_finished() && Instant::now() < checked_by {
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(
            !detached.is_finished(),
            "detached drainer exited behind an earlier unready head"
        );
        host.events.finish(&host, &x);
        let drained_by = Instant::now() + Duration::from_secs(3);
        loop {
            if host
                .events
                .pending
                .lock()
                .unwrap()
                .emitters
                .get(&d_local)
                .unwrap()
                .events
                .is_empty()
            {
                break;
            }
            assert!(
                Instant::now() < drained_by,
                "D's detached event was left without a drainer"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        detached.join().unwrap();
        let _ = host.events.enqueue(
            &inv(&y, "y-emitter"),
            std::slice::from_ref(&event),
            false,
            false,
        );
        let (sent, got) = std::sync::mpsc::channel();
        let worker = Arc::clone(&host);
        let worker = std::thread::spawn(move || {
            worker.events.finish(&worker, &y);
            let _ = sent.send(());
        });
        let returned = got.recv_timeout(Duration::from_secs(3)).is_ok();
        let pending = host.events.pending.lock().unwrap();
        let stranded = pending.emitters.get(&d_local).unwrap();
        let empty = stranded.events.is_empty();
        let queued = stranded.events.len();
        let running = stranded.background_running;
        drop(pending);
        if returned {
            worker.join().unwrap();
        }
        assert!(
            returned && empty,
            "D's detached event stranded ({} queued, drainer running: {}); later call returned: {returned}",
            queued,
            running
        );
    }

    #[test]
    fn s502_later_call_dispatches_foreign_ready_delivery_first() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let earlier = test_chain(&host, Vec::new());
        let later = test_chain(&host, Vec::new());
        let local = LocalName::parse("emitter").unwrap();
        let delivery = |chain: Arc<Chain>| Delivery {
            sequence: 0,
            ready_token: Arc::new(AtomicBool::new(false)),
            commit_ready_token: Arc::new(AtomicBool::new(false)),
            requires_commit_ready: false,
            chain,
            emitter: local.clone(),
            event: EventRecord {
                interface: "mods:emitter/changes@0.1.0".parse().unwrap(),
                function: "ping".into(),
                args: Value::Null,
            },
            hop: 0,
            accepted: Arc::new(AtomicBool::new(false)),
            recipients: BTreeMap::new(),
        };
        earlier.ready.store(true, Ordering::Release);
        later.ready.store(true, Ordering::Release);
        let mut pending = Pending::default();
        pending
            .emitters
            .entry(local.clone())
            .or_default()
            .events
            .push_back(delivery(Arc::clone(&earlier)));

        let taken = pending.take_ready().unwrap();
        assert!(Arc::ptr_eq(&taken.chain, &earlier));
        let emitter = pending.emitters.get_mut(&local).unwrap();
        emitter.active = false;
        emitter.events.push_back(delivery(Arc::clone(&later)));
        pending.dispatch_active = false;
        let taken = pending.take_ready().unwrap();
        assert!(Arc::ptr_eq(&taken.chain, &later));
    }

    // HOST-F-84 (part): page acceptance requires a stream-shaped body and the
    // host-issued reader generation for the executing owner and connection.
    #[tokio::test]
    async fn s460_page_acceptance_requires_all_reader_context() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let owner = "local/provider";
        let connection = "page-a";
        let mut sources = Vec::new();
        for (index, bad_owner, bad_connection, bad_generation, has_body, has_reader) in [
            (0, false, false, false, false, true),
            (1, false, false, false, true, false),
            (2, true, false, false, true, true),
            (3, false, true, false, true, true),
            (4, false, false, true, true, true),
        ] {
            let key = format!("ask/{index}");
            host.reader_streams.open(owner, &key).unwrap();
            let (generation, source) = host.reader_streams.attach(owner, &key, connection).unwrap();
            sources.push(source);
            if index == 0 {
                host.page_value(
                    connection,
                    owner,
                    wasmtime::component::Val::Record(vec![
                        ("reader".into(), wasmtime::component::Val::U64(generation)),
                        (
                            "body".into(),
                            wasmtime::component::Val::String("not-a-stream".into()),
                        ),
                    ]),
                    Arc::new(crate::CallInterrupt::new()),
                )
                .unwrap();
            } else {
                host.accept_page_attachment(
                    if bad_owner { "local/other" } else { owner },
                    if bad_connection { "page-b" } else { connection },
                    has_reader.then_some(if bad_generation {
                        generation + 1
                    } else {
                        generation
                    }),
                    has_body,
                );
            }
            assert_eq!(
                host.reader_streams
                    .write(owner, &key, generation, vec![1], 0)
                    .await,
                Err(super::super::reader_stream::Error::ReaderGone),
                "case {index} activated a reader"
            );
            host.accept_page_attachment(owner, connection, Some(generation), true);
            assert_eq!(
                host.reader_streams
                    .write(owner, &key, generation, vec![1], 0)
                    .await,
                Ok(())
            );
        }
    }

    // HOST-F-81: own identity is available in an ordinary call and timer firing;
    // the caller and firing origin remain separate values.
    #[tokio::test]
    async fn s450_host_f_81_self_identity_in_call_and_timer() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        host.install_folders(
            &[fixtures.join("async-provider"), fixtures.join("async-page")],
            0,
        )
        .unwrap();
        let local = LocalName::parse("async-page").unwrap();
        let call = |name| host.call_async(Caller::Page, local.clone(), name, Value::Null);
        assert_eq!(
            call("api.self-identity".into()).await.unwrap(),
            serde_json::json!("page|local/async-page")
        );
        assert_eq!(
            call("api.arm-self".into()).await.unwrap(),
            serde_json::json!(1)
        );
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let got = call("api.timer-identity".into()).await.unwrap();
                if got == serde_json::json!("host|local/async-page|local/async-page") {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("timer did not expose separate identities");
    }

    // HOST-F-82 (part): the real compiled maker library exports the shared
    // workflow interface and its timer sink on one provider mod.
    #[tokio::test]
    async fn s450_host_f_82_durable_provider_loads() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        host.install_folders(
            &[fixtures.join("wf-provider"), fixtures.join("wf-middle")],
            0,
        )
        .unwrap();
        assert_eq!(
            host.call_async(
                Caller::Page,
                LocalName::parse("wf-provider").unwrap(),
                "api.counts".into(),
                Value::Null,
            )
            .await
            .unwrap(),
            serde_json::json!([0, 0]),
        );
    }

    // HOST-F-82 (part): the shared interface starts a provider through a real
    // Call link, the result can be rejoined, and named steps run once.
    #[tokio::test]
    async fn s450_host_f_82_first_workflow_completes() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        host.install_folders(
            &[fixtures.join("wf-provider"), fixtures.join("wf-middle")],
            0,
        )
        .unwrap();
        let result = tokio::time::timeout(
            Duration::from_secs(8),
            host.call_async(
                Caller::Page,
                LocalName::parse("wf-middle").unwrap(),
                "api.run".into(),
                serde_json::json!({"id":"fresh","input":10}),
            ),
        )
        .await
        .expect("workflow did not finish")
        .unwrap();
        assert_eq!(result, serde_json::json!("12"));
    }

    // HOST-F-82 (part): the workflow mod's own page is the only page whose
    // immediate caller is `page` in this provider. Its timer carries the
    // provider's identity, and replay after reopening keeps that authority.
    #[tokio::test]
    async fn s464_page_owned_workflow_recovers_and_other_mod_cannot_read_it() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        host.install_folders(
            &[
                fixtures.join("wf-provider"),
                fixtures.join("wf-middle"),
                fixtures.join("wf-x"),
            ],
            0,
        )
        .unwrap();
        let provider = LocalName::parse("wf-provider").unwrap();
        let middle = LocalName::parse("wf-middle").unwrap();
        let other_page = LocalName::parse("wf-x").unwrap();
        let args = serde_json::json!({"id":"own-page", "input":100});
        assert_eq!(
            host.call_async(
                Caller::Page,
                provider.clone(),
                "api.kick".into(),
                args.clone()
            )
            .await
            .unwrap(),
            serde_json::json!("recorded")
        );
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        loop {
            let counts = host
                .call_async(
                    Caller::Page,
                    provider.clone(),
                    "api.counts".into(),
                    Value::Null,
                )
                .await
                .unwrap();
            if counts == serde_json::json!([1, 1]) {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "first run: {counts}");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let timers = host.state.timer_rows().unwrap();
        let (key, _, origin) = timers
            .iter()
            .find(|(key, _, _)| key.contains("/wf:"))
            .expect("page-owned run has a recovery timer");
        assert_eq!(origin, "local/wf-provider");
        let d = key.rsplit_once("/wf:").unwrap().1;
        let head: serde_json::Value = serde_json::from_slice(
            &host
                .state
                .transaction("local/wf-provider", &host.limits)
                .unwrap()
                .get(&format!("wf/{d}/head"))
                .unwrap()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(head["owner"], "page");
        assert_eq!(head["origin"], "local/wf-provider");

        assert_eq!(
            host.call_async(
                Caller::Page,
                middle.clone(),
                "api.status".into(),
                serde_json::json!({"id":"own-page"}),
            )
            .await
            .unwrap(),
            serde_json::json!("None")
        );
        assert_eq!(
            host.call_async(
                Caller::Page,
                other_page.clone(),
                "api.status".into(),
                serde_json::json!({"id":"own-page"}),
            )
            .await
            .unwrap(),
            serde_json::json!("None")
        );
        assert_eq!(
            host.call_async(
                Caller::Page,
                other_page,
                "api.cancel".into(),
                serde_json::json!({"id":"own-page"}),
            )
            .await
            .unwrap(),
            serde_json::json!("ERR:Failure::UnknownWorkflow")
        );

        let lock_released = host.home.on_lock_released();
        host.async_instances.stop_all();
        drop(host);
        // Windows exceeded the former three-second release wait under the
        // full host suite. Allow the same ten seconds as the home close tests.
        tokio::time::timeout(Duration::from_secs(10), lock_released)
            .await
            .expect("old host kept its home lock")
            .expect("home lock release signal was lost");

        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let started = std::time::Instant::now();
        let got = tokio::time::timeout(
            Duration::from_secs(90),
            host.call_async(Caller::Page, provider.clone(), "api.rejoin".into(), args),
        )
        .await
        .expect("page-owned workflow did not resume within 90 seconds");
        let elapsed = started.elapsed();
        assert!(
            elapsed < Duration::from_secs(5),
            "S495 page-owned rejoin took {elapsed:?}"
        );
        let got = got.unwrap();
        assert_eq!(got, serde_json::json!("102"));
        assert_eq!(
            host.call_async(
                Caller::Page,
                provider.clone(),
                "workflow.status".into(),
                serde_json::json!({"workflow":"review", "id":"own-page"}),
            )
            .await
            .unwrap(),
            serde_json::json!("done")
        );
        assert_eq!(
            host.call_async(Caller::Page, provider, "api.counts".into(), Value::Null)
                .await
                .unwrap(),
            serde_json::json!([1, 2])
        );
    }

    #[tokio::test]
    async fn s450_origin_clients_link_through_middle() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        host.install_folders(
            &[
                fixtures.join("wf-provider"),
                fixtures.join("wf-middle"),
                fixtures.join("wf-x"),
                fixtures.join("wf-y"),
            ],
            0,
        )
        .unwrap();
        for client in ["wf-x", "wf-y"] {
            assert_eq!(
                host.call_async(
                    Caller::Page,
                    LocalName::parse(client).unwrap(),
                    "api.status".into(),
                    serde_json::json!({"id":"absent"}),
                )
                .await
                .unwrap(),
                serde_json::json!("None"),
            );
        }
    }

    // A6: two X callers join one run; Y through the same M has the same
    // immediate owner but a different captured origin and cannot steer it.
    #[tokio::test]
    async fn s450_two_callers_and_cross_origin_refusal() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        host.install_folders(
            &[
                fixtures.join("wf-provider"),
                fixtures.join("wf-middle"),
                fixtures.join("wf-x"),
                fixtures.join("wf-y"),
            ],
            0,
        )
        .unwrap();
        let x = LocalName::parse("wf-x").unwrap();
        let y = LocalName::parse("wf-y").unwrap();
        let args = serde_json::json!({"id":"shared","input":10});
        let (first, second) = tokio::time::timeout(Duration::from_secs(8), async {
            tokio::join!(
                host.call_async(Caller::Page, x.clone(), "api.run".into(), args.clone()),
                host.call_async(Caller::Page, x.clone(), "api.run".into(), args.clone()),
            )
        })
        .await
        .expect("joined callers did not finish");
        assert_eq!(first.unwrap(), serde_json::json!("12"));
        assert_eq!(second.unwrap(), serde_json::json!("12"));
        assert_eq!(
            host.call_async(Caller::Page, y.clone(), "api.run".into(), args.clone(),)
                .await
                .unwrap(),
            serde_json::json!("ERR:Failure::NotYours"),
        );
        assert_eq!(
            host.call_async(
                Caller::Page,
                y,
                "api.cancel".into(),
                serde_json::json!({"id":"shared"}),
            )
            .await
            .unwrap(),
            serde_json::json!("ERR:Failure::NotYours"),
        );
        assert_eq!(
            host.call_async(
                Caller::Page,
                x,
                "api.run".into(),
                serde_json::json!({"id":"shared","input":11}),
            )
            .await
            .unwrap(),
            serde_json::json!("ERR:Failure::IdReused"),
        );
        assert_eq!(
            host.call_async(
                Caller::Page,
                LocalName::parse("wf-provider").unwrap(),
                "api.counts".into(),
                Value::Null,
            )
            .await
            .unwrap(),
            serde_json::json!([1, 1]),
        );
    }

    // The host rewrites a removed origin to the timer owner's identity. A6
    // must refuse both the first capture and a later resume under that fallback.
    #[tokio::test]
    async fn s450_removed_origin_before_first_firing_never_runs() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        host.install_folders(
            &[
                fixtures.join("wf-provider"),
                fixtures.join("wf-middle"),
                fixtures.join("wf-x"),
            ],
            0,
        )
        .unwrap();
        let paused = host.timers.pause_for_test();
        let x = LocalName::parse("wf-x").unwrap();
        assert_eq!(
            host.call_async(
                Caller::Page,
                x.clone(),
                "api.kick".into(),
                serde_json::json!({"id":"removed-before","input":10}),
            )
            .await
            .unwrap(),
            serde_json::json!("recorded"),
        );
        assert!(
            host.state
                .timer_rows()
                .unwrap()
                .iter()
                .any(|(_, _, origin)| origin == "local/wf-x")
        );
        host.remove(&x, false).unwrap();
        drop(paused);
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while !host.state.timer_rows().unwrap().is_empty() && std::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(host.state.timer_rows().unwrap().is_empty());
        assert_eq!(
            host.call_async(
                Caller::Page,
                LocalName::parse("wf-provider").unwrap(),
                "api.counts".into(),
                Value::Null,
            )
            .await
            .unwrap(),
            serde_json::json!([0, 0]),
        );
        assert_eq!(
            host.call_async(
                Caller::Page,
                LocalName::parse("wf-middle").unwrap(),
                "api.status".into(),
                serde_json::json!({"id":"removed-before"}),
            )
            .await
            .unwrap(),
            serde_json::json!("None"),
        );
    }

    #[tokio::test]
    async fn s450_removed_origin_after_capture_waits_for_owner() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        host.install_folders(
            &[
                fixtures.join("wf-provider"),
                fixtures.join("wf-middle"),
                fixtures.join("wf-x"),
            ],
            0,
        )
        .unwrap();
        let x = LocalName::parse("wf-x").unwrap();
        host.call_async(
            Caller::Page,
            x.clone(),
            "api.kick".into(),
            serde_json::json!({"id":"removed-after","input":99}),
        )
        .await
        .unwrap();
        let provider = LocalName::parse("wf-provider").unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while std::time::Instant::now() < deadline {
            if host
                .call_async(
                    Caller::Page,
                    provider.clone(),
                    "api.counts".into(),
                    Value::Null,
                )
                .await
                .unwrap()
                == serde_json::json!([1, 0])
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(
            host.call_async(
                Caller::Page,
                provider.clone(),
                "api.counts".into(),
                Value::Null
            )
            .await
            .unwrap(),
            serde_json::json!([1, 0]),
        );
        host.remove(&x, false).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(4);
        let middle = LocalName::parse("wf-middle").unwrap();
        let mut status = Value::Null;
        while std::time::Instant::now() < deadline {
            status = host
                .call_async(
                    Caller::Page,
                    middle.clone(),
                    "api.status".into(),
                    serde_json::json!({"id":"removed-after"}),
                )
                .await
                .unwrap();
            if status == serde_json::json!("Some(RunStatus::WaitingForOwner)") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(
            status,
            serde_json::json!("Some(RunStatus::WaitingForOwner)")
        );
        assert_eq!(
            host.call_async(Caller::Page, provider, "api.counts".into(), Value::Null)
                .await
                .unwrap(),
            serde_json::json!([1, 0]),
        );
        assert!(host.state.timer_rows().unwrap().is_empty());
    }

    // The link reverses over time, so there is no Call cycle: initial W -> M
    // arms M's timer under W's origin; final M -> W starts W's workflow from
    // that firing. W is genuinely the origin, yet looks like timer fallback.
    #[tokio::test]
    async fn s450_genuine_w_m_w_origin_is_ambiguous() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        host.install_folders(
            &[fixtures.join("wf-w-initial"), fixtures.join("wf-m-initial")],
            0,
        )
        .unwrap();
        let paused = host.timers.pause_for_test();
        let w = LocalName::parse("wf-provider").unwrap();
        let m = LocalName::parse("wf-middle").unwrap();
        assert_eq!(
            host.call_async(Caller::Page, w.clone(), "api.arm".into(), Value::Null)
                .await
                .unwrap(),
            serde_json::json!("armed"),
        );
        assert!(
            host.state
                .timer_rows()
                .unwrap()
                .iter()
                .any(|(key, _, origin)| key.ends_with("/to-w") && origin == "local/wf-provider")
        );
        host.install_folders(
            &[fixtures.join("wf-provider"), fixtures.join("wf-m-final")],
            0,
        )
        .unwrap();
        assert!(
            host.state
                .timer_rows()
                .unwrap()
                .iter()
                .any(|(key, _, origin)| key.ends_with("/to-w") && origin == "local/wf-provider")
        );
        drop(paused);
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut outcome = Value::Null;
        while std::time::Instant::now() < deadline {
            outcome = host
                .call_async(Caller::Page, m.clone(), "api.outcome".into(), Value::Null)
                .await
                .unwrap();
            if outcome != serde_json::json!("waiting") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(
            outcome,
            serde_json::json!("Err(Failure::Failed(\"origin ambiguous\"))")
        );
        assert_eq!(
            host.call_async(Caller::Page, w, "api.counts".into(), Value::Null)
                .await
                .unwrap(),
            serde_json::json!([0, 0]),
        );
        assert!(host.state.timer_rows().unwrap().is_empty());
    }

    // A6: the first step is journaled once, while a second step interrupted
    // before its journal commit runs again after the host reopens the same home.
    #[tokio::test]
    async fn s450_restart_mid_step_replays_only_unfinished_step() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        host.install_folders(
            &[fixtures.join("wf-provider"), fixtures.join("wf-middle")],
            0,
        )
        .unwrap();
        let middle = LocalName::parse("wf-middle").unwrap();
        let provider = LocalName::parse("wf-provider").unwrap();
        host.call_async(
            Caller::Page,
            middle.clone(),
            "api.kick".into(),
            serde_json::json!({"id":"interrupted","input":100}),
        )
        .await
        .unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        let mut counts = Value::Null;
        while std::time::Instant::now() < deadline {
            counts = host
                .call_async(
                    Caller::Page,
                    provider.clone(),
                    "api.counts".into(),
                    Value::Null,
                )
                .await
                .unwrap();
            if counts == serde_json::json!([1, 1]) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(counts, serde_json::json!([1, 1]));
        assert!(!host.state.timer_rows().unwrap().is_empty());
        // The last actor may own the final Arc. Weak::upgrade becomes None
        // before that thread finishes dropping Host and its home lock.
        let lock_released = host.home.on_lock_released();
        host.async_instances.stop_all();
        drop(host);
        // Windows exceeded the former three-second release wait under the
        // full host suite. Allow the same ten seconds as the home close tests.
        tokio::time::timeout(Duration::from_secs(10), lock_released)
            .await
            .expect("old host kept its home lock")
            .expect("home lock release signal was lost");

        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let started = std::time::Instant::now();
        let result = tokio::time::timeout(
            Duration::from_secs(90),
            host.call_async(
                Caller::Page,
                middle,
                "api.run".into(),
                serde_json::json!({"id":"interrupted","input":100}),
            ),
        )
        .await
        .expect("replayed workflow did not finish within 90 seconds");
        let elapsed = started.elapsed();
        assert!(
            elapsed < Duration::from_secs(5),
            "S495 replay took {elapsed:?}"
        );
        let result = result.unwrap();
        assert_eq!(result, serde_json::json!("102"));
        assert_eq!(
            host.call_async(Caller::Page, provider, "api.counts".into(), Value::Null)
                .await
                .unwrap(),
            serde_json::json!([1, 2]),
        );
    }

    // A6: a first step that traps after a visible side effect but before its
    // journal commit is retried, then bounded to failed("recovery").
    #[tokio::test]
    async fn s450_precommit_trap_retries_then_fails_recovery() {
        tokio::time::timeout(
            std::time::Duration::from_secs(20),
            s450_precommit_trap_retries_then_fails_recovery_body(),
        )
        .await
        .expect("precommit trap recovery test stalled");
    }

    async fn s450_precommit_trap_retries_then_fails_recovery_body() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        host.install_folders(
            &[fixtures.join("wf-provider"), fixtures.join("wf-middle")],
            0,
        )
        .unwrap();
        let middle = LocalName::parse("wf-middle").unwrap();
        let started = host
            .call_async(
                Caller::Page,
                middle.clone(),
                "api.kick".into(),
                serde_json::json!({"id":"trap-before-commit","input":500}),
            )
            .await;
        // The deliberately crashing first replay may win the race with the
        // in-memory future attachment; the committed head still persists.
        if let Err(error) = started {
            assert_eq!(error.code, CallCode::Trap);
        }
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut status = Value::Null;
        while std::time::Instant::now() < deadline {
            status = host
                .call_async(
                    Caller::Page,
                    middle.clone(),
                    "api.status".into(),
                    serde_json::json!({"id":"trap-before-commit"}),
                )
                .await
                .unwrap();
            if status == serde_json::json!("Some(RunStatus::Failed(\"recovery\"))") {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(
            status,
            serde_json::json!("Some(RunStatus::Failed(\"recovery\"))")
        );
        assert_eq!(
            host.call_async(
                Caller::Page,
                LocalName::parse("wf-provider").unwrap(),
                "api.counts".into(),
                Value::Null
            )
            .await
            .unwrap(),
            serde_json::json!([2, 0]),
        );
        assert_eq!(
            host.call_async(
                Caller::Page,
                middle,
                "api.run".into(),
                serde_json::json!({"id":"trap-before-commit","input":500})
            )
            .await
            .unwrap(),
            serde_json::json!("ERR:Failure::Failed(\"recovery\")"),
        );
    }

    #[tokio::test]
    async fn s450_host_f_82_real_workflow_call_and_join() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        host.install_folders(
            &[fixtures.join("wf-provider"), fixtures.join("wf-middle")],
            0,
        )
        .unwrap();
        let middle = LocalName::parse("wf-middle").unwrap();
        let provider = LocalName::parse("wf-provider").unwrap();
        let kick = host
            .call_async(
                Caller::Page,
                middle.clone(),
                "api.kick".into(),
                serde_json::json!({"id":"one","input":10}),
            )
            .await
            .unwrap();
        assert_eq!(kick, serde_json::json!("recorded"));
        let got = tokio::time::timeout(
            Duration::from_secs(8),
            host.call_async(
                Caller::Page,
                middle.clone(),
                "api.run".into(),
                serde_json::json!({"id":"one","input":10}),
            ),
        )
        .await
        .expect("workflow did not finish")
        .unwrap();
        assert_eq!(got, serde_json::json!("12"));
        let status = host
            .call_async(
                Caller::Page,
                middle,
                "api.status".into(),
                serde_json::json!({"id":"one"}),
            )
            .await
            .unwrap();
        assert_eq!(status, serde_json::json!("Some(RunStatus::Done)"));
        let counts = host
            .call_async(Caller::Page, provider, "api.counts".into(), Value::Null)
            .await
            .unwrap();
        assert_eq!(counts, serde_json::json!([1, 1]));
    }

    // HOST-F-6/HOST-F-7: one async task remains in this component instance
    // while a sync call observes its guest global; a guest trap resets it.
    #[tokio::test]
    async fn s443_host_f_6_host_f_7_async_overlap_and_trap_restart() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        host.install_folders(
            &[fixtures.join("async-provider"), fixtures.join("async-page")],
            0,
        )
        .unwrap();
        let local = LocalName::parse("async-page").unwrap();
        let waiter = {
            let host = Arc::clone(&host);
            let local = local.clone();
            tokio::spawn(async move {
                host.call_async(Caller::Page, local, "api.wait".into(), Value::Null)
                    .await
            })
        };
        let overlap = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if host
                    .call_async(
                        Caller::Page,
                        local.clone(),
                        "api.active-count".into(),
                        Value::Null,
                    )
                    .await
                    .unwrap()
                    == serde_json::json!(1)
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await;
        assert!(
            overlap.is_ok(),
            "a second call could not enter the waiting instance"
        );
        assert!(
            !waiter.is_finished(),
            "the async export did not remain pending"
        );
        let trap = tokio::time::timeout(
            Duration::from_secs(5),
            host.call_async(Caller::Page, local.clone(), "api.trap".into(), Value::Null),
        )
        .await
        .unwrap()
        .unwrap_err();
        assert_eq!(trap.code, CallCode::Trap);
        tokio::time::timeout(Duration::from_secs(5), waiter)
            .await
            .unwrap()
            .unwrap()
            .unwrap_err();
        assert_eq!(
            host.call_async(Caller::Page, local, "api.active-count".into(), Value::Null)
                .await
                .unwrap(),
            serde_json::json!(0)
        );
    }

    // HOST-F-8/HOST-F-31: state.commit exposes this task's first segment
    // before its async export returns; a later uncommitted segment is lost on trap.
    #[tokio::test]
    async fn s443_host_f_8_host_f_31_state_commit_is_visible_before_async_return() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        host.install_folders(
            &[fixtures.join("async-provider"), fixtures.join("async-page")],
            0,
        )
        .unwrap();
        let local = LocalName::parse("async-page").unwrap();
        let pending = {
            let host = Arc::clone(&host);
            let local = local.clone();
            tokio::spawn(async move {
                host.call_async(
                    Caller::Page,
                    local,
                    "api.commit-then-wait".into(),
                    Value::Null,
                )
                .await
            })
        };
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let flags = host
                    .call_async(
                        Caller::Page,
                        local.clone(),
                        "api.commit-flags".into(),
                        Value::Null,
                    )
                    .await
                    .unwrap();
                if flags == serde_json::json!(1) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("explicit commit was not visible while the writer waited");
        assert!(!pending.is_finished());
        assert_eq!(
            host.call_async(Caller::Page, local.clone(), "api.trap".into(), Value::Null)
                .await
                .unwrap_err()
                .code,
            CallCode::Trap
        );
        tokio::time::timeout(Duration::from_secs(5), pending)
            .await
            .unwrap()
            .unwrap()
            .unwrap_err();
        assert_eq!(
            host.call_async(Caller::Page, local, "api.commit-flags".into(), Value::Null)
                .await
                .unwrap(),
            serde_json::json!(1)
        );
    }

    #[tokio::test]
    async fn s443_host_6_7_inbound_refusal_keeps_page_instance() {
        let home = tempfile::tempdir().unwrap();
        let limits = Limits {
            inbound_pair_tasks: 0,
            ..Limits::default()
        };
        let host = Host::open(home.path(), Mode::Preview, limits).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        host.install_folders(
            &[fixtures.join("async-provider"), fixtures.join("async-page")],
            0,
        )
        .unwrap();
        let local = LocalName::parse("async-page").unwrap();
        let conn = host.hub.open_conn(&local);
        let error = host
            .call_connection(
                Caller::Page,
                local.clone(),
                "api.read".into(),
                Value::Null,
                Some(conn.id().into()),
            )
            .await
            .unwrap_err();
        assert_eq!(error.code, CallCode::Limit(Limit::Inbound));
        assert_eq!(
            host.call_async(Caller::Page, local, "api.quick".into(), Value::Null)
                .await
                .unwrap(),
            serde_json::json!(42)
        );
    }

    #[tokio::test]
    #[ignore = "exploratory handle-cap probe for S443 adversarial test"]
    async fn adv_s443_probe_handle_cap() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        for cap in 0..=8 {
            let home = tempfile::tempdir().unwrap();
            let limits = Limits {
                handles: cap,
                ..Limits::default()
            };
            let host = Host::open(home.path(), Mode::Preview, limits).unwrap();
            let installed = host.install_folders(
                &[fixtures.join("async-provider"), fixtures.join("async-page")],
                0,
            );
            if installed.is_err() {
                eprintln!("cap {cap}: install {installed:?}");
                continue;
            }
            let local = LocalName::parse("async-page").unwrap();
            let conn = host.hub.open_conn(&local);
            let result = host
                .call_connection(
                    Caller::Page,
                    local,
                    "api.read".into(),
                    Value::Null,
                    Some(conn.id().into()),
                )
                .await;
            eprintln!("cap {cap}: {result:?}");
        }
    }

    // HOST-F-62 (part): reverse-direction inbound handle and byte charges.
    #[tokio::test]
    async fn adv_s443_inbound_returned_stream_handle_is_charged() {
        let home = tempfile::tempdir().unwrap();
        let limits = Limits {
            inbound_pair_handles: 0,
            ..Limits::default()
        };
        let host = Host::open(home.path(), Mode::Preview, limits).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        host.install_folders(
            &[fixtures.join("async-provider"), fixtures.join("async-page")],
            0,
        )
        .unwrap();
        let local = LocalName::parse("async-page").unwrap();
        let conn = host.hub.open_conn(&local);
        let error = host
            .call_connection(
                Caller::Page,
                local.clone(),
                "api.read".into(),
                Value::Null,
                Some(conn.id().into()),
            )
            .await
            .unwrap_err();
        assert_eq!(error.code, CallCode::Limit(Limit::Inbound));
        assert_eq!(
            host.call_async(Caller::Page, local, "api.quick".into(), Value::Null)
                .await
                .unwrap(),
            serde_json::json!(42)
        );
    }

    // HOST-F-62 (part): a stream item counts against the inbound byte allowance.
    #[tokio::test]
    async fn adv_s443_inbound_stream_item_is_charged() {
        let home = tempfile::tempdir().unwrap();
        let limits = Limits {
            inbound_pair_bytes: 0,
            ..Limits::default()
        };
        let host = Host::open(home.path(), Mode::Preview, limits).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        host.install_folders(
            &[fixtures.join("async-provider"), fixtures.join("async-page")],
            0,
        )
        .unwrap();
        let local = LocalName::parse("async-page").unwrap();
        let conn = host.hub.open_conn(&local);
        let answer = host
            .call_connection(
                Caller::Page,
                local,
                "api.read".into(),
                Value::Null,
                Some(conn.id().into()),
            )
            .await
            .unwrap();
        let stream = answer["stream"].as_str().unwrap();
        for _ in 0..200 {
            match conn.poll(std::task::Waker::noop()) {
                crate::agent::streams::ConnPoll::Message(text) => {
                    let message: Value = serde_json::from_str(&text).unwrap();
                    if message["stream"] == stream && message["type"] == "stream" {
                        panic!("stream item crossed a zero-byte inbound allowance: {message}");
                    }
                    if message["stream"] == stream && message["type"] == "stream-end" {
                        return;
                    }
                }
                crate::agent::streams::ConnPoll::Pending => {
                    tokio::time::sleep(Duration::from_millis(10)).await
                }
                crate::agent::streams::ConnPoll::Closed => break,
            }
        }
        panic!("stream was not fenced by the inbound byte allowance");
    }

    // Host TECHNICAL 6.7: refusal ends one call, signals the guest and keeps the instance.
    #[tokio::test]
    async fn adv_s443_host_refusal_signals_guest_without_trapping_instance() {
        let home = tempfile::tempdir().unwrap();
        let limits = Limits {
            value_bytes: 1,
            ..Limits::default()
        };
        let host = Host::open(home.path(), Mode::Preview, limits).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        host.install_folders(
            &[fixtures.join("async-provider"), fixtures.join("async-page")],
            0,
        )
        .unwrap();
        let local = LocalName::parse("async-page").unwrap();
        let error = host
            .call_async(
                Caller::Page,
                local.clone(),
                "api.refuse-state".into(),
                Value::Null,
            )
            .await
            .unwrap_err();
        assert_eq!(error.code, CallCode::Limit(Limit::StateSize));
        for _ in 0..200 {
            let count = host
                .call_async(
                    Caller::Page,
                    local.clone(),
                    "api.refusal-count".into(),
                    Value::Null,
                )
                .await
                .unwrap();
            let after = host
                .call_async(
                    Caller::Page,
                    local.clone(),
                    "api.after-refusal-count".into(),
                    Value::Null,
                )
                .await
                .unwrap();
            if count == serde_json::json!(1) && after == serde_json::json!(15) {
                assert_eq!(
                    host.call_async(
                        Caller::Page,
                        local.clone(),
                        "api.staged-count".into(),
                        Value::Null,
                    )
                    .await
                    .unwrap(),
                    serde_json::json!(0),
                    "the refused task's earlier staged write was committed",
                );
                assert_eq!(
                    host.call_async(Caller::Page, local, "api.quick".into(), Value::Null)
                        .await
                        .unwrap(),
                    serde_json::json!(42)
                );
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("refused task did not receive exact WIT error, fenced commit, and cancellation");
    }

    // D006: nested Call imports are async-only. Refusal before provider entry
    // fails the caller with the exact code, fences its transaction and leaves
    // the same page instance callable.
    #[tokio::test]
    async fn adv_s443_nested_async_call_refusal_fences_and_recovers() {
        let home = tempfile::tempdir().unwrap();
        let limits = Limits {
            depth: 0,
            ..Limits::default()
        };
        let host = Host::open(home.path(), Mode::Preview, limits).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        host.install_folders(
            &[fixtures.join("async-provider"), fixtures.join("async-page")],
            0,
        )
        .unwrap();
        let local = LocalName::parse("async-page").unwrap();
        let error = host
            .call_async(
                Caller::Page,
                local.clone(),
                "api.probe-nested".into(),
                Value::Null,
            )
            .await
            .unwrap_err();
        assert_eq!(error.code, CallCode::Limit(Limit::Depth), "{error:?}");
        let mut flags = 0;
        for _ in 0..200 {
            flags = host
                .call_async(
                    Caller::Page,
                    local.clone(),
                    "api.probe-flags".into(),
                    Value::Null,
                )
                .await
                .unwrap()
                .as_u64()
                .unwrap();
            if flags & 1 != 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(
            flags, 1,
            "caller must observe cancellation without continuing or committing its pending write",
        );
        assert_eq!(
            host.call_async(Caller::Page, local, "api.quick".into(), Value::Null)
                .await
                .unwrap(),
            serde_json::json!(42)
        );
    }

    // HOST-F-62 (part), host 6.6 step 9: closing a pending page future
    // signals the linked provider and leaves its instance available.
    #[tokio::test]
    async fn s450_probe_immediate_future_across_link() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        host.install_folders(
            &[fixtures.join("async-provider"), fixtures.join("async-page")],
            0,
        )
        .unwrap();
        let local = LocalName::parse("async-page").unwrap();
        let conn = host.hub.open_conn(&local);
        let id = conn.id().to_owned();
        let answer = host
            .call_connection(
                Caller::Page,
                local,
                "api.future-ready".into(),
                Value::Null,
                Some(id),
            )
            .await
            .unwrap();
        assert!(answer["future"].is_string(), "{answer}");
    }

    #[tokio::test]
    async fn adv_s443_page_future_close_signals_linked_provider() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        host.install_folders(
            &[fixtures.join("async-provider"), fixtures.join("async-page")],
            0,
        )
        .unwrap();
        let local = LocalName::parse("async-page").unwrap();
        let conn = host.hub.open_conn(&local);
        let id = conn.id().to_owned();
        let answer = host
            .call_connection(
                Caller::Page,
                local.clone(),
                "api.future-hold".into(),
                Value::Null,
                Some(id.clone()),
            )
            .await
            .unwrap();
        assert!(answer["future"].is_string(), "{answer}");
        host.close_page_handles(&id);
        drop(conn);
        let provider = LocalName::parse("async-provider").unwrap();
        for _ in 0..200 {
            let count = host
                .call_async(
                    Caller::Page,
                    provider.clone(),
                    "api.cancelled-count".into(),
                    Value::Null,
                )
                .await
                .unwrap();
            if count == serde_json::json!(1) {
                assert_eq!(
                    host.call_async(Caller::Page, local, "api.quick".into(), Value::Null)
                        .await
                        .unwrap(),
                    serde_json::json!(42)
                );
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("provider did not observe closure of the page future");
    }

    #[tokio::test]
    async fn s443_host_f_62_real_page_provider_stream_and_cancel() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        host.install_folders(
            &[fixtures.join("async-provider"), fixtures.join("async-page")],
            0,
        )
        .unwrap();
        let local = LocalName::parse("async-page").unwrap();
        let conn = host.hub.open_conn(&local);
        let id = conn.id().to_owned();
        let answer = host
            .call_connection(
                Caller::Page,
                local.clone(),
                "api.read".into(),
                Value::Null,
                Some(id.clone()),
            )
            .await
            .unwrap();
        let stream = answer["stream"].as_str().unwrap().to_owned();
        let mut chunks = Vec::new();
        let mut ended = false;
        for _ in 0..200 {
            match conn.poll(std::task::Waker::noop()) {
                crate::agent::streams::ConnPoll::Message(text) => {
                    let message: Value = serde_json::from_str(&text).unwrap();
                    if message["stream"] != stream {
                        continue;
                    }
                    match message["type"].as_str() {
                        Some("stream") => chunks.push(
                            message["value"]
                                .as_array()
                                .unwrap()
                                .iter()
                                .map(|n| n.as_u64().unwrap() as u8)
                                .collect::<Vec<_>>(),
                        ),
                        Some("stream-end") => {
                            ended = true;
                            break;
                        }
                        _ => {}
                    }
                }
                crate::agent::streams::ConnPoll::Pending => {
                    tokio::time::sleep(Duration::from_millis(10)).await
                }
                crate::agent::streams::ConnPoll::Closed => panic!("page connection closed"),
            }
        }
        assert_eq!(chunks, [b"first".to_vec(), b"second".to_vec()]);
        assert!(ended);

        let hold = host
            .call_connection(
                Caller::Page,
                local,
                "api.hold".into(),
                Value::Null,
                Some(id.clone()),
            )
            .await
            .unwrap();
        assert!(hold["stream"].is_string());
        host.close_page_handles(&id);
        for _ in 0..200 {
            if host
                .call_async(
                    Caller::Page,
                    LocalName::parse("async-provider").unwrap(),
                    "api.cancelled-count".into(),
                    Value::Null,
                )
                .await
                .unwrap()
                == serde_json::json!(1)
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(
            host.call_async(
                Caller::Page,
                LocalName::parse("async-provider").unwrap(),
                "api.cancelled-count".into(),
                Value::Null
            )
            .await
            .unwrap(),
            serde_json::json!(1)
        );

        let hold = host
            .call_connection(
                Caller::Page,
                LocalName::parse("async-page").unwrap(),
                "api.hold".into(),
                Value::Null,
                Some(id.clone()),
            )
            .await
            .unwrap();
        assert!(hold["stream"].is_string());
        let grant = host
            .get(&LocalName::parse("async-page").unwrap())
            .unwrap()
            .grants
            .into_iter()
            .find(|state| matches!(state.grant, Grant::Call { .. }))
            .unwrap()
            .grant;
        host.revoke(&LocalName::parse("async-page").unwrap(), &grant)
            .unwrap();
        for _ in 0..200 {
            if host
                .call_async(
                    Caller::Page,
                    LocalName::parse("async-provider").unwrap(),
                    "api.cancelled-count".into(),
                    Value::Null,
                )
                .await
                .unwrap()
                == serde_json::json!(2)
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("withdrawal did not signal the provider");
    }

    // Host TECHNICAL 6.6: /channel sends the reply naming a stream before any of its
    // stream or stream-end messages. The reply gate is also used by the real page channel.
    #[tokio::test]
    async fn s487_page_stream_waits_for_handle_reply() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        host.install_folders(
            &[fixtures.join("async-provider"), fixtures.join("async-page")],
            0,
        )
        .unwrap();
        let local = LocalName::parse("async-page").unwrap();
        let conn = host.hub.open_conn(&local);
        let connection = conn.id().to_owned();
        for call in 0..50 {
            let cancel = host.begin_page_call(&connection);
            let answer = host
                .call_connection_cancel(
                    Caller::Page,
                    local.clone(),
                    "api.read".into(),
                    Value::Null,
                    Some(connection.clone()),
                    Some(Arc::clone(&cancel)),
                )
                .await
                .unwrap();
            let stream = answer["stream"].as_str().unwrap();
            // Give the stream worker time to get ahead of the simulated reply sender.
            tokio::time::sleep(Duration::from_millis(10)).await;
            assert!(
                matches!(
                    conn.poll(std::task::Waker::noop()),
                    crate::agent::streams::ConnPoll::Pending
                ),
                "call {call}: a stream message preceded its handle reply"
            );
            cancel.reply_sent();
            host.finish_page_call(&connection, &cancel);
            let mut chunks = Vec::new();
            tokio::time::timeout(Duration::from_secs(5), async {
                loop {
                    match conn.poll(std::task::Waker::noop()) {
                        crate::agent::streams::ConnPoll::Message(text) => {
                            let message: Value = serde_json::from_str(&text).unwrap();
                            assert_eq!(message["stream"], stream, "call {call}: {message}");
                            match message["type"].as_str() {
                                Some("stream") => chunks.push(message["value"].clone()),
                                Some("stream-end") => break,
                                _ => panic!("call {call}: unexpected message {message}"),
                            }
                        }
                        crate::agent::streams::ConnPoll::Pending => {
                            tokio::time::sleep(Duration::from_millis(1)).await;
                        }
                        crate::agent::streams::ConnPoll::Closed => {
                            panic!("call {call}: page connection closed")
                        }
                    }
                }
            })
            .await
            .expect("page stream did not end");
            assert_eq!(
                chunks,
                [serde_json::json!(b"first"), serde_json::json!(b"second")]
            );
        }
    }

    // HOST-F-84 (part): real page attachment, detach, and forged connection refusal.
    // HOST-F-85 (part): a later call writes to the attached page stream; not its timeout.
    #[tokio::test]
    async fn s460_page_reader_across_calls_and_detach() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        host.install_folders(
            &[fixtures.join("async-provider"), fixtures.join("async-page")],
            0,
        )
        .unwrap();
        let local = LocalName::parse("async-page").unwrap();
        assert_eq!(
            host.call_async(
                Caller::Page,
                local.clone(),
                "api.reader-write".into(),
                Value::Null
            )
            .await
            .unwrap(),
            serde_json::json!("Err(Error::Unknown)")
        );
        assert_eq!(
            host.call_async(
                Caller::Page,
                local.clone(),
                "api.reader-open".into(),
                Value::Null
            )
            .await
            .unwrap(),
            serde_json::json!(true)
        );
        assert_eq!(
            host.call_connection(
                Caller::Page,
                local.clone(),
                "api.reader-attach-without-page".into(),
                Value::Null,
                Some("forged-connection".into()),
            )
            .await
            .unwrap(),
            serde_json::json!(true)
        );
        let foreign = host
            .hub
            .open_conn(&LocalName::parse("async-provider").unwrap());
        assert_eq!(
            host.call_connection(
                Caller::Page,
                local.clone(),
                "api.reader-attach-without-page".into(),
                Value::Null,
                Some(foreign.id().to_owned()),
            )
            .await
            .unwrap(),
            serde_json::json!(true)
        );
        let conn = host.hub.open_conn(&local);
        let id = conn.id().to_owned();
        let answer = host
            .call_connection(
                Caller::Page,
                local.clone(),
                "api.reader-attach".into(),
                Value::Null,
                Some(id.clone()),
            )
            .await
            .unwrap();
        let stream = answer["body"]["stream"]
            .as_str()
            .expect("attached page stream")
            .to_owned();
        assert_eq!(
            host.call_async(
                Caller::Page,
                local.clone(),
                "api.reader-write".into(),
                Value::Null
            )
            .await
            .unwrap(),
            serde_json::json!("Ok(())")
        );
        let mut received = false;
        for _ in 0..200 {
            match conn.poll(std::task::Waker::noop()) {
                crate::agent::streams::ConnPoll::Message(text) => {
                    let message: Value = serde_json::from_str(&text).unwrap();
                    if message["type"] == "stream" && message["stream"] == stream {
                        assert_eq!(
                            message["value"],
                            serde_json::json!([97, 110, 115, 119, 101, 114])
                        );
                        received = true;
                        break;
                    }
                }
                crate::agent::streams::ConnPoll::Pending => {
                    tokio::time::sleep(Duration::from_millis(10)).await
                }
                crate::agent::streams::ConnPoll::Closed => panic!("page connection closed"),
            }
        }
        assert!(received, "page must receive the later call's item");
        host.close_page_handles(&id);
        assert_eq!(
            tokio::time::timeout(
                std::time::Duration::from_secs(30),
                host.call_async(Caller::Page, local, "api.reader-ended".into(), Value::Null)
            )
            .await
            .expect("detached reader must end")
            .unwrap(),
            serde_json::json!("Ok(End::ReaderGone)")
        );
    }

    #[test]
    fn a_nested_invocation_of_the_timer_owner_cannot_read_the_firing_origin() {
        let dir = tempfile::tempdir().unwrap();
        let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
        let snapshot = Arc::new(host.catalog.lock().unwrap().clone());
        let top = Invocation {
            ready_token: Arc::new(AtomicBool::new(false)),
            chain: Arc::new(Chain {
                host,
                snapshot,
                fakes: None,
                effects: Mutex::new(Effects::default()),
                publish: true,
                ready: AtomicBool::new(false),
                job: Arc::new(Job::new()),
                log: Mutex::new(Vec::new()),
                immediate: Mutex::new(Vec::new()),
                log_bytes: AtomicUsize::new(0),
                log_overflow: AtomicBool::new(false),
                connection: None,
                defers: false,
                deferred: AtomicBool::new(false),
                timer: Some(("tick".into(), 100)),
                firing_consumed: AtomicBool::new(false),
                unavailable: AtomicBool::new(false),
                agent: None,
                denied: Mutex::new(None),
            }),
            local: LocalName::parse("relay").unwrap(),
            identity: "local/relay".into(),
            depth: 0,
            hop: 0,
            link: false,
            origin: "local/relay-front".into(),
            origin_gen: None,
            via: None,
        };
        assert_eq!(top.firing_origin(), Some("local/relay-front"));
        // Exercise the read at re-entry depth directly. Calling back through the
        // fixture would wait on the mod lock that the outer firing already holds.
        let reentry = Invocation { depth: 2, ..top };
        assert_eq!(reentry.firing_origin(), None);
    }

    #[test]
    fn only_an_agent_tool_chain_names_an_origin_client_for_p17() {
        let dir = tempfile::tempdir().unwrap();
        let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
        let chain = |agent: Option<AgentRun>| {
            Arc::new(Chain {
                host: Arc::clone(&host),
                snapshot: Arc::new(host.catalog.lock().unwrap().clone()),
                fakes: None,
                effects: Mutex::new(Effects::default()),
                publish: true,
                ready: AtomicBool::new(false),
                job: Arc::new(Job::new()),
                log: Mutex::new(Vec::new()),
                immediate: Mutex::new(Vec::new()),
                log_bytes: AtomicUsize::new(0),
                log_overflow: AtomicBool::new(false),
                connection: None,
                defers: false,
                deferred: AtomicBool::new(false),
                timer: None,
                firing_consumed: AtomicBool::new(false),
                unavailable: AtomicBool::new(false),
                agent,
                denied: Mutex::new(None),
            })
        };
        let page = Invocation {
            ready_token: Arc::new(AtomicBool::new(false)),
            chain: chain(None),
            local: LocalName::parse("signer-holder").unwrap(),
            identity: "local/signer-holder".into(),
            depth: 0,
            hop: 0,
            link: true,
            origin: "local/signer-holder".into(),
            origin_gen: None,
            via: None,
        };
        assert_eq!(page.agent_origin_client(), None);
        let tool = Invocation {
            ready_token: Arc::new(AtomicBool::new(false)),
            chain: chain(Some(AgentRun {
                handle: "h".into(),
                tool: "t".into(),
                install: None,
            })),
            origin: "local/agent-front".into(),
            depth: 1,
            ..page
        };
        assert_eq!(
            tool.agent_origin_client().as_deref(),
            Some("local/agent-front")
        );
    }

    #[test]
    fn s126_timer_commit_uses_the_current_origin_install() {
        let dir = tempfile::tempdir().unwrap();
        let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
        let fixture = |name| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/mods")
                .join(name)
        };
        host.install_folders(&[fixture("counter"), fixture("shelf")], 0)
            .unwrap();
        let origin = LocalName::parse("shelf").unwrap();
        let mut catalog = host.catalog.lock().unwrap();
        let origin_gen = catalog.install_of(&origin);
        assert!(origin_gen.is_some());
        let effect = [Effect::TimerAfter {
            owner: crate::agent::ModRef {
                local: LocalName::parse("counter").unwrap(),
                identity: "local/counter".into(),
            },
            id: "tick".into(),
            due: 100,
            delay_ms: 10,
            origin: "local/shelf".into(),
            origin_gen,
        }];
        let committed_origin = |catalog: &crate::catalog::Catalog| {
            let ops = timer_ops(catalog, &effect);
            let [crate::state::TimerOp::After { origin, .. }] = ops.as_slice() else {
                panic!("expected one timer write, got {ops:?}");
            };
            origin.clone()
        };
        assert_eq!(committed_origin(&catalog), "local/shelf");
        catalog.bump_install(&origin);
        assert_ne!(catalog.install_of(&origin), origin_gen);
        assert_eq!(committed_origin(&catalog), "local/counter");
    }

    #[test]
    fn ac7_s12a_subscription_rechecks_grant_after_waiting_for_its_lock() {
        let dir = tempfile::tempdir().unwrap();
        // Preview avoids consent here: this unit test isolates runtime delivery.
        let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
        let fixture = |name| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/mods")
                .join(name)
        };
        host.install_folders(&[fixture("shelf"), fixture("recs")], 0)
            .unwrap();
        let recs = LocalName::parse("recs").unwrap();
        let grant = host
            .get(&recs)
            .unwrap()
            .grants
            .into_iter()
            .find(|g| matches!(g.grant, Grant::Subscribe { .. }))
            .unwrap()
            .grant;
        let lock = Arc::new(crate::CallLock::default());
        host.call_locks
            .lock()
            .expect("lock poisoned: another thread panicked while holding it")
            .insert("local/recs".into(), Arc::clone(&lock));
        let guard = lock.hold();
        let emitter = Arc::clone(&host);
        let thread = std::thread::Builder::new()
            .stack_size(16 << 20)
            .spawn(move || {
                emitter.call(
                    &Caller::Page,
                    &LocalName::parse("shelf").unwrap(),
                    "items.add",
                    serde_json::json!({"title":"X"}),
                )
            })
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        // The map and this test own two references. The third is the
        // subscriber invocation waiting at its call lock, after grant selection.
        while Arc::strong_count(&lock) < 3 {
            assert!(Instant::now() < deadline, "delivery did not start");
            std::thread::sleep(Duration::from_millis(1));
        }
        host.revoke(&recs, &grant).unwrap();
        drop(guard);
        assert_eq!(thread.join().unwrap().unwrap(), Value::Null);
        let reader = Arc::clone(&host);
        let received = std::thread::Builder::new()
            .stack_size(16 << 20)
            .spawn(move || reader.call(&Caller::Page, &recs, "api.received", Value::Null))
            .unwrap()
            .join()
            .unwrap()
            .unwrap();
        assert_eq!(received, serde_json::json!([]));
    }

    #[test]
    fn adv_r2_disable_and_remove_end_a_call_parked_in_a_wasi_sleep() {
        let dir = tempfile::tempdir().unwrap();
        let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        host.install_folders(
            &["latch", "relay", "advo", "advo-front"].map(|n| fixtures.join(n)),
            0,
        )
        .unwrap();
        let caller = Arc::clone(&host);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .stack_size(16 << 20)
            .spawn(move || {
                let _ = tx.send(
                    caller
                        .call(
                            &Caller::Page,
                            &LocalName::parse("advo-front").unwrap(),
                            "api.cancel-then-sleep",
                            serde_json::json!({"s": "x", "ms": 1_000_000_000u64}),
                        )
                        .map_err(|e| e.code),
                );
            })
            .unwrap();
        std::thread::sleep(Duration::from_millis(500));
        host.disable(&LocalName::parse("advo-front").unwrap())
            .unwrap();
        assert!(
            rx.recv_timeout(Duration::from_secs(5)).is_ok(),
            "the sleeping call survives its mod's disable"
        );
        host.enable(&LocalName::parse("advo-front").unwrap())
            .unwrap();
        let caller = Arc::clone(&host);
        let (call_tx, call_rx) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .stack_size(16 << 20)
            .spawn(move || {
                call_tx
                    .send(
                        caller
                            .call(
                                &Caller::Page,
                                &LocalName::parse("advo-front").unwrap(),
                                "api.cancel-then-sleep",
                                serde_json::json!({"s":"x", "ms":1_000_000_000u64}),
                            )
                            .map_err(|e| e.code),
                    )
                    .unwrap();
            })
            .unwrap();
        std::thread::sleep(Duration::from_millis(500));
        let remover = Arc::clone(&host);
        let (remove_tx, remove_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            remove_tx
                .send(remover.remove(&LocalName::parse("advo-front").unwrap(), true))
                .unwrap()
        });
        remove_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("remove stayed blocked in WASI sleep")
            .unwrap();
        assert_eq!(
            call_rx
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
                .unwrap_err(),
            crate::CallCode::Trap
        );
    }

    #[test]
    fn adv_s433_stuck_subscriber_freezes_its_emitter_after_disable() {
        let dir = tempfile::tempdir().unwrap();
        let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
        let fixture = |name| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/mods")
                .join(name)
        };
        host.install_folders(&[fixture("shelf"), fixture("recs")], 0)
            .unwrap();
        let lock = Arc::new(crate::CallLock::default());
        host.call_locks
            .lock()
            .unwrap()
            .insert("local/recs".into(), Arc::clone(&lock));
        let held = lock.hold();
        let add = |title: &'static str| {
            let host = Arc::clone(&host);
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::Builder::new()
                .stack_size(16 << 20)
                .spawn(move || {
                    tx.send(host.call(
                        &Caller::Page,
                        &LocalName::parse("shelf").unwrap(),
                        "items.add",
                        serde_json::json!({"title":title}),
                    ))
                    .unwrap();
                })
                .unwrap();
            rx
        };
        let first = add("X");
        let deadline = Instant::now() + Duration::from_secs(3);
        while Arc::strong_count(&lock) < 3 {
            assert!(Instant::now() < deadline, "delivery did not start");
            std::thread::sleep(Duration::from_millis(1));
        }
        host.disable(&LocalName::parse("recs").unwrap()).unwrap();
        first.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
        add("Y")
            .recv_timeout(Duration::from_secs(5))
            .unwrap()
            .unwrap();
        drop(held);
    }

    /// 19.6 (Timers): `Done.unavailable` says the call's own mod was disabled while it waited,
    /// not a nested call's: a firing keeps its row for the first only.
    #[test]
    fn unavailable_is_the_own_mods_not_a_nested_calls() {
        let dir = tempfile::tempdir().unwrap();
        let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        let names = ["latch", "relay", "advo", "advo-front"];
        host.install_folders(&names.map(|n| fixtures.join(n)), 0)
            .unwrap();
        // Each case: the mod whose lock is held while the call waits, then disabled.
        for (waits, own) in [("relay", false), ("advo-front", true)] {
            let lock = Arc::new(crate::CallLock::default());
            host.call_locks
                .lock()
                .expect("lock poisoned: another thread panicked while holding it")
                .insert(format!("local/{waits}"), Arc::clone(&lock));
            let guard = lock.hold();
            let caller = Arc::clone(&host);
            let thread = std::thread::Builder::new()
                .stack_size(16 << 20)
                .spawn(move || {
                    let mut start = Start::internal(
                        Who::Caller(Caller::Page),
                        LocalName::parse("advo-front").unwrap(),
                        "api.cancel-then-sleep".into(),
                        Args::Json(serde_json::json!({"s": "x", "ms": 0})),
                        "local/advo-front".into(),
                    );
                    start.internal = false;
                    run_start(&caller, start)
                })
                .unwrap();
            let deadline = Instant::now() + Duration::from_secs(3);
            while Arc::strong_count(&lock) < 3 {
                assert!(
                    Instant::now() < deadline,
                    "the call did not wait for {waits}"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
            let local = LocalName::parse(waits).unwrap();
            host.disable(&local).unwrap();
            drop(guard);
            let done = thread.join().unwrap();
            let code = done.result.as_ref().map_err(|e| e.code).err();
            assert_eq!(code, Some(CallCode::Disabled), "{waits}");
            assert_eq!(done.unavailable, own, "{waits}");
            host.enable(&local).unwrap();
        }
    }
}
