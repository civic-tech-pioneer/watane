//! The agent layer (TECHNICAL 19): the host functions of `streams` and `timers` at the
//! call, the effects that a chain applies after its durable commit (19.6) and the
//! application of those effects.

pub(crate) mod access;
pub(crate) mod accounts;
pub(crate) mod claude;
pub(crate) mod consent;
pub(crate) mod http;
pub(crate) mod streams;
pub(crate) mod timers;
pub(crate) mod tools;
pub(crate) mod v2;
pub(crate) mod v2_accounts;

use crate::runtime::call::{Chain, Invocation, LogGuard};
use crate::{CallCode, CallError, Host, LocalName, RequestRecord};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use streams::Consumer;
use wasmtime::component::Val;

const MAX_ID: usize = 128;
const MAX_LIVE: usize = 256;
const MAX_DELAY_MS: u64 = 2_592_000_000;

/// A mod by local name and identity: an identity alone does not tell two installs apart (19, Terms).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ModRef {
    pub local: LocalName,
    pub identity: String,
}

/// A request or stream effect of a call, applied after the whole chain succeeded and committed (19.6).
#[derive(Clone, Debug)]
pub(crate) enum Effect {
    TimerAfter {
        owner: ModRef,
        id: String,
        due: u64,
        delay_ms: u64,
        origin: String,
        origin_gen: Option<u64>,
    },
    TimerCancel {
        owner: ModRef,
        id: String,
    },
    AccessStart {
        id: String,
        owner: ModRef,
        owner_gen: Option<u64>,
        connection: String,
        question: access::Question,
    },
    /// `claude-session.say`, `interrupt` or `compact` (19.3).
    ClaudeWrite {
        id: String,
        what: claude::Write,
        by: ModRef,
    },
    /// `agent-tools.open` (19.5).
    AgentOpen {
        id: String,
        /// The caller name of the handle, `h<30 hex>`.
        name: String,
        owner: ModRef,
        owner_gen: Option<u64>,
        origin: String,
        origin_gen: Option<u64>,
        toolsets: Vec<String>,
    },
    /// `agent-tools.call` (19.5).
    AgentCall {
        handle: String,
        key: String,
        /// The id of the job's stream.
        id: String,
        local: LocalName,
        /// `<interface>.<function>` of the tool.
        function: String,
        /// The tool's name, and the install of its mod that the call resolved (19.5).
        tool: String,
        tool_install: Option<u64>,
        args: String,
        owner: ModRef,
        owner_gen: Option<u64>,
        origin: String,
        origin_gen: Option<u64>,
    },
}
impl Effect {
    /// The key of the consumer's 32-streams limit, for an effect that opens a stream.
    fn consumer_key(&self) -> Option<String> {
        match self {
            Self::AccessStart { owner, .. } => Consumer::Mod(owner.clone()).key(),
            _ => None,
        }
    }
}

pub(crate) fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn timer_now(_inv: &Invocation) -> u64 {
    #[cfg(test)]
    {
        if let Ok(host) = _inv.chain.host() {
            let fixed = host
                .timer_now_for_test
                .load(std::sync::atomic::Ordering::Relaxed);
            if fixed != 0 {
                return fixed;
            }
        }
    }
    unix_ms()
}

/// The requests of a chain, as a harness records them (2.6).
pub(crate) fn records(log: &[Effect]) -> Vec<RequestRecord> {
    log.iter()
        .filter_map(|e| match e {
            Effect::TimerAfter { id, delay_ms, .. } => Some(RequestRecord {
                function: "timers.after".into(),
                args: json!({"id": id, "delay-ms": delay_ms}),
            }),
            Effect::TimerCancel { id, .. } => Some(RequestRecord {
                function: "timers.cancel".into(),
                args: json!({"id": id}),
            }),
            _ => None,
        })
        .collect()
}

/// The timer writes of a top-level commit, in call order (19.6, 7).
/// An origin client that is no longer installed and enabled becomes the timer's own mod (19, Terms).
pub(crate) fn timer_ops(
    log: &[Effect],
    installed: impl Fn(&str, Option<u64>) -> bool,
) -> Vec<crate::state::TimerOp> {
    log.iter()
        .filter_map(|e| match e {
            Effect::TimerAfter {
                owner,
                id,
                due,
                origin,
                origin_gen,
                ..
            } => Some(crate::state::TimerOp::After {
                key: crate::state::timer_key(&owner.identity, id),
                due: *due,
                origin: if installed(origin, *origin_gen) {
                    origin.clone()
                } else {
                    owner.identity.clone()
                },
            }),
            Effect::TimerCancel { owner, id } => Some(crate::state::TimerOp::Cancel {
                key: crate::state::timer_key(&owner.identity, id),
            }),
            _ => None,
        })
        .collect()
}

/// What the call knows of a stream: its consumer mod, from a 0.2.0 Claude session or the hub;
/// none for a consumer that a test holds.
struct View {
    consumer: Option<ModRef>,
}

