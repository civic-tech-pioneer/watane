//! Optional workflow journal and replay engine (TECHNICAL 6.2; S434 4.1-4.3).

use ed25519_compact::sha512::Hash;
use futures::{
    channel::oneshot,
    future::{Either, LocalBoxFuture, select},
    pin_mut,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc, time::Duration};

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
    cursor: u32,
    version: String,
    recovery: Duration,
    sleepers: Rc<RefCell<BTreeMap<String, oneshot::Sender<()>>>>,
    cancels: Rc<RefCell<BTreeMap<String, oneshot::Sender<()>>>>,
}
impl std::fmt::Debug for Workflow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Workflow")
            .field("cursor", &self.cursor)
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
        let n = self.cursor;
        self.cursor = n
            .checked_add(1)
            .ok_or_else(|| Failure::Failed("too many steps".into()))?;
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
            .borrow_mut()
            .insert(self.key.clone(), send_cancel);
        let work = f();
        pin_mut!(work, wait_cancel);
        let result = match select(work, wait_cancel).await {
            Either::Left((result, _)) => result,
            Either::Right(_) => Err(Failure::Cancelled),
        };
        self.cancels.borrow_mut().remove(&self.key);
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
        let n = self.cursor;
        self.cursor = n
            .checked_add(1)
            .ok_or_else(|| Failure::Failed("too many steps".into()))?;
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
            self.sleepers.borrow_mut().insert(self.key.clone(), send);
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
        self.sleepers.borrow_mut().insert(self.key.clone(), wake);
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
        let handler = handler.clone();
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
pub struct Durable {
    io: Rc<dyn Backend>,
    registry: Registry,
    active: RefCell<BTreeMap<String, ()>>,
    waiters: RefCell<BTreeMap<String, Vec<oneshot::Sender<RunResult>>>>,
    checks: RefCell<BTreeMap<String, Check>>,
    sleepers: Rc<RefCell<BTreeMap<String, oneshot::Sender<()>>>>,
    cancels: Rc<RefCell<BTreeMap<String, oneshot::Sender<()>>>>,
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
        Self {
            io,
            registry,
            active: RefCell::new(BTreeMap::new()),
            waiters: RefCell::new(BTreeMap::new()),
            checks: RefCell::new(BTreeMap::new()),
            sleepers: Rc::new(RefCell::new(BTreeMap::new())),
            cancels: Rc::new(RefCell::new(BTreeMap::new())),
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
                let (send_check, recv_check) = oneshot::channel();
                self.arm_check(&key, Check::Join(key.clone(), send_check))?;
                recv_check.await.map_err(|_| Failure::Cancelled)??;
                let (send, recv) = oneshot::channel();
                if let Some(result) = read_head(self.io.as_ref(), &key)?.and_then(|h| h.result) {
                    let _ = send.send(result);
                } else {
                    self.waiters.borrow_mut().entry(key).or_default().push(send);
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
                    self.waiters.borrow_mut().entry(key).or_default().push(send);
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
    fn arm_check(&self, key: &str, check: Check) -> Result<(), Failure> {
        for _ in 0..10 {
            let mut head = read_head(self.io.as_ref(), key)?.ok_or(Failure::UnknownWorkflow)?;
            head.next_check = head
                .next_check
                .checked_add(1)
                .ok_or_else(|| Failure::Failed("check counter exhausted".into()))?;
            let id = format!("wc:{key}:{:016x}", head.next_check);
            write_head(self.io.as_ref(), key, &head)?;
            self.io.after(&id, Duration::ZERO)?;
            match self.io.commit() {
                Ok(()) => {
                    // A conflict cannot leave an alias in the instance's check table.
                    self.checks.borrow_mut().insert(id, check);
                    return Ok(());
                }
                Err(Failure::Conflict) => continue,
                Err(error) => return Err(error),
            }
        }
        Err(Failure::Conflict)
    }
    fn notify(&self, key: &str, result: RunResult) {
        for waiter in self.waiters.borrow_mut().remove(key).unwrap_or_default() {
            let _ = waiter.send(result.clone());
        }
    }
    /// Checks the origin from the timer, never from a caller argument.
    pub fn fired(&self, timer: &str, own_identity: &str) -> Result<Fire, Failure> {
        let pending_check = { self.checks.borrow_mut().remove(timer) };
        if let Some(check) = pending_check {
            let origin = self.io.firing_origin()?.ok_or(Failure::NotYours)?;
            let (key, answer, cancel) = match check {
                Check::Join(key, answer) => (key, answer, false),
                Check::Cancel(key, answer) => (key, answer, true),
            };
            let mut head = read_head(self.io.as_ref(), &key)?.ok_or(Failure::UnknownWorkflow)?;
            if head.origin.is_none() {
                self.checks.borrow_mut().insert(
                    timer.to_owned(),
                    if cancel {
                        Check::Cancel(key, answer)
                    } else {
                        Check::Join(key, answer)
                    },
                );
                self.io.after(timer, Duration::from_secs(1))?;
                self.io.commit()?;
                return Ok(Fire::Ended);
            }
            if head.origin.as_deref() != Some(&origin) {
                let _ = answer.send(Err(Failure::NotYours));
                return Ok(Fire::Ended);
            }
            if cancel {
                head.status = Status::Cancelled;
                head.result = Some(Err(Failure::Cancelled));
                write_head(self.io.as_ref(), &key, &head)?;
                self.io.cancel_timer(&timer_key(&key))?;
                self.io.commit()?;
                self.notify(&key, Err(Failure::Cancelled));
                if let Some(wake) = self.sleepers.borrow_mut().remove(&key) {
                    let _ = wake.send(());
                }
                if let Some(cancel) = self.cancels.borrow_mut().remove(&key) {
                    let _ = cancel.send(());
                }
            } else if head.status == Status::WaitingForOwner {
                head.status = Status::Running(head.steps);
                write_head(self.io.as_ref(), &key, &head)?;
                self.io.after(&timer_key(&key), Duration::ZERO)?;
                self.io.commit()?;
            }
            let _ = answer.send(Ok(()));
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
                for n in 0..head.steps {
                    self.io.delete(&step_key(key, n))?;
                }
                self.io.delete(&head_key(key))?;
                self.io.commit()?;
            }
            return Ok(Fire::Ended);
        }
        let origin = self.io.firing_origin()?.ok_or(Failure::NotYours)?;
        if head.origin.is_none() {
            if origin == own_identity && head.owner != own_identity {
                self.io.delete(&head_key(key))?;
                self.io.cancel_timer(&timer_key(key))?;
                self.io.commit()?;
                self.notify(key, Err(Failure::Failed("origin ambiguous".into())));
                return Ok(Fire::Ended);
            }
            head.origin = Some(origin.clone());
            write_head(self.io.as_ref(), key, &head)?;
            self.io.after(&timer_key(key), Duration::from_secs(60))?;
            self.io.commit()?;
        } else if head.origin.as_deref() != Some(&origin) {
            head.status = Status::WaitingForOwner;
            write_head(self.io.as_ref(), key, &head)?;
            self.io.cancel_timer(&timer_key(key))?;
            self.io.commit()?;
            return Ok(Fire::WaitingForOwner);
        }
        if self.active.borrow().contains_key(key) {
            if let Some(wake) = self.sleepers.borrow_mut().remove(key) {
                let recovery = self
                    .registry
                    .version(&head.workflow, &head.version)
                    .ok_or(Failure::UnknownWorkflow)?
                    .recovery;
                self.io.after(&timer_key(key), recovery)?;
                self.io.commit()?;
                let _ = wake.send(());
                return Ok(Fire::AlreadyRunning);
            }
            self.io.after(&timer_key(key), Duration::from_secs(60))?;
            self.io.commit()?;
            return Ok(Fire::AlreadyRunning);
        }
        let Some(reg) = self.registry.version(&head.workflow, &head.version) else {
            head.status = Status::Failed("version".into());
            head.result = Some(Err(Failure::Failed("version".into())));
            write_head(self.io.as_ref(), key, &head)?;
            self.io.cancel_timer(&timer_key(key))?;
            self.io.commit()?;
            self.notify(key, Err(Failure::Failed("version".into())));
            return Ok(Fire::Ended);
        };
        head.attempts += 1;
        if head.attempts >= reg.attempts {
            head.status = Status::Failed("recovery".into());
            head.result = Some(Err(Failure::Failed("recovery".into())));
            write_head(self.io.as_ref(), key, &head)?;
            self.io.cancel_timer(&timer_key(key))?;
            self.io.commit()?;
            self.notify(key, Err(Failure::Failed("recovery".into())));
            return Ok(Fire::Ended);
        }
        write_head(self.io.as_ref(), key, &head)?;
        self.io.after(&timer_key(key), reg.recovery)?;
        self.io.commit()?;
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
        self.active.borrow_mut().insert(key.into(), ());
        let wf = Workflow {
            io: self.io.clone(),
            key: key.into(),
            cursor: 0,
            version: reg.version.clone(),
            recovery: reg.recovery,
            sleepers: self.sleepers.clone(),
            cancels: self.cancels.clone(),
        };
        let result = (reg.handler)(wf, head.input).await;
        self.active.borrow_mut().remove(key);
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
        std::thread_local! {
            static WATANE_DURABLE: std::cell::RefCell<Option<std::rc::Rc<$crate::Durable>>> = const { std::cell::RefCell::new(None) };
        }
        fn durable_engine() -> std::rc::Rc<$crate::Durable> {
            WATANE_DURABLE.with(|slot| {
                let mut slot = slot.borrow_mut();
                std::rc::Rc::clone(slot.get_or_insert_with(|| {
                    std::rc::Rc::new($crate::Durable::new(std::rc::Rc::new(DurableHostBackend), $registry))
                }))
            })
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
                let (writer, reader) = wit_future::new(|| Err(exports::watane::workflow::workflow::Failure::Cancelled));
                let owner = watane::host::caller::identity().map_err(|e| $crate::Failure::Failed(format!("caller: {e:?}")));
                let engine = durable_engine();
                let wait = match owner {
                    Ok(owner) => engine.start(&workflow, &id, &input, &owner).await,
                    Err(error) => Err(error),
                };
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
                let Ok(own) = watane::host::caller::self_identity() else { return; };
                if matches!(engine.fired(&id, &own), Ok($crate::Fire::Run)) {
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
    use futures::{executor::block_on, future::pending, task::noop_waker};
    use std::{
        pin::Pin,
        task::{Context, Poll},
    };

    #[derive(Default)]
    struct Fake {
        state: RefCell<BTreeMap<String, Vec<u8>>>,
        pending: RefCell<BTreeMap<String, Option<Vec<u8>>>>,
        conflicts: RefCell<u32>,
        timers: RefCell<BTreeMap<String, Duration>>,
        origin: RefCell<Option<String>>,
        now: RefCell<u64>,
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
    fn registry(calls: Rc<RefCell<u32>>) -> Registry {
        let mut registry = Registry::default();
        register(
            &mut registry,
            "review",
            "v1",
            move |mut wf: Workflow, input: u32| {
                let calls = calls.clone();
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
        let first = Durable::new(io.clone(), registry(calls.clone()));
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
        let restarted = Durable::new(io.clone(), registry(calls.clone()));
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
        assert_eq!(
            restarted.fired(&check, "workflow-mod").unwrap(),
            Fire::Ended
        );
        let result_b = block_on(rejoin).unwrap();
        assert_eq!(block_on(result_b).unwrap().unwrap(), b"3");
        assert!(block_on(result_a).is_err()); // old instance's memory future died on restart
    }

    #[test]
    // DEV-F-58 (part): own-identity fallback is refused before a step.
    fn dev_f_58_fallback_is_refused() {
        let io = Rc::new(Fake::default());
        let engine = Durable::new(io.clone(), registry(Rc::new(RefCell::new(0))));
        let _ = block_on(engine.start("review", "one", b"1", "owner")).unwrap();
        let key = run_key("review", "owner", "one");
        *io.origin.borrow_mut() = Some("workflow-mod".into());
        assert_eq!(
            engine.fired(&timer_key(&key), "workflow-mod").unwrap(),
            Fire::Ended
        );
        assert_eq!(engine.status("review", "one", "owner").unwrap(), None);
        assert!(block_on(engine.start("review", "one", b"2", "owner")).is_ok());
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
        let engine = Durable::new(io.clone(), registry);
        let _ = block_on(engine.start("review", "one", b"1", "owner")).unwrap();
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
        let engine = Durable::new(io.clone(), registry(calls.clone()));
        let _ = block_on(engine.start("review", "one", b"1", "owner")).unwrap();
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
        let restarted = Durable::new(io.clone(), registry(calls));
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
        let engine = Durable::new(io.clone(), registry(Rc::new(RefCell::new(0))));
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
            .filter(|k| k.starts_with("wc:"))
            .last()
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
            .filter(|k| k.starts_with("wc:"))
            .last()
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
        let engine = Durable::new(io.clone(), registry(Rc::new(RefCell::new(0))));
        let _ = block_on(engine.start("review", "one", b"1", "middle")).unwrap();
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
        let _ = block_on(join).unwrap();
    }

    // DEV-F-57 (part): replay refuses a version no longer registered by the maker.
    #[test]
    fn dev_f_57_unregistered_version_fails_replay() {
        let io = Rc::new(Fake::default());
        let first = Durable::new(io.clone(), registry(Rc::new(RefCell::new(0))));
        let _ = block_on(first.start("review", "one", b"1", "owner")).unwrap();
        drop(first);
        let mut newer = Registry::default();
        register(
            &mut newer,
            "review",
            "v2",
            |_wf: Workflow, input: u32| async move { Ok::<u32, Failure>(input) },
        );
        let restarted = Durable::new(io.clone(), newer);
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
        let seen = calls.clone();
        register(
            &mut registry,
            "once",
            "v1",
            move |mut wf: Workflow, input: u32| {
                let seen = seen.clone();
                async move {
                    wf.step("outside", || async move {
                        *seen.borrow_mut() += 1;
                        Ok::<u32, Failure>(input + 1)
                    })
                    .await
                }
            },
        );
        let engine = Durable::new(io.clone(), registry);
        let _ = block_on(engine.start("once", "one", b"1", "owner")).unwrap();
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
        let engine = Durable::new(io.clone(), registry);
        let _ = block_on(engine.start("wait", "one", b"1", "owner")).unwrap();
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
}
