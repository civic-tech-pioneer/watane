//! Typed async call fakes for the contract Harness (TECHNICAL 2.6).

use super::super::{Ctx, json};
use crate::{CallCode, CallError};
use serde_json::Value;
use std::collections::VecDeque;
use std::pin::Pin;
use std::task::{Context, Poll};
use wasmtime::StoreContextMut;
use wasmtime::component::{
    Access, Destination, FutureProducer, FutureReader, StreamProducer, StreamReader, StreamResult,
    Type, Val,
};

fn bad(reason: &str) -> CallError {
    CallError::new(CallCode::Trap, reason)
}

fn byte_list(ty: &Type) -> bool {
    matches!(ty, Type::List(list) if matches!(list.ty(), Type::U8))
}

fn list(value: &Value) -> Result<Vec<u8>, CallError> {
    let values = value.as_array().ok_or_else(|| bad("expected byte list"))?;
    values
        .iter()
        .map(|value| {
            value
                .as_u64()
                .and_then(|number| u8::try_from(number).ok())
                .ok_or_else(|| bad("expected byte"))
        })
        .collect()
}

fn chunk(value: &Value) -> Result<Vec<u8>, CallError> {
    if let Some(text) = value.as_str() {
        return Ok(text.as_bytes().to_vec());
    }
    let hex = value
        .get("hex")
        .and_then(Value::as_str)
        .ok_or_else(|| bad("expected text or hex chunk"))?;
    if hex.len() % 2 != 0 {
        return Err(bad("hex chunk must have even length"));
    }
    (0..hex.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).map_err(CallError::internal))
        .collect()
}

pub(super) fn decode(
    store: &mut Access<'_, Ctx>,
    ty: &Type,
    fake: &Value,
) -> Result<Val, CallError> {
    match ty {
        Type::Future(future) => {
            let payload = future.ty().ok_or_else(|| bad("future has no payload"))?;
            if !byte_list(&payload) {
                return Err(bad("fake future payload must be list<u8>"));
            }
            let value = fake
                .get("future")
                .ok_or_else(|| bad("expected future fake"))?;
            let reader = FutureReader::new(&mut *store, ReadyFuture(Some(list(value)?)))
                .map_err(CallError::internal)?;
            Ok(Val::Future(
                reader
                    .try_into_future_any(&mut *store)
                    .map_err(CallError::internal)?,
            ))
        }
        Type::Stream(stream) => {
            let payload = stream.ty().ok_or_else(|| bad("stream has no payload"))?;
            if !byte_list(&payload) {
                return Err(bad("fake stream payload must be list<u8>"));
            }
            let parts = fake
                .get("stream")
                .and_then(Value::as_array)
                .ok_or_else(|| bad("expected stream fake"))?;
            let parts = parts
                .iter()
                .map(chunk)
                .collect::<Result<VecDeque<_>, _>>()?;
            let reader =
                StreamReader::new(&mut *store, ReadyStream(parts)).map_err(CallError::internal)?;
            Ok(Val::Stream(
                reader
                    .try_into_stream_any(&mut *store)
                    .map_err(CallError::internal)?,
            ))
        }
        _ => json::decode(ty, fake, "$"),
    }
}

struct ReadyFuture(Option<Vec<u8>>);
impl FutureProducer<Ctx> for ReadyFuture {
    type Item = Vec<u8>;

    fn poll_produce(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
        _: StoreContextMut<'_, Ctx>,
        finish: bool,
    ) -> Poll<wasmtime::Result<Option<Self::Item>>> {
        Poll::Ready(Ok(if finish { None } else { self.0.take() }))
    }
}

struct ReadyStream(VecDeque<Vec<u8>>);
impl StreamProducer<Ctx> for ReadyStream {
    type Item = Vec<u8>;
    type Buffer = Option<Vec<u8>>;

    fn poll_produce(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
        _: StoreContextMut<'_, Ctx>,
        mut destination: Destination<'_, Vec<u8>, Self::Buffer>,
        finish: bool,
    ) -> Poll<wasmtime::Result<StreamResult>> {
        if finish {
            return Poll::Ready(Ok(StreamResult::Cancelled));
        }
        match self.0.pop_front() {
            Some(part) => {
                destination.set_buffer(Some(part));
                Poll::Ready(Ok(StreamResult::Completed))
            }
            None => Poll::Ready(Ok(StreamResult::Dropped)),
        }
    }
}
