//! One long-lived component instance and task-group context per mod (TECHNICAL 6.5, 6.6).

use super::relay::{Relay, Wire};
use super::{CallFrame, Compiled, Function, limits, linker};
use crate::{CallCode, CallError, CallInterrupt, Host};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use wasmtime::Engine;
use wasmtime::component::{
    Destination, FutureConsumer, FutureProducer, FutureReader, Instance, Source, StreamConsumer,
    StreamProducer, StreamReader, StreamResult, TaskGroupHook, TaskGroupId, Val,
};

/// Commit policy lives with the call algorithm (including timer effects).
pub(super) type Commit = fn(&mut CallFrame) -> Result<bool, CallError>;

/// A dropped nested-call future is observable here even though Wasmtime does
/// not cancel its guest task when the host future is dropped.
struct CancelOnDrop(Option<Arc<CallInterrupt>>);
impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        if let Some(signal) = self.0.take() {
            signal.stop();
        }
    }
}

/// A returned value is passed on only after its task's writes have committed.
pub(super) struct AsyncReturn {
    pub values: Vec<Val>,
    pub timer_requested: bool,
}

/// A nested result that contains only store-independent wire values.
pub(super) struct WireReturn {
    pub values: Vec<Wire>,
    pub timer_requested: bool,
}

/// A producer waits while this one-item pipe is full. Closing the receiver
/// makes its next write return Dropped inside Wasmtime.
pub(super) struct ByteStream {
    pub receiver: tokio::sync::mpsc::Receiver<Vec<u8>>,
}
impl ByteStream {
    pub fn close(&mut self) {
        self.receiver.close();
    }

    /// The other mod owns this new reader in its own store. The bounded
    /// receiver keeps backpressure all the way back to the original producer.
    pub fn into_reader(
        self,
        store: impl wasmtime::AsContextMut<Data = super::Ctx>,
        cancel: Arc<CallInterrupt>,
        budget: limits::PipeBudget,
    ) -> wasmtime::Result<StreamReader<Vec<u8>>> {
        let signal = Arc::clone(&cancel);
        StreamReader::new(
            store,
            ByteProducer {
                receiver: self.receiver,
                cancel,
                cancelled: Box::pin(async move { signal.cancelled().await }),
                budget,
                item_charge: None,
                pending_item: None,
            },
        )
    }
}

pub(super) struct ByteFuture {
    pub receiver: tokio::sync::oneshot::Receiver<Vec<u8>>,
}

/// The fixed payload of `watane:workflow/workflow@0.1.0.start` (TECHNICAL 6.6).
/// It crosses stores as this typed result; no other future payload is admitted.
#[derive(
    Clone,
    Debug,
    wasmtime::component::ComponentType,
    wasmtime::component::Lift,
    wasmtime::component::Lower,
)]
#[component(variant)]
pub(super) enum WorkflowFailure {
    #[component(name = "unknown-workflow")]
    UnknownWorkflow,
    #[component(name = "bad-input")]
    BadInput(String),
    #[component(name = "id-reused")]
    IdReused,
    #[component(name = "not-yours")]
    NotYours,
    #[component(name = "failed")]
    Failed(String),
    #[component(name = "cancelled")]
    Cancelled,
}
pub(super) type WorkflowAnswer = Result<Vec<u8>, WorkflowFailure>;

pub(super) struct WorkflowFuture {
    pub(super) receiver: tokio::sync::oneshot::Receiver<WorkflowAnswer>,
}
impl WorkflowFuture {
    pub fn into_reader(
        self,
        store: impl wasmtime::AsContextMut<Data = super::Ctx>,
        cancel: Arc<CallInterrupt>,
        budget: limits::PipeBudget,
    ) -> wasmtime::Result<FutureReader<WorkflowAnswer>> {
        let signal = Arc::clone(&cancel);
        FutureReader::new(
            store,
            WorkflowFutureProducer {
                receiver: self.receiver,
                cancel,
                cancelled: Box::pin(async move { signal.cancelled().await }),
                budget,
                pending_item: None,
            },
        )
        .map_err(|error| error.context("workflow future: create caller reader"))
    }
}

struct WorkflowFutureProducer {
    receiver: tokio::sync::oneshot::Receiver<WorkflowAnswer>,
    cancel: Arc<CallInterrupt>,
    cancelled: Pin<Box<dyn std::future::Future<Output = ()> + Send>>,
    budget: limits::PipeBudget,
    pending_item: Option<WorkflowAnswer>,
}
impl Drop for WorkflowFutureProducer {
    fn drop(&mut self) {
        self.cancel.stop();
    }
}
impl FutureProducer<super::Ctx> for WorkflowFutureProducer {
    type Item = WorkflowAnswer;

    fn poll_produce(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        _: wasmtime::StoreContextMut<'_, super::Ctx>,
        finish: bool,
    ) -> Poll<wasmtime::Result<Option<Self::Item>>> {
        let this = self.get_mut();
        if finish {
            return Poll::Ready(Ok(None));
        }
        if this.cancel.load() || this.cancelled.as_mut().poll(cx).is_ready() {
            return Poll::Pending;
        }
        let value = if let Some(value) = this.pending_item.take() {
            value
        } else {
            match Pin::new(&mut this.receiver).poll(cx) {
                Poll::Ready(Ok(value)) => value,
                Poll::Ready(Err(_)) => {
                    this.cancel.stop();
                    return Poll::Pending;
                }
                Poll::Pending => return Poll::Pending,
            }
        };
        let size = match &value {
            Ok(bytes) => bytes.len(),
            Err(WorkflowFailure::BadInput(message) | WorkflowFailure::Failed(message)) => {
                message.len()
            }
            Err(_) => 0,
        };
        match this.budget.poll_deliver(size, cx.waker(), || {}) {
            Ok(Some(_charge)) => Poll::Ready(Ok(Some(value))),
            Ok(None) => {
                this.pending_item = Some(value);
                Poll::Pending
            }
            Err(_) => {
                this.cancel.stop();
                Poll::Pending
            }
        }
    }
}
impl ByteFuture {
    pub fn into_reader(
        self,
        store: impl wasmtime::AsContextMut<Data = super::Ctx>,
        cancel: Arc<CallInterrupt>,
        budget: limits::PipeBudget,
    ) -> wasmtime::Result<FutureReader<Vec<u8>>> {
        let signal = Arc::clone(&cancel);
        FutureReader::new(
            store,
            ByteFutureProducer {
                receiver: self.receiver,
                cancel,
                cancelled: Box::pin(async move { signal.cancelled().await }),
                budget,
                pending_item: None,
            },
        )
    }
}

/// A future pipe reports cancellation through Wasmtime's `finish` poll.
/// Returning an error from a `FutureReader::new` future poisons the entire
/// instance, while returning a fabricated byte value would acknowledge a
/// closed page handle. Keep the producer pending until the reader closes.
struct ByteFutureProducer {
    receiver: tokio::sync::oneshot::Receiver<Vec<u8>>,
    cancel: Arc<CallInterrupt>,
    cancelled: Pin<Box<dyn std::future::Future<Output = ()> + Send>>,
    budget: limits::PipeBudget,
    pending_item: Option<Vec<u8>>,
}
impl Drop for ByteFutureProducer {
    fn drop(&mut self) {
        self.cancel.stop();
    }
}
impl FutureProducer<super::Ctx> for ByteFutureProducer {
    type Item = Vec<u8>;

