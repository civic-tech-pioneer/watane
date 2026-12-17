//! Optional workflow journal and replay engine (TECHNICAL 6.2; S434 4.1-4.3).

use ed25519_compact::sha512::Hash;
use futures::channel::oneshot;
use futures::future::{Either, LocalBoxFuture, select};
use futures::pin_mut;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Failure {
    UnknownWorkflow,
    BadInput(String),
    IdReused,
    NotYours,
    Failed(String),
    Cancelled,
    #[doc(hidden)]
    Conflict,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Status {
    Running(u32),
    WaitingForOwner,
    Done,
    Failed(String),
    Cancelled,
}

/// A commit persists state writes and timer changes in one host transaction.
pub trait Backend {
    fn get(&self, key: &str) -> Result<Option<Vec<u8>>, Failure>;
    fn put(&self, key: &str, value: &[u8]) -> Result<(), Failure>;
    fn delete(&self, key: &str) -> Result<(), Failure>;
    fn commit(&self) -> Result<(), Failure>;
    fn after(&self, id: &str, delay: Duration) -> Result<(), Failure>;
    fn cancel_timer(&self, id: &str) -> Result<(), Failure>;
    /// Only a timer firing can reveal the resolved origin.
    fn firing_origin(&self) -> Result<Option<String>, Failure>;
    /// Milliseconds since the Unix epoch, from the guest's WASI system clock.
    fn now_millis(&self) -> Result<u64, Failure>;
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Head {
    workflow: String,
    version: String,
    owner: String,
    origin: Option<String>,
    id: String,
    input: Vec<u8>,
    status: Status,
    steps: u32,
    attempts: u32,
    #[serde(default)]
    next_check: u64,
    result: Option<Result<Vec<u8>, Failure>>,
}
#[derive(Serialize, Deserialize)]
struct Step {
    name: String,
    result: Result<serde_json::Value, Failure>,
}

/// Length prefixes make tuple fields unambiguous; SHA-512 is already on the allowlist.
pub fn run_key(workflow: &str, owner: &str, id: &str) -> String {
    let mut hash = Hash::new();
    for part in [workflow, owner, id] {
        hash.update((part.len() as u64).to_be_bytes());
        hash.update(part.as_bytes());
    }
    hash.finalize()[..16]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
fn head_key(d: &str) -> String {
    format!("wf/{d}/head")
}
fn step_key(d: &str, n: u32) -> String {
    format!("wf/{d}/step/{n}")
}
fn timer_key(d: &str) -> String {
    format!("wf:{d}")
}
fn encode<T: Serialize>(value: &T) -> Result<Vec<u8>, Failure> {
    serde_json::to_vec(value).map_err(|e| Failure::Failed(format!("journal: {e}")))
}
fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, Failure> {
    serde_json::from_slice(bytes).map_err(|e| Failure::Failed(format!("journal: {e}")))
}
fn read_head(io: &dyn Backend, d: &str) -> Result<Option<Head>, Failure> {
    io.get(&head_key(d))?.as_deref().map(decode).transpose()
}
fn write_head(io: &dyn Backend, d: &str, head: &Head) -> Result<(), Failure> {
    io.put(&head_key(d), &encode(head)?)
}

/// Code between steps runs again on replay; completed steps return their journaled result.
pub struct Workflow {
    io: Rc<dyn Backend>,
    key: String,
    cursor: Rc<Cell<u32>>,
    version: String,
    recovery: Duration,
    sleepers: Arc<Mutex<BTreeMap<String, oneshot::Sender<()>>>>,
    cancels: Arc<Mutex<BTreeMap<String, oneshot::Sender<()>>>>,
}
impl std::fmt::Debug for Workflow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Workflow")
            .field("cursor", &self.cursor.get())
            .field("version", &self.version)
            .finish_non_exhaustive()
    }
}
impl Workflow {
    fn commit_step(
        &self,
        n: u32,
        name: &str,
        recorded: Result<serde_json::Value, Failure>,
        delay: Duration,
    ) -> Result<(), Failure> {
        let bytes = encode(&Step {
            name: name.into(),
            result: recorded,
        })?;
        for _ in 0..10 {
            let mut head = read_head(self.io.as_ref(), &self.key)?.ok_or(Failure::Cancelled)?;
            if head.status == Status::Cancelled {
                return Err(Failure::Cancelled);
            }
            if head.version != self.version {
                return Err(Failure::Failed("version".into()));
            }
            if head.steps != n {
                return Err(Failure::Failed(format!("replay diverged at step {n}")));
            }
            self.io.put(&step_key(&self.key, n), &bytes)?;
            head.steps += 1;
            head.attempts = 0;
            head.status = Status::Running(head.steps);
            write_head(self.io.as_ref(), &self.key, &head)?;
            self.io.after(&timer_key(&self.key), delay)?;
            match self.io.commit() {
                Ok(()) => return Ok(()),
                Err(Failure::Conflict) => continue,
                Err(error) => return Err(error),
            }
        }
        Err(Failure::Conflict)
    }
    fn arm_timer(&self, delay: Duration) -> Result<(), Failure> {
        for _ in 0..10 {
            self.io.after(&timer_key(&self.key), delay)?;
            match self.io.commit() {
                Ok(()) => return Ok(()),
                Err(Failure::Conflict) => continue,
                Err(error) => return Err(error),
            }
        }
        Err(Failure::Conflict)
    }
    pub async fn step<T, F, Fut>(&mut self, name: &str, f: F) -> Result<T, Failure>
    where
        T: Serialize + DeserializeOwned,
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<T, Failure>>,
    {
        let n = self.cursor.get();
        self.cursor.set(
            n.checked_add(1)
                .ok_or_else(|| Failure::Failed("too many steps".into()))?,
        );
        let head = read_head(self.io.as_ref(), &self.key)?.ok_or(Failure::Cancelled)?;
        if head.version != self.version {
            return Err(Failure::Failed("version".into()));
        }
        if head.status == Status::Cancelled {
            return Err(Failure::Cancelled);
        }
        if n < head.steps {
            let step: Step = decode(
                &self
                    .io
                    .get(&step_key(&self.key, n))?
                    .ok_or_else(|| Failure::Failed("journal step missing".into()))?,
            )?;
            if step.name != name {
                return Err(Failure::Failed(format!("replay diverged at step {n}")));
            }
            return step.result.and_then(|v| {
                serde_json::from_value(v).map_err(|e| Failure::Failed(format!("journal: {e}")))
            });
        }
        if n > head.steps {
            return Err(Failure::Failed(format!("replay diverged at step {n}")));
        }
        let (send_cancel, wait_cancel) = oneshot::channel();
        self.cancels
            .lock()
            .expect("durable map poisoned")
            .insert(self.key.clone(), send_cancel);
        let work = f();
        pin_mut!(work, wait_cancel);
        let result = match select(work, wait_cancel).await {
            Either::Left((result, _)) => result,
            Either::Right(_) => Err(Failure::Cancelled),
        };
        self.cancels
            .lock()
            .expect("durable map poisoned")
            .remove(&self.key);
        if read_head(self.io.as_ref(), &self.key)?.is_none_or(|h| h.status == Status::Cancelled) {
            return Err(Failure::Cancelled);
        }
        let recorded = result.as_ref().map_err(Clone::clone).and_then(|v| {
            serde_json::to_value(v).map_err(|e| Failure::Failed(format!("step: {e}")))
        });
        self.commit_step(n, name, recorded, self.recovery)?;
        result
    }

    /// Journals the sleep boundary and its wake timer; replay skips it after completion.
    pub async fn sleep(&mut self, name: &str, delay: Duration) -> Result<(), Failure> {
        let n = self.cursor.get();
        self.cursor.set(
            n.checked_add(1)
                .ok_or_else(|| Failure::Failed("too many steps".into()))?,
        );
        let head = read_head(self.io.as_ref(), &self.key)?.ok_or(Failure::Cancelled)?;
        if head.version != self.version {
            return Err(Failure::Failed("version".into()));
        }
        if head.status == Status::Cancelled {
            return Err(Failure::Cancelled);
        }
        if n < head.steps {
            let step: Step = decode(
                &self
                    .io
                    .get(&step_key(&self.key, n))?
                    .ok_or_else(|| Failure::Failed("journal step missing".into()))?,
            )?;
            if step.name != name {
                return Err(Failure::Failed(format!("replay diverged at step {n}")));
            }
            let wake = step
                .result?
                .as_u64()
                .ok_or_else(|| Failure::Failed("journal wake missing".into()))?;
            let now = self.io.now_millis()?;
            if now >= wake {
                return Ok(());
            }
            let (send, wait) = oneshot::channel();
            self.sleepers
                .lock()
                .expect("durable map poisoned")
                .insert(self.key.clone(), send);
            self.arm_timer(Duration::from_millis(wake - now))?;
            wait.await.map_err(|_| Failure::Cancelled)?;
            return if read_head(self.io.as_ref(), &self.key)?
                .is_none_or(|h| h.status == Status::Cancelled)
            {
                Err(Failure::Cancelled)
            } else {
                Ok(())
            };
        }
        if n > head.steps {
            return Err(Failure::Failed(format!("replay diverged at step {n}")));
        }
        let (wake, wait) = oneshot::channel();
        self.sleepers
            .lock()
            .expect("durable map poisoned")
            .insert(self.key.clone(), wake);
        let millis = u64::try_from(delay.as_millis())
            .map_err(|_| Failure::Failed("delay too large".into()))?;
        let wake = self
            .io
            .now_millis()?
            .checked_add(millis)
            .ok_or_else(|| Failure::Failed("wake too late".into()))?;
        self.commit_step(n, name, Ok(serde_json::Value::from(wake)), delay)?;
        wait.await.map_err(|_| Failure::Cancelled)?;
        if read_head(self.io.as_ref(), &self.key)?.is_none_or(|h| h.status == Status::Cancelled) {
            Err(Failure::Cancelled)
        } else {
            Ok(())
        }
    }
}

type Handler = Rc<dyn Fn(Workflow, Vec<u8>) -> LocalBoxFuture<'static, Result<Vec<u8>, Failure>>>;
struct Registration {
    version: String,
    handler: Handler,
    retention: Option<Duration>,
    recovery: Duration,
    attempts: u32,
}
#[derive(Default)]
pub struct Registry {
    entries: BTreeMap<(String, String), Registration>,
    current: BTreeMap<String, String>,
}
impl std::fmt::Debug for Registry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Registry")
            .field("names", &self.current.keys().collect::<Vec<_>>())
            .finish()
    }
}
impl Registry {
    fn current(&self, name: &str) -> Option<&Registration> {
        let version = self.current.get(name)?;
        self.entries.get(&(name.into(), version.clone()))
    }
    fn version(&self, name: &str, version: &str) -> Option<&Registration> {
        self.entries.get(&(name.into(), version.into()))
    }
}

