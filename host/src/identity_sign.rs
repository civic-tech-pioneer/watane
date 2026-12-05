//! P17 identity signing: the types of the app's `IdentitySigner`, the request grammar and the
//! map from its errors to the WIT of `watane:host/identity-sign` (TECHNICAL 6.12).

use crate::{CallCode, CallError};
use serde_json::{Value, json};
use std::sync::Arc;

/// What the host passes to the app for one signature. Every field comes from the call
/// transport and the catalog, except `purpose` and `bytes`, which the mod gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdentitySignAsk {
    pub asker: String,
    pub name: String,
    pub origin: String,
    pub origin_client: Option<String>,
    pub purpose: String,
    pub bytes: Vec<u8>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdentitySignResult {
    pub asker: String,
    pub signature: [u8; 64],
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdentitySignError {
    NoIdentity,
    OwnHeadUnconfirmed,
    Compromised,
    Refused,
    Unavailable,
    InvalidRequest,
    IdentityChanged,
    NotGranted,
}
pub trait IdentitySigner: Send + Sync + 'static {
    fn public_key(&self, asker: &str) -> Result<String, IdentitySignError>;
    fn sign(
        &self,
        ask: IdentitySignAsk,
        still_granted: Arc<dyn Fn() -> bool + Send + Sync>,
    ) -> Result<IdentitySignResult, IdentitySignError>;
}

pub(crate) const MAX_PURPOSE: usize = 64;
pub(crate) const MAX_BYTES: usize = 65_536;

/// 1 to 64 bytes of `A-Z a-z 0-9 . _ - /`, with no empty slash component.
pub(crate) fn valid_request(purpose: &str, bytes: &[u8]) -> bool {
    !purpose.is_empty()
        && purpose.len() <= MAX_PURPOSE
        && bytes.len() <= MAX_BYTES
        && purpose.split('/').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        })
}

/// The WIT result of one function (6.12): `NotGranted` fails the whole call (W9), a changed
/// identity is `unavailable`.
pub(crate) fn wit_result(result: Result<Value, IdentitySignError>) -> Result<Value, CallError> {
    match result {
        Ok(value) => Ok(json!({"ok": value})),
        Err(error) => Ok(json!({"err": match error {
            IdentitySignError::NotGranted => {
                return Err(CallError::new(
                    CallCode::NotGranted,
                    "the signer no longer lets this mod sign",
                ));
            }
            IdentitySignError::NoIdentity => "no-identity",
            IdentitySignError::OwnHeadUnconfirmed => "own-head-unconfirmed",
            IdentitySignError::Compromised => "compromised",
            IdentitySignError::Refused => "refused",
            IdentitySignError::InvalidRequest => "invalid-request",
            IdentitySignError::Unavailable | IdentitySignError::IdentityChanged => "unavailable",
        }})),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // AC3: each variant maps to its WIT error.
    #[test]
    fn ac3_every_error_maps_to_its_wit_case() {
        let cases = [
            (IdentitySignError::NoIdentity, "no-identity"),
            (
                IdentitySignError::OwnHeadUnconfirmed,
                "own-head-unconfirmed",
            ),
            (IdentitySignError::Compromised, "compromised"),
            (IdentitySignError::Refused, "refused"),
            (IdentitySignError::Unavailable, "unavailable"),
            (IdentitySignError::InvalidRequest, "invalid-request"),
            (IdentitySignError::IdentityChanged, "unavailable"),
        ];
        for (error, wit) in cases {
            assert_eq!(wit_result(Err(error)).unwrap(), json!({"err": wit}));
        }
        assert_eq!(
            wit_result(Err(IdentitySignError::NotGranted))
                .unwrap_err()
                .code,
            CallCode::NotGranted
        );
        assert_eq!(wit_result(Ok(json!("k"))).unwrap(), json!({"ok": "k"}));
    }

    #[test]
    fn the_request_grammar_of_6_12() {
        assert!(valid_request("attitudes/vote", b""));
        assert!(valid_request(&"a".repeat(64), &vec![0; 65_536]));
        for bad in ["", "a b", "/a", "a/", "a//b", "é"] {
            assert!(!valid_request(bad, b""), "{bad:?}");
        }
        assert!(!valid_request(&"a".repeat(65), b""));
        assert!(!valid_request("a", &vec![0; 65_537]));
    }
}