    fn poll_produce(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        _: wasmtime::StoreContextMut<'_, super::Ctx>,
        finish: bool,
    ) -> Poll<wasmtime::Result<Option<Self::Item>>> {
        let this = self.get_mut();
        if finish {
            return Poll::Ready(Ok(None));
        }
        if this.cancel.load() || this.cancelled.as_mut().poll(cx).is_ready() {
            return Poll::Pending;
        }
        let value = if let Some(value) = this.pending_item.take() {
            value
        } else {
            match Pin::new(&mut this.receiver).poll(cx) {
                Poll::Ready(Ok(value)) => value,
                Poll::Ready(Err(_)) => {
                    this.cancel.stop();
                    return Poll::Pending;
                }
                Poll::Pending => return Poll::Pending,
            }
        };
        match this.budget.poll_deliver(value.len(), cx.waker(), || {}) {
            Ok(Some(_charge)) => Poll::Ready(Ok(Some(value))),
            Ok(None) => {
                this.pending_item = Some(value);
                Poll::Pending
            }
            Err(_) => {
                this.cancel.stop();
                Poll::Pending
            }
        }
    }
}

struct ByteProducer {
    receiver: tokio::sync::mpsc::Receiver<Vec<u8>>,
    cancel: Arc<CallInterrupt>,
    cancelled: Pin<Box<dyn std::future::Future<Output = ()> + Send>>,
    budget: limits::PipeBudget,
    item_charge: Option<limits::InboundGuard>,
    pending_item: Option<Vec<u8>>,
}
impl Drop for ByteProducer {
    fn drop(&mut self) {
        self.cancel.stop();
    }
}
impl StreamProducer<super::Ctx> for ByteProducer {
    type Item = Vec<u8>;
    type Buffer = Option<Vec<u8>>;

    fn poll_produce(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        _: wasmtime::StoreContextMut<'_, super::Ctx>,
        mut destination: Destination<'_, Vec<u8>, Option<Vec<u8>>>,
        finish: bool,
    ) -> Poll<wasmtime::Result<StreamResult>> {
        let this = self.get_mut();
        if this.cancel.load() || this.cancelled.as_mut().poll(cx).is_ready() {
            return Poll::Ready(Ok(StreamResult::Dropped));
        }
        this.item_charge.take();
        let next = if let Some(item) = this.pending_item.take() {
            Poll::Ready(Some(item))
        } else {
            this.receiver.poll_recv(cx)
        };
        match next {
            Poll::Ready(Some(item)) => {
                let bytes = item.len();
                let mut item = Some(item);
                match this
                    .budget
                    .poll_deliver(bytes, cx.waker(), || destination.set_buffer(item.take()))
                {
                    Ok(Some(charge)) => this.item_charge = Some(charge),
                    Ok(None) => {
                        this.pending_item = item;
                        return Poll::Pending;
                    }
                    Err(_) => {
                        this.cancel.stop();
                        return Poll::Ready(Ok(StreamResult::Dropped));
                    }
                }
                Poll::Ready(Ok(StreamResult::Completed))
            }
            Poll::Ready(None) => Poll::Ready(Ok(StreamResult::Dropped)),
            Poll::Pending if finish => Poll::Ready(Ok(StreamResult::Cancelled)),
            Poll::Pending => Poll::Pending,
        }
    }
}

enum Command {
    Call {
        function: Function,
        params: Vec<Val>,
        frame: Box<CallFrame>,
        commit: Commit,
        reply: tokio::sync::oneshot::Sender<Result<AsyncReturn, CallError>>,
    },
    CallWire {
        function: Function,
        params: Vec<Wire>,
        frame: Box<CallFrame>,
        commit: Commit,
        reply: tokio::sync::oneshot::Sender<Result<WireReturn, CallError>>,
    },
    Stream {
        value: Val,
        reply: tokio::sync::oneshot::Sender<Result<ByteStream, CallError>>,
    },
    Future {
        value: Val,
        reply: tokio::sync::oneshot::Sender<Result<ByteFuture, CallError>>,
    },
    WorkflowFuture {
        value: Val,
        reply: tokio::sync::oneshot::Sender<Result<WorkflowFuture, CallError>>,
    },
    SessionRep {
        value: Val,
        reply: tokio::sync::oneshot::Sender<Result<u32, CallError>>,
    },
    Close {
        value: Val,
        reply: tokio::sync::oneshot::Sender<Result<(), CallError>>,
    },
    DropObject {
        epoch: u64,
        handle: wasmtime::component::ResourceAny,
        reply: std::sync::mpsc::SyncSender<()>,
    },
    Stop,
}
struct PendingReply<T> {
    reply: tokio::sync::oneshot::Sender<Result<T, CallError>>,
    refusal: Arc<super::Refusal>,
}
impl<T> PendingReply<T> {
    fn fault(&self, store_fault: &CallError) -> CallError {
        self.refusal
            .current()
            .unwrap_or_else(|| store_fault.clone())
    }
}
type PendingCalls = Arc<Mutex<HashMap<u64, PendingReply<AsyncReturn>>>>;
type PendingWireCalls = Arc<Mutex<HashMap<u64, PendingReply<WireReturn>>>>;

thread_local! {
    // The actor's current-thread executor and its spawn_blocking pool can both
    // be the last owner of Host. Neither can join an actor: that actor may be
    // waiting for this runtime to finish or for its executor to send a reply.
    static ACTOR_RUNTIME_DEPTH: Cell<usize> = const { Cell::new(0) };
}

fn mark_actor_runtime_thread() {
    ACTOR_RUNTIME_DEPTH.with(|depth| depth.set(depth.get() + 1));
}

fn unmark_actor_runtime_thread() {
    ACTOR_RUNTIME_DEPTH.with(|depth| depth.set(depth.get() - 1));
}

fn on_actor_runtime_thread() -> bool {
    ACTOR_RUNTIME_DEPTH.with(|depth| depth.get() != 0)
}

struct ActorRuntimeThread;
impl ActorRuntimeThread {
    fn enter() -> Self {
        mark_actor_runtime_thread();
        Self
    }
}
impl Drop for ActorRuntimeThread {
    fn drop(&mut self) {
        unmark_actor_runtime_thread();
    }
}

fn actor_runtime() -> std::io::Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .on_thread_start(mark_actor_runtime_thread)
        .on_thread_stop(unmark_actor_runtime_thread)
        .build()
}

/// The actor's sender is removed at disable, update, removal, or a failed actor.
/// Only one actor is created per installed identity at a time.
#[derive(Debug, Default)]
pub(crate) struct AsyncInstances {
    actors: Mutex<HashMap<String, Actor>>,
    relay: Arc<Mutex<Relay>>,
}

#[derive(Debug)]
struct Actor {
    sender: tokio::sync::mpsc::UnboundedSender<Command>,
    interrupt: Arc<CallInterrupt>,
    thread: std::thread::JoinHandle<()>,
}

impl Actor {
    fn stop(self) {
        // Stop the guest's pending calls before asking its actor to exit. A
        // timer firing can otherwise retain the Host and its home lock while
        // the actor waits for that guest call to finish.
        self.interrupt.stop();
        let _ = self.sender.send(Command::Stop);
        if !on_actor_runtime_thread() && self.thread.thread().id() != std::thread::current().id() {
            let _ = self.thread.join();
        }
    }
}

impl AsyncInstances {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn relay(&self) -> &Arc<Mutex<Relay>> {
        &self.relay
    }

    pub(super) fn drop_object(
        &self,
        maker: &str,
        epoch: u64,
        handle: wasmtime::component::ResourceAny,
    ) {
        let (reply, completed) = std::sync::mpsc::sync_channel(0);
        let sender = self
            .actors
            .lock()
            .expect("async actor map lock poisoned")
            .get(maker)
            .map(|actor| actor.sender.clone());
        // Never hold the actor-map or relay lock while waiting: the maker may
        // need either to finish the destructor or to end its store.
        if let Some(sender) = sender
            && sender
                .send(Command::DropObject {
                    epoch,
                    handle,
                    reply,
                })
                .is_ok()
        {
            // A stale epoch, stopped actor, or failed store closes the
            // channel. Destruction in a live store signals completion.
            let _ = completed.recv();
        }
    }