pub fn register<'a, I, O, F, Fut>(
    registry: &'a mut Registry,
    name: &str,
    version: &str,
    handler: F,
) -> Options<'a>
where
    I: DeserializeOwned + 'static,
    O: Serialize + 'static,
    F: Fn(Workflow, I) -> Fut + 'static,
    Fut: Future<Output = Result<O, Failure>> + 'static,
{
    let handler = Rc::new(handler);
    let wrapped: Handler = Rc::new(move |wf, input| {
        let parsed: Result<I, _> = serde_json::from_slice(&input);
        let handler = Rc::clone(&handler);
        Box::pin(async move {
            let input = parsed.map_err(|e| Failure::BadInput(e.to_string()))?;
            encode(&handler(wf, input).await?)
        })
    });
    let key = (name.to_owned(), version.to_owned());
    registry.current.insert(name.into(), version.into());
    registry.entries.insert(
        key.clone(),
        Registration {
            version: version.into(),
            handler: wrapped,
            retention: None,
            recovery: Duration::from_secs(60),
            attempts: 10,
        },
    );
    Options {
        entry: registry.entries.get_mut(&key).expect("registered"),
    }
}
pub struct Options<'a> {
    entry: &'a mut Registration,
}
impl std::fmt::Debug for Options<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Options")
            .field("version", &self.entry.version)
            .finish()
    }
}
impl Options<'_> {
    pub fn forget_after(&mut self, d: Duration) -> &mut Self {
        self.entry.retention = Some(d);
        self
    }
    pub fn recover_after(&mut self, d: Duration) -> &mut Self {
        self.entry.recovery = d;
        self
    }
    pub fn max_attempts(&mut self, n: u32) -> &mut Self {
        self.entry.attempts = n;
        self
    }
}

