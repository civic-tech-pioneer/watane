//! `watane-log`: identity and signed, hash-chained channels. `Log`, `Error`
//! and the limits (TECHNICAL 2); no network code, and no knowledge of what a
//! body means.

mod entry;
mod identity;
mod key;
mod modsign;
mod store;
use ed25519_dalek::SigningKey;
pub use entry::{DecodeError, Entry, EntryId, IdTextError};
pub use key::{KeyTextError, PublicKey};
use std::fmt;
use std::path::{Path, PathBuf};
pub const MAX_KIND: usize = 32;
pub const MAX_BODY: usize = 65_536;
pub const MAX_ENTRY: usize = 65_728;
pub const MAX_SEQ: u64 = (1 << 53) - 1;
pub const BACKUP_LEN: usize = 108;

fn not_plain_text(path: &std::path::Path, expected: &str, link: bool) -> String {
    if link {
        format!(
            "{} is a symbolic link; a {expected} is required (a link is refused)",
            path.display()
        )
    } else {
        format!("{} is not a {expected}", path.display())
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error(
        "exposed: {path} has mode {mode:04o}; group and others must have no access (chmod 700 for the directory, 600 for the key)"
    )]
    Exposed { path: PathBuf, mode: u32 },
    #[error("{path} has mode {mode:04o}; the identity key requires mode 0600")]
    KeyMode { path: PathBuf, mode: u32 },
    #[error("{path} has {links} hard links; the identity key requires exactly one link")]
    KeyLinks { path: PathBuf, links: u64 },
    #[error("{path} is owned by user {owner}; the identity key must be owned by user {current}")]
    KeyOwner {
        path: PathBuf,
        owner: u32,
        current: u32,
    },
    #[error("{path} is owned by user {owner}; the log directory must be owned by user {current}")]
    DirectoryOwner {
        path: PathBuf,
        owner: u32,
        current: u32,
    },
    #[error("{}", not_plain_text(path, expected, *link))]
    NotPlain {
        path: PathBuf,
        expected: &'static str,
        link: bool,
    },
    #[error("the log directory path is empty")]
    EmptyPath,
    #[error("corrupt key file {path}: it must hold exactly 32 bytes")]
    CorruptKey { path: PathBuf },
    #[error("channel store: {0}")]
    Storage(String),
    #[error("corrupt store: entry {seq} of {author}: {cause}")]
    CorruptStore {
        author: PublicKey,
        seq: u64,
        cause: String,
    },
    #[error("invalid kind {0:?}: 1 to 32 bytes of [a-z0-9-], starting with a letter")]
    Kind(String),
    #[error("the body has {0} bytes; the limit is 65536")]
    BodyTooLarge(usize),
    #[error("configuration body is empty or exceeds 1 MiB")]
    BadConfigurationBody,
    #[error("configuration signature does not verify")]
    BadConfigurationSignature,
    #[error("configuration signer is not the expected home identity")]
    ForeignConfiguration,
    #[error("invalid P17 asker, purpose or payload")]
    InvalidModSign,
    #[error("the own identity changed during P17 signing")]
    IdentityChanged,
    #[error("the own channel is full")]
    ChannelFull,
    #[error("release reservation does not match the enrolled key or verified head")]
    ReleaseReservation,
    #[error("the channel of {0} is compromised; no entry can be added")]
    Compromised(PublicKey),
    #[error("the own channel was restored; confirm its newest head before signing")]
    OwnHeadUnconfirmed,
    #[error("entry {index} has author {found}, not {expected}")]
    AuthorMismatch {
        index: usize,
        expected: PublicKey,
        found: PublicKey,
    },
    #[error("the passphrase is empty")]
    EmptyPassphrase,
    #[error("bad backup: {field}: expected {expected}, found {found}")]
    BadBackup {
        field: &'static str,
        expected: String,
        found: String,
    },
    #[error("wrong passphrase or damaged backup")]
    WrongPassphrase,
    #[error("the current identity {0} has signed; it cannot be replaced")]
    IdentityInUse(PublicKey),
    #[error("this home holds no identity; it can read and store channels but never sign")]
    NoIdentity,
    #[error("{path} holds an identity; a home with no identity has no key file")]
    HasIdentity { path: PathBuf },
}
pub struct Log {
    inner: std::sync::Mutex<Inner>,
}
impl Log {
    pub fn open(dir: &Path) -> Result<Self, Error> {
        let (key, anchor) = identity::open(dir)?;
        let db = store::open(dir, &anchor)?;
        Ok(Self {
            inner: std::sync::Mutex::new(Inner {
                key: Some(key),
                db,
                dir: dir.to_owned(),
                anchor,
            }),
        })
    }
    pub fn open_keyless(dir: &Path) -> Result<Self, Error> {
        let anchor = identity::open_keyless(dir)?;
        let db = store::open(dir, &anchor)?;
        Ok(Self {
            inner: std::sync::Mutex::new(Inner {
                key: None,
                db,
                dir: dir.to_owned(),
                anchor,
            }),
        })
    }
    pub fn identity(&self) -> Option<PublicKey> {
        self.lock().identity()
    }
}