    /// Store teardown must not wait for guest code in another mod. The maker's
    /// actor processes this drop in FIFO order with its later commands.
    fn post_drop_object(&self, maker: &str, epoch: u64, handle: wasmtime::component::ResourceAny) {
        let sender = self
            .actors
            .lock()
            .expect("async actor map lock poisoned")
            .get(maker)
            .map(|actor| actor.sender.clone());
        if let Some(sender) = sender {
            let (reply, _completed) = std::sync::mpsc::sync_channel(0);
            let _ = sender.send(Command::DropObject {
                epoch,
                handle,
                reply,
            });
        }
    }

    /// Only a caller that has already built a fenced nested CallFrame may use
    /// this entry. Resource arguments are lowered by the maker actor.
    #[expect(
        clippy::too_many_arguments,
        reason = "the first call starts a mod's actor"
    )]
    pub(super) async fn invoke_wire(
        &self,
        engine: Engine,
        compiled: Arc<Compiled>,
        limits: limits::Limits,
        identity: String,
        interrupt: Arc<CallInterrupt>,
        function: Function,
        params: Vec<Wire>,
        frame: CallFrame,
        commit: Commit,
    ) -> Result<WireReturn, CallError> {
        let host = std::sync::Weak::<Host>::clone(&frame.invocation.chain.host);
        let (reply, result) = tokio::sync::oneshot::channel();
        let sender = match self.actor_sender(engine, compiled, limits, &identity, interrupt, host) {
            Ok(sender) => sender,
            Err(error) => {
                self.discard_wire(params);
                return Err(error);
            }
        };
        if let Err(failed) = sender.send(Command::CallWire {
            function,
            params,
            frame: Box::new(frame),
            commit,
            reply,
        }) {
            if let Command::CallWire { params, .. } = failed.0 {
                self.discard_wire(params);
            }
            return Err(Self::ended());
        }
        result.await.map_err(|_| Self::ended())?
    }

    fn discard_wire(&self, params: Vec<Wire>) {
        let drops = self
            .relay
            .lock()
            .expect("relay lock poisoned")
            .discard_wire(params);
        for (maker, epoch, handle) in drops {
            self.drop_object(&maker, epoch, handle);
        }
    }

    fn actor_sender(
        &self,
        engine: Engine,
        compiled: Arc<Compiled>,
        limits: limits::Limits,
        identity: &str,
        interrupt: Arc<CallInterrupt>,
        host: std::sync::Weak<Host>,
    ) -> Result<tokio::sync::mpsc::UnboundedSender<Command>, CallError> {
        let mut actors = self.actors.lock().expect("async actor map lock poisoned");
        match actors.entry(identity.to_owned()) {
            std::collections::hash_map::Entry::Occupied(entry) => Ok(entry.get().sender.clone()),
            std::collections::hash_map::Entry::Vacant(entry) => {
                let (sender, receiver) = tokio::sync::mpsc::unbounded_channel();
                let actor_identity = identity.to_owned();
                let actor_interrupt = Arc::clone(&interrupt);
                let thread = std::thread::Builder::new()
                    .name("watane-async-mod".into())
                    .stack_size(16 << 20)
                    .spawn(move || {
                        drive(
                            engine,
                            compiled,
                            limits,
                            interrupt,
                            host,
                            actor_identity,
                            receiver,
                        )
                    })
                    .map_err(CallError::internal)?;
                entry.insert(Actor {
                    sender: sender.clone(),
                    interrupt: actor_interrupt,
                    thread,
                });
                Ok(sender)
            }
        }
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "the first call starts a mod's actor"
    )]
    pub(super) fn invoke(
        &self,
        engine: Engine,
        compiled: Arc<Compiled>,
        limits: limits::Limits,
        identity: String,
        interrupt: Arc<CallInterrupt>,
        function: Function,
        params: Vec<Val>,
        frame: CallFrame,
        commit: Commit,
    ) -> Result<AsyncReturn, CallError> {
        Self::answer_blocking(self.enqueue_call(
            engine, compiled, limits, identity, interrupt, function, params, frame, commit,
        )?)
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "the first call starts a mod's actor"
    )]
    #[allow(
        dead_code,
        reason = "the nonblocking actor entry is used by later async host imports"
    )]
    pub(super) async fn invoke_async(
        &self,
        engine: Engine,
        compiled: Arc<Compiled>,
        limits: limits::Limits,
        identity: String,
        interrupt: Arc<CallInterrupt>,
        function: Function,
        params: Vec<Val>,
        frame: CallFrame,
        commit: Commit,
    ) -> Result<AsyncReturn, CallError> {
        let mut on_drop = CancelOnDrop(Some(Arc::clone(&frame.cancel)));
        let result = self
            .enqueue_call(
                engine, compiled, limits, identity, interrupt, function, params, frame, commit,
            )?
            .await
            .map_err(|_| Self::ended())?;
        // A returned async export may keep work in its task group. Its caller
        // got a result, so the cancellation signal must remain unset.
        drop(on_drop.0.take());
        result
    }

    fn answer_blocking(
        receiver: tokio::sync::oneshot::Receiver<Result<AsyncReturn, CallError>>,
    ) -> Result<AsyncReturn, CallError> {
        receiver.blocking_recv().map_err(|_| Self::ended())?
    }

    fn ended() -> CallError {
        CallError::new(
            CallCode::Trap,
            "the mod instance ended before its call returned",
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "the first call starts a mod's actor"
    )]
    fn enqueue_call(
        &self,
        engine: Engine,
        compiled: Arc<Compiled>,
        limits: limits::Limits,
        identity: String,
        interrupt: Arc<CallInterrupt>,
        function: Function,
        params: Vec<Val>,
        frame: CallFrame,
        commit: Commit,
    ) -> Result<tokio::sync::oneshot::Receiver<Result<AsyncReturn, CallError>>, CallError> {
        let (reply, result) = tokio::sync::oneshot::channel();
        let host = std::sync::Weak::<Host>::clone(&frame.invocation.chain.host);
        let mut command = Command::Call {
            function,
            params,
            frame: Box::new(frame),
            commit,
            reply,
        };
        for _ in 0..2 {
            let mut actors = self.actors.lock().expect("async actor map lock poisoned");
            let sender = match actors.entry(identity.clone()) {
                std::collections::hash_map::Entry::Occupied(entry) => entry.get().sender.clone(),
                std::collections::hash_map::Entry::Vacant(entry) => {
                    let (sender, receiver) = tokio::sync::mpsc::unbounded_channel();
                    let actor_engine = engine.clone();
                    let actor_compiled = Arc::clone(&compiled);
                    let actor_limits = limits.clone();
                    let actor_interrupt = Arc::clone(&interrupt);
                    let actor_host = std::sync::Weak::<Host>::clone(&host);
                    let actor_identity = identity.clone();
                    let thread = std::thread::Builder::new()
                        .name("watane-async-mod".into())
                        .stack_size(16 << 20)
                        .spawn(move || {
                            drive(
                                actor_engine,
                                actor_compiled,
                                actor_limits,
                                actor_interrupt,
                                actor_host,
                                actor_identity,
                                receiver,
                            )
                        })
                        .map_err(CallError::internal)?;
                    entry.insert(Actor {
                        sender: sender.clone(),
                        interrupt: Arc::clone(&interrupt),
                        thread,
                    });
                    sender
                }
            };
            match sender.send(command) {
                Ok(()) => {
                    drop(actors);
                    return Ok(result);
                }
                Err(error) => {
                    // A poisoned actor can end just before a call arrives.
                    actors.remove(&identity);
                    command = error.0;
                }
            }
        }
        Err(CallError::new(
            CallCode::Trap,
            "the mod instance could not accept a new call",
        ))
    }

    fn send_existing(&self, identity: &str, command: Command) -> Result<(), CallError> {
        let sender = self
            .actors
            .lock()
            .expect("async actor map lock poisoned")
            .get(identity)
            .map(|actor| actor.sender.clone())
            .ok_or_else(Self::ended)?;
        sender.send(command).map_err(|_| Self::ended())
    }

    fn enqueue_stream(
        &self,
        identity: &str,
        value: Val,
    ) -> Result<tokio::sync::oneshot::Receiver<Result<ByteStream, CallError>>, CallError> {
        let (reply, result) = tokio::sync::oneshot::channel();
        self.send_existing(identity, Command::Stream { value, reply })?;
        Ok(result)
    }

    pub(super) fn take_byte_stream(
        &self,
        identity: &str,
        value: Val,
    ) -> Result<ByteStream, CallError> {
        self.enqueue_stream(identity, value)?
            .blocking_recv()
            .map_err(|_| Self::ended())?
    }

    pub(super) async fn take_byte_stream_async(
        &self,
        identity: &str,
        value: Val,
    ) -> Result<ByteStream, CallError> {
        self.enqueue_stream(identity, value)?
            .await
            .map_err(|_| Self::ended())?
    }

    fn enqueue_future(
        &self,
        identity: &str,
        value: Val,
    ) -> Result<tokio::sync::oneshot::Receiver<Result<ByteFuture, CallError>>, CallError> {
        let (reply, result) = tokio::sync::oneshot::channel();
        self.send_existing(identity, Command::Future { value, reply })?;
        Ok(result)
    }

    pub(super) fn take_byte_future(
        &self,
        identity: &str,
        value: Val,
    ) -> Result<ByteFuture, CallError> {
        self.enqueue_future(identity, value)?
            .blocking_recv()
            .map_err(|_| Self::ended())?
    }

    pub(super) async fn take_byte_future_async(
        &self,
        identity: &str,
        value: Val,
    ) -> Result<ByteFuture, CallError> {
        self.enqueue_future(identity, value)?
            .await
            .map_err(|_| Self::ended())?
    }

    pub(super) async fn take_workflow_future_async(
        &self,
        identity: &str,
        value: Val,
    ) -> Result<WorkflowFuture, CallError> {
        let (reply, result) = tokio::sync::oneshot::channel();
        self.send_existing(identity, Command::WorkflowFuture { value, reply })?;
        result.await.map_err(|_| Self::ended())?
    }

    pub(super) fn take_workflow_future(
        &self,
        identity: &str,
        value: Val,
    ) -> Result<WorkflowFuture, CallError> {
        let (reply, result) = tokio::sync::oneshot::channel();
        self.send_existing(identity, Command::WorkflowFuture { value, reply })?;
        result.blocking_recv().map_err(|_| Self::ended())?
    }

    pub(super) async fn take_session_rep_async(
        &self,
        identity: &str,
        value: Val,
    ) -> Result<u32, CallError> {
        let (reply, result) = tokio::sync::oneshot::channel();
        self.send_existing(identity, Command::SessionRep { value, reply })?;
        result.await.map_err(|_| Self::ended())?
    }

    /// Close an unpiped result handle. Once attached to a pipe, close the
    /// ByteStream receiver instead; Wasmtime has transferred the read end.
    pub(super) fn close_value(&self, identity: &str, value: Val) -> Result<(), CallError> {
        let (reply, result) = tokio::sync::oneshot::channel();
        self.send_existing(identity, Command::Close { value, reply })?;
        result.blocking_recv().map_err(|_| Self::ended())?
    }
    pub(super) async fn close_value_async(
        &self,
        identity: &str,
        value: Val,
    ) -> Result<(), CallError> {
        let (reply, result) = tokio::sync::oneshot::channel();
        self.send_existing(identity, Command::Close { value, reply })?;
        result.await.map_err(|_| Self::ended())?
    }

    pub(crate) fn stop(&self, identity: &str) {
        let actor = self
            .actors
            .lock()
            .expect("async actor map lock poisoned")
            .remove(identity);
        if let Some(actor) = actor {
            actor.stop();
        }
    }
    pub(crate) fn interrupt(&self, identity: &str) {
        let interrupt = self
            .actors
            .lock()
            .expect("async actor map lock poisoned")
            .get(identity)
            .map(|actor| Arc::clone(&actor.interrupt));
        if let Some(interrupt) = interrupt {
            interrupt.stop();
        }
    }
    pub(crate) fn stop_all(&self) {
        let actors: Vec<_> = self
            .actors
            .lock()
            .expect("async actor map lock poisoned")
            .drain()
            .map(|(_, actor)| actor)
            .collect();
        // Cancel every generation before any actor can resume a nested call
        // in another generation during shutdown.
        for actor in &actors {
            actor.interrupt.stop();
        }
        for actor in actors {
            let _ = actor.sender.send(Command::Stop);
        }
    }

    /// Outside an actor runtime, host teardown waits for stores to drop before
    /// another host or direct redb reader opens the home. Inside one, it only
    /// signals actors: joining can deadlock against that runtime's shutdown.
    pub(crate) fn stop_all_and_join(&self) {
        let actors: Vec<_> = self
            .actors
            .lock()
            .expect("async actor map lock poisoned")
            .drain()
            .map(|(_, actor)| actor)
            .collect();
        for actor in &actors {
            actor.interrupt.stop();
        }
        for actor in &actors {
            let _ = actor.sender.send(Command::Stop);
        }
        if !on_actor_runtime_thread() {
            for actor in actors {
                if actor.thread.thread().id() != std::thread::current().id() {
                    let _ = actor.thread.join();
                }
            }
        }
    }
}

