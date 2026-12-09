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
use wasmtime::ResourceLimiter;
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
