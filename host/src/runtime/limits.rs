//! Limits (TECHNICAL 6.2) and error classification (TECHNICAL 6.7): `Limits`,
//! the memory limiter and the mapping of wasmtime errors to `CallError`.

#[derive(Clone, Debug)]
pub struct Limits {
    pub memory: usize,
    /// Wasmtime's component handle table is not charged to linear memory.
    pub handles: usize,
    pub inbound_pair_tasks: usize,
    pub inbound_pair_handles: usize,
    pub inbound_pair_bytes: usize,
    pub inbound_total_tasks: usize,
    pub inbound_total_handles: usize,
    pub inbound_total_bytes: usize,
    pub depth: u32,
    pub hops: u8,
    pub deliveries: usize,
    pub key_bytes: usize,
    pub value_bytes: usize,
    pub call_write_bytes: usize,
    pub quota_bytes: u64,
    pub outbox_events: usize,
    pub outbox_bytes: usize,
    pub effect_entries: usize,
    pub effect_bytes: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            memory: 64 << 20,
            handles: 10_000,
            inbound_pair_tasks: 100,
            inbound_pair_handles: 1_000,
            inbound_pair_bytes: 16 << 20,
            inbound_total_tasks: 1_000,
            inbound_total_handles: 5_000,
            inbound_total_bytes: 32 << 20,
            depth: 8,
            hops: 8,
            deliveries: 256,
            key_bytes: 1024,
            value_bytes: 4 << 20,
            call_write_bytes: 16 << 20,
            quota_bytes: 256 << 20,
            outbox_events: 256,
            outbox_bytes: 16 << 20,
            effect_entries: 1024,
            effect_bytes: 64 << 20,
        }
    }
}

use crate::{CallError, Limit};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use wasmtime::ResourceLimiter;
use wasmtime::component::Val;