struct Hook {
    current: Arc<Mutex<Option<TaskGroupId>>>,
    frames: FrameTracker,
}

#[derive(Clone)]
struct FrameTracker {
    book: Arc<Mutex<FrameBook>>,
    retire: tokio::sync::mpsc::UnboundedSender<()>,
}

#[derive(Default)]
struct FrameBook {
    next: u64,
    owners: HashMap<TaskGroupId, u64>,
    active: HashSet<u64>,
    parked: HashMap<u64, CallFrame>,
    finished: Vec<(TaskGroupId, u64)>,
}

fn retire_finished<K: Eq + std::hash::Hash + Copy, V>(
    groups: &mut HashMap<K, V>,
    finished: &mut Vec<(K, u64)>,
    owners: &mut HashMap<K, u64>,
    active: &HashSet<u64>,
) {
    finished.retain(|(group, owner)| {
        if active.contains(owner) {
            true
        } else {
            if owners.get(group) == Some(owner) {
                groups.remove(group);
                owners.remove(group);
            }
            false
        }
    });
}

struct ActiveCall {
    id: u64,
    frames: FrameTracker,
}

impl ActiveCall {
    fn new(id: u64, frames: FrameTracker) -> Self {
        Self { id, frames }
    }
}

impl Drop for ActiveCall {
    fn drop(&mut self) {
        let mut book = self.frames.book.lock().expect("frame book lock poisoned");
        book.active.remove(&self.id);
        book.parked.remove(&self.id);
        drop(book);
        // A group may already have finished while its return commit was active.
        // The actor can retire that frame now, even if no new call arrives.
        let _ = self.frames.retire.send(());
    }
}

fn retire_ready(store: &mut wasmtime::component::Access<'_, super::Ctx>, frames: &FrameTracker) {
    let mut book = frames.book.lock().expect("frame book lock poisoned");
    let mut finished = std::mem::take(&mut book.finished);
    let active = book.active.clone();
    retire_finished(
        &mut store.data_mut().groups,
        &mut finished,
        &mut book.owners,
        &active,
    );
    book.finished = finished;
}

