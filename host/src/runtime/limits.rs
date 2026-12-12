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
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::task::Waker;
use wasmtime::ResourceLimiter;
use wasmtime::component::{Type, Val};

#[derive(Default, Debug)]
pub(crate) struct InboundMeter {
    pairs: Mutex<HashMap<(String, String), InboundUse>>,
    waiters: Mutex<HashMap<u64, Waker>>,
    next_waiter: AtomicU64,
}
#[derive(Clone, Copy, Debug, Default)]
struct InboundUse {
    tasks: usize,
    handles: usize,
    bytes: usize,
}
#[derive(Debug)]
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
    host: std::sync::Weak<crate::Host>,
    consumer: crate::LocalName,
    interface: watane_pkg::InterfaceName,
    consumer_generation: Option<u64>,
    provider_generation: Option<u64>,
    waiter_id: u64,
}
impl PipeBudget {
    pub(super) fn new(
        meter: Arc<InboundMeter>,
        caller: String,
        callee: String,
        limits: Limits,
        host: &Arc<crate::Host>,
        consumer: crate::LocalName,
        interface: watane_pkg::InterfaceName,
    ) -> Result<Self, CallError> {
        let handle = meter.reserve_payload(caller.clone(), callee.clone(), 0, 1, &limits)?;
        let catalog = host.catalog.lock().expect("catalog lock poisoned");
        let consumer_generation = catalog.install_of(&consumer);
        let provider_generation = catalog
            .mods
            .iter()
            .find(|m| m.identity == callee)
            .and_then(|provider| catalog.install_of(&provider.local));
        let live = catalog.mods.iter().find(|m| m.local == consumer && m.identity == caller && m.enabled && m.error.is_none())
            .is_some_and(|consumer_mod| consumer_mod.grants.iter().any(|grant| grant.granted && matches!(&grant.grant, watane_pkg::Grant::Call { interface: granted_interface, .. } if granted_interface == &interface))
                && consumer_mod.links.iter().any(|link| matches!(link.kind, crate::LinkKind::Call)
                    && link.interface == interface
                    && link.provider.as_ref().and_then(|provider| catalog.mods.iter().find(|m| &m.local == provider))
                        .is_some_and(|provider| provider.identity == callee && provider.enabled && provider.error.is_none())));
        if !live || consumer_generation.is_none() || provider_generation.is_none() {
            return Err(CallError::new(
                crate::CallCode::Cancelled,
                "Call link withdrawn before pipe attachment",
            ));
        }
        let waiter_id = meter.next_waiter.fetch_add(1, Ordering::Relaxed);
        Ok(Self {
            meter,
            caller,
            callee,
            limits,
            _handle: handle,
            host: Arc::downgrade(host),
            consumer,
            interface,
            consumer_generation,
            provider_generation,
            waiter_id,
        })
    }
    pub(super) fn try_item(
        &self,
        bytes: usize,
        waker: &Waker,
    ) -> Result<Option<InboundGuard>, CallError> {
        self.meter.try_payload(
            self.caller.clone(),
            self.callee.clone(),
            bytes,
            &self.limits,
            waker,
            self.waiter_id,
        )
    }
    pub(super) fn poll_deliver(
        &self,
        bytes: usize,
        waker: &Waker,
        land: impl FnOnce(),
    ) -> Result<Option<InboundGuard>, CallError> {
        let host = self
            .host
            .upgrade()
            .ok_or_else(|| CallError::new(crate::CallCode::Cancelled, "host closed"))?;
        let catalog = host.catalog.lock().expect("catalog lock poisoned");
        let live = catalog.mods.iter().find(|m| m.local == self.consumer && m.identity == self.caller && m.enabled && catalog.install_of(&m.local) == self.consumer_generation)
            .is_some_and(|consumer| consumer.grants.iter().any(|grant| grant.granted && matches!(&grant.grant, watane_pkg::Grant::Call { interface, .. } if interface == &self.interface))
                && consumer.links.iter().any(|link| matches!(link.kind, crate::LinkKind::Call)
                    && link.interface == self.interface
                    && link.provider.as_ref().and_then(|provider| catalog.mods.iter().find(|m| &m.local == provider))
                        .is_some_and(|provider| provider.identity == self.callee && provider.enabled && catalog.install_of(&provider.local) == self.provider_generation)));
        if !live {
            return Err(CallError::new(
                crate::CallCode::Cancelled,
                "Call link withdrawn before pipe item",
            ));
        }
        let guard = self.try_item(bytes, waker)?;
        if guard.is_some() {
            land();
        }
        Ok(guard)
    }
}
impl Drop for PipeBudget {
    fn drop(&mut self) {
        self.meter
            .waiters
            .lock()
            .expect("inbound waiters lock poisoned")
            .remove(&self.waiter_id);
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
        drop(pairs);
        for (_, waker) in std::mem::take(
            &mut *self
                .meter
                .waiters
                .lock()
                .expect("inbound waiters lock poisoned"),
        ) {
            waker.wake();
        }
    }
}
impl InboundMeter {
    pub(super) fn reserve(
        self: &Arc<Self>,
        caller: String,
        callee: String,
        args: &[Val],
        types: &[Type],
        limits: &Limits,
    ) -> Result<InboundGuard, CallError> {
        if args.len() != types.len() {
            return Err(CallError::internal("inbound argument type count mismatch"));
        }
        let mut charge = InboundUse {
            tasks: 1,
            ..InboundUse::default()
        };
        for (value, ty) in args.iter().zip(types) {
            let (bytes, handles) = val_charge(value, ty);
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
    pub(super) fn reserve_value(
        self: &Arc<Self>,
        caller: String,
        callee: String,
        value: &Val,
        ty: &Type,
        limits: &Limits,
    ) -> Result<InboundGuard, CallError> {
        let (bytes, handles) = val_charge(value, ty);
        self.reserve_payload(caller, callee, bytes, handles, limits)
    }
    fn try_payload(
        self: &Arc<Self>,
        caller: String,
        callee: String,
        bytes: usize,
        limits: &Limits,
        waker: &Waker,
        waiter_id: u64,
    ) -> Result<Option<InboundGuard>, CallError> {
        if bytes > limits.inbound_pair_bytes || bytes > limits.inbound_total_bytes {
            return Err(CallError::limit(
                Limit::Inbound,
                "pipe item exceeds inbound byte allowance",
            ));
        }
        match self.reserve_payload(caller.clone(), callee.clone(), bytes, 0, limits) {
            Ok(guard) => Ok(Some(guard)),
            Err(error) if matches!(error.code, crate::CallCode::Limit(Limit::Inbound)) => {
                self.waiters
                    .lock()
                    .expect("inbound waiters lock poisoned")
                    .insert(waiter_id, waker.clone());
                match self.reserve_payload(caller, callee, bytes, 0, limits) {
                    Ok(guard) => Ok(Some(guard)),
                    Err(error) if matches!(error.code, crate::CallCode::Limit(Limit::Inbound)) => {
                        Ok(None)
                    }
                    Err(error) => Err(error),
                }
            }
            Err(error) => Err(error),
        }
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
fn val_charge(value: &Val, ty: &Type) -> (usize, usize) {
    let (bytes, handles) = value_charge(value);
    (bytes.max(canonical_charge(value, ty)), handles)
}

fn aligned(size: usize, alignment: usize) -> usize {
    size.saturating_add(alignment - 1) / alignment * alignment
}

// Canonical ABI memory32 layout. Use a four-byte discriminant even when a
// smaller one would fit: this is a conservative floor for every case.
fn type_layout(ty: &Type) -> (usize, usize) {
    match ty {
        Type::Bool | Type::S8 | Type::U8 => (1, 1),
        Type::S16 | Type::U16 => (2, 2),
        Type::S32 | Type::U32 | Type::Float32 | Type::Char => (4, 4),
        Type::S64 | Type::U64 | Type::Float64 => (8, 8),
        Type::String | Type::List(_) | Type::Map(_) => (8, 4),
        Type::Own(_) | Type::Borrow(_) | Type::Future(_) | Type::Stream(_) | Type::ErrorContext => {
            (4, 4)
        }
        Type::Enum(_) => (4, 4),
        Type::Flags(flags) => (flags.names().len().div_ceil(32).max(1) * 4, 4),
        Type::Option(option) => case_layout(std::iter::once(option.ty())),
        Type::Result(result) => case_layout([result.ok(), result.err()].into_iter().flatten()),
        Type::Variant(variant) => case_layout(variant.cases().filter_map(|case| case.ty)),
        Type::Tuple(tuple) => fields_layout(tuple.types()),
        Type::Record(record) => fields_layout(record.fields().map(|field| field.ty)),
        Type::FixedLengthList(list) => {
            let (size, alignment) = type_layout(&list.ty());
            (
                aligned(size, alignment).saturating_mul(list.len() as usize),
                alignment,
            )
        }
    }
}

fn fields_layout(types: impl Iterator<Item = Type>) -> (usize, usize) {
    let (mut size, mut alignment) = (0usize, 1usize);
    for ty in types {
        let (field_size, field_alignment) = type_layout(&ty);
        size = aligned(size, field_alignment).saturating_add(field_size);
        alignment = alignment.max(field_alignment);
    }
    (aligned(size, alignment), alignment)
}

fn case_layout(types: impl Iterator<Item = Type>) -> (usize, usize) {
    let (mut payload_size, mut alignment) = (0usize, 4usize);
    for ty in types {
        let (size, align) = type_layout(&ty);
        payload_size = payload_size.max(size);
        alignment = alignment.max(align);
    }
    (
        aligned(
            aligned(4, alignment).saturating_add(payload_size),
            alignment,
        ),
        alignment,
    )
}

fn dynamic_excess(value: &Val, ty: &Type) -> usize {
    canonical_charge(value, ty).saturating_sub(type_layout(ty).0)
}

fn canonical_charge(value: &Val, ty: &Type) -> usize {
    let base = type_layout(ty).0;
    match (value, ty) {
        (Val::String(s), Type::String) => base.saturating_add(s.len()),
        (Val::List(xs), Type::List(list)) => {
            let element = list.ty();
            let (size, alignment) = type_layout(&element);
            xs.iter().fold(base, |bytes, value| {
                bytes
                    .saturating_add(canonical_charge(value, &element).max(aligned(size, alignment)))
            })
        }
        (Val::Map(xs), Type::Map(map)) => {
            let (key, value_ty) = (map.key(), map.value());
            let (entry_size, _) = fields_layout([key.clone(), value_ty.clone()].into_iter());
            xs.iter().fold(base, |bytes, (k, v)| {
                bytes
                    .saturating_add(entry_size)
                    .saturating_add(dynamic_excess(k, &key))
                    .saturating_add(dynamic_excess(v, &value_ty))
            })
        }
        (Val::Tuple(xs), Type::Tuple(tuple)) => {
            tuple.types().zip(xs).fold(base, |bytes, (ty, value)| {
                bytes.saturating_add(dynamic_excess(value, &ty))
            })
        }
        (Val::Record(xs), Type::Record(record)) => record.fields().fold(base, |bytes, field| {
            bytes.saturating_add(
                xs.iter()
                    .find(|(name, _)| name == field.name)
                    .map_or(0, |(_, value)| dynamic_excess(value, &field.ty)),
            )
        }),
        (Val::FixedLengthList(xs), Type::FixedLengthList(list)) => {
            xs.iter().fold(base, |bytes, value| {
                bytes.saturating_add(dynamic_excess(value, &list.ty()))
            })
        }
        (Val::Option(Some(value)), Type::Option(option)) => {
            base.saturating_add(dynamic_excess(value, &option.ty()))
        }
        (Val::Result(Ok(Some(value))), Type::Result(result)) => result
            .ok()
            .map_or(base, |ty| base.saturating_add(dynamic_excess(value, &ty))),
        (Val::Result(Err(Some(value))), Type::Result(result)) => result
            .err()
            .map_or(base, |ty| base.saturating_add(dynamic_excess(value, &ty))),
        (Val::Variant(name, Some(value)), Type::Variant(variant)) => variant
            .cases()
            .find(|case| case.name == name)
            .and_then(|case| case.ty)
            .map_or(base, |ty| base.saturating_add(dynamic_excess(value, &ty))),
        _ => base,
    }
}

fn value_charge(value: &Val) -> (usize, usize) {
    match value {
        Val::Future(_) | Val::Stream(_) | Val::Resource(_) | Val::ErrorContext(_) => (4, 1),
        // The canonical string is a pointer/length pair. Reserve an extra
        // flat slot so a list of tiny strings cannot exhaust the receiver's
        // store while appearing cheap to the inbound meter.
        Val::String(s) => (s.len().saturating_add(16), 0),
        Val::Enum(s) => (s.len().max(4), 0),
        Val::List(xs) => {
            if xs.iter().all(|v| matches!(v, Val::U8(_))) {
                return (xs.len().saturating_add(8), 0);
            }
            xs.iter()
                .map(value_charge)
                .fold((8usize, 0usize), |(b, h), (next_b, next_h)| {
                    // A list element needs at least one canonical flat slot.
                    (b.saturating_add(next_b.max(8)), h.saturating_add(next_h))
                })
        }
        Val::Tuple(xs) | Val::FixedLengthList(xs) => xs
            .iter()
            .map(value_charge)
            .fold((0, 0), |(b, h), (next_b, next_h)| {
                (b.saturating_add(next_b), h.saturating_add(next_h))
            }),
        Val::Map(xs) => xs
            .iter()
            .flat_map(|(key, value)| [key, value])
            .map(value_charge)
            .fold((8usize, 0usize), |(b, h), (next_b, next_h)| {
                (b.saturating_add(next_b), h.saturating_add(next_h))
            }),
        Val::Record(xs) => xs
            .iter()
            .map(|(key, value)| {
                let (bytes, handles) = value_charge(value);
                (bytes.saturating_add(key.len()), handles)
            })
            .fold((0, 0), |(b, h), (next_b, next_h)| {
                (b.saturating_add(next_b), h.saturating_add(next_h))
            }),
        Val::Variant(_, inner) => {
            let (bytes, handles) = inner.as_ref().map_or((0, 0), |value| value_charge(value));
            (bytes.saturating_add(4), handles)
        }
        Val::Option(inner) => {
            let (bytes, handles) = inner.as_ref().map_or((0, 0), |value| value_charge(value));
            (bytes.saturating_add(4), handles)
        }
        Val::Result(inner) => inner
            .as_ref()
            .ok()
            .and_then(Option::as_ref)
            .or_else(|| inner.as_ref().err().and_then(Option::as_ref))
            .map_or((4, 0), |value| {
                let (bytes, handles) = value_charge(value);
                (bytes.saturating_add(4), handles)
            }),
        Val::Flags(names) => (names.iter().map(String::len).sum::<usize>().max(4), 0),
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

#[cfg(test)]
mod s443_tests {
    use super::*;

    #[test]
    fn s443_inbound_zero_size_list_elements_still_cost_a_val() {
        let empty = Val::List((0..4).map(|_| Val::Option(None)).collect());
        assert_eq!(value_charge(&empty), (40, 0));
        assert_eq!(value_charge(&Val::String(String::new())), (16, 0));
        assert_eq!(value_charge(&Val::List(Vec::new())), (8, 0));
    }

    // HOST-F-6/HOST-F-7: a feasible pipe item waits for released bytes;
    // an item larger than the absolute allowance is refused at once.
    #[test]
    fn s443_host_f_6_host_f_7_inbound_pipe_backpressure_and_absolute_refusal() {
        let meter = Arc::new(InboundMeter::default());
        let limits = Limits {
            inbound_pair_bytes: 4,
            inbound_total_bytes: 4,
            ..Limits::default()
        };
        let first = meter
            .reserve_payload("caller".into(), "callee".into(), 4, 0, &limits)
            .unwrap();
        let waker = Waker::noop();
        assert!(
            meter
                .try_payload("caller".into(), "callee".into(), 2, &limits, waker, 1)
                .unwrap()
                .is_none()
        );
        assert_eq!(meter.waiters.lock().unwrap().len(), 1);
        drop(first);
        assert!(
            meter
                .try_payload("caller".into(), "callee".into(), 2, &limits, waker, 1)
                .unwrap()
                .is_some()
        );
        assert!(matches!(
            meter
                .try_payload("caller".into(), "callee".into(), 5, &limits, waker, 1)
                .unwrap_err()
                .code,
            crate::CallCode::Limit(Limit::Inbound)
        ));
    }
}