impl Invocation {
    pub(crate) fn me(&self) -> ModRef {
        ModRef {
            local: self.local.clone(),
            identity: self.identity.clone(),
        }
    }
    /// The install generation of a mod as this chain's snapshot has it: the install that runs.
    fn package_of(&self, local: &LocalName) -> Option<u64> {
        self.chain.snapshot.install_of(local)
    }
    /// What a call may know of a stream (19.2): a 0.2.0 Claude session, else a host stream.
    fn view(&self, id: &str) -> Option<View> {
        let host = self.chain.host().ok()?;
        if let Some(bridge) = host.v2_sessions.by_id(id) {
            // Shared Claude method checks use this view. The v2 session
            // itself stays in the direct table, never in the legacy hub.
            let owner = bridge.owner.lock().expect("session owner lock").clone();
            return Some(View {
                consumer: Some(owner),
            });
        }
        let consumer = match host.hub.info(id)?.consumer {
            Consumer::Mod(owner) => Some(owner),
            #[cfg(test)]
            Consumer::Held { .. } => None,
        };
        Some(View { consumer })
    }
    /// The gate of 19.2 (Commit): held from the checks of a call to the push of its effect, so
    /// that two chains in flight cannot both pass a limit.
    fn gate<'a>(&self, host: &'a Host) -> Gate<'a> {
        let chains = host
            .chains
            .lock()
            .expect("lock poisoned: another thread panicked while holding it");
        let peers = chains
            .iter()
            .filter_map(std::sync::Weak::upgrade)
            .filter(|c| !Arc::ptr_eq(c, &self.chain))
            .collect();
        Gate {
            peers,
            _chains: chains,
        }
    }
    fn log(&self) -> LogGuard<'_> {
        self.chain.log_guard()
    }
}

/// The other chains in flight, with the lock that keeps them from changing (19.2, Commit).
struct Gate<'a> {
    peers: Vec<Arc<Chain>>,
    _chains: std::sync::MutexGuard<'a, Vec<std::sync::Weak<Chain>>>,
}
impl Gate<'_> {
    /// Every effect that another chain has queued.
    fn each(&self, mut visit: impl FnMut(&Effect)) {
        for chain in &self.peers {
            let log = chain
                .log
                .lock()
                .expect("lock poisoned: another thread panicked while holding it");
            log.iter().for_each(&mut visit);
        }
    }
}

/// A3 timers belong to the current task's transaction, including a task that
/// calls `state.commit` before its export returns (TECHNICAL 19.6). They are
/// staged in that task's frame, not in the old call-chain effect log.
pub(crate) fn stage_async_timer(
    inv: &Invocation,
    function: &str,
    args: &[Val],
    effects: &mut Vec<Effect>,
) -> Result<Value, CallError> {
    if function == "firing-origin" {
        return Ok(json!(inv.firing_origin()));
    }
    let id = match args.first() {
        Some(Val::String(id)) => id.clone(),
        _ => {
            return Err(CallError::internal(format!(
                "timers.{function}: bad argument"
            )));
        }
    };
    let me = inv.me();
    match function {
        "after" => {
            let delay = match args.get(1) {
                Some(Val::U64(delay)) => *delay,
                _ => return Err(CallError::internal("timers.after: bad delay")),
            };
            if inv.chain.agent.is_some() {
                return Err(CallError::new(
                    CallCode::NotGranted,
                    "timers.after outlives a call on borrowed authority",
                ));
            }
            if id.len() > MAX_ID {
                return Ok(json!({"err":"bad-id"}));
            }
            if delay > MAX_DELAY_MS {
                return Ok(json!({"err":"bad-delay"}));
            }
            let host = inv.chain.host()?;
            let gate = inv.gate(&host);
            let mut live = inv.chain.host()?.state.timer_ids(&me.identity)?;
            gate.each(|entry| {
                if let Effect::TimerAfter { owner, id, .. } = entry
                    && *owner == me
                {
                    live.insert(id.clone());
                }
            });
            for entry in effects.iter() {
                match entry {
                    Effect::TimerAfter { owner, id, .. } if *owner == me => {
                        live.insert(id.clone());
                    }
                    Effect::TimerCancel { owner, id } if *owner == me => {
                        live.remove(id);
                    }
                    _ => {}
                }
            }
            if !live.contains(&id) && live.len() >= MAX_LIVE {
                return Ok(json!({"err":"too-many"}));
            }
            effects.push(Effect::TimerAfter {
                owner: me,
                id,
                due: timer_now(inv).saturating_add(delay),
                delay_ms: delay,
                origin: inv.origin.clone(),
                origin_gen: inv.origin_gen,
            });
            Ok(json!({"ok":null}))
        }
        "cancel" => {
            effects.push(Effect::TimerCancel { owner: me, id });
            Ok(Value::Null)
        }
        _ => Err(CallError::new(
            CallCode::NoFunction,
            format!("no host function timers.{function}"),
        )),
    }
}