fn with_call_frame<R>(
    store: &mut wasmtime::component::Access<'_, super::Ctx>,
    frames: &FrameTracker,
    group: TaskGroupId,
    id: u64,
    f: impl FnOnce(&mut CallFrame) -> R,
) -> Option<R> {
    let mut book = frames.book.lock().expect("frame book lock poisoned");
    if book.owners.get(&group) == Some(&id) {
        store.data_mut().groups.get_mut(&group).map(f)
    } else {
        book.parked.get_mut(&id).map(f)
    }
}

impl TaskGroupHook for Hook {
    fn handle_start(&mut self, _: TaskGroupId) -> wasmtime::Result<()> {
        Ok(())
    }
    fn handle_enter(&mut self, id: TaskGroupId) -> wasmtime::Result<()> {
        *self.current.lock().expect("task group lock poisoned") = Some(id);
        Ok(())
    }
    fn handle_exit(&mut self, _: TaskGroupId) -> wasmtime::Result<()> {
        *self.current.lock().expect("task group lock poisoned") = None;
        Ok(())
    }
    fn handle_finish(&mut self, id: TaskGroupId) -> wasmtime::Result<()> {
        let mut book = self.frames.book.lock().expect("frame book lock poisoned");
        if let Some(owner) = book.owners.get(&id).copied() {
            book.finished.push((id, owner));
        }
        drop(book);
        let _ = self.frames.retire.send(());
        Ok(())
    }
}

fn drive(
    engine: Engine,
    compiled: Arc<Compiled>,
    limits: limits::Limits,
    interrupt: Arc<CallInterrupt>,
    host: std::sync::Weak<Host>,
    identity: String,
    mut commands: tokio::sync::mpsc::UnboundedReceiver<Command>,
) {
    let _actor_thread = ActorRuntimeThread::enter();
    let Ok(runtime) = actor_runtime() else {
        return;
    };
    // A guest trap poisons its store. Drop it and every unfinished call, then
    // instantiate a fresh one for the next command in this same actor.
    while !interrupt.load() && !commands.is_closed() {
        let mut store = linker::async_store(&engine, &limits, Arc::clone(&interrupt));
        store.data_mut().host = std::sync::Weak::clone(&host);
        let Some(owner) = host.upgrade() else { break };
        let store_epoch = owner
            .async_instances
            .relay()
            .lock()
            .expect("relay lock poisoned")
            .advance_maker_epoch(&identity);
        drop(owner);
        let (retire, mut retire_rx) = tokio::sync::mpsc::unbounded_channel();
        let frames = FrameTracker {
            book: Arc::new(Mutex::new(FrameBook::default())),
            retire,
        };
        // Keep each reply sender outside Wasmtime's task tree. A store fault
        // drops its guest tasks, but the actor can still report the fault's
        // actual limit or trap cause to every call that was in flight.
        let pending: PendingCalls = Arc::new(Mutex::new(HashMap::new()));
        let pending_wire: PendingWireCalls = Arc::new(Mutex::new(HashMap::new()));
        let mut next_call = 0u64;
        store.task_group_hook(Hook {
            current: Arc::clone(&store.data().current_group),
            frames: frames.clone(),
        });
        let instance = match runtime.block_on(compiled.pre.instantiate_async(&mut store)) {
            Ok(instance) => instance,
            Err(_) => return,
        };
        let result = runtime.block_on(store.run_concurrent(async |accessor| {
            let sync_gate = Arc::new(tokio::sync::Mutex::new(()));
            loop {
                let command = tokio::select! {
                    command = commands.recv() => command,
                    _ = retire_rx.recv() => {
                        accessor.with(|mut store| retire_ready(&mut store, &frames));
                        continue;
                    }
                };
                let Some(command) = command else { break };
                match command {
                    Command::DropObject {
                        epoch,
                        handle,
                        reply,
                    } => {
                        if epoch != store_epoch {
                            continue;
                        }
                        accessor.spawn(async move |accessor| {
                            let _ = handle.resource_drop_concurrent(accessor).await;
                            let _ = reply.send(());
                            Ok(())
                        })?;
                    }
                    Command::CallWire {
                        function,
                        params,
                        frame,
                        commit,
                        reply,
                    } => {
                        let call_id = next_call;
                        next_call = next_call.checked_add(1).expect("actor call id overflow");
                        let refusal = Arc::clone(&frame.refusal);
                        pending_wire
                            .lock()
                            .expect("pending wire lock poisoned")
                            .insert(call_id, PendingReply { reply, refusal });
                        let pending_call = Arc::clone(&pending_wire);
                        let gate = Arc::clone(&sync_gate);
                        let frames = frames.clone();
                        let host = host
                            .upgrade()
                            .ok_or_else(|| wasmtime::Error::msg("host ended"))?;
                        let relay = Arc::clone(host.async_instances.relay());
                        let maker = identity.clone();
                        let origin = if function.name.starts_with("[method]") {
                            params.first().and_then(|receiver| {
                                relay
                                    .lock()
                                    .expect("relay lock poisoned")
                                    .method_maker(receiver)
                                    .ok()
                                    .and_then(|(_, _, origin)| origin)
                            })
                        } else {
                            frame
                                .invocation
                                .via
                                .clone()
                                .map(|via| (frame.identity.clone(), via))
                        };
                        let exports: Vec<_> = accessor.with(|mut store| {
                            compiled
                                .resource_exports
                                .iter()
                                .filter_map(|(_, resource)| {
                                    let (interface, name) = resource.rsplit_once('.')?;
                                    let parent =
                                        instance.get_export_index(&mut store, None, interface)?;
                                    let index = instance.get_export_index(
                                        &mut store,
                                        Some(&parent),
                                        name,
                                    )?;
                                    let ty = instance.get_resource(&mut store, index)?;
                                    let payload = relay
                                        .lock()
                                        .expect("relay lock poisoned")
                                        .payload(resource);
                                    Some((ty, payload))
                                })
                                .collect()
                        });
                        accessor.spawn(async move |accessor| {
                            let _sync = if function.ty.async_() {
                                None
                            } else {
                                Some(gate.lock().await)
                            };
                            let outcome = accessor.with(|mut store| {
                                let mut relay = relay.lock().expect("relay lock poisoned");
                                params
                                    .into_iter()
                                    .map(|value| relay.lower_value(&mut store, &maker, value))
                                    .collect::<wasmtime::Result<Vec<_>>>()
                            });
                            let outcome = match outcome {
                                Ok(params) => {
                                    call_one(
                                        accessor, instance, function, params, *frame, frames,
                                        commit,
                                    )
                                    .await
                                }
                                Err(error) => Err((CallError::internal(error), false)),
                            };
                            let outcome = match outcome {
                                Ok(returned) => accessor
                                    .with(|mut store| {
                                        let mut relay = relay.lock().expect("relay lock poisoned");
                                        returned
                                            .values
                                            .into_iter()
                                            .map(|value| {
                                                relay
                                                    .lift_value(&mut store, &maker, value, &exports)
                                            })
                                            .collect::<wasmtime::Result<Vec<_>>>()
                                            .map(|values| {
                                                if let Some(origin) = &origin {
                                                    for value in &values {
                                                        relay.record_origin(value, origin);
                                                    }
                                                }
                                                WireReturn {
                                                    values,
                                                    timer_requested: returned.timer_requested,
                                                }
                                            })
                                            .map_err(CallError::internal)
                                    })
                                    .map_err(|error| (error, false)),
                                Err(error) => Err(error),
                            };
                            let trapped = outcome.as_ref().err().is_some_and(|(_, trap)| *trap);
                            let message = outcome
                                .as_ref()
                                .err()
                                .map(|(error, _)| error.message.clone());
                            if let Some(pending) = pending_call
                                .lock()
                                .expect("pending wire lock poisoned")
                                .remove(&call_id)
                            {
                                let _ = pending.reply.send(outcome.map_err(|(error, _)| error));
                            }
                            if trapped {
                                return Err(wasmtime::Error::msg(
                                    message.unwrap_or_else(|| "guest trapped".into()),
                                ));
                            }
                            Ok(())
                        })?;
                    }
                    Command::Stop => break,
                    Command::Call {
                        function,
                        params,
                        frame,
                        commit,
                        reply,
                    } => {
                        let call_id = next_call;
                        next_call = next_call.checked_add(1).expect("actor call id overflow");
                        let refusal = Arc::clone(&frame.refusal);
                        pending
                            .lock()
                            .expect("pending call lock poisoned")
                            .insert(call_id, PendingReply { reply, refusal });
                        let pending_call = Arc::clone(&pending);
                        let gate = Arc::clone(&sync_gate);
                        let frames = frames.clone();
                        accessor.spawn(async move |accessor| {
                            // A sync export owns the instance from start through its commit.
                            // Async exports can overlap it until their own commit point.
                            let _sync = if function.ty.async_() {
                                None
                            } else {
                                Some(gate.lock().await)
                            };
                            let outcome = call_one(
                                accessor, instance, function, params, *frame, frames, commit,
                            )
                            .await;
                            let trapped = outcome.as_ref().err().is_some_and(|(_, trap)| *trap);
                            let trap_message =
                                outcome.as_ref().err().map(|(e, _)| e.message.clone());
                            let outcome = outcome.map_err(|(error, _)| error);
                            if let Some(pending) = pending_call
                                .lock()
                                .expect("pending call lock poisoned")
                                .remove(&call_id)
                            {
                                let _ = pending.reply.send(outcome);
                            }
                            if trapped {
                                return Err(wasmtime::Error::msg(
                                    trap_message.unwrap_or_else(|| "guest trapped".into()),
                                ));
                            }
                            Ok(())
                        })?;
                    }
                    Command::Stream { value, reply } => {
                        let outcome = accessor.with(|mut store| {
                            let result = attach_stream(&mut store, value);
                            result
                                .map_err(|error| limits::classify(error, &store.data_mut().stderr))
                        });
                        let _ = reply.send(outcome);
                    }
                    Command::Future { value, reply } => {
                        let outcome = accessor.with(|mut store| {
                            let result = attach_future(&mut store, value);
                            result
                                .map_err(|error| limits::classify(error, &store.data_mut().stderr))
                        });
                        let _ = reply.send(outcome);
                    }
                    Command::WorkflowFuture { value, reply } => {
                        let outcome = accessor.with(|mut store| {
                            attach_workflow_future(&mut store, value)
                                .map_err(|error| limits::classify(error, &store.data_mut().stderr))
                        });
                        let _ = reply.send(outcome);
                    }
                    Command::SessionRep { value, reply } => {
                        let outcome = accessor.with(|mut store| {
                            let Val::Resource(resource) = value else {
                                return Err(CallError::internal("nested result is not a resource"));
                            };
                            resource
                                .try_into_resource::<crate::agent::v2::SessionMarker>(&mut store)
                                .map(|resource| resource.rep())
                                .map_err(CallError::internal)
                        });
                        let _ = reply.send(outcome);
                    }
                    Command::Close { value, reply } => {
                        let outcome = accessor.with(|mut store| {
                            let result = match value {
                                Val::Stream(mut stream) => stream.close(&mut store),
                                Val::Future(mut future) => future.close(&mut store),
                                _ => Err(wasmtime::Error::msg("not a future or stream")),
                            };
                            result
                                .map_err(|error| limits::classify(error, &store.data_mut().stderr))
                        });
                        let _ = reply.send(outcome);
                    }
                }
            }
            Ok::<_, wasmtime::Error>(())
        }));
        // The guest task tree can close a moved stream as if it were complete.
        // Publish store teardown before peers observe that apparent EOF.
        store.data().body_stop.send_replace(true);
        let error = match result {
            Ok(Ok(())) => {
                // Stop also drops the guest's owned resources. A kept session has
                // no Wasmtime destructor on store teardown, so end it explicitly.
                close_relay_hands(&host, &identity, store_epoch);
                close_owned_v2(&host, &identity);
                return;
            }
            Ok(Err(error)) | Err(error) => limits::classify(error, &store.data().stderr),
        };
        for (_, pending) in pending.lock().expect("pending call lock poisoned").drain() {
            let fault = pending.fault(&error);
            let _ = pending.reply.send(Err(fault));
        }
        for (_, pending) in pending_wire
            .lock()
            .expect("pending wire lock poisoned")
            .drain()
        {
            let fault = pending.fault(&error);
            let _ = pending.reply.send(Err(fault));
        }
        // Hands are scoped to this store epoch, so a caller that retries after
        // the trap cannot have its new store's hands removed here.
        close_relay_hands(&host, &identity, store_epoch);
        close_owned_v2(&host, &identity);
        // The poisoned store is gone. The next command starts a new instance.
    }
}