#[derive(Default, Debug)]
pub(crate) struct InboundMeter {
    pairs: Mutex<HashMap<(String, String), InboundUse>>,
}
#[derive(Clone, Copy, Debug, Default)]
struct InboundUse {
    tasks: usize,
    handles: usize,
    bytes: usize,
}
pub(super) struct InboundGuard {
    meter: Arc<InboundMeter>,
    pair: (String, String),
    charge: InboundUse,
}
pub(super) struct PipeBudget {
    meter: Arc<InboundMeter>,
    caller: String,
    callee: String,
    limits: Limits,
    _handle: InboundGuard,
}
impl PipeBudget {
    pub(super) fn new(
        meter: Arc<InboundMeter>,
        caller: String,
        callee: String,
        limits: Limits,
    ) -> Result<Self, CallError> {
        let handle = meter.reserve_payload(caller.clone(), callee.clone(), 0, 1, &limits)?;
        Ok(Self {
            meter,
            caller,
            callee,
            limits,
            _handle: handle,
        })
    }
    pub(super) fn item(&self, bytes: usize) -> Result<InboundGuard, CallError> {
        self.meter.reserve_payload(
            self.caller.clone(),
            self.callee.clone(),
            bytes,
            0,
            &self.limits,
        )
    }
}
impl Drop for InboundGuard {
    fn drop(&mut self) {
        let mut pairs = self.meter.pairs.lock().expect("inbound lock poisoned");
        if let Some(use_) = pairs.get_mut(&self.pair) {
            use_.tasks -= self.charge.tasks;
            use_.handles -= self.charge.handles;
            use_.bytes -= self.charge.bytes;
            if use_.tasks == 0 && use_.handles == 0 && use_.bytes == 0 {
                pairs.remove(&self.pair);
            }
        }
    }
}
impl InboundMeter {
    pub(super) fn reserve(
        self: &Arc<Self>,
        caller: String,
        callee: String,
        args: &[Val],
        limits: &Limits,
    ) -> Result<InboundGuard, CallError> {
        let mut charge = InboundUse {
            tasks: 1,
            ..InboundUse::default()
        };
        for value in args {
            let (bytes, handles) = val_charge(value);
            charge.bytes = charge.bytes.saturating_add(bytes);
            charge.handles = charge.handles.saturating_add(handles);
        }
        self.reserve_charge((caller, callee), charge, limits)
    }
    pub(super) fn reserve_payload(
        self: &Arc<Self>,
        caller: String,
        callee: String,
        bytes: usize,
        handles: usize,
        limits: &Limits,
    ) -> Result<InboundGuard, CallError> {
        self.reserve_charge(
            (caller, callee),
            InboundUse {
                tasks: 0,
                bytes,
                handles,
            },
            limits,
        )
    }
    fn reserve_charge(
        self: &Arc<Self>,
        pair: (String, String),
        charge: InboundUse,
        limits: &Limits,
    ) -> Result<InboundGuard, CallError> {
        let mut pairs = self.pairs.lock().expect("inbound lock poisoned");
        let one = pairs.get(&pair).copied().unwrap_or_default();
        let total = pairs
            .iter()
            .filter(|((_, callee), _)| callee == &pair.1)
            .fold(InboundUse::default(), |mut sum, (_, use_)| {
                sum.tasks += use_.tasks;
                sum.handles += use_.handles;
                sum.bytes += use_.bytes;
                sum
            });
        if one.tasks.saturating_add(charge.tasks) > limits.inbound_pair_tasks
            || one.handles.saturating_add(charge.handles) > limits.inbound_pair_handles
            || one.bytes.saturating_add(charge.bytes) > limits.inbound_pair_bytes
            || total.tasks.saturating_add(charge.tasks) > limits.inbound_total_tasks
            || total.handles.saturating_add(charge.handles) > limits.inbound_total_handles
            || total.bytes.saturating_add(charge.bytes) > limits.inbound_total_bytes
        {
            return Err(CallError::limit(
                Limit::Inbound,
                "inbound task, handle or byte allowance exceeded",
            ));
        }
        pairs.insert(
            pair.clone(),
            InboundUse {
                tasks: one.tasks + charge.tasks,
                handles: one.handles + charge.handles,
                bytes: one.bytes + charge.bytes,
            },
        );
        Ok(InboundGuard {
            meter: Arc::clone(self),
            pair,
            charge,
        })
    }
}
fn val_charge(value: &Val) -> (usize, usize) {
    match value {
        Val::Future(_) | Val::Stream(_) | Val::Resource(_) | Val::ErrorContext(_) => (0, 1),
        Val::String(s) | Val::Enum(s) => (s.len(), 0),
        Val::List(xs) | Val::Tuple(xs) | Val::FixedLengthList(xs) => {
            if xs.iter().all(|v| matches!(v, Val::U8(_))) {
                return (xs.len(), 0);
            }
            xs.iter()
                .map(val_charge)
                .fold((0, 0), |(b, h), (next_b, next_h)| {
                    (b.saturating_add(next_b), h.saturating_add(next_h))
                })
        }
        Val::Map(xs) => xs
            .iter()
            .flat_map(|(key, value)| [key, value])
            .map(val_charge)
            .fold((0, 0), |(b, h), (next_b, next_h)| {
                (b.saturating_add(next_b), h.saturating_add(next_h))
            }),
        Val::Record(xs) => xs
            .iter()
            .map(|(key, value)| {
                let (bytes, handles) = val_charge(value);
                (bytes.saturating_add(key.len()), handles)
            })
            .fold((0, 0), |(b, h), (next_b, next_h)| {
                (b.saturating_add(next_b), h.saturating_add(next_h))
            }),
        Val::Variant(name, inner) => {
            let (bytes, handles) = inner.as_ref().map_or((0, 0), |value| val_charge(value));
            (bytes.saturating_add(name.len()), handles)
        }
        Val::Option(inner) => inner.as_ref().map_or((0, 0), |value| val_charge(value)),
        Val::Result(inner) => inner
            .as_ref()
            .ok()
            .and_then(Option::as_ref)
            .or_else(|| inner.as_ref().err().and_then(Option::as_ref))
            .map_or((0, 0), |value| val_charge(value)),
        Val::Flags(names) => (names.iter().map(String::len).sum(), 0),
        _ => (8, 0),
    }
}
pub(crate) struct Limiter {
    maximum: usize,
    allocated: usize,
}
impl Limiter {
    pub fn new(maximum: usize) -> Self {
        Self {
            maximum,
            allocated: 0,
        }
    }
}
impl ResourceLimiter for Limiter {
    fn memory_growing(
        &mut self,
        current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        let total = self
            .allocated
            .saturating_add(desired.saturating_sub(current));
        if total > self.maximum || maximum.is_some_and(|max| desired > max) {
            return Err(CallError::limit(Limit::Memory, "linear memory limit exceeded").into());
        }
        self.allocated = total;
        Ok(true)
    }
    fn memory_grow_failed(&mut self, error: wasmtime::Error) -> wasmtime::Result<()> {
        Err(CallError::limit(Limit::Memory, format!("memory allocation failed: {error}")).into())
    }
    fn table_growing(
        &mut self,
        _current: usize,
        desired: usize,
        maximum: Option<usize>,
    ) -> wasmtime::Result<bool> {
        if desired > 100_000 || maximum.is_some_and(|max| desired > max) {
            return Err(CallError::limit(Limit::Memory, "table element limit exceeded").into());
        }
        Ok(true)
    }
    fn instances(&self) -> usize {
        64
    }
    fn tables(&self) -> usize {
        64
    }
    fn memories(&self) -> usize {
        16
    }
}
pub(crate) fn classify(
    error: wasmtime::Error,
    stderr: &wasmtime_wasi::p2::pipe::MemoryOutputPipe,
) -> CallError {
    if let Some(cause) = error
        .chain()
        .filter_map(|e| e.downcast_ref::<CallError>())
        .last()
    {
        return cause.clone();
    }
    let bytes = stderr.contents();
    let tail = &bytes[bytes.len().saturating_sub(4096)..];
    CallError::new(
        crate::CallCode::Trap,
        format!("{error:#}\n{}", String::from_utf8_lossy(tail)),
    )
}