type RunResult = Result<Vec<u8>, Failure>;
pub type RunWait = oneshot::Receiver<RunResult>;
enum Check {
    Join(String, oneshot::Sender<Result<(), Failure>>),
    Cancel(String, oneshot::Sender<Result<(), Failure>>),
}
/// Memory-only run and caller tables shared by all exports of one guest instance.
#[derive(Clone, Default)]
pub struct Shared {
    active: Arc<Mutex<BTreeMap<String, ()>>>,
    waiters: Arc<Mutex<BTreeMap<String, Vec<oneshot::Sender<RunResult>>>>>,
    checks: Arc<Mutex<BTreeMap<String, Check>>>,
    sleepers: Arc<Mutex<BTreeMap<String, oneshot::Sender<()>>>>,
    cancels: Arc<Mutex<BTreeMap<String, oneshot::Sender<()>>>>,
}
impl std::fmt::Debug for Shared {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Shared").finish_non_exhaustive()
    }
}
fn take_shared<T>(map: &Mutex<BTreeMap<String, T>>, key: &str) -> Option<T> {
    map.lock().expect("durable map poisoned").remove(key)
}
fn has_shared<T>(map: &Mutex<BTreeMap<String, T>>, key: &str) -> bool {
    map.lock().expect("durable map poisoned").contains_key(key)
}
pub struct Durable {
    io: Rc<dyn Backend>,
    registry: Registry,
    active: Arc<Mutex<BTreeMap<String, ()>>>,
    waiters: Arc<Mutex<BTreeMap<String, Vec<oneshot::Sender<RunResult>>>>>,
    checks: Arc<Mutex<BTreeMap<String, Check>>>,
    sleepers: Arc<Mutex<BTreeMap<String, oneshot::Sender<()>>>>,
    cancels: Arc<Mutex<BTreeMap<String, oneshot::Sender<()>>>>,
}
/// A dropped guest task must not leave the run marked active until its next
/// recovery firing. In particular, a trapped call can drop `run` mid-step.
#[derive(Debug)]
struct ActiveRun {
    active: Arc<Mutex<BTreeMap<String, ()>>>,
    key: String,
}
impl Drop for ActiveRun {
    fn drop(&mut self) {
        self.active
            .lock()
            .expect("durable map poisoned")
            .remove(&self.key);
    }
}
impl std::fmt::Debug for Durable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Durable")
            .field("registry", &self.registry)
            .finish_non_exhaustive()
    }
}
impl Durable {
    pub fn new(io: Rc<dyn Backend>, registry: Registry) -> Self {
        Self::new_with_shared(io, registry, &Shared::default())
    }
    pub fn new_with_shared(io: Rc<dyn Backend>, registry: Registry, shared: &Shared) -> Self {
        Self {
            io,
            registry,
            active: Arc::clone(&shared.active),
            waiters: Arc::clone(&shared.waiters),
            checks: Arc::clone(&shared.checks),
            sleepers: Arc::clone(&shared.sleepers),
            cancels: Arc::clone(&shared.cancels),
        }
    }
    /// Commits the head and first timer before returning. Reuse with changed input fails.
    pub async fn start(
        &self,
        workflow: &str,
        id: &str,
        input: &[u8],
        owner: &str,
    ) -> Result<RunWait, Failure> {
        let reg = self
            .registry
            .current(workflow)
            .ok_or(Failure::UnknownWorkflow)?;
        let key = run_key(workflow, owner, id);
        for _ in 0..10 {
            if let Some(head) = read_head(self.io.as_ref(), &key)? {
                if head.input != input {
                    return Err(Failure::IdReused);
                }
                // In a timer firing (or a Harness with a firing-origin fake),
                // the resolved origin is already available. A finished run
                // can answer from its journal without scheduling a check.
                if let Some(result) = head.result {
                    // This failure has no captured origin to authorize against. It
                    // contains no workflow output, and a late join must finish too.
                    let ambiguous = head.origin.is_none();
                    let origin = if ambiguous {
                        None
                    } else {
                        self.io.firing_origin()?
                    };
                    if ambiguous || origin.is_some() {
                        if !ambiguous && head.origin.as_deref() != origin.as_deref() {
                            return Err(Failure::NotYours);
                        }
                        let (send, recv) = oneshot::channel();
                        let _ = send.send(result);
                        return Ok(recv);
                    }
                }
                let (send_check, recv_check) = oneshot::channel();
                self.arm_check(&key, Check::Join(key.clone(), send_check))?;
                recv_check.await.map_err(|_| Failure::Cancelled)??;
                let (send, recv) = oneshot::channel();
                if let Some(result) = read_head(self.io.as_ref(), &key)?.and_then(|h| h.result) {
                    let _ = send.send(result);
                } else {
                    self.waiters
                        .lock()
                        .expect("durable map poisoned")
                        .entry(key)
                        .or_default()
                        .push(send);
                }
                return Ok(recv);
            }
            write_head(
                self.io.as_ref(),
                &key,
                &Head {
                    workflow: workflow.into(),
                    version: reg.version.clone(),
                    owner: owner.into(),
                    origin: None,
                    id: id.into(),
                    input: input.into(),
                    status: Status::Running(0),
                    steps: 0,
                    attempts: 0,
                    next_check: 0,
                    result: None,
                },
            )?;
            self.io.after(&timer_key(&key), Duration::ZERO)?;
            match self.io.commit() {
                Ok(()) => {
                    let (send, recv) = oneshot::channel();
                    self.waiters
                        .lock()
                        .expect("durable map poisoned")
                        .entry(key)
                        .or_default()
                        .push(send);
                    return Ok(recv);
                }
                Err(Failure::Conflict) => continue,
                Err(error) => return Err(error),
            }
        }
        Err(Failure::Conflict)
    }
    pub fn status(&self, workflow: &str, id: &str, owner: &str) -> Result<Option<Status>, Failure> {
        Ok(read_head(self.io.as_ref(), &run_key(workflow, owner, id))?.map(|h| h.status))
    }
    pub async fn cancel(&self, workflow: &str, id: &str, owner: &str) -> Result<(), Failure> {
        let key = run_key(workflow, owner, id);
        read_head(self.io.as_ref(), &key)?.ok_or(Failure::UnknownWorkflow)?;
        let (send, recv) = oneshot::channel();
        self.arm_check(&key, Check::Cancel(key.clone(), send))?;
        recv.await.map_err(|_| Failure::Cancelled)?
    }
    fn arm_check(&self, key: &str, mut check: Check) -> Result<(), Failure> {
        for _ in 0..10 {
            let mut head = read_head(self.io.as_ref(), key)?.ok_or(Failure::UnknownWorkflow)?;
            head.next_check = head
                .next_check
                .checked_add(1)
                .ok_or_else(|| Failure::Failed("check counter exhausted".into()))?;
            let id = format!("wc:{key}:{:016x}", head.next_check);
            write_head(self.io.as_ref(), key, &head)?;
            self.io.after(&id, Duration::ZERO)?;
            // A due timer may fire as soon as commit publishes it.
            self.checks
                .lock()
                .expect("durable map poisoned")
                .insert(id.clone(), check);
            match self.io.commit() {
                Ok(()) => return Ok(()),
                Err(error) => {
                    check = self
                        .checks
                        .lock()
                        .expect("durable map poisoned")
                        .remove(&id)
                        .ok_or_else(|| Failure::Failed("check timer fired before commit".into()))?;
                    if error != Failure::Conflict {
                        return Err(error);
                    }
                }
            }
        }
        Err(Failure::Conflict)
    }
    fn notify(&self, key: &str, result: RunResult) {
        for waiter in take_shared(&self.waiters, key).unwrap_or_default() {
            let _ = waiter.send(result.clone());
        }
    }
    fn commit_firing(&self, mut apply: impl FnMut() -> Result<(), Failure>) -> Result<(), Failure> {
        for _ in 0..10 {
            apply()?;
            match self.io.commit() {
                Ok(()) => return Ok(()),
                Err(Failure::Conflict) => continue,
                Err(error) => return Err(error),
            }
        }
        Err(Failure::Conflict)
    }
    fn fail_checks(&self, key: &str, failure: Failure) {
        let ids: Vec<_> = self
            .checks
            .lock()
            .expect("durable map poisoned")
            .iter()
            .filter_map(|(id, check)| {
                let check_key = match check {
                    Check::Join(k, _) | Check::Cancel(k, _) => k,
                };
                (check_key == key).then(|| id.clone())
            })
            .collect();
        for id in ids {
            if let Some(check) = take_shared(&self.checks, &id) {
                match check {
                    Check::Join(_, answer) | Check::Cancel(_, answer) => {
                        let _ = answer.send(Err(failure.clone()));
                    }
                }
            }
        }
    }
    /// Checks the origin from the timer, never from a caller argument.
    pub fn fired(&self, timer: &str, own_identity: &str) -> Result<Fire, Failure> {
        let pending_check = take_shared(&self.checks, timer);
        if let Some(check) = pending_check {
            let (key, answer, cancel) = match check {
                Check::Join(key, answer) => (key, answer, false),
                Check::Cancel(key, answer) => (key, answer, true),
            };
            let origin = match self.io.firing_origin()?.ok_or(Failure::NotYours) {
                Ok(origin) => origin,
                Err(error) => {
                    let _ = answer.send(Err(error.clone()));
                    return Err(error);
                }
            };
            let head = match read_head(self.io.as_ref(), &key)?.ok_or(Failure::UnknownWorkflow) {
                Ok(head) => head,
                Err(error) => {
                    let _ = answer.send(Err(error.clone()));
                    return Err(error);
                }
            };
            if head.result.is_some() {
                let result = if head.origin.is_none_or(|saved| saved == origin) {
                    Ok(())
                } else {
                    Err(Failure::NotYours)
                };
                let _ = answer.send(result);
                return Ok(Fire::Ended);
            }
            if head.origin.is_none() {
                self.checks.lock().expect("durable map poisoned").insert(
                    timer.to_owned(),
                    if cancel {
                        Check::Cancel(key, answer)
                    } else {
                        Check::Join(key, answer)
                    },
                );
                if let Err(error) =
                    self.commit_firing(|| self.io.after(timer, Duration::from_secs(1)))
                {
                    if let Some(check) = take_shared(&self.checks, timer) {
                        match check {
                            Check::Join(_, answer) | Check::Cancel(_, answer) => {
                                let _ = answer.send(Err(error.clone()));
                            }
                        }
                    }
                    return Err(error);
                }
                return Ok(Fire::Ended);
            }
            if head.origin.as_deref() != Some(&origin) {
                let _ = answer.send(Err(Failure::NotYours));
                return Ok(Fire::Ended);
            }
            if cancel {
                if let Err(error) = self.commit_firing(|| {
                    let mut head =
                        read_head(self.io.as_ref(), &key)?.ok_or(Failure::UnknownWorkflow)?;
                    head.status = Status::Cancelled;
                    head.result = Some(Err(Failure::Cancelled));
                    write_head(self.io.as_ref(), &key, &head)?;
                    self.io.cancel_timer(&timer_key(&key))
                }) {
                    let _ = answer.send(Err(error.clone()));
                    return Err(error);
                }
                self.notify(&key, Err(Failure::Cancelled));
                if let Some(wake) = take_shared(&self.sleepers, &key) {
                    let _ = wake.send(());
                }
                if let Some(cancel) = take_shared(&self.cancels, &key) {
                    let _ = cancel.send(());
                }
            } else if head.status == Status::WaitingForOwner {
                let resumed = self.commit_firing(|| {
                    let mut head =
                        read_head(self.io.as_ref(), &key)?.ok_or(Failure::UnknownWorkflow)?;
                    head.status = Status::Running(head.steps);
                    write_head(self.io.as_ref(), &key, &head)?;
                    self.io.after(&timer_key(&key), Duration::ZERO)
                });
                if let Err(error) = resumed {
                    let _ = answer.send(Err(error.clone()));
                    return Err(error);
                }
            } else if head.result.is_none() && !has_shared(&self.active, &key) {
                // A former instance may have left its active run's 60-second
                // recovery timer behind. This verified check is the first
                // wake after reopen, so make that run due now.
                if let Err(error) =
                    self.commit_firing(|| self.io.after(&timer_key(&key), Duration::ZERO))
                {
                    let _ = answer.send(Err(error.clone()));
                    return Err(error);
                }
            }
            let _ = answer.send(Ok(()));
            return Ok(Fire::Ended);
        }
        // Check timers belong to an instance's in-memory waiter map. A timer
        // left behind by a restart or a trapped call has no waiter to wake.
        if timer.starts_with("wc:") {
            return Ok(Fire::Ended);
        }
        let key = timer.strip_prefix("wf:").ok_or(Failure::UnknownWorkflow)?;
        let mut head = read_head(self.io.as_ref(), key)?.ok_or(Failure::UnknownWorkflow)?;
        if head.result.is_some() {
            if self
                .registry
                .version(&head.workflow, &head.version)
                .is_some_and(|r| r.retention.is_some())
            {
                self.commit_firing(|| {
                    for n in 0..head.steps {
                        self.io.delete(&step_key(key, n))?;
                    }
                    self.io.delete(&head_key(key))
                })?;
            }
            return Ok(Fire::Ended);
        }
        let origin = self.io.firing_origin()?.ok_or(Failure::NotYours)?;
        if head.origin.is_none() {
            // A direct page call owns its mod's origin. Every other caller
            // remains ambiguous with the host's missing-origin fallback.
            if origin == own_identity && head.owner != "page" {
                self.commit_firing(|| {
                    let mut head =
                        read_head(self.io.as_ref(), key)?.ok_or(Failure::UnknownWorkflow)?;
                    head.status = Status::Failed("origin ambiguous".into());
                    head.result = Some(Err(Failure::Failed("origin ambiguous".into())));
                    write_head(self.io.as_ref(), key, &head)?;
                    if let Some(retention) = self
                        .registry
                        .version(&head.workflow, &head.version)
                        .and_then(|registration| registration.retention)
                    {
                        self.io.after(&timer_key(key), retention)
                    } else {
                        self.io.cancel_timer(&timer_key(key))
                    }
                })?;
                let failure = Failure::Failed("origin ambiguous".into());
                self.notify(key, Err(failure.clone()));
                self.fail_checks(key, failure);
                return Ok(Fire::Ended);
            }
            self.commit_firing(|| {
                let mut head = read_head(self.io.as_ref(), key)?.ok_or(Failure::UnknownWorkflow)?;
                head.origin = Some(origin.clone());
                write_head(self.io.as_ref(), key, &head)?;
                self.io.after(&timer_key(key), Duration::from_secs(60))
            })?;
            head = read_head(self.io.as_ref(), key)?.ok_or(Failure::UnknownWorkflow)?;
        } else if head.origin.as_deref() != Some(&origin) {
            self.commit_firing(|| {
                let mut head = read_head(self.io.as_ref(), key)?.ok_or(Failure::UnknownWorkflow)?;
                head.status = Status::WaitingForOwner;
                write_head(self.io.as_ref(), key, &head)?;
                self.io.cancel_timer(&timer_key(key))
            })?;
            return Ok(Fire::WaitingForOwner);
        }
        if has_shared(&self.active, key) {
            if has_shared(&self.sleepers, key) {
                let recovery = self
                    .registry
                    .version(&head.workflow, &head.version)
                    .ok_or(Failure::UnknownWorkflow)?
                    .recovery;
                self.commit_firing(|| self.io.after(&timer_key(key), recovery))?;
                if let Some(wake) = take_shared(&self.sleepers, key) {
                    let _ = wake.send(());
                }
                return Ok(Fire::AlreadyRunning);
            }
            self.commit_firing(|| self.io.after(&timer_key(key), Duration::from_secs(60)))?;
            return Ok(Fire::AlreadyRunning);
        }
        let Some(reg) = self.registry.version(&head.workflow, &head.version) else {
            self.commit_firing(|| {
                let mut head = read_head(self.io.as_ref(), key)?.ok_or(Failure::UnknownWorkflow)?;
                head.status = Status::Failed("version".into());
                head.result = Some(Err(Failure::Failed("version".into())));
                write_head(self.io.as_ref(), key, &head)?;
                self.io.cancel_timer(&timer_key(key))
            })?;
            self.notify(key, Err(Failure::Failed("version".into())));
            return Ok(Fire::Ended);
        };
        let mut ended = false;
        self.commit_firing(|| {
            let mut head = read_head(self.io.as_ref(), key)?.ok_or(Failure::UnknownWorkflow)?;
            head.attempts += 1;
            ended = head.attempts >= reg.attempts;
            if ended {
                head.status = Status::Failed("recovery".into());
                head.result = Some(Err(Failure::Failed("recovery".into())));
            }
            write_head(self.io.as_ref(), key, &head)?;
            if ended {
                self.io.cancel_timer(&timer_key(key))
            } else {
                self.io.after(&timer_key(key), reg.recovery)
            }
        })?;
        if ended {
            self.notify(key, Err(Failure::Failed("recovery".into())));
            return Ok(Fire::Ended);
        }
        Ok(Fire::Run)
    }
    pub async fn run(&self, key: &str) -> Result<Vec<u8>, Failure> {
        let head = read_head(self.io.as_ref(), key)?.ok_or(Failure::UnknownWorkflow)?;
        let reg = self
            .registry
            .version(&head.workflow, &head.version)
            .ok_or(Failure::UnknownWorkflow)?;
        if head.origin.is_none() || head.status == Status::WaitingForOwner {
            return Err(Failure::NotYours);
        }
        if let Some(result) = head.result {
            return result;
        }
        let prior = self
            .active
            .lock()
            .expect("durable map poisoned")
            .insert(key.into(), ());
        debug_assert!(prior.is_none(), "one live Durable::run future per key");
        let active = ActiveRun {
            active: Arc::clone(&self.active),
            key: key.into(),
        };
        let cursor = Rc::new(Cell::new(0));
        let wf = Workflow {
            io: Rc::clone(&self.io),
            key: key.into(),
            cursor: Rc::clone(&cursor),
            version: reg.version.clone(),
            recovery: reg.recovery,
            sleepers: Arc::clone(&self.sleepers),
            cancels: Arc::clone(&self.cancels),
        };
        let mut result = (reg.handler)(wf, head.input).await;
        drop(active);
        let journal_steps = read_head(self.io.as_ref(), key)?
            .ok_or(Failure::Cancelled)?
            .steps;
        if cursor.get() < journal_steps {
            result = Err(Failure::Failed(format!(
                "replay diverged at step {}",
                cursor.get()
            )));
        }
        let mut committed = false;
        for _ in 0..10 {
            let mut head = read_head(self.io.as_ref(), key)?.ok_or(Failure::Cancelled)?;
            if head.status == Status::Cancelled {
                return Err(Failure::Cancelled);
            }
            head.status = match &result {
                Ok(_) => Status::Done,
                Err(Failure::Cancelled) => Status::Cancelled,
                Err(Failure::Failed(message) | Failure::BadInput(message)) => {
                    Status::Failed(message.clone())
                }
                Err(e) => Status::Failed(format!("{e:?}")),
            };
            head.result = Some(result.clone());
            write_head(self.io.as_ref(), key, &head)?;
            if let Some(d) = reg.retention {
                self.io.after(&timer_key(key), d)?;
            } else {
                self.io.cancel_timer(&timer_key(key))?;
            }
            match self.io.commit() {
                Ok(()) => {
                    committed = true;
                    break;
                }
                Err(Failure::Conflict) => continue,
                Err(error) => return Err(error),
            }
        }
        if !committed {
            return Err(Failure::Conflict);
        }
        self.notify(key, result.clone());
        result
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Fire {
    Run,
    AlreadyRunning,
    WaitingForOwner,
    Ended,
}

/// Bind the workflow and timer-sink exports in a maker's world. The maker supplies
/// a `Registry` expression and can implement its other exports on `DurableExport`.
///
/// The world must import host state, caller, timers and export workflow and timer-sink.
#[macro_export]
macro_rules! export_workflows {
    (path: $path:literal, world: $world:literal, registry: $registry:expr) => {
        wit_bindgen::generate!({ path: $path, world: $world, generate_all });

        pub struct DurableExport;
        struct DurableHostBackend;
        fn durable_state_error(error: watane::host::state::StateError) -> $crate::Failure {
            match error {
                watane::host::state::StateError::Conflict => $crate::Failure::Conflict,
                other => $crate::Failure::Failed(format!("state: {other:?}")),
            }
        }
        impl $crate::Backend for DurableHostBackend {
            fn get(&self, key: &str) -> Result<Option<Vec<u8>>, $crate::Failure> {
                watane::host::state::get(key).map_err(durable_state_error)
            }
            fn put(&self, key: &str, value: &[u8]) -> Result<(), $crate::Failure> {
                watane::host::state::put(key, value).map_err(durable_state_error)
            }
            fn delete(&self, key: &str) -> Result<(), $crate::Failure> {
                watane::host::state::delete(key).map_err(durable_state_error)
            }
            fn commit(&self) -> Result<(), $crate::Failure> {
                watane::host::state::commit().map_err(durable_state_error)
            }
            fn after(&self, id: &str, delay: std::time::Duration) -> Result<(), $crate::Failure> {
                let millis = u64::try_from(delay.as_millis()).map_err(|_| $crate::Failure::Failed("delay too large".into()))?;
                watane::host::timers::after(id, millis).map_err(|e| $crate::Failure::Failed(format!("timer: {e:?}")))
            }
            fn cancel_timer(&self, id: &str) -> Result<(), $crate::Failure> {
                watane::host::timers::cancel(id).map_err(|e| $crate::Failure::Failed(format!("timer: {e:?}")))
            }
            fn firing_origin(&self) -> Result<Option<String>, $crate::Failure> {
                watane::host::timers::firing_origin().map_err(|e| $crate::Failure::Failed(format!("timer: {e:?}")))
            }
            fn now_millis(&self) -> Result<u64, $crate::Failure> {
                Ok(u64::try_from(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
                    .map_err(|e| $crate::Failure::Failed(format!("clock: {e}")))?.as_millis())
                    .map_err(|_| $crate::Failure::Failed("clock overflow".into()))?)
            }
        }
        static WATANE_DURABLE_SHARED: std::sync::OnceLock<$crate::Shared> = std::sync::OnceLock::new();
        fn durable_engine() -> std::rc::Rc<$crate::Durable> {
            std::rc::Rc::new($crate::Durable::new_with_shared(
                std::rc::Rc::new(DurableHostBackend),
                $registry,
                WATANE_DURABLE_SHARED.get_or_init($crate::Shared::default),
            ))
        }
        fn durable_failure(error: $crate::Failure) -> exports::watane::workflow::workflow::Failure {
            use exports::watane::workflow::workflow::Failure as Out;
            match error {
                $crate::Failure::UnknownWorkflow => Out::UnknownWorkflow,
                $crate::Failure::BadInput(v) => Out::BadInput(v),
                $crate::Failure::IdReused => Out::IdReused,
                $crate::Failure::NotYours => Out::NotYours,
                $crate::Failure::Failed(v) => Out::Failed(v),
                $crate::Failure::Cancelled => Out::Cancelled,
                $crate::Failure::Conflict => Out::Failed("conflict".into()),
            }
        }
        impl exports::watane::workflow::workflow::Guest for DurableExport {
            async fn start(workflow: String, id: String, input: Vec<u8>) ->
                wit_bindgen::rt::async_support::FutureReader<Result<Vec<u8>, exports::watane::workflow::workflow::Failure>> {
                let owner = watane::host::caller::identity().map_err(|e| $crate::Failure::Failed(format!("caller: {e:?}")));
                let engine = durable_engine();
                let wait = match owner {
                    Ok(owner) => engine.start(&workflow, &id, &input, &owner).await,
                    Err(error) => Err(error),
                };
                let (writer, reader) = wit_future::new(|| Err(exports::watane::workflow::workflow::Failure::Cancelled));
                drop(wit_bindgen::rt::async_support::spawn_local(async move {
                    let result = match wait {
                        Ok(wait) => wait.await.unwrap_or(Err($crate::Failure::Cancelled)),
                        Err(error) => Err(error),
                    }.map_err(durable_failure);
                    let _ = writer.write(result).await;
                }));
                reader
            }
            fn status(workflow: String, id: String) -> Option<exports::watane::workflow::workflow::RunStatus> {
                use exports::watane::workflow::workflow::RunStatus as Out;
                let owner = watane::host::caller::identity().ok()?;
                durable_engine().status(&workflow, &id, &owner).ok().flatten().map(|status| match status {
                    $crate::Status::Running(n) => Out::Running(n),
                    $crate::Status::WaitingForOwner => Out::WaitingForOwner,
                    $crate::Status::Done => Out::Done,
                    $crate::Status::Failed(v) => Out::Failed(v),
                    $crate::Status::Cancelled => Out::Cancelled,
                })
            }
            async fn cancel(workflow: String, id: String) -> Result<(), exports::watane::workflow::workflow::Failure> {
                let owner = watane::host::caller::identity().map_err(|e| durable_failure($crate::Failure::Failed(format!("caller: {e:?}"))))?;
                durable_engine().cancel(&workflow, &id, &owner).await.map_err(durable_failure)
            }
        }
        impl exports::watane::host::timer_sink::Guest for DurableExport {
            async fn fired(id: String) {
                let engine = durable_engine();
                let own = watane::host::caller::self_identity()
                    .unwrap_or_else(|error| panic!("durable self identity failed: {error:?}"));
                let fire = engine.fired(&id, &own)
                    .unwrap_or_else(|error| panic!("durable timer firing failed: {error:?}"));
                if matches!(fire, $crate::Fire::Run) {
                    if let Some(key) = id.strip_prefix("wf:") {
                        let key = key.to_owned();
                        drop(wit_bindgen::rt::async_support::spawn_local(async move {
                            let _ = engine.run(&key).await;
                        }));
                    }
                }
            }
        }
        export!(DurableExport);
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::executor::block_on;
    use futures::future::pending;
    use futures::task::noop_waker;
    use std::cell::RefCell;
    use std::pin::Pin;
    use std::task::{Context, Poll};

    #[derive(Default)]
    struct Fake {
        state: RefCell<BTreeMap<String, Vec<u8>>>,
        pending: RefCell<BTreeMap<String, Option<Vec<u8>>>>,
        conflicts: RefCell<u32>,
        timers: RefCell<BTreeMap<String, Duration>>,
        origin: RefCell<Option<String>>,
        now: RefCell<u64>,
        on_commit: RefCell<Option<Box<dyn Fn()>>>,
    }
    impl Backend for Fake {
        fn get(&self, key: &str) -> Result<Option<Vec<u8>>, Failure> {
            if let Some(value) = self.pending.borrow().get(key) {
                return Ok(value.clone());
            }
            Ok(self.state.borrow().get(key).cloned())
        }
        fn put(&self, key: &str, value: &[u8]) -> Result<(), Failure> {
            self.pending
                .borrow_mut()
                .insert(key.into(), Some(value.into()));
            Ok(())
        }
        fn delete(&self, key: &str) -> Result<(), Failure> {
            self.pending.borrow_mut().insert(key.into(), None);
            Ok(())
        }
        fn commit(&self) -> Result<(), Failure> {
            let conflict = {
                let mut count = self.conflicts.borrow_mut();
                if *count > 0 {
                    *count -= 1;
                    true
                } else {
                    false
                }
            };
            if conflict {
                self.pending.borrow_mut().clear();
                return Err(Failure::Conflict);
            }
            for (key, value) in std::mem::take(&mut *self.pending.borrow_mut()) {
                if let Some(value) = value {
                    self.state.borrow_mut().insert(key, value);
                } else {
                    self.state.borrow_mut().remove(&key);
                }
            }
            if let Some(callback) = { self.on_commit.borrow_mut().take() } {
                callback();
            }
            Ok(())
        }
        fn after(&self, id: &str, delay: Duration) -> Result<(), Failure> {
            self.timers.borrow_mut().insert(id.into(), delay);
            Ok(())
        }
        fn cancel_timer(&self, id: &str) -> Result<(), Failure> {
            self.timers.borrow_mut().remove(id);
            Ok(())
        }
        fn firing_origin(&self) -> Result<Option<String>, Failure> {
            Ok(self.origin.borrow().clone())
        }
        fn now_millis(&self) -> Result<u64, Failure> {
            Ok(*self.now.borrow())
        }
    }

    #[test]
    fn s450_finished_rejoin_with_known_origin_answers_without_check_timer() {
        let io = Rc::new(Fake::default());
        let engine = Durable::new(
            Rc::clone(&io) as Rc<dyn Backend>,
            registry(Rc::new(RefCell::new(0))),
        );
        let key = run_key("review", "owner", "one");
        write_head(
            io.as_ref(),
            &key,
            &Head {
                workflow: "review".into(),
                version: "v1".into(),
                owner: "owner".into(),
                origin: Some("page".into()),
                id: "one".into(),
                input: b"1".into(),
                status: Status::Done,
                steps: 0,
                attempts: 1,
                next_check: 0,
                result: Some(Ok(b"3".into())),
            },
        )
        .unwrap();
        io.commit().unwrap();

        *io.origin.borrow_mut() = Some("page".into());
        let joined = block_on(engine.start("review", "one", b"1", "owner")).unwrap();
        assert_eq!(block_on(joined).unwrap().unwrap(), b"3");
        assert!(io.timers.borrow().is_empty());

        *io.origin.borrow_mut() = Some("other".into());
        assert!(matches!(
            block_on(engine.start("review", "one", b"1", "owner")),
            Err(Failure::NotYours)
        ));
        assert!(io.timers.borrow().is_empty());

        *io.origin.borrow_mut() = None;
        let mut join = Box::pin(engine.start("review", "one", b"1", "owner"));
        let waker = noop_waker();
        assert!(matches!(
            join.as_mut().poll(&mut Context::from_waker(&waker)),
            Poll::Pending
        ));
        assert!(io.timers.borrow().keys().any(|id| id.starts_with("wc:")));
    }
    fn registry(calls: Rc<RefCell<u32>>) -> Registry {
        let mut registry = Registry::default();
        register(
            &mut registry,
            "review",
            "v1",
            move |mut wf: Workflow, input: u32| {
                let calls = Rc::clone(&calls);
                async move {
                    let first = wf
                        .step("draft", || async {
                            *calls.borrow_mut() += 1;
                            Ok::<_, Failure>(input + 1)
                        })
                        .await?;
                    wf.sleep("cool-off", Duration::from_secs(1)).await?;
                    let second = wf
                        .step("judge", || async { Ok::<_, Failure>(first + 1) })
                        .await?;
                    Ok::<_, Failure>(second)
                }
            },
        );
        registry
    }

    #[test]
    // DEV-F-57, DEV-F-59 (part): replay after restart and recorded result.
    fn dev_f_57_dev_f_59_finished_step_replays_after_restart() {
        let io = Rc::new(Fake::default());
        let calls = Rc::new(RefCell::new(0));
        let first = Durable::new(
            Rc::clone(&io) as Rc<dyn Backend>,
            registry(Rc::clone(&calls)),
        );
        let result_a = block_on(first.start("review", "one", b"1", "owner")).unwrap();
        let key = run_key("review", "owner", "one");
        *io.origin.borrow_mut() = Some("origin".into());
        assert_eq!(
            first.fired(&timer_key(&key), "workflow-mod").unwrap(),
            Fire::Run
        );
        let mut task = Box::pin(first.run(&key));
        let waker = noop_waker();
        let mut cx = Context::from_waker(&waker);
        assert!(matches!(
            Pin::as_mut(&mut task).poll(&mut cx),
            Poll::Pending
        ));
        assert_eq!(*calls.borrow(), 1);
        drop(task);
        drop(first);
        *io.now.borrow_mut() = 1_000;
        let restarted = Durable::new(
            Rc::clone(&io) as Rc<dyn Backend>,
            registry(Rc::clone(&calls)),
        );
        assert_eq!(
            restarted.fired(&timer_key(&key), "workflow-mod").unwrap(),
            Fire::Run
        );
        assert_eq!(block_on(restarted.run(&key)).unwrap(), b"3");
        assert_eq!(*calls.borrow(), 1);
        assert_eq!(
            restarted.status("review", "one", "owner").unwrap(),
            Some(Status::Done)
        );
        // A regular call cannot read a firing origin; it still validates a
        // finished rejoin through the check timer.
        *io.origin.borrow_mut() = None;
        let mut rejoin = Box::pin(restarted.start("review", "one", b"1", "owner"));
        assert!(matches!(
            Pin::as_mut(&mut rejoin).poll(&mut cx),
            Poll::Pending
        ));
        let check = io
            .timers
            .borrow()
            .keys()
            .find(|k| k.starts_with("wc:"))
            .unwrap()
            .clone();
        *io.origin.borrow_mut() = Some("origin".into());
        assert_eq!(
            restarted.fired(&check, "workflow-mod").unwrap(),
            Fire::Ended
        );
        let result_b = block_on(rejoin).unwrap();
        assert_eq!(block_on(result_b).unwrap().unwrap(), b"3");
        block_on(result_a).expect_err("old instance's memory future died on restart");
    }

    #[test]
    // DEV-F-57, DEV-F-59 (part): a dropped replay releases its active marker,
    // so the next due timer retries immediately instead of taking the 60 s arm.
    fn s489_dropped_run_retries_on_next_due_timer() {
        let io = Rc::new(Fake::default());
        let engine = Durable::new(
            Rc::clone(&io) as Rc<dyn Backend>,
            registry(Rc::new(RefCell::new(0))),
        );
        let _wait = block_on(engine.start("review", "one", b"1", "owner")).unwrap();
        let key = run_key("review", "owner", "one");
        *io.origin.borrow_mut() = Some("origin".into());
        assert_eq!(
            engine.fired(&timer_key(&key), "workflow-mod"),
            Ok(Fire::Run)
        );
        let mut running = Box::pin(engine.run(&key));
        let waker = noop_waker();
        assert!(matches!(
            running.as_mut().poll(&mut Context::from_waker(&waker)),
            Poll::Pending
        ));
        assert!(has_shared(&engine.active, &key));
        drop(running);
        assert!(!has_shared(&engine.active, &key));
        assert_eq!(
            engine.fired(&timer_key(&key), "workflow-mod"),
            Ok(Fire::Run)
        );
    }

    #[test]
    // DEV-F-57, DEV-F-58 (part): a verified rejoin after restart must wake a
    // pending run even if its old instance left a 60-second recovery timer.
    fn regress_s495_verified_rejoin_wakes_future_recovery_timer() {
        let io = Rc::new(Fake::default());
        let calls = Rc::new(RefCell::new(0));
        let old = Durable::new(
            Rc::clone(&io) as Rc<dyn Backend>,
            registry(Rc::clone(&calls)),
        );
        let _old_wait = block_on(old.start("review", "one", b"1", "page")).unwrap();
        let key = run_key("review", "page", "one");
        let timer = timer_key(&key);
        *io.origin.borrow_mut() = Some("local/workflow-mod".into());
        assert_eq!(old.fired(&timer, "local/workflow-mod"), Ok(Fire::Run));
        let mut running = Box::pin(old.run(&key));
        let waker = noop_waker();
        let mut cx = Context::from_waker(&waker);
        assert!(matches!(running.as_mut().poll(&mut cx), Poll::Pending));
        assert_eq!(
            old.fired(&timer, "local/workflow-mod"),
            Ok(Fire::AlreadyRunning)
        );
        assert_eq!(
            io.timers.borrow().get(&timer),
            Some(&Duration::from_secs(60))
        );
        drop(running);
        drop(old);

        let reopened = Durable::new(
            Rc::clone(&io) as Rc<dyn Backend>,
            registry(Rc::clone(&calls)),
        );
        *io.origin.borrow_mut() = None;
        let mut rejoin = Box::pin(reopened.start("review", "one", b"1", "page"));
        assert!(matches!(rejoin.as_mut().poll(&mut cx), Poll::Pending));
        let check = io
            .timers
            .borrow()
            .keys()
            .find(|id| id.starts_with("wc:"))
            .unwrap()
            .clone();
        *io.origin.borrow_mut() = Some("local/workflow-mod".into());
        assert_eq!(
            reopened.fired(&check, "local/workflow-mod"),
            Ok(Fire::Ended)
        );
        assert_eq!(
            io.timers.borrow().get(&timer),
            Some(&Duration::ZERO),
            "a verified rejoin must make the old recovery timer due now"
        );
    }

    #[test]
    // DEV-F-57, DEV-F-58 (part): a verified rejoin of an active sleeping run
    // leaves its wake deadline alone.
    fn regress_s495_rejoin_of_active_sleeping_run_keeps_wake_timer() {
        let io = Rc::new(Fake::default());
        let engine = Durable::new(
            Rc::clone(&io) as Rc<dyn Backend>,
            registry(Rc::new(RefCell::new(0))),
        );
        let _wait = block_on(engine.start("review", "one", b"1", "page")).unwrap();
        let key = run_key("review", "page", "one");
        let timer = timer_key(&key);
        *io.origin.borrow_mut() = Some("local/workflow-mod".into());
        assert_eq!(engine.fired(&timer, "local/workflow-mod"), Ok(Fire::Run));
        let mut running = Box::pin(engine.run(&key));
        let waker = noop_waker();
        let mut cx = Context::from_waker(&waker);
        assert!(matches!(running.as_mut().poll(&mut cx), Poll::Pending));
        assert!(has_shared(&engine.sleepers, &key));
        assert_eq!(
            io.timers.borrow().get(&timer),
            Some(&Duration::from_secs(1))
        );
        *io.origin.borrow_mut() = None;
        let mut rejoin = Box::pin(engine.start("review", "one", b"1", "page"));
        assert!(matches!(rejoin.as_mut().poll(&mut cx), Poll::Pending));
        let check = io
            .timers
            .borrow()
            .keys()
            .find(|id| id.starts_with("wc:"))
            .unwrap()
            .clone();
        *io.origin.borrow_mut() = Some("local/workflow-mod".into());
        assert_eq!(engine.fired(&check, "local/workflow-mod"), Ok(Fire::Ended));
        assert_eq!(
            io.timers.borrow().get(&timer),
            Some(&Duration::from_secs(1)),
            "a check must not make an active, sleeping run due early"
        );
        assert!(has_shared(&engine.sleepers, &key));
    }

    #[test]
    // DEV-F-57, DEV-F-58 (part): the page's host-supplied owner may share the
    // executing mod's origin, and replay uses that same recorded identity.
    fn dev_f_57_dev_f_58_page_owned_run_resumes_after_restart() {
        let io = Rc::new(Fake::default());
        let calls = Rc::new(RefCell::new(0));
        let first = Durable::new(
            Rc::clone(&io) as Rc<dyn Backend>,
            registry(Rc::clone(&calls)),
        );
        let old_wait = block_on(first.start("review", "page-one", b"1", "page")).unwrap();
        let key = run_key("review", "page", "page-one");
        *io.origin.borrow_mut() = Some("local/workflow-mod".into());
        assert_eq!(
            first.fired(&timer_key(&key), "local/workflow-mod").unwrap(),
            Fire::Run
        );
        assert_eq!(
            read_head(io.as_ref(), &key)
                .unwrap()
                .unwrap()
                .origin
                .as_deref(),
            Some("local/workflow-mod")
        );
        let mut running = Box::pin(first.run(&key));
        let waker = noop_waker();
        let mut cx = Context::from_waker(&waker);
        assert!(matches!(
            Pin::as_mut(&mut running).poll(&mut cx),
            Poll::Pending
        ));
        assert_eq!(*calls.borrow(), 1);
        drop(running);
        drop(first);

        *io.now.borrow_mut() = 1_000;
        let restarted = Durable::new(
            Rc::clone(&io) as Rc<dyn Backend>,
            registry(Rc::clone(&calls)),
        );
        assert_eq!(
            restarted
                .fired(&timer_key(&key), "local/workflow-mod")
                .unwrap(),
            Fire::Run
        );
        assert_eq!(block_on(restarted.run(&key)).unwrap(), b"3");
        assert_eq!(*calls.borrow(), 1);
        assert_eq!(
            restarted.status("review", "page-one", "page").unwrap(),
            Some(Status::Done)
        );
        assert_eq!(
            restarted
                .status("review", "page-one", "local/other")
                .unwrap(),
            None
        );

        // A later ordinary page call must verify through its own timer, even
        // though the first capture and replay were both from the same mod.
        *io.origin.borrow_mut() = None;
        let mut rejoin = Box::pin(restarted.start("review", "page-one", b"1", "page"));
        assert!(matches!(
            Pin::as_mut(&mut rejoin).poll(&mut cx),
            Poll::Pending
        ));
        let check = io
            .timers
            .borrow()
            .keys()
            .find(|k| k.starts_with("wc:"))
            .unwrap()
            .clone();
        *io.origin.borrow_mut() = Some("local/workflow-mod".into());
        assert_eq!(
            restarted.fired(&check, "local/workflow-mod").unwrap(),
            Fire::Ended
        );
        assert_eq!(block_on(block_on(rejoin).unwrap()).unwrap().unwrap(), b"3");
        block_on(old_wait).expect_err("old instance's waiter dies on restart");
    }

    #[test]
    fn s450_unknown_check_timer_after_restart_or_trap_ends() {
        let io = Rc::new(Fake::default());
        let first = Durable::new(
            Rc::clone(&io) as Rc<dyn Backend>,
            registry(Rc::new(RefCell::new(0))),
        );
        drop(block_on(first.start("review", "one", b"1", "owner")).unwrap());
        let mut rejoin = Box::pin(first.start("review", "one", b"1", "owner"));
        let waker = noop_waker();
        let mut cx = Context::from_waker(&waker);
        assert!(matches!(
            Pin::as_mut(&mut rejoin).poll(&mut cx),
            Poll::Pending
        ));
        let check = io
            .timers
            .borrow()
            .keys()
            .find(|id| id.starts_with("wc:"))
            .unwrap()
            .clone();
        drop(rejoin); // A trapped call can leave its check timer behind.
        drop(first);
        let restarted = Durable::new(
            Rc::clone(&io) as Rc<dyn Backend>,
            registry(Rc::new(RefCell::new(0))),
        );
        assert_eq!(
            restarted.fired(&check, "workflow-mod").unwrap(),
            Fire::Ended
        );
        assert_eq!(
            restarted
                .fired("wc:unknown:0000000000000001", "workflow-mod")
                .unwrap(),
            Fire::Ended
        );
        assert!(matches!(
            restarted.fired("invalid", "workflow-mod"),
            Err(Failure::UnknownWorkflow)
        ));
    }

    #[test]
    fn s450_forget_after_deletes_finished_journal() {
        let io = Rc::new(Fake::default());
        let mut registry = Registry::default();
        register(
            &mut registry,
            "short",
            "v1",
            |_wf: Workflow, input: u32| async move { Ok::<u32, Failure>(input + 1) },
        )
        .forget_after(Duration::from_secs(30));
        let engine = Durable::new(Rc::clone(&io) as Rc<dyn Backend>, registry);
        drop(block_on(engine.start("short", "one", b"1", "owner")).unwrap());
        let key = run_key("short", "owner", "one");
        *io.origin.borrow_mut() = Some("origin".into());
        assert_eq!(
            engine.fired(&timer_key(&key), "workflow-mod").unwrap(),
            Fire::Run
        );
        assert_eq!(block_on(engine.run(&key)).unwrap(), b"2");
        assert_eq!(
            engine.status("short", "one", "owner").unwrap(),
            Some(Status::Done)
        );
        assert_eq!(
            io.timers.borrow().get(&timer_key(&key)),
            Some(&Duration::from_secs(30))
        );
        assert_eq!(
            engine.fired(&timer_key(&key), "workflow-mod").unwrap(),
            Fire::Ended
        );
        assert_eq!(engine.status("short", "one", "owner").unwrap(), None);
    }

    #[test]
    fn s541_cancel_finished_run_preserves_result() {
        let io = Rc::new(Fake::default());
        let mut registry = Registry::default();
        register(
            &mut registry,
            "short",
            "v1",
            |_wf: Workflow, input: u32| async move { Ok::<u32, Failure>(input + 1) },
        );
        let engine = Durable::new(Rc::clone(&io) as Rc<dyn Backend>, registry);
        drop(block_on(engine.start("short", "one", b"1", "owner")).unwrap());
        let key = run_key("short", "owner", "one");
        *io.origin.borrow_mut() = Some("origin".into());
        assert_eq!(
            engine.fired(&timer_key(&key), "workflow-mod").unwrap(),
            Fire::Run
        );
        assert_eq!(block_on(engine.run(&key)).unwrap(), b"2");
        let before = io.get(&key).unwrap();
        let mut cancel = Box::pin(engine.cancel("short", "one", "owner"));
        let waker = noop_waker();
        let mut cx = Context::from_waker(&waker);
        assert!(Pin::as_mut(&mut cancel).poll(&mut cx).is_pending());
        let check = io
            .timers
            .borrow()
            .keys()
            .find(|id| id.starts_with("wc:"))
            .unwrap()
            .clone();
        assert_eq!(engine.fired(&check, "workflow-mod").unwrap(), Fire::Ended);
        assert_eq!(block_on(cancel), Ok(()));
        assert_eq!(
            engine.status("short", "one", "owner").unwrap(),
            Some(Status::Done)
        );
        assert_eq!(io.get(&key).unwrap(), before);
    }

    #[test]
    // DEV-F-58 (part): every non-page owner rejects an own-identity capture.
    fn dev_f_58_fallback_is_refused() {
        let io = Rc::new(Fake::default());
        let engine = Durable::new(
            Rc::clone(&io) as Rc<dyn Backend>,
            registry(Rc::new(RefCell::new(0))),
        );
        for owner in ["local/w", "host", "agent:h", "workflow-mod"] {
            drop(block_on(engine.start("review", "one", b"1", owner)).unwrap());
            let key = run_key("review", owner, "one");
            *io.origin.borrow_mut() = Some("workflow-mod".into());
            assert_eq!(
                engine.fired(&timer_key(&key), "workflow-mod").unwrap(),
                Fire::Ended,
                "owner {owner}"
            );
            assert_eq!(
                engine.status("review", "one", owner).unwrap(),
                Some(Status::Failed("origin ambiguous".into()))
            );
            let late = block_on(engine.start("review", "one", b"1", owner)).unwrap();
            assert!(
                matches!(block_on(late), Ok(Err(Failure::Failed(message))) if message == "origin ambiguous")
            );
            drop(block_on(engine.start("review", "two", b"2", owner)).unwrap());
        }
    }

    #[test]
    // DEV-F-59 (part): recovery attempts are counted before replay.
    fn dev_f_59_replay_trap_before_commit_retries_then_fails() {
        let io = Rc::new(Fake::default());
        let mut registry = registry(Rc::new(RefCell::new(0)));
        registry
            .entries
            .get_mut(&(String::from("review"), String::from("v1")))
            .unwrap()
            .attempts = 2;
        let engine = Durable::new(Rc::clone(&io) as Rc<dyn Backend>, registry);
        drop(block_on(engine.start("review", "one", b"1", "owner")).unwrap());
        let key = run_key("review", "owner", "one");
        *io.origin.borrow_mut() = Some("origin".into());
        assert_eq!(
            engine.fired(&timer_key(&key), "workflow-mod").unwrap(),
            Fire::Run
        );
        assert_eq!(
            engine.fired(&timer_key(&key), "workflow-mod").unwrap(),
            Fire::Ended
        );
        assert_eq!(
            engine.status("review", "one", "owner").unwrap(),
            Some(Status::Failed("recovery".into()))
        );
    }

    #[test]
    // DEV-F-57, DEV-F-59 (part): a sleep keeps its wake deadline and recovery timer.
    fn dev_f_57_dev_f_59_sleep_replay_waits_until_wake() {
        let io = Rc::new(Fake::default());
        let calls = Rc::new(RefCell::new(0));
        let engine = Durable::new(
            Rc::clone(&io) as Rc<dyn Backend>,
            registry(Rc::clone(&calls)),
        );
        drop(block_on(engine.start("review", "one", b"1", "owner")).unwrap());
        let key = run_key("review", "owner", "one");
        *io.origin.borrow_mut() = Some("origin".into());
        assert_eq!(
            engine.fired(&timer_key(&key), "workflow-mod").unwrap(),
            Fire::Run
        );
        let mut task = Box::pin(engine.run(&key));
        let waker = noop_waker();
        let mut cx = Context::from_waker(&waker);
        assert!(matches!(
            Pin::as_mut(&mut task).poll(&mut cx),
            Poll::Pending
        ));
        assert_eq!(
            io.timers.borrow().get(&timer_key(&key)),
            Some(&Duration::from_secs(1))
        );
        drop(task);
        drop(engine);
        let restarted = Durable::new(Rc::clone(&io) as Rc<dyn Backend>, registry(calls));
        *io.now.borrow_mut() = 200;
        assert_eq!(
            restarted.fired(&timer_key(&key), "workflow-mod").unwrap(),
            Fire::Run
        );
        let mut replay = Box::pin(restarted.run(&key));
        assert!(matches!(
            Pin::as_mut(&mut replay).poll(&mut cx),
            Poll::Pending
        ));
        assert_eq!(
            io.timers.borrow().get(&timer_key(&key)),
            Some(&Duration::from_millis(800))
        );
        *io.now.borrow_mut() = 1_000;
        assert_eq!(
            restarted.fired(&timer_key(&key), "workflow-mod").unwrap(),
            Fire::AlreadyRunning
        );
        assert_eq!(
            io.timers.borrow().get(&timer_key(&key)),
            Some(&Duration::from_secs(60))
        );
        assert_eq!(block_on(replay).unwrap(), b"3");
    }

    #[test]
    // DEV-F-58, DEV-F-59 (part): same owner cannot cross origins; two waiters share one result.
    fn dev_f_58_dev_f_59_same_owner_different_origins_cannot_join_or_cancel() {
        let io = Rc::new(Fake::default());
        let engine = Durable::new(
            Rc::clone(&io) as Rc<dyn Backend>,
            registry(Rc::new(RefCell::new(0))),
        );
        let first = block_on(engine.start("review", "one", b"1", "middle")).unwrap();
        let key = run_key("review", "middle", "one");
        *io.origin.borrow_mut() = Some("x".into());
        assert_eq!(
            engine.fired(&timer_key(&key), "workflow-mod").unwrap(),
            Fire::Run
        );
        let waker = noop_waker();
        let mut cx = Context::from_waker(&waker);

        let mut foreign_join = Box::pin(engine.start("review", "one", b"1", "middle"));
        assert!(matches!(
            Pin::as_mut(&mut foreign_join).poll(&mut cx),
            Poll::Pending
        ));
        let check = io
            .timers
            .borrow()
            .keys()
            .find(|k| k.starts_with("wc:"))
            .unwrap()
            .clone();
        *io.origin.borrow_mut() = Some("y".into());
        assert_eq!(engine.fired(&check, "workflow-mod").unwrap(), Fire::Ended);
        assert!(matches!(block_on(foreign_join), Err(Failure::NotYours)));

        let mut foreign_cancel = Box::pin(engine.cancel("review", "one", "middle"));
        assert!(matches!(
            Pin::as_mut(&mut foreign_cancel).poll(&mut cx),
            Poll::Pending
        ));
        let check = io
            .timers
            .borrow()
            .keys()
            .rfind(|k| k.starts_with("wc:"))
            .unwrap()
            .clone();
        assert_eq!(engine.fired(&check, "workflow-mod").unwrap(), Fire::Ended);
        assert_eq!(block_on(foreign_cancel), Err(Failure::NotYours));
        assert_eq!(
            engine.status("review", "one", "middle").unwrap(),
            Some(Status::Running(0))
        );

        let mut join = Box::pin(engine.start("review", "one", b"1", "middle"));
        assert!(matches!(
            Pin::as_mut(&mut join).poll(&mut cx),
            Poll::Pending
        ));
        let check = io
            .timers
            .borrow()
            .keys()
            .rfind(|k| k.starts_with("wc:"))
            .unwrap()
            .clone();
        *io.origin.borrow_mut() = Some("x".into());
        assert_eq!(engine.fired(&check, "workflow-mod").unwrap(), Fire::Ended);
        let second = block_on(join).unwrap();
        let mut task = Box::pin(engine.run(&key));
        assert!(matches!(
            Pin::as_mut(&mut task).poll(&mut cx),
            Poll::Pending
        ));
        *io.now.borrow_mut() = 1_000;
        assert_eq!(
            engine.fired(&timer_key(&key), "workflow-mod").unwrap(),
            Fire::AlreadyRunning
        );
        assert_eq!(block_on(task).unwrap(), b"3");
        assert_eq!(block_on(first).unwrap().unwrap(), b"3");
        assert_eq!(block_on(second).unwrap().unwrap(), b"3");
    }

    // DEV-F-58 (part): a rejoin firing cannot capture the first caller's origin.
    #[test]
    fn dev_f_58_rejoin_before_first_capture_waits_for_the_first_firing() {
        let io = Rc::new(Fake::default());
        let engine = Durable::new(
            Rc::clone(&io) as Rc<dyn Backend>,
            registry(Rc::new(RefCell::new(0))),
        );
        drop(block_on(engine.start("review", "one", b"1", "middle")).unwrap());
        let key = run_key("review", "middle", "one");
        let mut join = Box::pin(engine.start("review", "one", b"1", "middle"));
        let waker = noop_waker();
        let mut cx = Context::from_waker(&waker);
        assert!(matches!(
            Pin::as_mut(&mut join).poll(&mut cx),
            Poll::Pending
        ));
        let check = io
            .timers
            .borrow()
            .keys()
            .find(|k| k.starts_with("wc:"))
            .unwrap()
            .clone();
        *io.origin.borrow_mut() = Some("x".into());
        assert_eq!(engine.fired(&check, "workflow-mod").unwrap(), Fire::Ended);
        assert!(matches!(
            Pin::as_mut(&mut join).poll(&mut cx),
            Poll::Pending
        ));
        assert_eq!(
            engine.fired(&timer_key(&key), "workflow-mod").unwrap(),
            Fire::Run
        );
        assert_eq!(engine.fired(&check, "workflow-mod").unwrap(), Fire::Ended);
        drop(block_on(join).unwrap());
    }

    // DEV-F-57 (part): replay refuses a version no longer registered by the maker.
    #[test]
    fn dev_f_57_unregistered_version_fails_replay() {
        let io = Rc::new(Fake::default());
        let first = Durable::new(
            Rc::clone(&io) as Rc<dyn Backend>,
            registry(Rc::new(RefCell::new(0))),
        );
        drop(block_on(first.start("review", "one", b"1", "owner")).unwrap());
        drop(first);
        let mut newer = Registry::default();
        register(
            &mut newer,
            "review",
            "v2",
            |_wf: Workflow, input: u32| async move { Ok::<u32, Failure>(input) },
        );
        let restarted = Durable::new(Rc::clone(&io) as Rc<dyn Backend>, newer);
        let key = run_key("review", "owner", "one");
        *io.origin.borrow_mut() = Some("origin".into());
        assert_eq!(
            restarted.fired(&timer_key(&key), "workflow-mod").unwrap(),
            Fire::Ended
        );
        assert_eq!(
            restarted.status("review", "one", "owner").unwrap(),
            Some(Status::Failed("version".into()))
        );
    }

    // DEV-F-59 (part): a journal commit conflict retries without repeating an outside step.
    #[test]
    fn dev_f_59_step_commit_conflict_does_not_repeat_the_step() {
        let io = Rc::new(Fake::default());
        let calls = Rc::new(RefCell::new(0u32));
        let mut registry = Registry::default();
        let seen = Rc::clone(&calls);
        register(
            &mut registry,
            "once",
            "v1",
            move |mut wf: Workflow, input: u32| {
                let seen = Rc::clone(&seen);
                async move {
                    wf.step("outside", || async move {
                        *seen.borrow_mut() += 1;
                        Ok::<u32, Failure>(input + 1)
                    })
                    .await
                }
            },
        );
        let engine = Durable::new(Rc::clone(&io) as Rc<dyn Backend>, registry);
        drop(block_on(engine.start("once", "one", b"1", "owner")).unwrap());
        let key = run_key("once", "owner", "one");
        *io.origin.borrow_mut() = Some("origin".into());
        assert_eq!(
            engine.fired(&timer_key(&key), "workflow-mod").unwrap(),
            Fire::Run
        );
        *io.conflicts.borrow_mut() = 1;
        assert_eq!(block_on(engine.run(&key)).unwrap(), b"2");
        assert_eq!(*calls.borrow(), 1);
    }

    // DEV-F-58 (part): cancellation drops a step future and leaves no journaled result.
    #[test]
    fn dev_f_58_cancel_drops_the_step_in_progress() {
        let io = Rc::new(Fake::default());
        let mut registry = Registry::default();
        register(
            &mut registry,
            "wait",
            "v1",
            |mut wf: Workflow, input: u32| async move {
                wf.step("pending", || async move {
                    let _: () = pending().await;
                    Ok::<u32, Failure>(input)
                })
                .await
            },
        );
        let engine = Durable::new(Rc::clone(&io) as Rc<dyn Backend>, registry);
        drop(block_on(engine.start("wait", "one", b"1", "owner")).unwrap());
        let key = run_key("wait", "owner", "one");
        *io.origin.borrow_mut() = Some("origin".into());
        assert_eq!(
            engine.fired(&timer_key(&key), "workflow-mod").unwrap(),
            Fire::Run
        );
        let mut running = Box::pin(engine.run(&key));
        let waker = noop_waker();
        let mut cx = Context::from_waker(&waker);
        assert!(matches!(
            Pin::as_mut(&mut running).poll(&mut cx),
            Poll::Pending
        ));
        let mut cancelling = Box::pin(engine.cancel("wait", "one", "owner"));
        assert!(matches!(
            Pin::as_mut(&mut cancelling).poll(&mut cx),
            Poll::Pending
        ));
        let check = io
            .timers
            .borrow()
            .keys()
            .find(|k| k.starts_with("wc:"))
            .unwrap()
            .clone();
        assert_eq!(engine.fired(&check, "workflow-mod").unwrap(), Fire::Ended);
        assert_eq!(block_on(cancelling), Ok(()));
        assert_eq!(block_on(running), Err(Failure::Cancelled));
        assert_eq!(
            engine.status("wait", "one", "owner").unwrap(),
            Some(Status::Cancelled)
        );
        assert!(io.get(&step_key(&key, 0)).unwrap().is_none());
    }

    #[test]
    fn dev_f_57_replay_rejects_unused_recorded_steps() {
        let io = Rc::new(Fake::default());
        let mut original = Registry::default();
        register(
            &mut original,
            "changed",
            "v1",
            |mut wf: Workflow, input: u32| async move {
                let _: u32 = wf.step("first", || async { Ok(1) }).await?;
                let _: u32 = wf.step("second", || async { Ok(2) }).await?;
                pending::<Result<u32, Failure>>().await.or(Ok(input))
            },
        );
        let engine = Durable::new(Rc::clone(&io) as Rc<dyn Backend>, original);
        drop(block_on(engine.start("changed", "one", b"1", "owner")).unwrap());
        let key = run_key("changed", "owner", "one");
        *io.origin.borrow_mut() = Some("origin".into());
        assert_eq!(
            engine.fired(&timer_key(&key), "workflow-mod").unwrap(),
            Fire::Run
        );
        let mut running = Box::pin(engine.run(&key));
        let waker = noop_waker();
        let mut cx = Context::from_waker(&waker);
        assert!(matches!(
            Pin::as_mut(&mut running).poll(&mut cx),
            Poll::Pending
        ));
        assert_eq!(read_head(io.as_ref(), &key).unwrap().unwrap().steps, 2);
        drop(running);
        drop(engine);

        let mut changed = Registry::default();
        register(
            &mut changed,
            "changed",
            "v1",
            |mut wf: Workflow, _input: u32| async move {
                let _: u32 = wf.step("first", || async { Ok(99) }).await?;
                Ok::<u32, Failure>(42)
            },
        );
        let restarted = Durable::new(Rc::clone(&io) as Rc<dyn Backend>, changed);
        assert_eq!(
            restarted.fired(&timer_key(&key), "workflow-mod").unwrap(),
            Fire::Run
        );
        assert_eq!(
            block_on(restarted.run(&key)),
            Err(Failure::Failed("replay diverged at step 1".into()))
        );
        assert_eq!(
            restarted.status("changed", "one", "owner").unwrap(),
            Some(Status::Failed("replay diverged at step 1".into()))
        );
    }

    #[test]
    fn dev_f_59_timer_conflicts_preserve_capture_recovery_and_check() {
        let io = Rc::new(Fake::default());
        let engine = Durable::new(
            Rc::clone(&io) as Rc<dyn Backend>,
            registry(Rc::new(RefCell::new(0))),
        );
        drop(block_on(engine.start("review", "one", b"1", "middle")).unwrap());
        let key = run_key("review", "middle", "one");
        let mut join = Box::pin(engine.start("review", "one", b"1", "middle"));
        let waker = noop_waker();
        let mut cx = Context::from_waker(&waker);
        assert!(matches!(
            Pin::as_mut(&mut join).poll(&mut cx),
            Poll::Pending
        ));
        let check = io
            .timers
            .borrow()
            .keys()
            .find(|id| id.starts_with("wc:"))
            .unwrap()
            .clone();
        *io.origin.borrow_mut() = Some("origin".into());
        *io.conflicts.borrow_mut() = 1;
        assert_eq!(engine.fired(&check, "workflow-mod").unwrap(), Fire::Ended);
        assert!(
            engine
                .checks
                .lock()
                .expect("durable map poisoned")
                .contains_key(&check)
        );
        *io.conflicts.borrow_mut() = 1;
        assert_eq!(
            engine.fired(&timer_key(&key), "workflow-mod").unwrap(),
            Fire::Run
        );
        assert_eq!(
            read_head(io.as_ref(), &key)
                .unwrap()
                .unwrap()
                .origin
                .as_deref(),
            Some("origin")
        );
        assert_eq!(read_head(io.as_ref(), &key).unwrap().unwrap().attempts, 1);
        assert!(io.timers.borrow().contains_key(&timer_key(&key)));
        *io.conflicts.borrow_mut() = 1;
        assert_eq!(engine.fired(&check, "workflow-mod").unwrap(), Fire::Ended);
        drop(block_on(join).expect("matching rejoin should pass"));
        *io.conflicts.borrow_mut() = 1;
        assert_eq!(
            engine.fired(&timer_key(&key), "workflow-mod").unwrap(),
            Fire::Run
        );
        assert_eq!(read_head(io.as_ref(), &key).unwrap().unwrap().attempts, 2);
        assert!(io.timers.borrow().contains_key(&timer_key(&key)));
    }

    #[test]
    fn dev_f_58_check_is_registered_before_timer_commit_can_fire_it() {
        let io = Rc::new(Fake::default());
        let engine = Rc::new(Durable::new(
            Rc::clone(&io) as Rc<dyn Backend>,
            registry(Rc::new(RefCell::new(0))),
        ));
        let _first = block_on(engine.start("review", "one", b"1", "middle")).unwrap();
        let key = run_key("review", "middle", "one");
        *io.origin.borrow_mut() = Some("origin".into());
        assert_eq!(
            engine.fired(&timer_key(&key), "workflow-mod").unwrap(),
            Fire::Run
        );
        let fired = Rc::new(RefCell::new(None));
        let engine_for_commit = Rc::clone(&engine);
        let io_for_commit = Rc::clone(&io);
        let fired_for_commit = Rc::clone(&fired);
        *io.on_commit.borrow_mut() = Some(Box::new(move || {
            let check = io_for_commit
                .timers
                .borrow()
                .keys()
                .find(|id| id.starts_with("wc:"))
                .unwrap()
                .clone();
            *fired_for_commit.borrow_mut() = Some(engine_for_commit.fired(&check, "workflow-mod"));
        }));
        let joined = block_on(engine.start("review", "one", b"1", "middle")).unwrap();
        assert_eq!(fired.borrow_mut().take().unwrap().unwrap(), Fire::Ended);
        drop(joined);
    }

    #[test]
    fn dev_f_59_distinct_export_engines_share_a_waiter_and_result() {
        let io = Rc::new(Fake::default());
        let shared = Shared::default();
        let starter = Durable::new_with_shared(
            Rc::clone(&io) as Rc<dyn Backend>,
            registry(Rc::new(RefCell::new(0))),
            &shared,
        );
        let timer = Durable::new_with_shared(
            Rc::clone(&io) as Rc<dyn Backend>,
            registry(Rc::new(RefCell::new(0))),
            &shared,
        );
        let result = block_on(starter.start("review", "one", b"1", "owner")).unwrap();
        let key = run_key("review", "owner", "one");
        *io.origin.borrow_mut() = Some("origin".into());
        assert_eq!(
            timer.fired(&timer_key(&key), "workflow-mod").unwrap(),
            Fire::Run
        );
        let mut task = Box::pin(timer.run(&key));
        let waker = noop_waker();
        let mut cx = Context::from_waker(&waker);
        assert!(matches!(
            Pin::as_mut(&mut task).poll(&mut cx),
            Poll::Pending
        ));
        *io.now.borrow_mut() = 1_000;
        assert_eq!(
            timer.fired(&timer_key(&key), "workflow-mod").unwrap(),
            Fire::AlreadyRunning
        );
        assert_eq!(block_on(task).unwrap(), b"3");
        assert_eq!(block_on(result).unwrap().unwrap(), b"3");
    }

    #[test]
    fn dev_f_58_ambiguous_capture_releases_pending_rejoin() {
        let io = Rc::new(Fake::default());
        let engine = Durable::new(
            Rc::clone(&io) as Rc<dyn Backend>,
            registry(Rc::new(RefCell::new(0))),
        );
        let first = block_on(engine.start("review", "one", b"1", "middle")).unwrap();
        let key = run_key("review", "middle", "one");
        let mut join = Box::pin(engine.start("review", "one", b"1", "middle"));
        let waker = noop_waker();
        let mut cx = Context::from_waker(&waker);
        assert!(matches!(
            Pin::as_mut(&mut join).poll(&mut cx),
            Poll::Pending
        ));
        let check = io
            .timers
            .borrow()
            .keys()
            .find(|id| id.starts_with("wc:"))
            .unwrap()
            .clone();
        *io.origin.borrow_mut() = Some("workflow-mod".into());
        assert_eq!(engine.fired(&check, "workflow-mod").unwrap(), Fire::Ended);
        assert_eq!(
            engine.fired(&timer_key(&key), "workflow-mod").unwrap(),
            Fire::Ended
        );
        assert!(
            matches!(block_on(join), Err(Failure::Failed(message)) if message == "origin ambiguous")
        );
        assert!(
            matches!(block_on(first), Ok(Err(Failure::Failed(message))) if message == "origin ambiguous")
        );
        assert!(
            engine
                .checks
                .lock()
                .expect("durable map poisoned")
                .is_empty()
        );
        // A waiter arriving after the timer fired sees the journaled failure.
        let late = block_on(engine.start("review", "one", b"1", "middle")).unwrap();
        assert!(
            matches!(block_on(late), Ok(Err(Failure::Failed(message))) if message == "origin ambiguous")
        );
        assert_eq!(
            engine.status("review", "one", "middle").unwrap(),
            Some(Status::Failed("origin ambiguous".into()))
        );
    }

    #[test]
    fn dev_f_58_cancel_after_ambiguous_failure_finishes() {
        let io = Rc::new(Fake::default());
        let engine = Durable::new(
            Rc::clone(&io) as Rc<dyn Backend>,
            registry(Rc::new(RefCell::new(0))),
        );
        drop(block_on(engine.start("review", "one", b"1", "host")).unwrap());
        let key = run_key("review", "host", "one");
        *io.origin.borrow_mut() = Some("workflow-mod".into());
        assert_eq!(
            engine.fired(&timer_key(&key), "workflow-mod").unwrap(),
            Fire::Ended
        );
        let mut cancel = Box::pin(engine.cancel("review", "one", "host"));
        let waker = noop_waker();
        let mut cx = Context::from_waker(&waker);
        assert!(Pin::as_mut(&mut cancel).poll(&mut cx).is_pending());
        let check = io
            .timers
            .borrow()
            .keys()
            .find(|id| id.starts_with("wc:"))
            .unwrap()
            .clone();
        assert_eq!(engine.fired(&check, "workflow-mod").unwrap(), Fire::Ended);
        assert!(matches!(
            Pin::as_mut(&mut cancel).poll(&mut cx),
            Poll::Ready(Ok(()))
        ));
    }

    #[test]
    fn dev_f_58_ambiguous_failure_respects_forget_after() {
        let io = Rc::new(Fake::default());
        let mut registry = Registry::default();
        register(
            &mut registry,
            "short",
            "v1",
            |_wf: Workflow, input: u32| async move { Ok::<u32, Failure>(input + 1) },
        )
        .forget_after(Duration::from_secs(30));
        let engine = Durable::new(Rc::clone(&io) as Rc<dyn Backend>, registry);
        drop(block_on(engine.start("short", "one", b"1", "host")).unwrap());
        let key = run_key("short", "host", "one");
        *io.origin.borrow_mut() = Some("workflow-mod".into());
        assert_eq!(
            engine.fired(&timer_key(&key), "workflow-mod").unwrap(),
            Fire::Ended
        );
        assert_eq!(
            io.timers.borrow().get(&timer_key(&key)),
            Some(&Duration::from_secs(30))
        );
        assert_eq!(
            engine.fired(&timer_key(&key), "workflow-mod").unwrap(),
            Fire::Ended
        );
        assert_eq!(engine.status("short", "one", "host").unwrap(), None);
    }

    #[test]
    fn dev_f_58_failure_text_cannot_bypass_captured_origin() {
        let io = Rc::new(Fake::default());
        let mut registry = Registry::default();
        register(
            &mut registry,
            "failed",
            "v1",
            |_wf: Workflow, _input: u32| async move {
                Err::<u32, Failure>(Failure::Failed("origin ambiguous".into()))
            },
        );
        let engine = Durable::new(Rc::clone(&io) as Rc<dyn Backend>, registry);
        drop(block_on(engine.start("failed", "one", b"1", "owner")).unwrap());
        let key = run_key("failed", "owner", "one");
        *io.origin.borrow_mut() = Some("first".into());
        assert_eq!(
            engine.fired(&timer_key(&key), "workflow-mod").unwrap(),
            Fire::Run
        );
        assert!(
            matches!(block_on(engine.run(&key)), Err(Failure::Failed(message)) if message == "origin ambiguous")
        );
        *io.origin.borrow_mut() = Some("second".into());
        assert!(matches!(
            block_on(engine.start("failed", "one", b"1", "owner")),
            Err(Failure::NotYours)
        ));
    }
}