/// A stopped or poisoned store leaves kept host resources without a guest
/// destructor. Handed-off resources have another owner and stay live.
fn close_owned_v2(host: &std::sync::Weak<Host>, identity: &str) {
    let Some(host) = host.upgrade() else { return };
    for bridge in host.v2_sessions.take_owned(identity) {
        bridge.finish(serde_json::json!("gone"));
        host.stop_v2_session(&bridge.id, serde_json::json!("gone"));
    }
    for rep in host.v2_toolsets.owned_by(identity) {
        if let Some(bridge) = host.v2_toolsets.remove(rep) {
            host.close_handle(&bridge.id);
        }
    }
}

fn close_relay_hands(host: &std::sync::Weak<Host>, identity: &str, epoch: u64) {
    let Some(host) = host.upgrade() else { return };
    let drops = host
        .async_instances
        .relay()
        .lock()
        .expect("relay lock poisoned")
        .release_holder(identity, epoch);
    for (maker, epoch, handle) in drops {
        host.async_instances.post_drop_object(&maker, epoch, handle);
    }
}

async fn call_one(
    accessor: &wasmtime::component::Accessor<super::Ctx>,
    instance: Instance,
    function: Function,
    params: Vec<Val>,
    frame: CallFrame,
    frames: FrameTracker,
    commit: Commit,
) -> Result<AsyncReturn, (CallError, bool)> {
    let mut results = vec![Val::Bool(false); function.ty.results().len()];
    let func = accessor
        .with(|mut store| -> Result<_, CallError> {
            // A finished group may have queued retirement before this call.
            retire_ready(&mut store, &frames);
            let (_, interface) = instance
                .get_export(&mut store, None, &function.interface)
                .ok_or_else(|| CallError::internal("compiled interface disappeared"))?;
            let (_, export) = instance
                .get_export(&mut store, Some(&interface), &function.name)
                .ok_or_else(|| CallError::internal("compiled function disappeared"))?;
            instance
                .get_func(&mut store, export)
                .ok_or_else(|| CallError::internal("compiled export is not a function"))
        })
        .map_err(|error| (error, false))?;
    let call = accessor
        .with(|mut store| func.start_call_concurrent(&mut store, &params, &mut results))
        .map_err(|e| {
            let stderr = accessor.with(|mut store| store.data_mut().stderr.clone());
            let error = limits::classify(e, &stderr);
            let trap = error.code == CallCode::Trap;
            (error, trap)
        })?;
    let group = call.group();
    let refusal = Arc::clone(&frame.refusal);
    let cancel = Arc::clone(&frame.cancel);
    let id = accessor.with(|mut store| {
        let mut book = frames.book.lock().expect("frame book lock poisoned");
        let id = book.next;
        book.next = book.next.checked_add(1).expect("frame call id overflow");
        book.active.insert(id);
        let previous_owner = book.owners.insert(group, id);
        if let Some(previous) = store.data_mut().groups.insert(group, frame)
            && let Some(previous_owner) = previous_owner.filter(|owner| book.active.contains(owner))
        {
            book.parked.insert(previous_owner, previous);
        }
        id
    });
    let _active_call = ActiveCall::new(id, frames.clone());
    let outcome = tokio::select! {
        biased;
        error = refusal.wait() => {
            accessor.with(|mut store| {
                with_call_frame(&mut store, &frames, group, id, super::call::abort_refused_frame);
            });
            return Err((error, false));
        },
        outcome = func.finish_call_concurrent(accessor, call) => outcome,
        () = cancel.cancelled() => {
            accessor.with(|mut store| {
                with_call_frame(&mut store, &frames, group, id, super::call::abort_refused_frame);
            });
            return Err((CallError::new(CallCode::Cancelled, "caller cancelled the call"), false));
        },
    };
    if let Some(error) = refusal.current() {
        accessor.with(|mut store| {
            with_call_frame(
                &mut store,
                &frames,
                group,
                id,
                super::call::abort_refused_frame,
            );
        });
        return Err((error, false));
    }
    if let Err(error) = outcome {
        let stderr = accessor.with(|mut store| store.data_mut().stderr.clone());
        let error = limits::classify(error, &stderr);
        let trap = error.code == CallCode::Trap;
        return Err((error, trap));
    }
    if function.subscription && matches!(results.first(), Some(Val::Result(Err(_)))) {
        accessor.with(|mut store| {
            with_call_frame(
                &mut store,
                &frames,
                group,
                id,
                super::call::abort_refused_frame,
            );
        });
        let code = match results.first() {
            Some(Val::Result(Err(Some(value)))) => match value.as_ref() {
                Val::Enum(code) => code.as_str(),
                _ => "internal",
            },
            _ => "internal",
        };
        let call_code = super::linker::refusal_code(code).unwrap_or(CallCode::Internal);
        return Err((
            CallError::new(call_code, format!("subscription returned {code}")),
            false,
        ));
    }
    // The value remains in the actor until the commit succeeds. If the guest
    // group still exists, its frame stays in Ctx.groups for later state.commit
    // and cancellation. A finished group's slot may be reused before this
    // commit; the old call's frame is then parked under its host call ID.
    let timer_requested = accessor
        .with(|mut store| {
            with_call_frame(&mut store, &frames, group, id, |frame| {
                frame._inbound = None;
                let timer_requested = frame.timer_requested;
                commit(frame)?;
                Ok::<_, CallError>(timer_requested)
            })
            .ok_or_else(|| CallError::new(CallCode::Internal, "call frame ended before commit"))?
        })
        .map_err(|error| (error, false))?;
    Ok(AsyncReturn {
        values: results,
        timer_requested,
    })
}

