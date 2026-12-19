//! `watane-host`, the security core that installs and runs mods (TECHNICAL 2.1):
//! `Host`, its modes and the crate's re-exports.

pub const ASYNC_HOST_WIT: &str = include_str!("../wit/v0.2.0/host.wit");
pub const WATANE_JS: &str = include_str!("watane.js");

mod agent;
pub use agent::accounts::{Account, AccountError, AccountSource, JudgeAccount, judge_origin};
pub use agent::consent::{Consent, ConsentAnswer, ConsentRequest};
#[cfg(all(watane_dev_profile, debug_assertions))]
pub use agent::http::TestNet;
#[cfg(all(watane_dev_profile, debug_assertions))]
pub use followed_read::FollowedReadTestNet;
mod api;
mod bus;
mod catalog;
mod confirm;
mod env;
pub use env::EnvFixture;
mod error;
mod followed_read;
pub use confirm::{
    Answer, Ask, Confirm, FollowedKey, FollowedKeyError, FollowedKeySource, FollowedReadError,
    FollowedReadRow, FollowedReadSource, InstallRequest, Installed, ManageOutcome, ManageRequest,
    Reduction, RequestId, Requester,
};
mod harness;
mod home;
mod identity_sign;
mod manage;
mod pages;
mod preview_caller;
/// Check a caller-scope fixture with the same parser that the preview host uses.
pub fn validate_caller_scope_fixture(bytes: &[u8]) -> Result<(), HostError> {
    preview_caller::parse(bytes).map(|_| ())
}
pub mod picked_folder;
mod runtime;
mod server;
mod state;
mod tools;
pub use runtime::limits::Limits;
pub use tools::{FunctionInfo, Handle, Token, TokenId, TokenInfo, ToolsetName};

#[cfg(feature = "test-streams")]
pub use agent::streams::TestClock;
pub use catalog::{
    Bind, Change, GrantState, InstalledMod, LinkKind, LinkView, MissingProvider, Plan, PlanEdge,
    PlanEntry, Source,
};
pub use error::{CallCode, CallError, HostError, Limit, VerifyCheck};
pub use harness::{
    EventRecord, Fakes, Harness, ManageRecord, Outcome, RequestRecord, StateAwaitWarning,
};
pub use home::{LocalName, RunInfo, default_home};
pub use identity_sign::{IdentitySignAsk, IdentitySignError, IdentitySignResult, IdentitySigner};
use serde::{Deserialize, Serialize};
pub use server::Served;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
pub use watane_log;
pub use watane_pkg;

pub const DEFAULT_PORT: u16 = 47341;

#[derive(Clone)]
pub enum Mode {
    Home { app: Option<Arc<dyn Confirm>> },
    Preview,
}
impl std::fmt::Debug for Mode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Home { app } => f.debug_struct("Home").field("app", &app.is_some()).finish(),
            Self::Preview => f.write_str("Preview"),
        }
    }
}
impl Mode {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::Home { .. } => "home",
            Self::Preview => "preview",
        }
    }
    pub(crate) fn has_app(&self) -> bool {
        matches!(self, Self::Home { app: Some(_) })
    }
}

#[derive(Debug)]
pub(crate) struct PageConnection {
    local: LocalName,
    sender: tokio::sync::mpsc::Sender<String>,
}

#[derive(Debug)]
pub struct Host {
    catalog: Mutex<catalog::Catalog>,
    serving: AtomicBool,
    port: std::sync::atomic::AtomicU16,
    pub(crate) installing: tokio::sync::Mutex<()>,
    engine: Arc<wasmtime::Engine>,
    limits: Limits,
    state: state::State,
    #[cfg(test)]
    timer_now_for_test: std::sync::atomic::AtomicU64,
    call_locks: Mutex<std::collections::BTreeMap<String, Arc<CallLock>>>,
    /// One component-model async actor and store per enabled 0.2.0 mod.
    async_instances: runtime::async_instance::AsyncInstances,
    /// Transient page readers of 0.2.0 provider streams (6.6).
    reader_streams: runtime::reader_stream::ReaderStreams,
    inbound: Arc<runtime::limits::InboundMeter>,
    /// Connection-owned component-model results. A channel close cancels them.
    page_handles: Mutex<
        std::collections::HashMap<String, std::collections::HashMap<String, Arc<CallInterrupt>>>,
    >,
    /// Calls launched by a page channel before they return a page handle. Closing the channel
    /// signals these tasks as well as the handles they may later return (6.6 step 7).
    page_calls: Mutex<std::collections::HashMap<String, Vec<Arc<CallInterrupt>>>>,
    page_connections: Mutex<std::collections::HashMap<String, PageConnection>>,
    /// Active byte pipes keyed by the consumer's Call link for withdrawal fences.
    async_pipes: Mutex<
        Vec<(
            LocalName,
            watane_pkg::InterfaceName,
            std::sync::Weak<CallInterrupt>,
        )>,
    >,
    /// One interruption flag per installed identity. A disable leaves the old flag set;
    /// re-enable starts with a new flag so an old call cannot resume.
    call_interrupts: Mutex<std::collections::BTreeMap<String, Arc<CallInterrupt>>>,
    /// The chains in flight, and the gate of 19.2 (Commit): a call checks the limits and queues
    /// its effect, and a chain takes its log to apply it, under this lock.
    chains: Mutex<Vec<std::sync::Weak<runtime::call::Chain>>>,
    /// Held by `remove` from its start to its end: an install of a local name waits for the
    /// removal of that name to finish (4.4).
    removes: Mutex<()>,
    bus: bus::PageBus,
    tools: Mutex<tools::Tools>,
    weak: std::sync::Weak<Host>,
    events: runtime::call::Deliveries,
    fakes: Mutex<Option<Fakes>>,
    requests: Mutex<manage::Requests>,
    /// Harness only: the fake requests answered so far (6.10).
    manage_serial: std::sync::atomic::AtomicUsize,
    /// Streams and page connections (19.2).
    hub: Arc<agent::streams::Hub>,
    access: Mutex<std::collections::HashMap<String, agent::access::Open>>,
    v2_access: Mutex<std::collections::HashMap<String, Arc<agent::access::Direct>>>,
    fake_access: Mutex<std::collections::HashMap<&'static str, ConsentAnswer>>,
    /// Timers (19.6).
    timers: Arc<agent::timers::Timers>,
    /// The start number of this open (19.1, `host-info`).
    generation: u64,
    /// The live `claude` runs (19.3).
    sessions: Arc<agent::claude::Sessions>,
    /// Host-defined 0.2.0 session resources and their component readers.
    v2_sessions: agent::v2::Sessions,
    v2_toolsets: agent::v2::Toolsets,
    /// A preview only: the program run in place of `claude` (19.9).
    fake_claude: Mutex<Option<PathBuf>>,
    followed_keys_fixture: Mutex<Option<Vec<FollowedKey>>>,
    followed_read_fixture: Mutex<Option<Vec<followed_read::FixtureRow>>>,
    env_fixture: Mutex<std::collections::BTreeMap<String, String>>,
    preview_callers: Mutex<std::collections::BTreeMap<LocalName, preview_caller::PreviewCaller>>,
    #[cfg(all(watane_dev_profile, debug_assertions))]
    followed_read_net: Mutex<Option<FollowedReadTestNet>>,
    /// Harness only: the asks that an `identity-sign` fake received (2.6, P17).
    fake_identity_asks: Mutex<Vec<IdentitySignAsk>>,
    /// The handles of `agent-tools` (19.5).
    handles: Arc<agent::tools::Handles>,
    /// The live streams of `https-stream` (19.4).
    /// Live 0.2.0 account requests, stopped when an account or consent changes.
    v2_accounts: Arc<agent::v2_accounts::Live>,
    /// Tests only: the names that `https-stream` connects to a local address (19.9).
    #[cfg(all(watane_dev_profile, debug_assertions))]
    test_net: Mutex<Option<TestNet>>,
    /// Tests only: holds the runs of agent tools just before their authority is read (19.9).
    #[cfg(feature = "test-streams")]
    agent_gate: agent::tools::AgentGate,
    // Fields drop in declaration order. Keep the home lock until all other fields,
    // including the state database, have been dropped.
    home: home::Home,
}