/// Sign only the frozen release entry of a verified reservation. No identity file is opened.
pub fn encode_reserved_release(
    seed: &[u8; 32],
    expected: PublicKey,
    head: Option<Head>,
    seq: u64,
    prev: Option<EntryId>,
    time: u64,
    body: &[u8],
) -> Result<Vec<u8>, Error> {
    if body.len() > MAX_BODY {
        return Err(Error::BodyTooLarge(body.len()));
    }
    if head.is_some_and(|head| head.seq >= MAX_SEQ) {
        return Err(Error::ChannelFull);
    }
    let key = SigningKey::from_bytes(seed);
    if key.verifying_key().as_bytes() != expected.as_bytes()
        || seq > MAX_SEQ
        || time > MAX_SEQ
        || match head {
            Some(head) => seq != head.seq + 1 || prev != Some(head.id),
            None => seq != 0 || prev.is_some(),
        }
    {
        return Err(Error::ReleaseReservation);
    }
    Ok(entry::sign_entry(&key, seq, prev, time, "release", body)
        .bytes()
        .to_vec())
}
impl fmt::Debug for Log {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.identity() {
            Some(key) => write!(f, "Log {{ identity: {key} }}"),
            None => f.write_str("Log { keyless }"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Head {
    pub seq: u64,
    pub id: EntryId,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ingest {
    pub stored: Vec<EntryId>,
    pub gap: Option<u64>,
    pub status: Status,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Ok,
    Compromised(Box<Fork>),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fork {
    pub chain: Entry,
    pub other: Entry,
}
struct Inner {
    key: Option<SigningKey>,
    db: rusqlite::Connection,
    dir: PathBuf,
    /// The checked directory handle; identity file operations are relative to it.
    anchor: identity::Anchor,
}
impl Inner {
    fn identity(&self) -> Option<PublicKey> {
        self.key.as_ref().map(|key| {
            PublicKey::from_bytes(key.verifying_key().as_bytes()).expect("generated public key")
        })
    }
}
impl Log {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .expect("lock poisoned: another thread panicked while holding it")
    }
    pub fn append(&self, kind: &str, body: &[u8]) -> Result<Entry, Error> {
        let mut inner = self.lock();
        let Inner { key, db, .. } = &mut *inner;
        let key = key.as_ref().ok_or(Error::NoIdentity)?;
        if !entry::valid_kind(kind) {
            return Err(Error::Kind(kind.to_owned()));
        }
        if body.len() > MAX_BODY {
            return Err(Error::BodyTooLarge(body.len()));
        }
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        store::append(tx, key, kind, body)
    }
    /// P17: one signature in the fixed `watane/mod-sign/1` domain (TECHNICAL 4.4). The signed
    /// marker is durable in `meta` before the signature is returned.
    pub fn sign_mod_message(
        &self,
        asker: &str,
        purpose: &str,
        bytes: &[u8],
        expected: &PublicKey,
    ) -> Result<[u8; 64], Error> {
        let mut inner = self.lock();
        let Inner { key, db, .. } = &mut *inner;
        let key = key.as_ref().ok_or(Error::NoIdentity)?;
        let own =
            PublicKey::from_bytes(key.verifying_key().as_bytes()).expect("generated public key");
        if own != *expected {
            return Err(Error::IdentityChanged);
        }
        let message = modsign::message(asker, purpose, bytes)?;
        store::mark_signed(db, &own)?;
        Ok(modsign::sign(key, &message))
    }
    /// One signature in the fixed `watane/config/1` domain over opaque bytes (TECHNICAL 4.4).
    /// It writes the same durable signed marker as P17 before it returns.
    pub fn sign_configuration(&self, body: &[u8], expected: &PublicKey) -> Result<[u8; 64], Error> {
        let mut inner = self.lock();
        let Inner { key, db, .. } = &mut *inner;
        let key = key.as_ref().ok_or(Error::NoIdentity)?;
        let own =
            PublicKey::from_bytes(key.verifying_key().as_bytes()).expect("generated public key");
        let message = modsign::config_message(body)?;
        if own != *expected {
            return Err(Error::ForeignConfiguration);
        }
        store::mark_signed(db, &own)?;
        Ok(modsign::sign(key, &message))
    }
    /// Checks `signature` over `body` in the configuration domain against this home's identity.
    pub fn verify_configuration(
        &self,
        body: &[u8],
        signature: &[u8; 64],
        expected: &PublicKey,
    ) -> Result<(), Error> {
        let own = self.lock().identity().ok_or(Error::NoIdentity)?;
        let message = modsign::config_message(body)?;
        if own != *expected {
            return Err(Error::ForeignConfiguration);
        }
        ed25519_dalek::VerifyingKey::from_bytes(own.as_bytes())
            .and_then(|k| {
                k.verify_strict(&message, &ed25519_dalek::Signature::from_bytes(signature))
            })
            .map_err(|_| Error::BadConfigurationSignature)
    }
    /// Whether the own identity has an entry or a P17 or configuration signed marker.
    pub fn has_signed(&self) -> Result<bool, Error> {
        let inner = self.lock();
        match inner.identity() {
            Some(own) => store::signed(&inner.db, &own),
            None => Ok(false),
        }
    }
    pub fn ingest(&self, author: &PublicKey, entries: &[Entry]) -> Result<Ingest, Error> {
        for (index, e) in entries.iter().enumerate() {
            if e.author() != *author {
                return Err(Error::AuthorMismatch {
                    index,
                    expected: *author,
                    found: e.author(),
                });
            }
        }
        let mut inner = self.lock();
        let tx = inner
            .db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        store::ingest(tx, author, entries)
    }
    pub fn entries(
        &self,
        author: &PublicKey,
        from_seq: u64,
        limit: usize,
    ) -> Result<Vec<Entry>, Error> {
        store::entries(&self.lock().db, author, from_seq, limit)
    }
    pub fn head(&self, author: &PublicKey) -> Result<Option<Head>, Error> {
        Ok(store::head(&self.lock().db, author)?.map(|e| Head {
            seq: e.seq(),
            id: e.id(),
        }))
    }
    pub fn status(&self, author: &PublicKey) -> Result<Status, Error> {
        store::status(&self.lock().db, author)
    }
    pub fn own_head_confirmed(&self) -> Result<bool, Error> {
        let inner = self.lock();
        match inner.identity() {
            Some(author) => store::confirmed(&inner.db, &author),
            None => Ok(true),
        }
    }
    pub fn confirm_own_head(&self) -> Result<(), Error> {
        let inner = self.lock();
        inner.key.as_ref().ok_or(Error::NoIdentity)?;
        inner
            .db
            .execute("DELETE FROM meta WHERE key='unconfirmed'", [])?;
        Ok(())
    }
    pub fn export_identity(&self, passphrase: &str) -> Result<Vec<u8>, Error> {
        let seed = zeroize::Zeroizing::new(
            self.lock()
                .key
                .as_ref()
                .ok_or(Error::NoIdentity)?
                .to_bytes(),
        );
        identity::export(&seed, passphrase)
    }
    pub fn restore_identity(&self, backup: &[u8], passphrase: &str) -> Result<PublicKey, Error> {
        self.lock().key.as_ref().ok_or(Error::NoIdentity)?;
        let key = identity::decrypt(backup, passphrase)?;
        let public =
            PublicKey::from_bytes(key.verifying_key().as_bytes()).expect("generated public key");
        let mut inner = self.lock();
        let current = inner.identity().ok_or(Error::NoIdentity)?;
        if public == current {
            return Ok(public);
        }
        let tx = inner
            .db
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        if store::signed(&tx, &current)? {
            return Err(Error::IdentityInUse(current));
        }
        tx.execute("INSERT INTO meta(key,value) VALUES ('unconfirmed',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",[public.as_bytes()])?;
        tx.commit()?;
        let Inner {
            key: slot,
            dir,
            anchor,
            ..
        } = &mut *inner;
        identity::replace(dir, anchor, key, slot)?;
        Ok(public)
    }
    pub fn drop_identity(&self) -> Result<(), Error> {
        let mut inner = self.lock();
        let author = inner.identity().ok_or(Error::NoIdentity)?;
        let Inner {
            key,
            db,
            dir,
            anchor,
        } = &mut *inner;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        if store::signed(&tx, &author)? {
            return Err(Error::IdentityInUse(author));
        }
        tx.execute(
            "DELETE FROM meta WHERE key='unconfirmed' AND value=?1",
            [author.as_bytes()],
        )?;
        identity::remove(dir, anchor, key)?;
        tx.commit()?;
        Ok(())
    }
    pub fn channels(&self) -> Result<Vec<PublicKey>, Error> {
        store::channels(&self.lock().db)
    }
}
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Self::Storage(e.to_string())
    }
}
