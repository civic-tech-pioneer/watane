//! Fully reads async values for the contract Harness (TECHNICAL 2.6).

use super::json;
use crate::{CallError, Host};
use serde_json::{Value, json};
use wasmtime::component::Val;

fn bytes(bytes: Vec<u8>) -> Value {
    match String::from_utf8(bytes) {
        Ok(text) => json!(text),
        Err(error) => json!({
            "hex": error
                .into_bytes()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        }),
    }
}

pub(super) fn read(host: &Host, identity: &str, value: Val) -> Result<Value, CallError> {
    Ok(match value {
        Val::Future(value) => {
            let future = host
                .async_instances
                .take_byte_future(identity, Val::Future(value))?;
            let value = future
                .receiver
                .blocking_recv()
                .map_err(CallError::internal)?;
            json!({"future": value})
        }
        Val::Stream(value) => {
            let mut stream = host
                .async_instances
                .take_byte_stream(identity, Val::Stream(value))?;
            let mut parts = Vec::new();
            while let Some(part) = stream.receiver.blocking_recv() {
                parts.push(bytes(part));
            }
            json!({"stream": parts})
        }
        Val::List(values) | Val::Tuple(values) => Value::Array(
            values
                .into_iter()
                .map(|value| read(host, identity, value))
                .collect::<Result<_, _>>()?,
        ),
        Val::Record(values) => Value::Object(
            values
                .into_iter()
                .map(|(key, value)| Ok((key, read(host, identity, value)?)))
                .collect::<Result<_, CallError>>()?,
        ),
        Val::Option(None) => Value::Null,
        Val::Option(Some(value)) => read(host, identity, *value)?,
        Val::Variant(name, None) => json!(name),
        Val::Variant(name, Some(value)) => json!({name: read(host, identity, *value)?}),
        Val::Result(result) => {
            let (case, value) = match result {
                Ok(value) => ("ok", value),
                Err(value) => ("err", value),
            };
            json!({case: match value {
                Some(value) => read(host, identity, *value)?,
                None => Value::Null,
            }})
        }
        value => json::encode(&value)?,
    })
}
