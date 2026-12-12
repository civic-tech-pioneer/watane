//! Typed async call fakes for the contract Harness (TECHNICAL 2.6).

use super::super::async_instance::{WorkflowAnswer, WorkflowFailure};
use super::super::{Ctx, json};
use crate::{CallCode, CallError};
use serde_json::Value;
use std::collections::VecDeque;
use std::pin::Pin;
use std::task::{Context, Poll};
use wasmtime::StoreContextMut;
use wasmtime::component::{
    Access, Destination, FutureProducer, FutureReader, StreamProducer, StreamReader, StreamResult,
    Type, Val, VecBuffer,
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
    if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(bad("hex chunk must contain only ASCII hex digits"));
    }
    if hex.len() % 2 != 0 {
        return Err(bad("hex chunk must have even length"));
    }
    (0..hex.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).map_err(CallError::internal))
        .collect()
}

fn workflow_answer(value: &Value) -> Result<WorkflowAnswer, CallError> {
    let object = value
        .as_object()
        .filter(|object| object.len() == 1)
        .ok_or_else(|| bad("expected workflow future result"))?;
    if let Some(ok) = object.get("ok") {
        return Ok(Ok(list(ok)?));
    }
    let failure = object
        .get("err")
        .ok_or_else(|| bad("expected workflow future result"))?;
    let failure = match failure {
        Value::String(code) if code == "unknown-workflow" => WorkflowFailure::UnknownWorkflow,
        Value::String(code) if code == "id-reused" => WorkflowFailure::IdReused,
        Value::String(code) if code == "not-yours" => WorkflowFailure::NotYours,
        Value::String(code) if code == "cancelled" => WorkflowFailure::Cancelled,
        Value::Object(object) if object.len() == 1 => {
            let (code, message) = object.iter().next().expect("one failure case");
            let message = message
                .as_str()
                .ok_or_else(|| bad("expected workflow failure text"))?
                .to_owned();
            match code.as_str() {
                "bad-input" => WorkflowFailure::BadInput(message),
                "failed" => WorkflowFailure::Failed(message),
                _ => return Err(bad("unknown workflow failure")),
            }
        }
        _ => return Err(bad("unknown workflow failure")),
    };
    Ok(Err(failure))
}

fn workflow_result(ty: &Type) -> bool {
    matches!(ty, Type::Result(result)
        if result.ok().is_some_and(|ty| byte_list(&ty))
        && result.err().is_some_and(|ty| matches!(ty, Type::Variant(_))))
}

pub(super) fn decode(
    store: &mut Access<'_, Ctx>,
    ty: &Type,
    fake: &Value,
) -> Result<Val, CallError> {
    match ty {
        Type::Future(future) => {
            let payload = future.ty().ok_or_else(|| bad("future has no payload"))?;
            let value = fake
                .get("future")
                .ok_or_else(|| bad("expected future fake"))?;
            if workflow_result(&payload) {
                let reader = FutureReader::new(
                    &mut *store,
                    ReadyWorkflowFuture(Some(workflow_answer(value)?)),
                )
                .map_err(CallError::internal)?;
                return Ok(Val::Future(
                    reader
                        .try_into_future_any(&mut *store)
                        .map_err(CallError::internal)?,
                ));
            }
            if !byte_list(&payload) {
                return Err(bad(
                    "fake future payload must be list<u8> or workflow result",
                ));
            }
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
            if !byte_list(&payload) && !matches!(payload, Type::U8) {
                return Err(bad("fake stream payload must be u8 or list<u8>"));
            }
            let parts = fake
                .get("stream")
                .and_then(Value::as_array)
                .ok_or_else(|| bad("expected stream fake"))?;
            let parts = parts
                .iter()
                .map(chunk)
                .collect::<Result<VecDeque<_>, _>>()?;
            if parts.iter().any(Vec::is_empty) {
                return Err(bad("fake stream chunk must not be empty"));
            }
            if matches!(payload, Type::U8) {
                let reader = StreamReader::new(&mut *store, ReadyByteStream(parts))
                    .map_err(CallError::internal)?;
                Ok(Val::Stream(
                    reader
                        .try_into_stream_any(&mut *store)
                        .map_err(CallError::internal)?,
                ))
            } else {
                let reader = StreamReader::new(&mut *store, ReadyStream(parts))
                    .map_err(CallError::internal)?;
                Ok(Val::Stream(
                    reader
                        .try_into_stream_any(&mut *store)
                        .map_err(CallError::internal)?,
                ))
            }
        }
        _ => json::decode(ty, fake, "$"),
    }
}

struct ReadyFuture(Option<Vec<u8>>);
struct ReadyWorkflowFuture(Option<WorkflowAnswer>);
impl FutureProducer<Ctx> for ReadyWorkflowFuture {
    type Item = WorkflowAnswer;

    fn poll_produce(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
        _: StoreContextMut<'_, Ctx>,
        finish: bool,
    ) -> Poll<wasmtime::Result<Option<Self::Item>>> {
        Poll::Ready(Ok(if finish { None } else { self.0.take() }))
    }
}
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
struct ReadyByteStream(VecDeque<Vec<u8>>);
impl StreamProducer<Ctx> for ReadyByteStream {
    type Item = u8;
    type Buffer = VecBuffer<u8>;

    fn poll_produce(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
        _: StoreContextMut<'_, Ctx>,
        mut destination: Destination<'_, u8, Self::Buffer>,
        finish: bool,
    ) -> Poll<wasmtime::Result<StreamResult>> {
        if finish {
            return Poll::Ready(Ok(StreamResult::Cancelled));
        }
        match self.0.pop_front() {
            Some(part) => {
                destination.set_buffer(part.into());
                Poll::Ready(Ok(StreamResult::Completed))
            }
            None => Poll::Ready(Ok(StreamResult::Dropped)),
        }
    }
}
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

#[cfg(test)]
mod adv_s446 {
    #[test]
    #[allow(
        clippy::disallowed_methods,
        reason = "the regression asserts malformed fake input never unwinds"
    )]
    fn adv_s446_p1_1_hex_chunk_non_ascii_refused_not_panic() {
        let fake = serde_json::json!({"hex": "a\u{e9}a"});
        let result = std::panic::catch_unwind(|| super::chunk(&fake).is_err());
        assert_eq!(result.ok(), Some(true));
    }
}