fn attach_stream(
    store: &mut wasmtime::component::Access<'_, super::Ctx>,
    value: Val,
) -> wasmtime::Result<ByteStream> {
    let Val::Stream(any) = value else {
        return Err(wasmtime::Error::msg("result is not a stream"));
    };
    let (sender, receiver) = tokio::sync::mpsc::channel(1);
    if let Ok(reader) = any.clone().try_into_stream_reader::<Vec<u8>>() {
        reader.pipe(store, ByteSink::<Vec<u8>>::new(sender))?;
    } else {
        let reader = any.try_into_stream_reader::<u8>()?;
        reader.pipe(store, ByteSink::<u8>::new(sender))?;
    }
    Ok(ByteStream { receiver })
}

fn attach_future(
    store: &mut wasmtime::component::Access<'_, super::Ctx>,
    value: Val,
) -> wasmtime::Result<ByteFuture> {
    let Val::Future(any) = value else {
        return Err(wasmtime::Error::msg("result is not a future"));
    };
    let reader = any.try_into_future_reader::<Vec<u8>>()?;
    let (sender, receiver) = tokio::sync::oneshot::channel();
    reader.pipe(store, ByteFutureSink(Some(sender)))?;
    Ok(ByteFuture { receiver })
}

fn attach_workflow_future(
    store: &mut wasmtime::component::Access<'_, super::Ctx>,
    value: Val,
) -> wasmtime::Result<WorkflowFuture> {
    let Val::Future(any) = value else {
        return Err(wasmtime::Error::msg("workflow result is not a future"));
    };
    let reader = any
        .try_into_future_reader::<WorkflowAnswer>()
        .map_err(|error| error.context("workflow future: attach reader"))?;
    let (sender, receiver) = tokio::sync::oneshot::channel();
    reader
        .pipe(store, WorkflowFutureSink(Some(sender)))
        .map_err(|error| error.context("workflow future: attach pipe"))?;
    Ok(WorkflowFuture { receiver })
}

struct WorkflowFutureSink(Option<tokio::sync::oneshot::Sender<WorkflowAnswer>>);
impl FutureConsumer<super::Ctx> for WorkflowFutureSink {
    type Item = WorkflowAnswer;

    fn poll_consume(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
        mut store: wasmtime::StoreContextMut<'_, super::Ctx>,
        mut source: Source<'_, WorkflowAnswer>,
        finish: bool,
    ) -> Poll<wasmtime::Result<()>> {
        let this = self.get_mut();
        // A dropped workflow wait does not cancel the journaled run. Keep the
        // source attached until it yields: returning Ready before reading an
        // item detaches an open guest future and wedges a later rejoin.
        if finish {
            this.0.take();
            return Poll::Ready(Ok(()));
        }
        let mut item = None;
        source.read(&mut store, &mut item)?;
        if let Some(value) = item {
            if let Some(sender) = this.0.take() {
                let _ = sender.send(value);
            }
            return Poll::Ready(Ok(()));
        }
        Poll::Pending
    }
}

struct ByteFutureSink(Option<tokio::sync::oneshot::Sender<Vec<u8>>>);
impl FutureConsumer<super::Ctx> for ByteFutureSink {
    type Item = Vec<u8>;

    fn poll_consume(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
        mut store: wasmtime::StoreContextMut<'_, super::Ctx>,
        mut source: Source<'_, Vec<u8>>,
        _: bool,
    ) -> Poll<wasmtime::Result<()>> {
        // FutureReader::pipe consumes the reader, so the public `close` API is
        // no longer available. Leave the source unread after page closure:
        // Wasmtime's future-to-stream adapter then returns Cancelled to the
        // producer instead of acknowledging a value nobody can receive.
        let this = self.get_mut();
        if this.0.as_ref().is_none_or(|sender| sender.is_closed()) {
            this.0.take();
            return Poll::Ready(Ok(()));
        }
        let mut item = None;
        source.read(&mut store, &mut item)?;
        if let (Some(value), Some(sender)) = (item, this.0.take()) {
            let _ = sender.send(value);
        }
        Poll::Ready(Ok(()))
    }
}

trait ByteItems: wasmtime::component::Lift + Send + Sync + Unpin + 'static {
    const CAPACITY: usize;
    fn into_bytes(items: Vec<Self>) -> Vec<u8>;
}
impl ByteItems for Vec<u8> {
    const CAPACITY: usize = 1;
    fn into_bytes(items: Vec<Self>) -> Vec<u8> {
        items.into_iter().next().expect("one list item was read")
    }
}
impl ByteItems for u8 {
    const CAPACITY: usize = 64 << 10;
    fn into_bytes(items: Vec<Self>) -> Vec<u8> {
        items
    }
}

type Reservation = Pin<
    Box<
        dyn Future<
                Output = Result<
                    tokio::sync::mpsc::OwnedPermit<Vec<u8>>,
                    tokio::sync::mpsc::error::SendError<()>,
                >,
            > + Send,
    >,
