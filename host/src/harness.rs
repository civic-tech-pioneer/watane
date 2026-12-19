//! `Harness` (TECHNICAL 2.6): runs one built mod on a temporary preview home
//! with faked imports, for the contract tests of `dev`.

use crate::{CallError, Caller, Host, HostError, Limits, LocalName};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use watane_pkg::InterfaceName;

/// Interface without version -> function -> JSON result.
pub type Fakes = BTreeMap<String, BTreeMap<String, Value>>;

/// A state key written after a package call without a commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateAwaitWarning {
    pub key: String,
    pub awaited_call: String,
    /// An overlay existed at the awaited call, so only committing before it repairs the pattern.
    pub commit_only: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    pub value: Value,
    pub events: Vec<EventRecord>,
    /// Step 10: the reductions and requests of `watane:host/manage` (6.10).
    pub manages: Vec<ManageRecord>,
    /// Step 11: the requests of a succeeded call (19.1, 19.6).
    pub requests: Vec<RequestRecord>,
}

/// A request of 19.6, e.g. `timers.after {"id":"t","delay-ms":5}`.
#[derive(Debug, Clone, PartialEq)]
pub struct RequestRecord {
    pub function: String,
    pub args: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ManageRecord {
    pub function: String,
    pub args: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EventRecord {
    pub interface: InterfaceName,
    pub function: String,
    pub args: Value,
}

/// One built mod in a fresh preview home, without a server.
#[derive(Debug)]
pub struct Harness {
    // Fields drop in this order: close the database and lock before removal.
    host: Arc<Host>,
    home: TemporaryHome,
    local: LocalName,
    fixture_lock: std::sync::Mutex<()>,
}

impl Harness {
    /// Installs the built folder alone, using fakes for call imports.
    pub fn open(built_mod: &Path, fakes: Fakes) -> Result<Self, HostError> {
        let home = TemporaryHome::new()?;
        let host = Host::open(&home.0, crate::Mode::Preview, Limits::default())?;
        host.state.enable_await_warnings();
        *host
            .fakes
            .lock()
            .expect("lock poisoned: another thread panicked while holding it") = Some(fakes);
        let plan = host
            .catalog
            .lock()
            .expect("lock poisoned: another thread panicked while holding it")
            .plan(
                host.home(),
                &[crate::Source::Folder(built_mod.to_path_buf())],
                &host.engine,
                &host.state,
                true,
                true,
            )?;
        let installed = host
            .catalog
            .lock()
            .expect("lock poisoned: another thread panicked while holding it")
            .commit(host.home(), plan, &[], true)?;
        let local = installed
            .into_iter()
            .next()
            .ok_or_else(|| HostError::Internal("harness install returned no mod".into()))?
            .local;
        Ok(Self {
            host,
            home,
            local,
            fixture_lock: std::sync::Mutex::new(()),
        })
    }

    /// Close and reopen the same disposable home, preserving the installed mod and fakes.
    /// A due timer resumes under the host's normal scheduler after reopening.
    pub fn restart(self) -> Result<Self, HostError> {
        let Self {
            host, home, local, ..
        } = self;
        let fakes = host
            .fakes
            .lock()
            .expect("harness fakes lock poisoned")
            .clone();
        host.async_instances.stop_all();
        let old = Arc::downgrade(&host);
        drop(host);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while old.upgrade().is_some() {
            if std::time::Instant::now() >= deadline {
                return Err(HostError::Internal(
                    "harness restart could not stop the previous mod actors".into(),
                ));
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        // A worker can hold the old home's lock briefly after the final Host Arc
        // drops. Observe the actual lock before reopening; Weak alone is not a
        // release signal, particularly on Windows.
        let host = loop {
            match Host::open(&home.0, crate::Mode::Preview, Limits::default()) {
                Ok(host) => break host,
                Err(HostError::Busy(_)) if std::time::Instant::now() < deadline => {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                Err(HostError::Busy(_)) => {
                    return Err(HostError::Internal(
                        "harness restart timed out waiting for the previous home lock".into(),
                    ));
                }
                Err(error) => return Err(error),
            }
        };
        host.state.enable_await_warnings();
        *host.fakes.lock().expect("harness fakes lock poisoned") = fakes;
        Ok(Self {
            host,
            home,
            local,
            fixture_lock: std::sync::Mutex::new(()),
        })
    }

    /// Calls an export as the page, with a 16 MiB stack on any calling thread.
    pub fn call(&self, function: &str, args: Value) -> Result<Outcome, CallError> {
        let _lock = self
            .fixture_lock
            .lock()
            .expect("harness fixture lock poisoned");
        self.call_inner(function, args)
    }

    /// Calls a P3 export through the async page call surface.
    pub async fn call_async(&self, function: &str, args: Value) -> Result<Value, CallError> {
        self.host
            .call_async(Caller::Page, self.local.clone(), function.to_owned(), args)
            .await
    }

    /// Drain observations produced by contract steps since the previous drain.
    pub fn take_state_await_warnings(&self) -> Vec<StateAwaitWarning> {
        self.host.state.take_await_warnings()
    }

    /// Call an export with a preview-only named caller and optional approved scope.
    pub fn call_as(
        &self,
        function: &str,
        args: Value,
        caller: &str,
        scope: Option<&str>,
    ) -> Result<Outcome, CallError> {
        let _lock = self
            .fixture_lock
            .lock()
            .expect("harness fixture lock poisoned");
        let fixture = crate::preview_caller::PreviewCaller {
            caller: caller.into(),
            scope: scope.map(str::to_owned),
        };
        crate::preview_caller::validate(&fixture)
            .map_err(|error| CallError::new(crate::CallCode::BadRequest, error.to_string()))?;
        self.host
            .preview_callers
            .lock()
            .expect("preview caller fixture lock poisoned")
            .insert(self.local.clone(), fixture);
        let result = self.call_inner(function, args);
        self.host
            .preview_callers
            .lock()
            .expect("preview caller fixture lock poisoned")
            .remove(&self.local);
        result
    }

    fn call_inner(&self, function: &str, args: Value) -> Result<Outcome, CallError> {
        std::thread::scope(|scope| {
            std::thread::Builder::new()
                .name("watane-harness-call".into())
                .stack_size(16 << 20)
                .spawn_scoped(scope, || {
                    self.host
                        .call_outcome(&Caller::Page, &self.local, function, args, false)
                })
                .map_err(CallError::internal)?
                .join()
                .map_err(|_| CallError::internal("harness call thread panicked"))?
        })
    }

    /// Runs only a subscription export, as its provider slug.
    pub fn deliver(&self, function: &str, args: Value) -> Result<Outcome, CallError> {
        let provider = {
            let catalog = self
                .host
                .catalog
                .lock()
                .expect("lock poisoned: another thread panicked while holding it");
            let compiled = catalog.components.get(&self.local).ok_or_else(|| {
                CallError::new(crate::CallCode::NoFunction, "mod has no logic part")
            })?;
            compiled.subscription_provider(function).map_err(|error| {
                if error.code != crate::CallCode::NoFunction
                    || error.message.starts_with("ambiguous subscription function")
                {
                    return error;
                }
                if compiled.functions().iter().any(|candidate| {
                    format!("{}.{}", candidate.interface, candidate.name) == function
                        || format!("{}.{}", candidate.interface.interface(), candidate.name)
                            == function
                }) {
                    CallError::new(
                        crate::CallCode::NoFunction,
                        format!("{function} is not a subscription export"),
                    )
                } else if function.contains(':') || function.contains('/') {
                    CallError::new(
                        crate::CallCode::NoFunction,
                        format!("unknown provider or subscription export {function}"),
                    )
                } else {
                    CallError::new(
                        crate::CallCode::NoFunction,
                        format!("no subscription function {function}"),
                    )
                }
            })?
        };
        std::thread::scope(|scope| {
            std::thread::Builder::new()
                .name("watane-harness-deliver".into())
                .stack_size(16 << 20)
                .spawn_scoped(scope, || {
                    crate::runtime::call::run(
                        &self.host,
                        &Caller::Mod(provider),
                        &self.local,
                        function,
                        args,
                        false,
                        true,
                    )
                })
                .map_err(CallError::internal)?
                .join()
                .map_err(|_| CallError::internal("harness delivery thread panicked"))?
        })
    }

    /// The asks that the `identity-sign` fake received, in call order (2.6, P17).
    pub fn identity_sign_asks(&self) -> Vec<crate::IdentitySignAsk> {
        self.host
            .fake_identity_asks
            .lock()
            .expect("lock poisoned: another thread panicked while holding it")
            .clone()
    }

    #[doc(hidden)]
    pub fn home(&self) -> &Path {
        &self.home.0
    }
}

#[derive(Debug)]
struct TemporaryHome(PathBuf);

impl TemporaryHome {
    fn new() -> Result<Self, HostError> {
        loop {
            let mut random = [0; 16];
            getrandom::fill(&mut random).map_err(|error| HostError::Internal(error.to_string()))?;
            let name: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
            let path = std::env::temp_dir().join(format!("watane-harness-{name}"));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error.into()),
            }
        }
    }
}

impl Drop for TemporaryHome {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