/// One generation of a mod's calls. The watch signal also wakes a blocking WASI poll.
#[derive(Debug)]
struct CallInterrupt {
    stopped: AtomicBool,
    signal: tokio::sync::watch::Sender<bool>,
    reply: tokio::sync::watch::Sender<bool>,
    children: Mutex<Vec<std::sync::Weak<CallInterrupt>>>,
}
impl CallInterrupt {
    fn new() -> Self {
        let (signal, _) = tokio::sync::watch::channel(false);
        let (reply, _) = tokio::sync::watch::channel(true);
        Self {
            stopped: AtomicBool::new(false),
            signal,
            reply,
            children: Mutex::new(Vec::new()),
        }
    }
    fn reply_pending(&self) {
        self.reply.send_replace(false);
    }
    fn reply_sent(&self) {
        self.reply.send_replace(true);
    }
    async fn wait_for_reply(&self) {
        let mut reply = self.reply.subscribe();
        if !*reply.borrow() {
            let _ = reply.changed().await;
        }
    }
    fn load(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }
    fn stop(&self) {
        if self.stopped.swap(true, Ordering::AcqRel) {
            return;
        }
        self.signal.send_replace(true);
        let children: Vec<_> = self
            .children
            .lock()
            .expect("call children lock poisoned")
            .iter()
            .filter_map(std::sync::Weak::upgrade)
            .collect();
        for child in children {
            child.stop();
        }
    }
    fn add_child(&self, child: &Arc<CallInterrupt>) {
        let mut children = self.children.lock().expect("call children lock poisoned");
        if self.load() {
            drop(children);
            child.stop();
        } else {
            children.retain(|child| child.strong_count() > 0);
            children.push(Arc::downgrade(child));
        }
    }
    async fn cancelled(&self) {
        let mut signal = self.signal.subscribe();
        if *signal.borrow() {
            return;
        }
        let _ = signal.changed().await;
    }
}

/// A mod's serial call gate. A disable wakes calls queued at the gate without
/// waiting for the call holding it to return.
#[derive(Debug, Default)]
struct CallLock {
    held: Mutex<bool>,
    wake: Condvar,
}
struct CallGuard<'a>(&'a CallLock);
impl CallLock {
    fn lock(&self, interrupt: &CallInterrupt) -> Result<CallGuard<'_>, CallError> {
        let mut held = self.held.lock().expect("call lock poisoned");
        while *held {
            if interrupt.load() {
                return Err(CallError::new(
                    CallCode::Disabled,
                    "mod disabled or removed while waiting",
                ));
            }
            held = self.wake.wait(held).expect("call lock poisoned");
        }
        if interrupt.load() {
            return Err(CallError::new(
                CallCode::Disabled,
                "mod disabled or removed while waiting",
            ));
        }
        *held = true;
        Ok(CallGuard(self))
    }
    fn hold(&self) -> CallGuard<'_> {
        let mut held = self.held.lock().expect("call lock poisoned");
        while *held {
            held = self.wake.wait(held).expect("call lock poisoned");
        }
        *held = true;
        CallGuard(self)
    }
    fn wake(&self) {
        let _held = self.held.lock().expect("call lock poisoned");
        self.wake.notify_all();
    }
}
impl Drop for CallGuard<'_> {
    fn drop(&mut self) {
        *self.0.held.lock().expect("call lock poisoned") = false;
        self.0.wake.notify_all();
    }
}

/// A removal may fail after interrupting a call. Keep a fresh token available for
/// later calls if the old mod is still installed.
struct ResetCallInterrupt<'a> {
    host: &'a Host,
    identity: String,
}
impl Drop for ResetCallInterrupt<'_> {
    fn drop(&mut self) {
        self.host
            .call_interrupts
            .lock()
            .expect("call interrupt lock poisoned")
            .remove(&self.identity);
    }
}