>;

struct ByteSink<T> {
    sender: tokio::sync::mpsc::Sender<Vec<u8>>,
    reservation: Option<Reservation>,
    _item: std::marker::PhantomData<T>,
}
impl<T> ByteSink<T> {
    fn new(sender: tokio::sync::mpsc::Sender<Vec<u8>>) -> Self {
        Self {
            sender,
            reservation: None,
            _item: std::marker::PhantomData,
        }
    }
}

impl<T: ByteItems> StreamConsumer<super::Ctx> for ByteSink<T> {
    type Item = T;

    fn poll_consume(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        mut store: wasmtime::StoreContextMut<'_, super::Ctx>,
        mut source: Source<'_, T>,
        finish: bool,
    ) -> Poll<wasmtime::Result<StreamResult>> {
        let this = self.get_mut();
        if this.sender.is_closed() {
            return Poll::Ready(Ok(StreamResult::Dropped));
        }
        if finish {
            return Poll::Ready(Ok(StreamResult::Cancelled));
        }
        let reserve = this
            .reservation
            .get_or_insert_with(|| Box::pin(this.sender.clone().reserve_owned()));
        let permit = match reserve.as_mut().poll(cx) {
            Poll::Ready(Ok(permit)) => permit,
            Poll::Ready(Err(_)) => return Poll::Ready(Ok(StreamResult::Dropped)),
            Poll::Pending => return Poll::Pending,
        };
        this.reservation = None;
        let mut items = Vec::with_capacity(T::CAPACITY);
        source.read(&mut store, &mut items)?;
        if items.is_empty() {
            // The producer has no item in this poll. Capacity is available for
            // its next write; dropping the permit frees the reservation.
            return Poll::Ready(Ok(StreamResult::Completed));
        }
        permit.send(T::into_bytes(items));
        Poll::Ready(Ok(StreamResult::Completed))
    }
}

#[cfg(test)]
mod frame_tests {
    use super::*;

    fn fake_actor(
        body: impl FnOnce(tokio::sync::mpsc::UnboundedReceiver<Command>) + Send + 'static,
    ) -> Actor {
        let (sender, commands) = tokio::sync::mpsc::unbounded_channel();
        Actor {
            sender,
            interrupt: Arc::new(CallInterrupt::new()),
            thread: std::thread::spawn(move || body(commands)),
        }
    }

    #[test]
    fn host_drop_on_an_actor_blocking_thread_does_not_hang() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), crate::Mode::Preview, crate::Limits::default()).unwrap();
        let (give, take) = std::sync::mpsc::channel::<Arc<Host>>();
        let (finished, done) = std::sync::mpsc::channel();
        let actor = fake_actor(move |mut commands| {
            let runtime = actor_runtime().unwrap();
            runtime.block_on(async move {
                // Match linker's imports: the last host handle can live on
                // this actor runtime's blocking pool.
                let _work = tokio::task::spawn_blocking(move || drop(take.recv().unwrap()));
                while let Some(command) = commands.recv().await {
                    if matches!(command, Command::Stop) {
                        break;
                    }
                }
            });
            drop(runtime);
            let _ = finished.send(());
        });
        host.async_instances
            .actors
            .lock()
            .unwrap()
            .insert("local/a".into(), actor);
        give.send(host).unwrap();
        done.recv_timeout(std::time::Duration::from_secs(10))
            .expect(
                "host drop on the actor's blocking thread deadlocked with the actor's runtime drop",
            );
    }

    #[test]
    fn actor_runtime_marks_its_blocking_pool() {
        let runtime = actor_runtime().unwrap();
        assert!(runtime.block_on(async {
            tokio::task::spawn_blocking(on_actor_runtime_thread)
                .await
                .unwrap()
        }));
    }

    #[test]
    fn actor_stop_on_an_actor_runtime_only_signals() {
        let (stopped, stop_received) = std::sync::mpsc::channel();
        let (release, proceed) = std::sync::mpsc::channel();
        let (ended, finished) = std::sync::mpsc::channel();
        let actor = fake_actor(move |mut commands| {
            while let Some(command) = commands.blocking_recv() {
                if matches!(command, Command::Stop) {
                    stopped.send(()).unwrap();
                    proceed.recv().unwrap();
                    break;
                }
            }
            ended.send(()).unwrap();
        });
        let runtime = actor_runtime().unwrap();
        runtime.block_on(async {
            tokio::task::spawn_blocking(move || actor.stop())
                .await
                .unwrap();
        });
        stop_received
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        release.send(()).unwrap();
        finished
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
    }

    #[test]
    fn host_drop_waits_for_each_actor_thread_to_end() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), crate::Mode::Preview, crate::Limits::default()).unwrap();
        let ended = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = Arc::clone(&ended);
        let actor = fake_actor(move |mut commands| {
            while let Some(command) = commands.blocking_recv() {
                if matches!(command, Command::Stop) {
                    break;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
            flag.store(true, std::sync::atomic::Ordering::SeqCst);
        });
        host.async_instances
            .actors
            .lock()
            .unwrap()
            .insert("local/a".into(), actor);
        drop(host);
        assert!(
            ended.load(std::sync::atomic::Ordering::SeqCst),
            "host drop returned before its actor ended"
        );
    }

    #[test]
    fn finished_group_keeps_frame_until_return_commit() {
        let mut groups = HashMap::from([(1u64, ())]);
        let mut owners = HashMap::from([(1u64, 10u64)]);
        let active = HashSet::from([10u64]);
        let mut finished = vec![(1u64, 10u64)];
        retire_finished(&mut groups, &mut finished, &mut owners, &active);
        assert!(
            groups.contains_key(&1),
            "return commit still needs the frame"
        );
        assert_eq!(finished, [(1, 10)]);
        retire_finished(&mut groups, &mut finished, &mut owners, &HashSet::new());
        assert!(!groups.contains_key(&1));
        assert!(finished.is_empty());
    }

    #[test]
    fn finished_old_owner_cannot_retire_reused_group_slot() {
        let mut groups = HashMap::from([(1u64, "new frame")]);
        let mut owners = HashMap::from([(1u64, 20u64)]);
        let mut finished = vec![(1u64, 10u64)];
        retire_finished(&mut groups, &mut finished, &mut owners, &HashSet::new());
        assert_eq!(groups.get(&1), Some(&"new frame"));
        assert_eq!(owners.get(&1), Some(&20));
        assert!(finished.is_empty());
    }

    #[test]
    fn completed_call_wakes_actor_to_retire_finished_frame_without_next_call() {
        let (retire, mut receiver) = tokio::sync::mpsc::unbounded_channel();
        let frames = FrameTracker {
            book: Arc::new(Mutex::new(FrameBook {
                active: HashSet::from([10]),
                ..FrameBook::default()
            })),
            retire,
        };
        drop(ActiveCall::new(10, frames.clone()));
        assert_eq!(receiver.try_recv(), Ok(()));
        let book = frames.book.lock().unwrap();
        assert!(!book.active.contains(&10));
        assert!(book.finished.is_empty());
    }

    #[test]
    fn store_fault_preserves_import_refusal_for_pending_call() {
        let cancel = Arc::new(CallInterrupt::new());
        let refusal = super::super::Refusal::new(cancel);
        let (reply, _receiver) = tokio::sync::oneshot::channel::<Result<AsyncReturn, CallError>>();
        let pending = PendingReply { reply, refusal };
        let trap = CallError::new(CallCode::Trap, "guest trapped");
        assert_eq!(pending.fault(&trap).code, CallCode::Trap);
        pending
            .refusal
            .reject(CallError::new(CallCode::NotGranted, "env grant withdrawn"));
        assert_eq!(pending.fault(&trap).code, CallCode::NotGranted);
    }
}