fn live_mod(
    catalog: &crate::catalog::Catalog,
    local: Option<&LocalName>,
    identity: &str,
    pkg: Option<u64>,
) -> bool {
    catalog.mods.iter().any(|m| {
        m.identity == identity
            && m.enabled
            && m.error.is_none()
            && local.is_none_or(|l| &m.local == l)
            && pkg.is_some_and(|g| catalog.install_of(&m.local) == Some(g))
    })
}

impl Host {
    /// Runs `f` holding the gate of the chains in flight (19.2, Commit). No 0.2.0 effect queues
    /// stream bytes in a chain, so the pending bytes it passes, for the origin and in all, are 0.
    pub(crate) fn with_pending<R>(&self, _origin: &str, f: impl FnOnce((usize, usize)) -> R) -> R {
        let _gate = self
            .chains
            .lock()
            .expect("lock poisoned: another thread panicked while holding it");
        f((0, 0))
    }
    /// The pending bytes of the chains in flight, without waiting for their gate: `None` when the
    /// gate or a chain's log is busy. The hub lock is held by the caller, which is after the gate
    /// in the lock order, so it may only try (19.2, Commit).
    pub(crate) fn try_pending(&self) -> Option<Pending> {
        let chains = self.chains.try_lock().ok()?;
        chains
            .iter()
            .filter_map(std::sync::Weak::upgrade)
            .all(|c| c.log.try_lock().is_ok())
            .then(Pending::default)
    }
    /// A chain ended, committed or rolled back: the producers refused while it ran are scanned
    /// again, with the gate held (19.2, In flight).
    pub(crate) fn chain_ended(&self) {
        let _gate = self
            .chains
            .lock()
            .expect("lock poisoned: another thread panicked while holding it");
        self.hub.scan_ready_with(Pending::default());
    }
    /// Applies the effects of a succeeded chain, in call order (19.6, At apply).
    pub(crate) fn apply_effects(&self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::TimerAfter { owner, id, due, .. } => self
                    .timers
                    .arm(crate::state::timer_key(&owner.identity, &id), due),
                Effect::TimerCancel { .. } => {}
                Effect::AccessStart {
                    id,
                    owner,
                    owner_gen,
                    connection,
                    question,
                } => {
                    let valid = {
                        let catalog = self.catalog.lock().expect("catalog lock");
                        live_mod(&catalog, Some(&owner.local), &owner.identity, owner_gen)
                            && self.hub.conn_live(&connection, &owner.local)
                    };
                    self.access_start(id, owner, owner_gen, connection, question, valid);
                }
                Effect::ClaudeWrite { id, what, by } => self.claude_write(&id, what, &by),
                Effect::AgentOpen {
                    id,
                    name,
                    owner,
                    owner_gen,
                    origin,
                    origin_gen,
                    toolsets,
                } => {
                    // The owner and the origin client must still be the installs of the call.
                    let valid = {
                        let catalog = self
                            .catalog
                            .lock()
                            .expect("lock poisoned: another thread panicked while holding it");
                        live_mod(&catalog, Some(&owner.local), &owner.identity, owner_gen)
                            && live_mod(&catalog, None, &origin, origin_gen)
                    };
                    self.agent_open(
                        id, name, owner, owner_gen, origin, origin_gen, toolsets, valid,
                    );
                }
                Effect::AgentCall {
                    handle,
                    key,
                    id,
                    local,
                    function,
                    tool,
                    tool_install,
                    args,
                    owner,
                    owner_gen,
                    origin,
                    origin_gen,
                } => {
                    let valid = {
                        let catalog = self
                            .catalog
                            .lock()
                            .expect("lock poisoned: another thread panicked while holding it");
                        live_mod(&catalog, Some(&owner.local), &owner.identity, owner_gen)
                            && live_mod(&catalog, None, &origin, origin_gen)
                    };
                    self.agent_call(
                        handle,
                        key,
                        id,
                        tools::ToolRun {
                            local,
                            function,
                            name: tool,
                            install: tool_install,
                        },
                        args,
                        owner,
                        (origin, origin_gen),
                        valid,
                    );
                }
            }
        }
    }
}

/// The bytes that chains in flight have queued, by origin and in all (19.2, Commit).
/// The third part is each stream's own pending items and bytes, as a push counts them.
pub(crate) type Pending = (
    std::collections::HashMap<String, usize>,
    usize,
    std::collections::HashMap<String, (usize, usize)>,
);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s574_v2_start_generation_check_rejects_replaced_install() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), crate::Mode::Preview, crate::Limits::default()).unwrap();
        let provider = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/mods/s448-provider");
        host.install_folders(&[provider], 0).unwrap();
        let local = LocalName::parse("s448-provider").unwrap();
        let mut catalog = host.catalog.lock().unwrap();
        let generation = catalog.install_of(&local);
        assert!(live_mod(
            &catalog,
            Some(&local),
            "local/s448-provider",
            generation
        ));
        catalog.bump_install(&local);
        assert!(!live_mod(
            &catalog,
            Some(&local),
            "local/s448-provider",
            generation
        ));
    }
}