impl Host {
    #[cfg(feature = "test-streams")]
    pub fn test_legacy_page_connection_count(&self) -> usize {
        self.hub.connection_count()
    }
    pub fn env_names(&self, prefix: &str) -> Vec<String> {
        let names: Vec<String> = if self.is_preview() {
            self.env_fixture
                .lock()
                .expect("env fixture lock poisoned")
                .keys()
                .cloned()
                .collect()
        } else {
            std::env::vars_os()
                .filter_map(|(name, _)| name.into_string().ok())
                .collect()
        };
        let mut names: Vec<_> = names
            .into_iter()
            .filter(|name| {
                name.starts_with(prefix)
                    && watane_pkg::env::valid_name(name)
                    && !watane_pkg::env::protected_name(name)
            })
            .collect();
        names.sort();
        names.dedup();
        names
    }
    pub(crate) fn env_value(&self, name: &str) -> Option<String> {
        // The linker checks the live prefix and protected-name registry before calling this.
        if self.is_preview() {
            self.env_fixture
                .lock()
                .expect("env fixture lock poisoned")
                .get(name)
                .cloned()
        } else {
            std::env::var(name).ok()
        }
    }
    pub fn set_env_fixture(&self, path: &Path) -> Result<(), HostError> {
        if !self.is_preview() {
            return Err(HostError::BadRequest(
                "env fixture requires preview mode".into(),
            ));
        }
        if self.serving.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(HostError::BadRequest(
                "env fixture must be set before serving".into(),
            ));
        }
        let bytes =
            std::fs::read(path).map_err(|e| HostError::BadRequest(format!("env fixture: {e}")))?;
        let mut deserializer = serde_json::Deserializer::from_slice(&bytes);
        let env::EnvFixture(values) = serde::Deserialize::deserialize(&mut deserializer)
            .map_err(|e| HostError::BadRequest(format!("env fixture: {e}")))?;
        deserializer
            .end()
            .map_err(|e| HostError::BadRequest(format!("env fixture: {e}")))?;
        *self.env_fixture.lock().expect("env fixture lock poisoned") = values;
        Ok(())
    }
    /// Load provider caller identities and approved scopes for a preview only.
    pub fn set_caller_scope_fixture(&self, path: &Path) -> Result<(), HostError> {
        if !self.is_preview() {
            return Err(HostError::BadRequest(
                "caller scope fixture requires preview mode".into(),
            ));
        }
        if self.serving.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(HostError::BadRequest(
                "caller scope fixture must be set before serving".into(),
            ));
        }
        let bytes = std::fs::read(path)
            .map_err(|error| HostError::BadRequest(format!("caller scope fixture: {error}")))?;
        let values = preview_caller::parse(&bytes)?;
        *self
            .preview_callers
            .lock()
            .expect("preview caller fixture lock poisoned") = values;
        Ok(())
    }
    pub(crate) fn preview_caller(
        &self,
        local: &LocalName,
    ) -> Option<preview_caller::PreviewCaller> {
        self.is_preview()
            .then(|| {
                self.preview_callers
                    .lock()
                    .expect("preview caller fixture lock poisoned")
                    .get(local)
                    .cloned()
            })
            .flatten()
    }
    #[cfg(all(watane_dev_profile, debug_assertions))]
    pub fn set_followed_read_test_net(&self, net: FollowedReadTestNet) {
        *self
            .followed_read_net
            .lock()
            .expect("followed read net lock poisoned") = Some(net);
    }
    pub fn set_followed_read_fixture(&self, path: &Path) -> Result<(), HostError> {
        if !self.is_preview() {
            return Err(HostError::BadRequest(
                "followed read fixture requires preview mode".into(),
            ));
        }
        let rows = followed_read::read_fixture(path)?;
        *self
            .followed_read_fixture
            .lock()
            .expect("followed read fixture lock poisoned") = Some(rows);
        Ok(())
    }
    pub fn set_followed_keys_fixture(&self, path: &Path) -> Result<(), HostError> {
        if !self.is_preview() {
            return Err(HostError::BadRequest(
                "followed keys fixture requires preview mode".into(),
            ));
        }
        let bytes = std::fs::read(path)
            .map_err(|e| HostError::BadRequest(format!("followed keys fixture: {e}")))?;
        let keys: Vec<FollowedKey> = serde_json::from_slice(&bytes)
            .map_err(|e| HostError::BadRequest(format!("followed keys fixture: {e}")))?;
        let mut seen = std::collections::BTreeSet::new();
        if keys
            .iter()
            .any(|key| key.key.is_empty() || !seen.insert(key.key.clone()))
        {
            return Err(HostError::BadRequest(
                "followed keys fixture has an empty or duplicate key".into(),
            ));
        }
        *self
            .followed_keys_fixture
            .lock()
            .expect("followed keys fixture lock poisoned") = Some(keys);
        Ok(())
    }
    pub fn open(path: &Path, mode: Mode, limits: Limits) -> Result<Arc<Self>, HostError> {
        let home = home::Home::open(path, mode)?;
        picked_folder::FolderStore::new(&home.path).map_err(|e| HostError::BadHome {
            path: home.path.clone(),
            reason: format!("folder parent: {e:?}"),
        })?;
        // Step 11 (3.1 step 3): the groups that a crashed host left, and `runs/`.
        agent::claude::run::clean_runs(&home.path);
        let engine = Arc::new(runtime::engine()?);
        let mut catalog = catalog::Catalog::open(&home.path, &engine)?;
        catalog.retry_orphans(&home.path);
        let state = state::State::open(&home.path)?;
        state
            .sweep_timers(
                &catalog
                    .mods
                    .iter()
                    .map(|m| (state::mod_id(&m.identity), m.identity.as_str()))
                    .collect(),
            )
            .map_err(|e| HostError::Internal(format!("cannot recover timers: {}", e.message)))?;
        let tools = tools::Tools::open(&home.path)?;
        let generation = state.next_generation()?;
        let host = Arc::new_cyclic(|weak| Self {
            weak: std::sync::Weak::<Host>::clone(weak),
            events: runtime::call::Deliveries::default(),
            fakes: Mutex::new(None),
            requests: Mutex::new(manage::Requests::default()),
            manage_serial: std::sync::atomic::AtomicUsize::new(0),
            hub: agent::streams::Hub::new(),
            page_handles: Mutex::new(std::collections::HashMap::new()),
            reader_streams: runtime::reader_stream::ReaderStreams::default(),
            page_calls: Mutex::new(std::collections::HashMap::new()),
            page_connections: Mutex::new(std::collections::HashMap::new()),
            async_pipes: Mutex::new(Vec::new()),
            inbound: Arc::default(),
            access: Mutex::new(std::collections::HashMap::new()),
            v2_access: Mutex::new(std::collections::HashMap::new()),
            fake_access: Mutex::new(std::collections::HashMap::new()),
            timers: agent::timers::Timers::new(),
            generation,
            sessions: Arc::default(),
            v2_sessions: agent::v2::Sessions::default(),
            v2_toolsets: agent::v2::Toolsets::default(),
            handles: Arc::default(),
            v2_accounts: Arc::default(),
            #[cfg(all(watane_dev_profile, debug_assertions))]
            test_net: Mutex::new(None),
            #[cfg(feature = "test-streams")]
            agent_gate: agent::tools::AgentGate::default(),
            fake_claude: Mutex::new(None),
            followed_keys_fixture: Mutex::new(None),
            followed_read_fixture: Mutex::new(None),
            env_fixture: Mutex::new(std::collections::BTreeMap::new()),
            preview_callers: Mutex::new(std::collections::BTreeMap::new()),
            #[cfg(all(watane_dev_profile, debug_assertions))]
            followed_read_net: Mutex::new(None),
            fake_identity_asks: Mutex::new(Vec::new()),
            tools: Mutex::new(tools),
            bus: bus::PageBus::new(1024),
            state,
            #[cfg(test)]
            timer_now_for_test: std::sync::atomic::AtomicU64::new(0),
            call_locks: Mutex::new(std::collections::BTreeMap::new()),
            async_instances: runtime::async_instance::AsyncInstances::new(),
            call_interrupts: Mutex::new(std::collections::BTreeMap::new()),
            chains: Mutex::new(Vec::new()),
            removes: Mutex::new(()),
            engine,
            limits,
            home,
            catalog: Mutex::new(catalog),
            serving: AtomicBool::new(false),
            port: std::sync::atomic::AtomicU16::new(0),
            installing: tokio::sync::Mutex::new(()),
        });
        host.hub.start(&host)?;
        host.timers.start(&host)?;
        Ok(host)
    }

    /// Blocking. The calling thread needs a 16 MiB stack.
    pub fn call(
        &self,
        caller: &Caller,
        local: &LocalName,
        function: &str,
        args: serde_json::Value,
    ) -> Result<serde_json::Value, CallError> {
        self.call_outcome(caller, local, function, args, true)
            .map(|outcome| outcome.value)
    }

    pub(crate) fn call_outcome(
        &self,
        caller: &Caller,
        local: &LocalName,
        function: &str,
        args: serde_json::Value,
        publish: bool,
    ) -> Result<Outcome, CallError> {
        runtime::call::run(self, caller, local, function, args, publish, false)
    }
    pub async fn call_async(
        self: &Arc<Self>,
        caller: Caller,
        local: LocalName,
        function: String,
        args: serde_json::Value,
    ) -> Result<serde_json::Value, CallError> {
        self.call_connection(caller, local, function, args, None)
            .await
    }
    /// An agent's tool of a handle token (19.5): `call_async` as the handle's origin client, after
    /// the decision of Authority at the run.
    pub(crate) async fn call_agent_async(
        self: &Arc<Self>,
        run: agent::tools::AgentRun,
        handle: Handle,
        local: LocalName,
        function: String,
        args: serde_json::Value,
    ) -> Result<serde_json::Value, agent::tools::AgentFailure> {
        let host = Arc::clone(self);
        let (tx, rx) = tokio::sync::oneshot::channel();
        std::thread::Builder::new()
            .name("watane-call".into())
            .stack_size(16 << 20)
            .spawn(move || {
                let result = runtime::call::run_agent(&host, &run, handle, &local, &function, args);
                drop(host);
                let _ = tx.send(result);
            })
            .map_err(|e| agent::tools::AgentFailure::Call(CallError::internal(e)))?;
        rx.await
            .map_err(|e| agent::tools::AgentFailure::Call(CallError::internal(e)))?
    }
    /// `call_async` of a page call that names its `/events` connection (8.2).
    pub(crate) async fn call_connection(
        self: &Arc<Self>,
        caller: Caller,
        local: LocalName,
        function: String,
        args: serde_json::Value,
        connection: Option<String>,
    ) -> Result<serde_json::Value, CallError> {
        self.call_connection_cancel(caller, local, function, args, connection, None)
            .await
    }

    pub(crate) async fn call_connection_cancel(
        self: &Arc<Self>,
        caller: Caller,
        local: LocalName,
        function: String,
        args: serde_json::Value,
        connection: Option<String>,
        cancel: Option<Arc<CallInterrupt>>,
    ) -> Result<serde_json::Value, CallError> {
        let host = Arc::clone(self);
        let (tx, rx) = tokio::sync::oneshot::channel();
        std::thread::Builder::new()
            .name("watane-call".into())
            .stack_size(16 << 20)
            .spawn(move || {
                let result = runtime::call::run_connection_cancel(
                    &host, &caller, &local, &function, args, true, false, connection, cancel,
                )
                .map(|outcome| outcome.value);
                drop(host);
                let _ = tx.send(result);
            })
            .map_err(CallError::internal)?;
        rx.await.map_err(CallError::internal)?
    }

    pub(crate) fn begin_page_call(&self, connection: &str) -> Arc<CallInterrupt> {
        let cancel = Arc::new(CallInterrupt::new());
        cancel.reply_pending();
        self.page_calls
            .lock()
            .expect("page calls lock poisoned")
            .entry(connection.to_owned())
            .or_default()
            .push(Arc::clone(&cancel));
        cancel
    }

    pub(crate) fn finish_page_call(&self, connection: &str, cancel: &Arc<CallInterrupt>) {
        let mut calls = self.page_calls.lock().expect("page calls lock poisoned");
        if let Some(active) = calls.get_mut(connection) {
            active.retain(|entry| !Arc::ptr_eq(entry, cancel));
            if active.is_empty() {
                calls.remove(connection);
            }
        }
    }

    pub(crate) fn close_page_calls(&self, connection: &str) {
        let calls = self
            .page_calls
            .lock()
            .expect("page calls lock poisoned")
            .remove(connection);
        if let Some(calls) = calls {
            for cancel in calls {
                cancel.stop();
            }
        }
    }

    /// A preview only (else `bad_request`): the program that every `claude-code` and
    /// `claude-code-shell` start runs in place of `claude` (19.9).
    pub fn set_fake_claude(&self, program: &Path) -> Result<(), HostError> {
        if !self.is_preview() {
            return Err(HostError::BadRequest(
                "a fake claude can be set in a preview only".into(),
            ));
        }
        *self
            .fake_claude
            .lock()
            .expect("lock poisoned: another thread panicked while holding it") =
            Some(program.to_path_buf());
        Ok(())
    }

    pub fn home(&self) -> &Path {
        &self.home.path
    }
    pub fn is_preview(&self) -> bool {
        matches!(self.home.mode, Mode::Preview)
    }

    pub fn install_folders(
        &self,
        folders: &[PathBuf],
        port: u16,
    ) -> Result<Vec<InstalledMod>, HostError> {
        let plan = self.plan(folders.iter().cloned().map(Source::Folder).collect())?;
        if plan.needs_confirmation() {
            return Err(HostError::Refused(
                "use install with the app to confirm the install".into(),
            ));
        }
        self.commit_plan(plan, &[], port)
    }
    pub fn plan(&self, sources: Vec<Source>) -> Result<Plan, HostError> {
        self.plan_with(sources, vec![])
    }
    pub fn plan_with(&self, sources: Vec<Source>, binds: Vec<Bind>) -> Result<Plan, HostError> {
        self.catalog
            .lock()
            .expect("lock poisoned: another thread panicked while holding it")
            .plan_with(
                self.home(),
                &sources,
                &self.engine,
                &self.state,
                self.is_preview(),
                false,
                &binds,
            )
    }
    pub async fn install(
        &self,
        plan: Plan,
        requester: Requester,
    ) -> Result<Vec<InstalledMod>, HostError> {
        let _install = self.installing.lock().await;
        self.install_locked(plan, requester).await
    }
    /// A participant-started import into a newly created home (4.3, 12.1). In a home whose
    /// catalog revision is 0 it skips `Confirm::install` when the app's one-shot answer for
    /// `plan.initial_digest(&withhold)` is yes; every other case asks as `install_existing_configuration`.
    pub async fn install_initial_configuration(
        &self,
        plan: Plan,
        withhold: Vec<(LocalName, watane_pkg::Grant)>,
    ) -> Result<Vec<InstalledMod>, HostError> {
        let _install = self.installing.lock().await;
        let initial = {
            let catalog = self
                .catalog
                .lock()
                .expect("lock poisoned: another thread panicked while holding it");
            catalog.validate(&plan, self.home())?;
            catalog.revision() == 0
        };
        let Mode::Home { app: Some(app) } = &self.home.mode else {
            return self.install_asked(plan, Requester::App).await;
        };
        if !initial {
            return self.install_asked(plan, Requester::App).await;
        }
        for entry in plan.entries() {
            if !matches!(entry.change, Change::New) || entry.release.is_none() {
                return Err(HostError::Refused(format!(
                    "{} is not a new verified release",
                    entry.local
                )));
            }
        }
        for (local, grant) in &withhold {
            let declared = plan
                .entries()
                .iter()
                .any(|e| e.local == *local && e.grants.contains(grant));
            if !declared {
                return Err(HostError::Refused(format!(
                    "{local} does not declare a withheld grant"
                )));
            }
        }
        if !app.initial_configuration(plan.initial_digest(&withhold)) {
            return self.install_asked(plan, Requester::App).await;
        }
        self.finish_install(plan, Requester::App, withhold, None)
    }
    /// An import into a continuing home: always asks with `Confirm::install`, also when every
    /// entry is unchanged (4.3, 12.1).
    pub async fn install_existing_configuration(
        &self,
        plan: Plan,
    ) -> Result<Vec<InstalledMod>, HostError> {
        let _install = self.installing.lock().await;
        self.install_asked(plan, Requester::App).await
    }
    /// `install_locked` that asks even when the plan needs no confirmation.
    async fn install_asked(
        &self,
        plan: Plan,
        requester: Requester,
    ) -> Result<Vec<InstalledMod>, HostError> {
        self.install_checked(plan, requester, true).await
    }
    /// The caller holds `installing` (section 11: `/api/install` plans under it).
    pub(crate) async fn install_locked(
        &self,
        plan: Plan,
        requester: Requester,
    ) -> Result<Vec<InstalledMod>, HostError> {
        self.install_checked(plan, requester, false).await
    }
    async fn install_checked(
        &self,
        plan: Plan,
        requester: Requester,
        always_ask: bool,
    ) -> Result<Vec<InstalledMod>, HostError> {
        self.catalog
            .lock()
            .expect("lock poisoned: another thread panicked while holding it")
            .validate(&plan, self.home())?;
        // Step 10 (6.10, 12.1): outside a preview, a manager's install asks whenever its plan has
        // an entry other than `Unchanged`.
        let manager = match &requester {
            Requester::Mod(by) => {
                if !self.is_manager(by) {
                    return Err(HostError::Refused(format!("{by} holds no grant to manage")));
                }
                Some(by.clone())
            }
            _ => None,
        };
        let asks = always_ask
            || plan.needs_confirmation()
            || manager.is_some()
                && !self.is_preview()
                && plan
                    .entries()
                    .iter()
                    .any(|e| !matches!(e.change, Change::Unchanged));
        let withhold = if asks {
            let Mode::Home { app: Some(app) } = &self.home.mode else {
                return Err(HostError::Refused(
                    "no app is attached to confirm the install".into(),
                ));
            };
            let request = InstallRequest {
                entries: plan.entries().to_vec(),
                requester: requester.clone(),
                digest: plan.digest(),
            };
            match tokio::time::timeout(std::time::Duration::from_secs(600), app.install(request))
                .await
            {
                Ok(Answer::Approve { digest, withhold }) if digest == plan.digest() => withhold,
                Ok(Answer::Approve { .. }) => return Err(HostError::StalePlan),
                _ => return Err(HostError::Refused("install was not approved".into())),
            }
        } else {
            vec![]
        };
        self.finish_install(plan, requester, withhold, manager)
    }
    /// Steps after consent: the manager still holds its grant, the commit, then `installed`.
    fn finish_install(
        &self,
        plan: Plan,
        requester: Requester,
        withhold: Vec<(LocalName, watane_pkg::Grant)>,
        manager: Option<LocalName>,
    ) -> Result<Vec<InstalledMod>, HostError> {
        if let Some(by) = &manager
            && !self.is_manager(by)
        {
            return Err(HostError::Refused(format!("{by} lost its grant to manage")));
        }
        let mut report = Installed {
            requester,
            new: vec![],
            updated: vec![],
        };
        for entry in plan.entries() {
            match entry.change {
                Change::New => report.new.push(entry.local.clone()),
                Change::Update { .. } => report.updated.push(entry.local.clone()),
                Change::Unchanged => {}
            }
        }
        let installed = self.commit_plan(
            plan,
            &withhold,
            self.port.load(std::sync::atomic::Ordering::Acquire),
        )?;
        if (!report.new.is_empty() || !report.updated.is_empty())
            && let Mode::Home { app: Some(app) } = &self.home.mode
        {
            app.installed(&report);
        }
        Ok(installed)
    }
    fn commit_plan(
        &self,
        plan: Plan,
        withhold: &[(LocalName, watane_pkg::Grant)],
        port: u16,
    ) -> Result<Vec<InstalledMod>, HostError> {
        let _removes = self
            .removes
            .lock()
            .expect("lock poisoned: another thread panicked while holding it");
        let updates: Vec<_> = plan
            .entries()
            .iter()
            .filter(|e| matches!(e.change, Change::Update { .. }))
            .map(|e| e.local.clone())
            .collect();
        // A preview's install enables the mods it was given: those that were disabled get `reload`.
        let revived: Vec<_> = if self.is_preview() {
            plan.entries()
                .iter()
                .filter(|e| plan.supplies(&e.identity))
                .filter(|e| self.get(&e.local).is_some_and(|m| !m.enabled))
                .map(|e| e.local.clone())
                .collect()
        } else {
            vec![]
        };
        let updated: Vec<(String, bool)> = {
            let catalog = self.catalog.lock().expect("catalog lock poisoned");
            updates
                .iter()
                .filter_map(|local| {
                    let identity = catalog
                        .mods
                        .iter()
                        .find(|m| &m.local == local)?
                        .identity
                        .clone();
                    let async_model = catalog
                        .components
                        .get(local)
                        .is_some_and(|component| component.async_model());
                    Some((identity, async_model))
                })
                .collect()
        };
        // A persistent actor must never serve the next install with compiled code
        // from the previous one, even when the mod identity stays the same.
        let mut reset_updates = Vec::new();
        for (identity, async_model) in &updated {
            if *async_model {
                self.interrupt_calls(identity);
                reset_updates.push(ResetCallInterrupt {
                    host: self,
                    identity: identity.clone(),
                });
            }
        }
        let (installed, drains) = {
            let mut catalog = self.catalog.lock().expect("catalog lock poisoned");
            let installed = catalog.commit(self.home(), plan, withhold, self.is_preview())?;
            let mut relay = self
                .async_instances
                .relay()
                .lock()
                .expect("relay lock poisoned");
            let drains = updated
                .iter()
                .map(|(identity, _)| relay.withdraw_maker(identity))
                .collect::<Vec<_>>();
            (installed, drains)
        };
        for drain in drains {
            drain.wait();
        }
        for local in &revived {
            if let Some(identity) = self.get(local).map(|m| m.identity) {
                self.call_interrupts
                    .lock()
                    .expect("call interrupt lock poisoned")
                    .insert(identity, Arc::new(CallInterrupt::new()));
            }
        }
        for (identity, _) in updated {
            // An update of either side ends its streams (19.2, Ends).
            self.hub.end_mod(&identity);
        }
        // A firing that found its mod updated kept its row, and a mod whose error cleared gets
        // its timers back: arm every row again (19.6).
        self.timers.reload(self);
        for local in &updates {
            self.bus.send(local, bus::RELOAD);
        }
        for local in revived.iter().filter(|l| !updates.contains(l)) {
            self.bus.send(local, bus::RELOAD);
        }
        self.catalog_written();
        Ok(installed
            .into_iter()
            .map(|m| self.mod_view(m, port))
            .collect())
    }
    fn mod_view(&self, mut m: InstalledMod, port: u16) -> InstalledMod {
        m.page = m
            .page
            .and_then(|_| (port != 0).then(|| format!("http://{}.localhost:{port}/", m.local)));
        m
    }
    pub fn mods(&self) -> Vec<InstalledMod> {
        let mut mods = self
            .catalog
            .lock()
            .expect("lock poisoned: another thread panicked while holding it")
            .mods
            .clone();
        mods.sort_by(|a, b| a.local.cmp(&b.local));
        let port = self.port.load(std::sync::atomic::Ordering::Acquire);
        mods.into_iter().map(|m| self.mod_view(m, port)).collect()
    }
    pub fn get(&self, local: &LocalName) -> Option<InstalledMod> {
        self.mods().into_iter().find(|m| &m.local == local)
    }
    /// Read a checked installed mod from the current catalog tree while the catalog is stable.
    pub fn read_installed_mod(&self, local: &LocalName) -> Result<watane_pkg::Mod, HostError> {
        let catalog = self
            .catalog
            .lock()
            .expect("lock poisoned: another thread panicked while holding it");
        if !catalog.mods.iter().any(|m| &m.local == local) {
            return Err(HostError::NoSuchMod(local.to_string()));
        }
        let path = catalog::mods_root(self.home())?.join(local.as_ref());
        watane_pkg::Mod::read(&path).map_err(|error| HostError::InvalidMod {
            input: path.display().to_string(),
            reason: error.to_string(),
        })
    }
    /// Changes the whole catalog in one write: nothing changes if `change` fails.
    fn change_catalog(
        &self,
        change: impl FnOnce(&mut catalog::Catalog) -> Result<(), HostError>,
    ) -> Result<(), HostError> {
        let mut catalog = self
            .catalog
            .lock()
            .expect("lock poisoned: another thread panicked while holding it");
        let mut next = catalog.clone();
        change(&mut next)?;
        next.save(self.home())?;
        *catalog = next;
        Ok(())
    }
    fn change_mod(
        &self,
        local: &LocalName,
        change: impl FnOnce(&mut InstalledMod) -> Result<(), HostError>,
    ) -> Result<(), HostError> {
        self.change_catalog(|next| {
            let m = next
                .mods
                .iter_mut()
                .find(|m| &m.local == local)
                .ok_or_else(|| HostError::NoSuchMod(local.to_string()))?;
            change(m)
        })
    }
    pub fn enable(&self, local: &LocalName) -> Result<(), HostError> {
        // An already enabled mod owns the token used by its running calls. Replacing
        // it would let a call started during remove escape that removal's interrupt.
        let mut was_enabled = false;
        self.change_mod(local, |m| {
            if m.enabled {
                was_enabled = true;
                return Ok(());
            }
            m.enabled = true;
            self.call_interrupts
                .lock()
                .expect("call interrupt lock poisoned")
                .insert(m.identity.clone(), Arc::new(CallInterrupt::new()));
            Ok(())
        })?;
        if was_enabled {
            return Ok(());
        }
        self.bus.send(local, bus::RELOAD);
        self.catalog_written();
        // A disabled mod's timers waited (19.6).
        self.timers.reload(self);
        Ok(())
    }
    pub fn disable(&self, local: &LocalName) -> Result<(), HostError> {
        let (identity, drain) = {
            let mut catalog = self.catalog.lock().expect("catalog lock poisoned");
            let mut next = catalog.clone();
            let m = next
                .mods
                .iter_mut()
                .find(|m| &m.local == local)
                .ok_or_else(|| HostError::NoSuchMod(local.to_string()))?;
            m.enabled = false;
            let identity = m.identity.clone();
            next.save(self.home())?;
            *catalog = next;
            // Stop the token of the call being disabled while its catalog row is
            // stable. A concurrent enable may install a new token after this lock.
            self.call_token(&identity).stop();
            let drain = self
                .async_instances
                .relay()
                .lock()
                .expect("relay lock poisoned")
                .withdraw_maker(&identity);
            (Some(identity), drain)
        };
        if let Some(identity) = identity {
            self.interrupt_calls_without_token(&identity);
            self.hub.end_mod(&identity);
        }
        drain.wait();
        self.bus.send(local, bus::CLOSE);
        self.catalog_written();
        Ok(())
    }
    pub(crate) fn call_token(&self, identity: &str) -> Arc<CallInterrupt> {
        Arc::clone(
            self.call_interrupts
                .lock()
                .expect("call interrupt lock poisoned")
                .entry(identity.to_owned())
                .or_insert_with(|| Arc::new(CallInterrupt::new())),
        )
    }
    fn interrupt_calls(&self, identity: &str) {
        self.call_token(identity).stop();
        self.interrupt_calls_without_token(identity);
    }
    fn interrupt_calls_without_token(&self, identity: &str) {
        self.reader_streams.close_owner(identity);
        // An already-enabled mod can have a newer host token than its live actor.
        self.async_instances.interrupt(identity);
        // Wake a spinning guest before the actor join waits for it to exit.
        self.engine.increment_epoch();
        self.async_instances.stop(identity);
        let lock = self
            .call_locks
            .lock()
            .expect("call lock map poisoned")
            .get(identity)
            .cloned();
        if let Some(lock) = lock {
            lock.wake();
        }
        // There is no ticker: stores of other mods continue from their
        // deadline callback after this disable or remove epoch advance.
    }
    fn set_grant(
        &self,
        local: &LocalName,
        grant: &watane_pkg::Grant,
        granted: bool,
    ) -> Result<(), HostError> {
        let drain = {
            let mut catalog = self.catalog.lock().expect("catalog lock poisoned");
            let mut next = catalog.clone();
            let origin_identity = next
                .mods
                .iter()
                .find(|m| &m.local == local)
                .map(|m| m.identity.clone());
            {
                let m = next
                    .mods
                    .iter_mut()
                    .find(|m| &m.local == local)
                    .ok_or_else(|| HostError::NoSuchMod(local.to_string()))?;
                let state = m
                    .grants
                    .iter_mut()
                    .find(|g| &g.grant == grant)
                    .ok_or_else(|| HostError::NotDeclared {
                        local: local.clone(),
                        grant: grant.clone(),
                    })?;
                state.granted = granted;
                // A mod that became a manager reaches no agent until a new consent (4.4, S68).
                if granted && *grant == watane_pkg::Grant::Manage {
                    next.drop_toolset_names(local);
                }
            }
            next.save(self.home())?;
            *catalog = next;
            match (granted, origin_identity, grant) {
                (false, Some(identity), watane_pkg::Grant::Call { interface, .. }) => Some(
                    self.async_instances
                        .relay()
                        .lock()
                        .expect("relay lock poisoned")
                        .withdraw_origin(&identity, interface),
                ),
                _ => None,
            }
        };
        if let Some(drain) = drain {
            drain.wait();
        }
        if !granted && let watane_pkg::Grant::Call { interface, .. } = grant {
            self.fence_async_pipes(local, interface);
        }
        self.catalog_written();
        Ok(())
    }
    pub fn grant(&self, local: &LocalName, grant: &watane_pkg::Grant) -> Result<(), HostError> {
        if *grant == watane_pkg::Grant::PickedFolder {
            return Err(HostError::BadRequest(
                "use the native folder give-back action".into(),
            ));
        }
        self.set_grant(local, grant, true)
    }
    pub fn grant_folder(&self, local: &LocalName) -> Result<(), HostError> {
        let expected_identity = self
            .get(local)
            .ok_or_else(|| HostError::NoSuchMod(local.to_string()))?
            .identity;
        self.change_catalog(|next| {
            let m = next
                .mods
                .iter_mut()
                .find(|m| &m.local == local)
                .ok_or_else(|| HostError::NoSuchMod(local.to_string()))?;
            if m.identity != expected_identity {
                return Err(HostError::NoSuchMod(local.to_string()));
            }
            let state = m
                .grants
                .iter_mut()
                .find(|g| g.grant == watane_pkg::Grant::PickedFolder)
                .ok_or_else(|| HostError::NotDeclared {
                    local: local.clone(),
                    grant: watane_pkg::Grant::PickedFolder,
                })?;
            if state.granted {
                return Err(HostError::BadRequest("folder already granted".into()));
            }
            let store = picked_folder::FolderStore::new(self.home())
                .map_err(|e| HostError::Internal(format!("folder parent: {e:?}")))?;
            if m.folder_binding.is_none() {
                m.folder_binding = Some(
                    store
                        .create()
                        .map_err(|e| HostError::Internal(format!("create folder: {e:?}")))?,
                );
            }
            let binding = m.folder_binding.as_ref().ok_or_else(|| {
                HostError::Internal("folder binding missing after creation".into())
            })?;
            store
                .root(binding)
                .map_err(|e| HostError::Internal(format!("folder root: {e:?}")))?;
            m.picked_folder = m
                .folder_binding
                .as_ref()
                .map(|b| self.home().join("folders").join(&b.name));
            state.granted = true;
            Ok(())
        })?;
        self.catalog_written();
        Ok(())
    }
    pub fn revoke(&self, local: &LocalName, grant: &watane_pkg::Grant) -> Result<(), HostError> {
        self.set_grant(local, grant, false)
    }
    pub fn remove(&self, local: &LocalName, delete_data: bool) -> Result<(), HostError> {
        // Lock the mod before the catalog; a running call may read the catalog.
        let removed = self.get(local);
        let mut binding = None;
        let identity = removed
            .clone()
            .ok_or_else(|| HostError::NoSuchMod(local.to_string()))?
            .identity;
        self.interrupt_calls(&identity);
        let _reset_interrupt = ResetCallInterrupt {
            host: self,
            identity: identity.clone(),
        };
        let lock = Arc::clone(
            self.call_locks
                .lock()
                .expect("lock poisoned: another thread panicked while holding it")
                .entry(identity.clone())
                .or_default(),
        );
        let _call = lock.hold();
        // Never hold the global removal gate while waiting for a call to stop.
        let _removes = self
            .removes
            .lock()
            .expect("lock poisoned: another thread panicked while holding it");
        // Lock order: the redb write transaction, then the catalog (a timer commit takes them in
        // this order). The catalog lock is kept until the data is deleted, so a plan that sees
        // the new generation never finds the data (4.2 step 6, 4.4).
        let mut held = None;
        let mut maker_drain = None;
        let mut change = || -> Result<(), HostError> {
            let mut catalog = self
                .catalog
                .lock()
                .expect("lock poisoned: another thread panicked while holding it");
            if !catalog
                .mods
                .iter()
                .any(|m| &m.local == local && m.identity == identity)
            {
                return Err(HostError::NoSuchMod(local.to_string()));
            }
            binding = catalog
                .mods
                .iter()
                .find(|m| &m.local == local)
                .and_then(|m| m.folder_binding.clone());
            let mut next = catalog.clone();
            next.mods.retain(|m| &m.local != local);
            if let Some(binding) = &binding {
                if delete_data {
                    next.kept_folders.remove(&identity);
                } else {
                    next.kept_folders.insert(identity.clone(), binding.clone());
                }
            }
            next.components.remove(local);
            next.bump_install(local);
            for m in &mut next.mods {
                m.binds.retain(|b| b.to != identity);
            }
            // A later mod under this local name reaches no agent until a new consent (4.4, S68).
            next.drop_toolset_names(local);
            next.relink(self.home(), self.is_preview())?;
            next.save_removed(self.home())?;
            *catalog = next;
            maker_drain = Some(
                self.async_instances
                    .relay()
                    .lock()
                    .expect("relay lock poisoned")
                    .withdraw_maker(&identity),
            );
            held = Some(catalog);
            Ok(())
        };
        // A delete failure is reported at the end; the catalog commit stands.
        let data = if delete_data {
            self.state.delete_within(&identity, &mut change)?
        } else {
            change()?;
            Ok(())
        };
        drop(held);
        if let Some(drain) = maker_drain {
            drain.wait();
        }
        // What protects authority runs first and does not depend on the folder: the streams
        // end, the timers that carry the removed mod are rewritten (4.4, 19.6). A failure is
        // reported at the end; the folder goes last.
        self.hub.end_mod(&identity);
        // Its scratch workspaces go with it (19.3, Folders; 4.4).
        let scratch = self
            .state
            .scratch_removed(&identity)
            .map_err(|e| HostError::Internal(e.message))
            .map(|ids| {
                for id in ids {
                    let _ = std::fs::remove_dir_all(self.home().join("scratch").join(id));
                }
            });
        let owners = self
            .catalog
            .lock()
            .expect("lock poisoned: another thread panicked while holding it")
            .mods
            .iter()
            .map(|m| (state::mod_id(&m.identity), m.identity.clone()))
            .collect();
        let sessions = self
            .state
            .sessions_removed(&identity)
            .map_err(|e| HostError::Internal(e.message));
        let rewritten = self
            .state
            .timers_removed(&identity, &owners)
            .map_err(|e| HostError::Internal(e.message));
        self.bus.send(local, bus::CLOSE);
        self.catalog_written();
        // Package trees in committed generations are immutable. The next install
        // omits this row; a former tree is collected after a later pointer swap.
        let picked = if delete_data {
            binding.as_ref().map_or(Ok(()), |binding| {
                picked_folder::FolderStore::new(self.home())
                    .and_then(|store| store.delete(binding))
                    .map_err(|e| HostError::Internal(format!("delete folder: {e:?}")))
            })
        } else {
            Ok(())
        };
        if picked.is_err()
            && let Some(binding) = binding
        {
            self.change_catalog(|next| {
                next.orphan_folders.push(catalog::FolderOrphan {
                    identity: identity.clone(),
                    binding,
                });
                Ok(())
            })?;
        }
        data.and(rewritten).and(scratch).and(sessions).and(picked)
    }
}
impl Drop for Host {
    /// The host closes: no Claude session or mod actor outlives it.
    fn drop(&mut self) {
        self.sessions.stop_all();
        self.async_instances.stop_all_and_join();
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Ready {
    pub watane: u32,
    pub mode: String,
    pub home: PathBuf,
    pub port: u16,
    pub api: String,
    pub mcp: Option<String>,
    pub token: Option<String>,
    pub mods: Vec<ReadyMod>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub judge_origin: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReadyMod {
    pub local: LocalName,
    pub page: Option<String>,
}

#[derive(Clone, Debug)]
pub enum Caller {
    Page,
    Agent(Handle),
    Mod(LocalName),
}
impl Caller {
    pub fn who(&self) -> String {
        match self {
            Self::Page => "page".into(),
            Self::Agent(handle) => format!("agent:{handle}"),
            Self::Mod(local) => format!("mod:{local}"),
        }
    }
}

/// The writer's counters since open (TECHNICAL 19.9).
#[cfg(feature = "test-streams")]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TestStats {
    pub commits: u64,
    pub commit_time: std::time::Duration,
    /// The part of `commits` and `commit_time` that the host's own writes made (timers); the
    /// rest is the mods' transactions.
    pub host_commits: u64,
    pub host_commit_time: std::time::Duration,
    pub state_bytes_read: u64,
    pub state_bytes_written: u64,
}
/// The hold that `Host::hold_agent_runs` made; dropping it lets the held runs go on.
#[cfg(feature = "test-streams")]
#[derive(Debug)]
pub struct AgentHold {
    host: std::sync::Weak<Host>,
}
#[cfg(feature = "test-streams")]
impl AgentHold {
    /// The runs that wait at the hold now.
    pub fn waiting(&self) -> usize {
        self.host.upgrade().map_or(0, |h| h.agent_gate.waiting())
    }
    /// The runs of agent tools that ended since the host opened, whether they ran the tool or not.
    pub fn finished(&self) -> usize {
        self.host.upgrade().map_or(0, |h| h.agent_gate.finished())
    }
    /// Lets the held runs go on; the hold stays for `waiting` and `finished`.
    pub fn release(&self) {
        if let Some(h) = self.host.upgrade() {
            h.agent_gate.release();
        }
    }
}
#[cfg(feature = "test-streams")]
impl Drop for AgentHold {
    fn drop(&mut self) {
        self.release();
    }
}
#[cfg(feature = "test-streams")]
impl Host {
    /// Holds every run of an agent tool (a job or a `tools/call`) just before the host reads
    /// the authority to run it (19.5, Authority at the run), until the returned hold is dropped.
    pub fn hold_agent_runs(&self) -> AgentHold {
        self.agent_gate.hold();
        AgentHold {
            host: std::sync::Weak::<Host>::clone(&self.weak),
        }
    }
    pub fn set_test_clock(&self, clock: TestClock) {
        self.hub.set_clock(&clock);
    }
    pub fn test_stats(&self) -> TestStats {
        use std::sync::atomic::Ordering::Relaxed;
        let s = &self.state.stats;
        TestStats {
            commits: s.commits.load(Relaxed),
            commit_time: std::time::Duration::from_nanos(s.commit_nanos.load(Relaxed)),
            host_commits: s.host_commits.load(Relaxed),
            host_commit_time: std::time::Duration::from_nanos(s.host_commit_nanos.load(Relaxed)),
            state_bytes_read: s.bytes_read.load(Relaxed),
            state_bytes_written: s.bytes_written.load(Relaxed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s592_enable_during_remove_keeps_removes_interrupt() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        host.install_folders(&[fixture("counter")], 0).unwrap();
        let local = LocalName::parse("counter").unwrap();
        let identity = host.get(&local).unwrap().identity;
        // remove()'s first step: the mod is still enabled and its token is stopped.
        host.interrupt_calls(&identity);

        host.enable(&local).unwrap();

        assert!(
            host.call_token(&identity).load(),
            "enable gave a call started during remove a token remove does not stop"
        );
    }

    // #795: enable on an already enabled mod during its remove must not give a
    // call a token that the remove never stops.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn adv_s592_enable_during_remove_lets_call_outlive_remove() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        host.install_folders(&[fixture("adv-nap")], 0).unwrap();
        let nap = LocalName::parse("adv-nap").unwrap();
        let identity = host.get(&nap).unwrap().identity;
        // Stand in for any holder of the mod's call gate: remove waits here after
        // its interrupt, with the mod still enabled in the catalog.
        let gate = Arc::clone(
            host.call_locks
                .lock()
                .unwrap()
                .entry(identity.clone())
                .or_default(),
        );
        let held = gate.hold();
        let (h, n) = (Arc::clone(&host), nap.clone());
        let removing = std::thread::spawn(move || h.remove(&n, false));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !host.call_token(&identity).load() {
            assert!(
                std::time::Instant::now() < deadline,
                "remove never interrupted"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        // A second enable (the person, or a manager) of the mod that is being removed.
        host.enable(&nap).unwrap();
        let (h, n) = (Arc::clone(&host), nap.clone());
        let pending = tokio::spawn(async move {
            h.call_async(Caller::Page, n, "api.nap".into(), serde_json::Value::Null)
                .await
        });
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        drop(held);
        tokio::task::spawn_blocking(move || removing.join().unwrap())
            .await
            .unwrap()
            .unwrap();
        assert!(host.get(&nap).is_none(), "remove did not complete");
        let ended = tokio::time::timeout(std::time::Duration::from_secs(5), pending).await;
        assert!(
            ended.is_ok(),
            "a call started during remove outlived the remove"
        );
    }

    #[test]
    fn s592_enabling_enabled_mod_keeps_running_calls_token_and_skips_reload() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        host.install_folders(&[fixture("counter")], 0).unwrap();
        let local = LocalName::parse("counter").unwrap();
        let identity = host.get(&local).unwrap().identity;
        let token = host.call_token(&identity);
        let mut reloads = host.bus.publication().subscribe();

        host.enable(&local).unwrap();

        assert!(Arc::ptr_eq(&token, &host.call_token(&identity)));
        assert!(
            reloads.try_recv().is_err(),
            "enable restarted an active mod"
        );
    }

    // stop_all cancels each actor's pending calls. A timer worker can otherwise
    // keep the old Host (and its home lock) alive during a restart.
    #[tokio::test]
    async fn s489_stop_all_cancels_each_actors_pending_calls() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        host.install_folders(&[fixture("wf-provider"), fixture("wf-middle")], 0)
            .unwrap();
        let provider = LocalName::parse("wf-provider").unwrap();
        host.call_async(
            Caller::Page,
            LocalName::parse("wf-middle").unwrap(),
            "api.kick".into(),
            serde_json::json!({"id":"stopped","input":100}),
        )
        .await
        .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            let counts = host
                .call_async(
                    Caller::Page,
                    provider.clone(),
                    "api.counts".into(),
                    serde_json::Value::Null,
                )
                .await
                .unwrap();
            if counts == serde_json::json!([1, 1]) {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "first run: {counts}");
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let token = host.call_token(&host.get(&provider).unwrap().identity);
        assert!(!token.load());
        let lock_released = host.home.on_lock_released();
        host.async_instances.stop_all();
        assert!(token.load(), "stopped actors left an in-flight call live");
        drop(host);
        tokio::time::timeout(std::time::Duration::from_secs(10), lock_released)
            .await
            .expect("stopped workflow kept the old home lock")
            .expect("home lock release signal was lost");
        Host::open(home.path(), Mode::Preview, Limits::default())
            .expect("reopen the stopped workflow home");
    }

    #[test]
    fn s443_finished_page_call_leaves_no_entry() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), Mode::Preview, Limits::default()).unwrap();
        let a = host.begin_page_call("c");
        let b = host.begin_page_call("c");
        host.finish_page_call("c", &a);
        assert_eq!(host.page_calls.lock().unwrap()["c"].len(), 1);
        host.finish_page_call("c", &b);
        assert!(!host.page_calls.lock().unwrap().contains_key("c"));
    }

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/mods")
            .join(name)
    }

    #[test]
    fn d002_a_preview_install_sends_reload_only_to_the_mods_it_enabled() {
        let dir = tempfile::tempdir().unwrap();
        let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
        let folders = [fixture("counter"), fixture("echo")];
        host.install_folders(&folders, 0).unwrap();
        let counter = LocalName::parse("counter").unwrap();
        host.disable(&counter).unwrap();
        let mut rx = host.bus.publication().subscribe();
        host.install_folders(&folders, 0).unwrap();
        let mut sent = vec![];
        while let Ok((local, message)) = rx.try_recv() {
            sent.push((local.to_string(), message.to_string()));
        }
        assert_eq!(sent, [("counter".to_owned(), bus::RELOAD.to_owned())]);
    }

    #[test]
    fn s126_remove_waits_for_the_mod_call_lock() {
        let dir = tempfile::tempdir().unwrap();
        let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
        host.install_folders(&[fixture("counter")], 0).unwrap();
        let local = LocalName::parse("counter").unwrap();
        let lock = Arc::new(CallLock::default());
        host.call_locks
            .lock()
            .unwrap()
            .insert("local/counter".into(), Arc::clone(&lock));
        let held = lock.hold();
        let (tx, rx) = std::sync::mpsc::channel();
        let worker = Arc::clone(&host);
        let removing = std::thread::spawn(move || tx.send(worker.remove(&local, true)).unwrap());
        rx.recv_timeout(std::time::Duration::from_millis(100))
            .unwrap_err();
        drop(held);
        rx.recv_timeout(std::time::Duration::from_secs(10))
            .unwrap()
            .unwrap();
        removing.join().unwrap();
        assert!(host.get(&LocalName::parse("counter").unwrap()).is_none());
    }

    #[test]
    fn adv_s433_removing_a_spinning_mod_freezes_every_other_install() {
        let dir = tempfile::tempdir().unwrap();
        let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
        host.install_folders(&[fixture("hog"), fixture("counter")], 0)
            .unwrap();
        let call_lock = Arc::new(CallLock::default());
        host.call_locks
            .lock()
            .unwrap()
            .insert("local/hog".into(), Arc::clone(&call_lock));
        let (spin_tx, spin_rx) = std::sync::mpsc::channel();
        let spinner = Arc::clone(&host);
        let spin = std::thread::Builder::new()
            .stack_size(16 << 20)
            .spawn(move || {
                spin_tx
                    .send(spinner.call(
                        &Caller::Page,
                        &LocalName::parse("hog").unwrap(),
                        "api.spin",
                        serde_json::Value::Null,
                    ))
                    .unwrap();
            })
            .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while Arc::strong_count(&call_lock) < 3 {
            assert!(
                std::time::Instant::now() < deadline,
                "hog call did not start"
            );
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let (remove_tx, remove_rx) = std::sync::mpsc::channel();
        let remover = Arc::clone(&host);
        let remove = std::thread::spawn(move || {
            remove_tx
                .send(remover.remove(&LocalName::parse("hog").unwrap(), true))
                .unwrap();
        });
        let (install_tx, install_rx) = std::sync::mpsc::channel();
        let installer = Arc::clone(&host);
        let install = std::thread::spawn(move || {
            install_tx
                .send(installer.install_folders(&[fixture("echo")], 0))
                .unwrap();
        });
        let concurrent_install = install_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        assert!(
            concurrent_install.is_ok() || matches!(&concurrent_install, Err(HostError::StalePlan))
        );
        remove_rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
            .unwrap();
        assert_eq!(
            spin_rx
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap()
                .unwrap_err()
                .code,
            CallCode::Trap
        );
        spin.join().unwrap();
        remove.join().unwrap();
        install.join().unwrap();
        if concurrent_install.is_err() {
            host.install_folders(&[fixture("echo")], 0).unwrap();
        }
        assert!(host.get(&LocalName::parse("echo").unwrap()).is_some());
    }

    #[test]
    fn s126_restart_reconciles_timers_with_the_committed_catalog() {
        let dir = tempfile::tempdir().unwrap();
        let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
        host.install_folders(&[fixture("counter"), fixture("shelf")], 0)
            .unwrap();
        let due = u64::MAX;
        let timer = |owner, id, origin: &str| state::TimerOp::After {
            key: state::timer_key(owner, id),
            due,
            origin: origin.into(),
        };
        // The catalog save survived. The old timer table is still on disk.
        host.state
            .timer_write(&[
                timer("local/gone", "owned", "local/shelf"),
                timer("local/counter", "borrowed", "local/gone"),
                timer("local/counter", "kept", "local/shelf"),
            ])
            .unwrap();
        drop(host);

        let host = Host::open(dir.path(), Mode::Preview, Limits::default()).unwrap();
        let row = |owner, id| host.state.timer_row(&state::timer_key(owner, id)).unwrap();
        assert_eq!(row("local/gone", "owned"), None);
        assert_eq!(
            row("local/counter", "borrowed"),
            Some((due, "local/counter".into()))
        );
        assert_eq!(
            row("local/counter", "kept"),
            Some((due, "local/shelf".into()))
        );
    }
}
