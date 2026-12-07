//! The consent boundary: the `Confirm` trait and the statements it is shown.
//! Every signature waits on a `Decision` from the participant in the app.

use crate::{EntryId, Link, PublicKey, Release, ReleaseRef};
pub trait Confirm: Send + Sync {
    /// Blocks until the participant answers in the app. dist holds its
    /// own-channel lock during the call, so an implementation must not call
    /// set_name, publish, withdraw, list, include or unlist of the same Dist
    /// (it would wait forever).
    fn confirm(&self, request: &SignRequest) -> Decision;
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Approve,
    Refuse,
}

/// What a mod asks the app to sign once (P17). `asker`, `name` and `origin` come from the host's
/// transport and catalog, never from the mod's arguments.
#[derive(Clone, Debug, PartialEq)]
pub struct ModSignRequest {
    pub asker: String,
    pub name: String,
    pub origin: String,
    pub origin_client: Option<String>,
    pub purpose: String,
    pub bytes: Vec<u8>,
}
#[derive(Clone, Debug, PartialEq)]
#[allow(
    clippy::large_enum_variant,
    reason = "the fixed interface (TECHNICAL 3) holds the statement inline"
)]
pub enum SignRequest {
    /// A saved configuration (4.1.1): the participant's one yes for the exact body.
    ConfigSave {
        identity: PublicKey,
        id: [u8; 16],
        created_ms: u64,
        entries: usize,
        digest: String, // lowercase hex BLAKE3 of the exact body bytes
    },
    Statement {
        channel: PublicKey,
        fingerprint: String,
        statement: Statement, // decoded from the exact body bytes that dist signs
    },
    ModSign {
        asker: String,
        name: String,
        origin: String,
        origin_client: Option<String>,
        purpose: String,
        length: u32,
        digest: String, // lowercase hex BLAKE3-256 of the bytes
    },
}
#[derive(Clone, Debug, PartialEq)]
pub enum Statement {
    Profile(Profile),
    List(Listing),
    Include(Listing),
    Unlist {
        entry: EntryId,
        listing: Listing,
        include: bool,
    },
    /// `reference`: own key, slug and version. `release`: pkg's body (PKG-F-20).
    Release {
        reference: ReleaseRef,
        release: Release,
    },
    /// `reference` and `release`: the release that it withdraws.
    Withdraw {
        withdraw: Withdraw,
        reference: ReleaseRef,
        release: Release,
    },
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Withdraw {
    pub release: EntryId,
    pub reason: String,
} // the body (4.1)
impl Statement {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Profile(_) => "profile",
            Self::List(_) => "list",
            Self::Include(_) => "include",
            Self::Unlist { .. } => "unlist",
            Self::Release { .. } => "release",
            Self::Withdraw { .. } => "withdraw",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listing {
    pub link: Link,
    pub note: String,
}
