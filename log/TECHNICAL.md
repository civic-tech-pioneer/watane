# log: technical specification

How `log` does what `FUNCTIONAL.md` says. This file is the one place for
every byte that `log` writes or reads. `log` depends on no watane subsystem.

## 1. Crate and layout

One crate at the root of this folder: package `watane-log`, lib
`watane_log`. No binary.

```text
log/
  Cargo.toml
  src/lib.rs        Log, Error, the limits; re-exports
  src/key.rs        PublicKey, z-base-32, the strict check of a key and a signature
  src/entry.rs      Entry, EntryId, DecodeError; encode, decode, sign
  src/identity.rs   the key file: create, read, replace; the backup format
  src/store.rs      the SQLite channel store: append, ingest, reads, forks
  src/schema.sql    the schema, version 1
  tests/oracle/mod.rs   independent helpers (section 8.1); never imports watane_log
  tests/*.rs        one file for each group of section 8.2
```

The inner modules are private. Only the items of section 2 are public.

## 2. Public API

```rust
pub const MAX_KIND: usize = 32;            // bytes
pub const MAX_BODY: usize = 65_536;        // bytes
pub const MAX_ENTRY: usize = 65_728;       // bytes of the largest valid entry encoding
pub const MAX_SEQ: u64 = (1 << 53) - 1;    // also the largest time
pub const BACKUP_LEN: usize = 108;

/// An Ed25519 public key. Every value is canonical and not of small order.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PublicKey([u8; 32]);
impl PublicKey {
    pub fn from_bytes(bytes: &[u8; 32]) -> Result<PublicKey, KeyTextError>;
    pub fn as_bytes(&self) -> &[u8; 32];
    pub fn fingerprint(&self) -> String;   // the first 10 characters of the text form
}
impl Display for PublicKey;                // 52 characters of z-base-32 (section 4.1)
impl FromStr for PublicKey { type Err = KeyTextError; }
impl Debug for PublicKey;                  // "PublicKey(<text>)"

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum KeyTextError {
    #[error("a key text has 52 characters, not {0}")]  Length(usize),
    #[error("a key text has only z-base-32 characters")] Alphabet,
    #[error("the unused bits of the key text are not zero")] UnusedBits,
    #[error("the bytes are not a canonical Ed25519 point")] NotCanonical,
    #[error("the key is a point of small order")] SmallOrder,
}

/// The BLAKE3 hash of the encoding of an entry.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EntryId([u8; 32]);
impl EntryId {
    pub fn from_bytes(bytes: [u8; 32]) -> EntryId;
    pub fn as_bytes(&self) -> &[u8; 32];
}
impl Display for EntryId;                  // 64 lower-case hex characters
impl FromStr for EntryId { type Err = IdTextError; }  // exactly 64 of [0-9a-f]
impl Debug for EntryId;                    // "EntryId(<hex>)"
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("an entry id is 64 lower-case hex characters")]
pub struct IdTextError;

/// A verified entry. The only constructors are `Entry::decode` and
/// `Log::append`, so every value passed the strict rule of section 4.5.
#[derive(Clone, PartialEq, Eq)]
pub struct Entry { /* raw bytes, id and the parsed fields */ }
impl Entry {
    pub fn decode(bytes: &[u8]) -> Result<Entry, DecodeError>;
    pub fn bytes(&self) -> &[u8];          // the exact encoding (section 4.3)
    pub fn id(&self) -> EntryId;
    pub fn author(&self) -> PublicKey;
    pub fn seq(&self) -> u64;
    pub fn prev(&self) -> Option<EntryId>; // None only at seq 0
    pub fn time(&self) -> u64;             // ms since the Unix epoch, as the author's clock said
    pub fn kind(&self) -> &str;
    pub fn body(&self) -> &[u8];
}
impl Debug for Entry;                      // id, author, seq, kind; not the body

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Head { pub seq: u64, pub id: EntryId }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ingest {
    pub stored: Vec<EntryId>,   // newly stored, in seq order
    pub gap: Option<u64>,       // the lowest seq that was kept out because it does not follow the head
    pub status: Status,         // after this call
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status { Ok, Compromised(Box<Fork>) }

/// Two validly signed entries of one author that cannot both be in one chain.
/// Either `other.seq == chain.seq` and the ids differ, or
/// `other.seq == chain.seq + 1` and `other.prev() != Some(chain.id())`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fork { pub chain: Entry, pub other: Entry }

/// The identity and the channel store of one directory. Send + Sync.
/// Every method blocks: async callers use `spawn_blocking`.
pub struct Log { /* Mutex<Inner { dir, signing key (an Option from step 8), rusqlite::Connection }> */ }
impl Log {
    pub fn open(dir: &Path) -> Result<Log, Error>;                 // creates the identity at the first open
    pub fn open_keyless(dir: &Path) -> Result<Log, Error>;         // step 8: no identity, none created (5.5)
    pub fn identity(&self) -> Option<PublicKey>;                   // None on a keyless Log (step 8)
    pub fn drop_identity(&self) -> Result<(), Error>;              // step 8: delete an identity that signed nothing (5.5)
    pub fn channels(&self) -> Result<Vec<PublicKey>, Error>;       // step 8: every author with a stored entry, key order
    pub fn append(&self, kind: &str, body: &[u8]) -> Result<Entry, Error>;
    /// P17: fixed-domain, length-checked message only; durable signed marker (4.4, 5.5).
    pub fn sign_mod_message(&self, asker: &str, purpose: &str, bytes: &[u8], expected: &PublicKey) -> Result<[u8; 64], Error>;
    pub fn has_signed(&self) -> Result<bool, Error>; // own entry or the one durable `mod-signed` marker (P17 or configuration)
    pub fn sign_configuration(&self, body: &[u8], expected: &PublicKey) -> Result<[u8; 64], Error>; // opaque body, dist caller only
    pub fn verify_configuration(&self, body: &[u8], signature: &[u8; 64], expected: &PublicKey) -> Result<(), Error>;
    pub fn ingest(&self, author: &PublicKey, entries: &[Entry]) -> Result<Ingest, Error>;
    pub fn entries(&self, author: &PublicKey, from_seq: u64, limit: usize) -> Result<Vec<Entry>, Error>;
    pub fn head(&self, author: &PublicKey) -> Result<Option<Head>, Error>;
    pub fn status(&self, author: &PublicKey) -> Result<Status, Error>;
    pub fn export_identity(&self, passphrase: &str) -> Result<Vec<u8>, Error>;   // BACKUP_LEN bytes
    pub fn restore_identity(&self, backup: &[u8], passphrase: &str) -> Result<PublicKey, Error>;
    pub fn own_head_confirmed(&self) -> Result<bool, Error>;
    pub fn confirm_own_head(&self) -> Result<(), Error>;
}
impl Debug for Log;                        // "Log { identity: <text> }" or "Log { keyless }"; never the secret

/// S425. For the isolated dist signer after its 5.2.1 checks.
/// The kind is fixed to `release`. Returns canonical entry bytes (4.4.1).
pub fn encode_reserved_release(
    seed: &[u8; 32], expected: PublicKey, head: Option<Head>,
    seq: u64, prev: Option<EntryId>, time: u64, body: &[u8],
) -> Result<Vec<u8>, Error>;
```

`Log` holds one `Mutex`. A poisoned mutex is recovered with
`PoisonError::into_inner`: each write is one SQLite transaction or one
atomic rename, so a panic leaves no half state.

## 3. Errors

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum DecodeError {                      // in the order of the checks of section 4.6
    #[error("the entry has {0} bytes; the limit is 65728")]           TooLarge(usize),
    #[error("not an entry: {0}")]                                       Malformed(&'static str),
    #[error("not the deterministic encoding of an entry")]              NotDeterministic,
    #[error("the author is not a valid key: {0}")]                      Author(KeyTextError),
    #[error("the kind is not 1 to 32 bytes of [a-z0-9-] starting with a letter")] Kind,
    #[error("the body has {0} bytes; the limit is 65536")]              BodyTooLarge(usize),
    #[error("seq or time is above 2^53 - 1")]                           OutOfRange,
    #[error("seq 0 has a previous id, or a later seq has none")]        Prev,
    #[error("the signature does not verify under the strict rule")]     Signature,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: std::io::Error },
    #[error("exposed: {path} has mode {mode:04o}; group and others must have no access (chmod 700 for the directory, 600 for the key)")]
    Exposed { path: PathBuf, mode: u32 },
    #[error("{path} has mode {mode:04o}; the identity key requires mode 0600")]
    KeyMode { path: PathBuf, mode: u32 },
    #[error("{path} has {links} hard links; the identity key requires exactly one link")]
    KeyLinks { path: PathBuf, links: u64 },
    #[error("{path} is owned by user {owner}; the identity key must be owned by user {current}")]
    KeyOwner { path: PathBuf, owner: u32, current: u32 },
    #[error("{path} is owned by user {owner}; the log directory must be owned by user {current}")]
    DirectoryOwner { path: PathBuf, owner: u32, current: u32 },
    #[error("{path} is not a {expected}")]           // link: "{path} is a symbolic link; a {expected} is required (a link is refused)"
    NotPlain { path: PathBuf, expected: &'static str, link: bool }, // expected: "directory" or "regular file"
    #[error("the log directory path is empty")]
    EmptyPath,                                        // Log::open("")
    #[error("corrupt key file {path}: it must hold exactly 32 bytes")]
    CorruptKey { path: PathBuf },
    #[error("channel store: {0}")]
    Storage(String),                                  // SQLite failures, unknown schema version
    #[error("corrupt store: entry {seq} of {author}: {cause}")]
    CorruptStore { author: PublicKey, seq: u64, cause: String },
    #[error("invalid kind {0:?}: 1 to 32 bytes of [a-z0-9-], starting with a letter")]
    Kind(String),
    #[error("the body has {0} bytes; the limit is 65536")]
    BodyTooLarge(usize),
    #[error("configuration body is empty or exceeds 1 MiB")] // size only
    BadConfigurationBody,
    #[error("configuration signature does not verify")]
    BadConfigurationSignature,
    #[error("configuration signer is not the expected home identity")]
    ForeignConfiguration,
    #[error("invalid P17 asker, purpose or payload")]
    InvalidModSign,
    #[error("the own identity changed during P17 signing")]
    IdentityChanged,
    #[error("the release reservation does not match the enrolled key or verified head")]
    ReleaseReservation,
    #[error("the own channel is full")]
    ChannelFull,                                      // next seq above MAX_SEQ
    #[error("the channel of {0} is compromised; no entry can be added")]
    Compromised(PublicKey),
    #[error("the own channel was restored; confirm its newest head before signing")]
    OwnHeadUnconfirmed,
    #[error("entry {index} has author {found}, not {expected}")]
    AuthorMismatch { index: usize, expected: PublicKey, found: PublicKey },
    #[error("the passphrase is empty")]
    EmptyPassphrase,
    #[error("bad backup: {field}: expected {expected}, found {found}")]
    BadBackup { field: &'static str, expected: String, found: String }, // field: length, magic, memory, passes, lanes
    #[error("wrong passphrase or damaged backup")]
    WrongPassphrase,
    #[error("the current identity {0} has signed; it cannot be replaced")]
    IdentityInUse(PublicKey),
    #[error("this home holds no identity; it can read and store channels but never sign")]
    NoIdentity,                                       // step 8: a keyless Log (5.5)
    #[error("{path} holds an identity; a home with no identity has no key file")]
    HasIdentity { path: PathBuf },                    // step 8: open_keyless of a directory with identity.key
}
```

Each message names the cause (F-QUAL-3). `dist` shows it unchanged.

## 4. Formats

### 4.1 Text form of a public key

- 52 characters of z-base-32, alphabet `ybndrfg8ejkmcpqxot1uwisza345h769`,
  most significant bit first, no padding. The last character carries 1 bit
  of key and 4 unused bits, which must be zero.
- A parser refuses another length, an upper-case letter, a character outside
  the alphabet and non-zero unused bits, in that order of checks. Then
  `PublicKey::from_bytes` applies.
- The fingerprint is the first 10 characters. It is for display only; no code
  compares fingerprints.
- The text is a valid DNS label (lower-case letters and digits, 52 < 63).
- Example (RFC 8032 test 1): bytes `d75a9801…f707511a` give
  `47pjoycnsrfmxikm95jh13y88e8qnhzu5kungjpxyepgt7a8krpy`.

`PublicKey::from_bytes` accepts 32 bytes only if they decompress to a point
(ed25519-dalek `VerifyingKey::from_bytes`), the point compresses back to the
same 32 bytes, and `is_weak()` is false.

### 4.2 Text form of an entry id

64 lower-case hex characters. A parser refuses upper case.

### 4.3 Entry encoding

An entry is the CBOR array of 7 items, in the core deterministic encoding of
RFC 8949 section 4.2.1: definite lengths, and each head in its shortest form.

| # | Field | CBOR | Bytes |
|---|---|---|---|
| | header | array(7) | `87` |
| 1 | author | byte string of 32 | `58 20` + 32 bytes |
| 2 | seq | unsigned integer, 0 ≤ seq ≤ 2^53−1 | shortest form |
| 3 | prev | null at seq 0; else byte string of 32: the id of the entry at seq − 1 | `f6`, or `58 20` + 32 bytes |
| 4 | time | unsigned integer, 0 ≤ time ≤ 2^53−1, ms since the Unix epoch | shortest form |
| 5 | kind | text string, 1 to 32 bytes, grammar `[a-z][a-z0-9-]*` | `61`..`77`, or `78 18`..`78 20`, + bytes |
| 6 | body | byte string, 0 to 65 536 bytes; opaque to `log` | shortest head + bytes |
| 7 | sig | byte string of 64: Ed25519 R ‖ S | `58 40` + 64 bytes |

Shortest form of an unsigned integer n (major type 0; for a length, the same
with major type 2 or 3): n ≤ 23 → one byte `n`; n ≤ 0xff → `18 n`;
n ≤ 0xffff → `19` + 2 bytes big-endian; n ≤ 0xffffffff → `1a` + 4 bytes;
else `1b` + 8 bytes.

MAX_ENTRY = 1 + 34 + 9 + 34 + 9 + 34 + (5 + 65 536) + 66 = 65 728.

The encoding is self-delimiting, so a sequence of entries can be stored back
to back. The container of a published folder is `dist`'s (section 11).

### 4.4 Signed bytes and entry id

- **Signed bytes** = the 15 bytes `77 61 74 61 6e 65 2f 65 6e 74 72 79 2f 31 00`
  (ASCII `watane/entry/1` and a zero byte) ‖ `86` ‖ items 1 to 6 encoded as in
  section 4.3. The prefix separates the domain: no other watane signature can
  equal an entry signature.
- **Signature**: Ed25519 of RFC 8032 section 5.1.6 (pure; no context, no
  prehash) with the identity key over the signed bytes. One message gives one
  signature.
- **Entry id** = BLAKE3-256 of the whole entry encoding (all 7 items).

P17 has one other fixed domain: signed bytes are ASCII `watane/mod-sign/1` and `00`, then big-endian u16 asker byte length, asker UTF-8 bytes, big-endian u16 purpose byte length, purpose ASCII bytes, big-endian u32 payload byte length, and payload bytes. The asker is the exact installed identity `<publisher>/<slug>` or `local/<slug>` from host transport, under the pkg identity grammar; purpose is 1–64 bytes with host 6.12 grammar; payload is 0–65,536 bytes. `sign_mod_message` accepts these fields, never an arbitrary prebuilt message, and returns a 64-byte pure Ed25519 signature. It checks `expected` against the current identity and refuses a mismatch, unconfirmed restored head, keyless home, or compromised own channel. It signs under the log lock, writes and syncs a durable signed marker in `meta` for that identity before returning a signature. A failed marker write returns an error and no signature to the caller, even if an internal signature was computed. The marker survives reopen, and `has_signed`, `drop_identity` and `restore_identity` treat it like an own head. It is not a channel entry. The app still must obtain a fresh dist confirmation; this fixed-domain log method is not exposed to a mod. The prefix differs from `watane/entry/1\0`, so an entry verifier cannot accept it.

Configuration signatures use pure Ed25519 over ASCII `watane/config/1`, one zero byte and an opaque body of 1..=1,048,576 bytes. `sign_configuration(body, expected)` checks the live identity against `expected`, refuses a keyless home, unconfirmed restored head or compromised own channel, signs under the log lock, and persists the same signed marker used by P17 before returning. `verify_configuration` checks `expected` equals this home's live identity, then verifies the signature over that domain and the exact passed bytes; it does not decode the body or a pkg type. `dist` alone calls these methods for signing after the app's consent-window confirmation (dist 4.1.1); verification requires no confirmation. `verify_configuration` on a keyless home is `NoIdentity`. `BadConfigurationBody` is the size error only (empty or over 1 MiB); the log never reads the body's grammar. A wrong `expected` identity is `ForeignConfiguration`, and a bad signature `BadConfigurationSignature`. The prefix cannot equal an entry or P17 message.

Configuration domain golden (opaque body `80`, an empty CBOR array only
for this signature test): with the RFC 8032 test-1 seed below, message hex
`776174616e652f636f6e6669672f310080` has signature hex
`127b5c26aa5fb26a6065f0fff015c8f45ecd1e6abb6411fbea61de777d93645235ce894e4366d5382819e51b077b21ec810b0e9323490fb5739f6c067d168904`.
Computed independently with Python `cryptography` Ed25519; this body is not
a valid dist configuration and log deliberately does not know that grammar.

P17 golden vector: the RFC 8032 test-1 seed below, asker `local/signer-holder`, purpose `attitudes/vote`, payload ASCII `yes`. Message hex is `776174616e652f6d6f642d7369676e2f310000136c6f63616c2f7369676e65722d686f6c646572000e6174746974756465732f766f746500000003796573`; signature hex is `b353eb5916f8cfff29fa0c8035106194995fa34ede47f94cbbc829b1c05fbb75916c2fe1a5a5f7d79bb5bb32c122c7ef078bd88b2a0533fdfe130c142bd08c00`. The build test checks these fixed bytes with the independent `ed25519-compact` oracle and strict verification; Node.js `crypto.sign` independently generated the stated signature.

Golden vectors. The secret key is the seed of RFC 8032 test 1
(`9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60`).
The signatures were made with Node.js 25 `crypto.sign`, an implementation
independent of ed25519-dalek, and the ids with the `blake3` crate.

| | Entry 0 | Entry 1 |
|---|---|---|
| seq, prev | 0, null | 1, id of entry 0 |
| time | 1767225600000 | 1767225601000 |
| kind, body | `profile`, ASCII `hello` | `release`, `01 02 03` |
| length | 126 | 157 |
| id | `26e9f56befea2e5c43ba15e0fbfb28ac527d50d703ea3db5b0a6d89732a2fa20` | `4f193a17cf9a3f16a29b3a58da0ac358cf6ff3eef28669a2ce8e4e4367abd176` |

```text
entry 0:
875820d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a00
f61b0000019b76daa8006770726f66696c654568656c6c6f58401783608165a9ea936ffa
3b538b1e0918f9a47521ed025a22a37e5082710b4c1ddae418c709d8e90d7fa273e1be68
aeeb772bfb6c44bc1c2c28dd570c7b8c4c02
entry 1:
875820d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a01
582026e9f56befea2e5c43ba15e0fbfb28ac527d50d703ea3db5b0a6d89732a2fa201b00
00019b76daabe86772656c656173654301020358402b5caac5bf68e6075addc9d84f83f7
37ed5c9c42bbbe904d9cb55f8c9696246ebb3b3bd03c2d3a1d2cd28fd986d507d3acbc66
b89cd61cf886b16b9db53c9107
```

Join the lines of each entry before you decode the hex.

#### 4.4.1 Reserved unattended release entry (S425)

Realises: F-PUB-10, F-AGENT-4, LOG-F-28.

`encode_reserved_release` uses the 4.3 and 4.4 encoder and signer with
an in-memory seed and the frozen fields supplied by dist 5.2.1 after it has revalidated the package, body, source, provider and listing checks at signing. The entry
kind is fixed to `release` by this operation. It verifies the derived
public key against the enrolled key and the reserved sequence and previous
entry id against the verified head before signing. A different key,
sequence or predecessor gives `ReleaseReservation`. At genesis use seq 0
and no predecessor. The usual range and size checks still apply. It accepts no caller
chosen kind or signing domain, makes no identity file and never returns
the seed. The operation returns signed bytes. The same reserved fields yield the
same entry bytes. The
controller durably commits the entry before any public output. An app
home still uses `append` and its own confirmed-head rules.

### 4.5 The strict rule

An entry signature (R ‖ S) under author key A is valid if and only if:
A and R are canonical encodings, neither A nor R has small order, S < L,
and [S]B = R + [k]A without the cofactor, where k = SHA-512(R ‖ A ‖ signed
bytes) mod L. Code: `PublicKey::from_bytes` (section 4.1) for A, then
ed25519-dalek `VerifyingKey::verify_strict`, which refuses a small-order R,
a non-canonical R (it compares the compressed R) and S ≥ L (the
`legacy_compatibility` feature must stay off). This is the only signature
check in watane. Plain RFC 8032 and ZIP 215 accept more; a looser rule would
accept entries that a watane reader refuses.

### 4.6 Decode

`Entry::decode(bytes)` applies these checks in this order and returns the
first failure:

1. `bytes.len() ≤ MAX_ENTRY`, else `TooLarge`.
2. Parse: an array header of 7; a byte string of 32; an unsigned integer
   (u64); null or a byte string of 32; an unsigned integer; a text string
   (UTF-8); a byte string; a byte string of 64; then the end of the input.
   Else `Malformed` with the item name.
3. Encode the parsed fields by section 4.3. If the result differs from
   `bytes`, then `NotDeterministic`. This refuses long heads, indefinite
   lengths and tags.
4. `PublicKey::from_bytes(author)`, else `Author`.
5. Kind grammar and length, else `Kind`. Body length ≤ 65 536, else
   `BodyTooLarge`.
6. seq ≤ MAX_SEQ and time ≤ MAX_SEQ, else `OutOfRange`.
7. `(seq == 0) == prev.is_none()`, else `Prev`.
8. The strict rule of section 4.5, else `Signature`.

`decode` does not check the chain. Only the store checks `prev` against a
stored entry (section 5.2).

### 4.7 The directory of a `Log`

The caller chooses the directory. `host` reserves `<home>/log/` for it
(section 11).

```text
<dir>/                 mode 0700
  identity.key         mode 0600; exactly 32 bytes: the Ed25519 secret key (seed) of RFC 8032
  channels.db          mode 0600; SQLite, with channels.db-wal and channels.db-shm
```

No macOS keychain. The key is a file, like an SSH key. The reasons: the
threat model of `spec/TECHNICAL.md` section 6 does not protect against
another program of the same user, and the keychain would not change that for
an unsigned program. A file works the same on macOS and Linux and in
headless tests. A backup must give out the seed anyway. A keychain is a
later hardening.

`Log::open(dir)` on Unix:
1. An empty path is `EmptyPath` ("the log directory path is empty").
2. If `dir` is missing, create it and its missing parents with mode 0700
   (`DirBuilder::recursive(true).mode(0o700)`).
3. `symlink_metadata(dir)`: not a directory is `NotPlain { expected: "directory", link }` (`link` is true for a symbolic link); `mode & 0o077 != 0`
   is `Exposed`. An owner different from the effective UID is `DirectoryOwner`.
4. Open `dir` once with `O_DIRECTORY | O_NOFOLLOW`, check that handle with `fstat` (the same
   kind, mode and owner checks as step 3), and take an exclusive lock across key lookup and
   creation. This handle is the anchor: every later file operation of the `Log` (read, create,
   replace and remove the key, the temporary file of a write, and the creation of `channels.db`)
   is `openat`, `renameat`, `unlinkat` or `statat` relative to it, and the `Log` keeps it. The
   parent path is not checked again, and a parent writable by others is not refused: with every
   file operation relative to the held handle, a swapped parent redirects none of them. Two
   things remain: before step 3 and step 4 finish, a swap can point `dir` at another directory
   of the participant's own with mode 0700 (pre-existing; nothing in it is readable by the
   attacker), and SQLite opens `channels.db` by path (section 4.8), where a swap is detected, not
   prevented. Each `replace` or
   `remove` checks the held handle again and locks it for the call. Open the key with
   `openat(anchor, "identity.key", O_NOFOLLOW)` and check the handle with `fstat`:
   - missing: create the key (below);
   - a symbolic link: `NotPlain { expected: "regular file", link: true }`;
   - a FIFO, device, directory, or socket: `NotPlain { expected: "regular file", link: false }`;
   - a link count other than 1: `KeyLinks`;
   - `mode & 0o077 != 0`: `Exposed`;
   - other modes besides 0600: `KeyMode`;
   - an owner different from the process's effective user ID: `KeyOwner`.

   Get the process's effective UID with `rustix::process::geteuid`.
   Linux uses `O_PATH` to inspect the inode without opening a device for I/O. After the checks,
   open the held descriptor through `/proc/self/fd` and check the read
   handle again. Linux needs procfs mounted at `/proc` to read the key.
   macOS uses `O_NONBLOCK | O_NOCTTY` and checks the handle before reading
   any bytes. A device driver can still receive an open request on macOS.
   Planting a device node in the private log directory requires root,
   which is outside the threat model in spec/TECHNICAL.md section 6. The
   type check refuses the device before any bytes are read.

   Read the seed from the validated handle. A length other than 32 is
   `CorruptKey`.
5. Open the store (section 4.8).

Create the key: 32 bytes from `getrandom::fill`. Write them to
`.identity.key.<32 hex random>.tmp`, created with `openat(anchor, .., O_CREAT | O_EXCL |
O_NOFOLLOW, 0600)`. Set mode 0600 on the open file and `sync_all` it. While still holding the
directory lock, use `renameat` on the anchor to publish it as `identity.key`, then `fsync` the
anchor. If a step fails, remove the temporary file with `unlinkat` on the anchor.
The key has one name as soon as it is published. Hold the seed in
`zeroize::Zeroizing`.

Sweep: a crash between creating the temporary file and its rename leaves a file that holds a
key seed. `open`, `open_keyless` and `restore_identity`, under the directory lock and through the
anchor, remove each entry whose name is exactly `.identity.key.<32 lowercase hex>.tmp`. Nothing
else in the directory is touched. An entry that cannot be removed (a directory of that name, a
permission error) does not fail the call. `open_keyless` sweeps only after its key check has
found no `identity.key` (section 5.5); a keyed directory is refused before the sweep.

Replace the key (restore only): take the same directory lock and publish the
new key over `identity.key` using the same write, rename and sync sequence. The rename is the
publish: once it succeeds, the new key is the one in memory, also when the directory sync after
it fails, and that sync error is still returned (section 5.4, `restore_identity` step 5). A
failure before the rename leaves the old key on disk and in memory.

What stays by path on Unix: the missing-directory creation and the first check of step 3 (before
the anchor exists), and SQLite's own open of `channels.db` and its `-wal` and `-shm` files
(section 4.8). On Windows, key, lock and temporary-file operations still use paths
while the final directory handle is held for each key call. That handle is released
when the call returns; the Windows `Anchor` kept by `Log` holds no handle.
`channels.db` is then created by path, and SQLite opens it by path, without a
held directory handle or a same-file check. A same-user program can redirect
key, lock, temporary-file and sweep paths by changing a junction or symbolic link in
a parent. For `channels.db`, its `-wal` and `-shm` files, a plain rename and
replacement of the log directory or a parent also suffices. The shared
Windows file helpers do not offer operations relative to the checked directory
handle; closing this limit needs new FFI and a checked handle-relative API.

On Windows, create each missing directory component with a protected
owner-only DACL. Open the final directory without following a reparse
point, check the owner and DACL on the handle, and hold that handle during
key work. Serialize key lookup, creation and replacement with an
exclusive lock on a private `.identity.lock` file. `open_keyless` takes it
too, for the sweep, but only after it has checked that `identity.key` is absent (and checks
again under the lock): a keyed directory is refused with `HasIdentity` and gains no file, and a
keyless directory holds that file. The lock file remains
in the directory. It must have exactly one link and an owner-only DACL.

The shared `windows-fs::private_dir` reports OS failures in creation,
opening or inspection as `PrivateDirError::Io`. A wrong file kind, owner
or DACL found during validation is `PrivateDirError::Invalid`.

Open the key with `FILE_FLAG_OPEN_REPARSE_POINT`. Before reading any
seed bytes, refuse reparse points, nondisk or nonregular files, multiple
links, a foreign owner or a DACL other than one owner-only allow entry.
A key creation uses `CREATE_NEW` with a protected owner-only DACL. Check
the handle before writing the seed, then flush the file and publish it
using `windows-fs::publish(tmp, key, replace)`. It calls `MoveFileExW`
with `MOVEFILE_WRITE_THROUGH` and adds `MOVEFILE_REPLACE_EXISTING` when
`replace` is true. Identity publication passes true under the lock.
If the filesystem cannot supply the required protections, opening or
creating an identity fails with an error at the path.

Known limits: on Unix, when a key operation fails and the unlock of the anchor after it fails
too, the unlock error is returned and the earlier write or sync error is lost (two failures in
one operation; accepted, S162 r1). On Windows, `MoveFileExW` may report failure after
a key replacement took effect: the in-memory identity can then disagree with the disk
until reopen. `dist` then treats the restore as failed and keeps the old `site.json`;
after reopen, the new identity can have the old identity's site URL (dist 5.5).
The Windows sweep enumerates and removes temporary names by path, so a same-user
change to a junction or symbolic link in a parent can redirect it.

On every platform, restore commits the proposed identity's `unconfirmed` marker
to SQLite before writing the key. If the current identity is already unconfirmed,
a second restore can replace its marker and then fail at the key write. The old
identity remains but now appears confirmed, so it can append from seq 0 and
fork its published channel.

### 4.8 The channel store

`channels.db`: create the empty file with `openat(anchor, "channels.db", O_CREAT | O_EXCL |
O_NOFOLLOW, 0600)` on the checked directory handle (section 4.7) before SQLite opens it, so that SQLite copies that mode to the `-wal` and `-shm`
files. Windows creates the empty database with a protected owner-only
DACL. SQLite's sidecar files inherit the private directory's DACL.
Pragmas at each open: `journal_mode = WAL`, `synchronous = FULL`,
`busy_timeout = 5000`. Retry `journal_mode = WAL` on `SQLITE_BUSY` for up to
5 s (two first opens race on it). At `user_version` 0 with no table, run
`schema.sql` in one `BEGIN IMMEDIATE` transaction. Any other version than 1
is `Storage("unsupported schema version <n>")`, and the file is not changed.

SQLite opens `channels.db` by path, because it needs the directory for `-wal` and `-shm`; a
handle-relative open needs a custom VFS, which is out of scope. On Unix, a parent
swapped after the check can redirect SQLite's open, but not the identity key.
The open does not pass
`SQLITE_OPEN_NOFOLLOW`: with it SQLite refuses a link in any component of the path, and a link in a
parent of the log directory is allowed (section 4.7; macOS's temporary directory is under such a
link). Nor does it pass `SQLITE_OPEN_CREATE`: the file already exists, so a path swapped to a
directory without a database fails the open and SQLite creates no `channels.db` there. Right after
the open, also a failed one, on Unix, the store compares
`(st_dev, st_ino)` of `statat(anchor, "channels.db", AT_SYMLINK_NOFOLLOW)` with `stat` of the path;
a mismatch is `Io` at the path ("not the channels.db of the checked log directory"), the handle is
dropped, and nothing else changes. `watane-log` has no `unsafe`, so SQLite's own file handle is out
of reach: the check narrows the window of a swap, it does not close it (section 7, "Not protected").

```sql
CREATE TABLE meta (key TEXT PRIMARY KEY, value BLOB NOT NULL) STRICT;
CREATE TABLE entries (
  author BLOB NOT NULL, seq INTEGER NOT NULL, id BLOB NOT NULL UNIQUE,
  raw BLOB NOT NULL, PRIMARY KEY (author, seq)) STRICT;
CREATE TABLE forks (
  author BLOB PRIMARY KEY, chain BLOB NOT NULL, other BLOB NOT NULL) STRICT;
CREATE TRIGGER entries_no_update BEFORE UPDATE ON entries BEGIN SELECT RAISE(ABORT, 'immutable'); END;
CREATE TRIGGER entries_no_delete BEFORE DELETE ON entries BEGIN SELECT RAISE(ABORT, 'immutable'); END;
CREATE TRIGGER forks_no_update BEFORE UPDATE ON forks BEGIN SELECT RAISE(ABORT, 'immutable'); END;
CREATE TRIGGER forks_no_delete BEFORE DELETE ON forks BEGIN SELECT RAISE(ABORT, 'immutable'); END;
PRAGMA user_version = 1;
```

- `entries.raw` is the entry encoding; `author`, `seq` and `id` are copies
  for lookup. `forks.chain` and `forks.other` are the encodings of the two
  entries of the proof.
- `meta` holds `key = 'unconfirmed'`, `value` = the 32 bytes of an identity restored in this directory whose own head is not confirmed. `key = 'mod-signed'`, `value` = the 32 bytes of the identity that made a P17 or configuration signature in this directory: the durable signed marker, written in the same transaction (synchronous FULL) before either signing method returns. The local marker is not carried by the identity backup.
- **Read check.** Each read of a row decodes `raw` with `Entry::decode` and
  checks that the columns equal the decoded author, seq and id. A fork row
  must decode to two entries of its `author` in the relation of `Fork`. A
  failure is `CorruptStore` and changes nothing.
- The code uses plain `INSERT`, never `REPLACE`.

### 4.9 Identity backup

108 bytes. Integers are u32 little-endian.

| Offset | Length | Field |
|---|---|---|
| 0 | 8 | magic: ASCII `watanek1` |
| 8 | 4 | Argon2id memory in KiB; an export writes 65536 |
| 12 | 4 | Argon2id passes; an export writes 3 |
| 16 | 4 | Argon2id lanes; an export writes 4 |
| 20 | 16 | salt, random for each export |
| 36 | 24 | nonce, random for each export |
| 60 | 48 | XChaCha20-Poly1305 ciphertext of the 32-byte seed, the 16-byte tag at the end |

- Password: the UTF-8 bytes of the NFC form of the passphrase. An empty
  passphrase (after NFC) is `EmptyPassphrase`, at export and at restore.
- Key: Argon2id version 0x13, the header parameters, the salt, 32 bytes of
  output, no secret, no associated data. The parameters are the second
  recommendation of RFC 9106.
- Cipher: XChaCha20-Poly1305 with the 32-byte key and the nonce; the
  associated data is bytes 0 to 59.
- Restore refuses, before Argon2id runs, with `BadBackup { field, expected, found }` ("bad backup: <field>: expected <e>, found <f>", e.g. `expected 108 bytes, found 107 bytes`): a length
  other than 108 (`"length"`), another magic (`"magic"`, `found` shows the 8 bytes in double quotes with non-printable and non-ASCII bytes escaped, e.g. `"\xffatanek1"`), memory outside
  8192..=1048576 or below 8 × lanes (`"memory"`), passes outside 1..=10
  (`"passes"`), lanes outside 1..=16 (`"lanes"`). A failed tag is
  `WrongPassphrase`.
- `log` gives bytes. The app chooses the file name and how to show it.

Golden vector: the seed of RFC 8032 test 1, passphrase `correct horse`, salt
`00 01 … 0f`, nonce `10 11 … 27`. Node.js 25 (`crypto.argon2Sync`,
`chacha20-poly1305` with an HChaCha20 subkey) decrypts it to the seed, so the
vector does not depend on the Rust crates.

```text
776174616e656b31000001000300000004000000000102030405060708090a0b0c0d0e0f
101112131415161718191a1b1c1d1e1f2021222324252627e2d8d174adbc08bfce3774a8
a87915ecea1faa48eab9e5bc6b51f1727ca433d267325d6d08ee1b378c413ad95e167c5d
```

## 5. Behaviour

### 5.1 Append

`append(kind, body)`:
1. Check the kind grammar (`Kind`) and the body length (`BodyTooLarge`).
2. Lock; `BEGIN IMMEDIATE`.
3. A fork row for the identity: `Compromised`. A `meta` row `unconfirmed`
   equal to the identity: `OwnHeadUnconfirmed`.
4. Read the head of the identity (read check). seq = head.seq + 1, or 0;
   above MAX_SEQ is `ChannelFull`. prev = head.id.
5. time = the system clock in ms since the epoch, clamped to 0..=MAX_SEQ.
6. Sign the signed bytes (section 4.4), build the encoding, insert, commit.
7. Return the entry.

`append` never asks. Its caller asks the participant first (W13, F-AGENT-4). The isolated release entry operation is 4.4.1.

### 5.2 Ingest

`ingest(author, entries)`:
1. If an entry has another author: `AuthorMismatch` for the first one;
   nothing is written.
2. Lock; `BEGIN IMMEDIATE`. If a fork row exists for `author`: commit nothing
   and return `stored = []`, `gap = None` and the compromised status.
3. Sort the entries by (seq, id bytes) and drop repeated ids.
4. For each entry e, with h the current head (read check):
   - an entry s is stored at e.seq: if s.id = e.id, skip e. Else insert the
     fork row (chain = s, other = e) and stop the loop;
   - e.seq = h.seq + 1 (or 0 with no head): if e.prev = h.id (both absent at
     seq 0), insert e and make it the head. Else insert the fork row
     (chain = the head entry, other = e) and stop the loop;
   - e.seq > h.seq + 1: keep e out; set gap to e.seq if gap is unset.
5. Commit. The entries stored before a fork in the same call stay stored.
6. Return the stored ids, the gap and the status.

A channel starts only at seq 0, so each stored channel is a whole chain
from its first entry. `ingest` accepts entries of the own identity: that is
how the own head is learned after a restore. A fork in the own channel marks
it compromised like any other.

### 5.3 Reads

- `entries(author, from_seq, limit)`: the stored entries with
  seq ≥ from_seq, in seq order, at most `limit`. A `from_seq` above i64::MAX
  gives an empty list.
- `head(author)`: the entry with the highest seq, or None.
- `status(author)`: validate all stored entries of the author, then return
  `Compromised` with the checked fork row, or `Ok`. A corrupt stored entry
  must not appear as a healthy channel (S26).
- Each read applies the read check (section 4.8).

`log` keeps every stored entry, also of a channel that `dist` no longer
follows. Nothing deletes an entry or a proof.

### 5.4 Backup and restore

- `export_identity(passphrase)`: section 4.9 with fresh salt and nonce from
  `getrandom`.
- `restore_identity(backup, passphrase)`:
  1. Decode and decrypt (section 4.9) before taking the lock, because
     Argon2id takes about a second. Derive the public key P.
  2. Lock. If P is the current identity: return P, change nothing.
  3. If the own channel of the current identity has an entry or its `mod-signed` marker (P17 or configuration) exists:
     `IdentityInUse`.
  4. In one transaction, write the `meta` row `unconfirmed` = P.
  5. Replace the key file (section 4.7). Once the rename has published the new key, the new
     key is the one in memory, whether the directory sync after it succeeds or not; a sync
     error is still returned. A failure before the rename leaves the old key on disk and in
     memory.
  6. Return P.
  A crash between steps 4 and 5 leaves the old key; the participant runs the
  restore again.
- `own_head_confirmed()`: false only if the `unconfirmed` row equals the
  identity.
- `confirm_own_head()`: delete the `unconfirmed` row. The caller calls it
  after it ingested the own channel from its published copy, or after the
  participant states that the identity never published.

A `Log` reads its key at open and after its own restore. Each directory has
one `Log` in one process (the app's `dist`); a second `Log` of the same
directory keeps its old key after a restore.

### 5.5 A home with no identity (step 8)

A replica among the participant's own machines holds no signing key
(spec W33). Such a `Log` reads, verifies and stores every channel as
`Log::open` does, and never signs. No format changes: a keyless directory
is a directory without `identity.key`.

- `open_keyless(dir)`: steps 1 to 3 of `open` (4.7). Then
  `symlink_metadata(dir/identity.key)`: present in any form is
  `HasIdentity { path }`, and nothing changes; a key is never deleted or
  ignored by an open. Then open the store (4.8). No key is created.
- On a keyless `Log`: `identity()` is `None`; `append`,
  `export_identity`, `restore_identity`, `confirm_own_head` and
  `drop_identity`, `sign_configuration` and `verify_configuration` are `NoIdentity`; `own_head_confirmed()` is `Ok(true)`
  (nothing waits for a confirmation); `ingest`, `entries`, `head`,
  `status` and `channels` work as on any `Log`. A `meta` row
  `unconfirmed` is ignored.
- `drop_identity()`: lock. Keyless: `NoIdentity`. The own channel has an
  entry or its `mod-signed` marker (P17 or configuration) exists: `IdentityInUse`, and nothing changes. Else, in one transaction,
  delete the `meta` row `unconfirmed` when it names the identity; remove
  `identity.key` and `sync_all` the directory; zeroize the seed in memory.
  From then on this `Log` is keyless. A later `Log::open` of the directory
  creates a new identity (4.7); the caller that wants a keyless home opens
  it with `open_keyless` (`node` 5.6). On Windows an unused identity
  refuses the drop before any transaction commits or key changes because
  no directory flush is available to make the removal durable.
- `channels()`: `SELECT DISTINCT author FROM entries ORDER BY author`,
  each through `PublicKey::from_bytes`. A wrong length or invalid key is
  `Storage` with "corrupt store: invalid channel author" and the cause:
  `CorruptStore` requires a valid `PublicKey`, which this row cannot supply.
  The own channel is in it when it has an entry.

`Log` stays one type: a keyless `Log` is a `Log` whose `Inner` holds no
key (`Option<SigningKey>`). The caller, `dist`, refuses each signing path
first (`dist` 5.12); `NoIdentity` here is the second guard.

## 6. Libraries

The colos prototype `../colos/crates/colos-log` compiled and passed its tests
with these versions (its `Cargo.lock`). Edition 2024, rust-version 1.91.

```toml
[package]
name = "watane-log"
version = "0.1.0"
edition = "2024"
rust-version = "1.91"
license = "MIT OR Apache-2.0"

[lib]
name = "watane_log"

[dependencies]
ed25519-dalek = "3.0"            # default features (fast, zeroize); never legacy_compatibility
getrandom = "0.4"                # getrandom::fill
blake3 = "1.8"
minicbor = { version = "2.3", default-features = false, features = ["alloc"] }
argon2 = { version = "0.6", default-features = false, features = ["alloc"] }
chacha20poly1305 = { version = "0.11", default-features = false, features = ["alloc"] }
rusqlite = { version = "0.41", features = ["bundled"] }
rustix = { version = "1", default-features = false, features = ["process", "fs"] } # effective UID; openat, renameat, unlinkat, statat
data-encoding = "2.11"           # z-base-32 (custom Specification) and HEXLOWER
unicode-normalization = "0.1.26"
zeroize = "1.9"
thiserror = "2.0"

[target.'cfg(windows)'.dependencies]
watane-log-windows-fs = { path = "windows-fs" }

[dev-dependencies]
tempfile = "3.27"
ed25519-compact = "2.6"          # oracle signer: KeyPair::from_seed(Seed::new(seed)), kp.sk.sign(msg, None)
proptest = "1.12"

[lints]
workspace = true

[profile.dev.package.argon2]
opt-level = 3
[profile.dev.package.blake2]
opt-level = 3
```

The shared Windows platform crate `watane-log-windows-fs` lives in
`windows-fs/`. It uses `windows-sys` 0.61 for Win32 security and file APIs.
It inherits workspace lints and allows `unsafe_code` only for that FFI
(spec/TECHNICAL 2). `watane-log` uses no unsafe code.

z-base-32 with `data-encoding`: `Specification::new()`, push the alphabet to
`symbols`, keep the default `check_trailing_bits = true`, no padding. The
colos file `src/zbase32.rs` does exactly this.

## 7. Security properties

| Property | Enforced by |
|---|---|
| The key stays private during signing | It is held in zeroized memory. No API returns it and `Debug` shows only the public key. Ordinary backup exports are encrypted. The participant can provision an S425 release secret in their controller. |
| Other users cannot read or plant the key | The directory and key must deny other users access. Unix uses mode bits and Windows uses an owner-only DACL. The key must be a regular file with one link and the current user as its owner. Creation checks for an absent key and publishes under the lock (4.7). On Unix every key operation is relative to the checked directory handle, so a swapped parent path redirects none of them; SQLite's open of `channels.db` is by path, and a swap is only detected there (4.8, below). |
| No signing oracle | No arbitrary raw-message `sign`. A signature exists in an own-channel entry or in the fixed P17 mod-sign and configuration domains (4.4), whose durable marker prevents key deletion or replacement. The participant approves each P17 call and configuration save in the app consent window before dist asks log to sign. |
| One rule for everyone | `Entry` has no public constructor except `decode` and `append`. The reserved release signer returns canonical bytes under 4.4.1, and those bytes use the full `decode` checks of 4.6 when read. |
| One byte form, one id | The decoder re-encodes and compares (section 4.6 step 3). |
| Forks are found and kept | Section 5.2; the fork row is immutable; a compromised channel takes no further entry, and the own channel takes no append. |
| No accidental self-fork after a restore | `OwnHeadUnconfirmed` (section 5.4). |
| Stored data cannot silently change | The read check on every row; SQLite triggers refuse UPDATE and DELETE. |
| Bounded work on hostile input | `MAX_ENTRY` before parsing; backup parameter bounds before Argon2id. |
| Durability | WAL with `synchronous = FULL`; `sync_all` of the key and its directory. |

Not protected, as in `spec/TECHNICAL.md` section 6: another program of the
same user (it can read the key file), a compromised operating system, and a
web host that withholds new entries.

Also not protected, because SQLite opens by path and `watane-log` has no VFS (section 4.8): whoever
can write a parent of the log directory can swap it and swap it back inside the window between the
anchor check and SQLite's open, or redirect the `-wal` and `-shm` names, which SQLite derives from the
path. On Unix, the inode check of 4.8 does not see a swap restored before the check;
on Windows there is no inode check, so it does not detect even a lasting swap.
Consequences: SQLite can work on a database that is not
the one on the anchor, so the own head can come from a database the attacker owns (a second entry at an
already published seq forks the own channel) and `drop_identity`'s `IdentityInUse` check can be
bypassed; stored data can be changed through the `-wal` file, and the read check (section 4.8) sees
only what it reads. A parent writable by another user is outside the threat model of
`spec/TECHNICAL.md` section 6 (the participant's own folders), so no check refuses it.

## 8. Test plan

Commands: `cargo test` (all), `cargo clippy --all-targets -- -D warnings`,
`cargo fmt --check`. Property tests use proptest with
`PROPTEST_RNG_SEED` fixed in CI (default seed 0) and 256 cases.

### 8.1 Oracles (`tests/oracle/mod.rs`)

The oracle never calls `watane_log` to compute an expected value.

- `cbor::entry(author, seq, prev, time, kind, body, sig)` and
  `cbor::signed(...)`: a byte builder that writes section 4.3 by hand. It
  can also write a long head, an indefinite length or a map, for refusal
  cases.
- `zbase32(bytes)`: a bit-by-bit encoder, independent of `data-encoding`.
- `sign(seed, msg)`: `ed25519-compact`, an Ed25519 implementation
  independent of ed25519-dalek.
- `blake3`: the `blake3` crate is the hash primitive, not code under test.
- The entry and backup golden vectors of 4.4 and 4.9 were made with Node.js; the 4.4 configuration signature vector was made with Python `cryptography` Ed25519.
- `model::Chain`: an in-memory model of section 5.2 written in the test
  (a `BTreeMap<seq, id>`, a head, an optional fork pair), for S28.
- The RFC 8032 test 1 key pair.

### 8.2 Tests

| File | Scenarios | Checks | Oracle |
|---|---|---|---|
| `key_text.rs` | S5, S6 | text form, parse refusals, small-order and non-canonical keys (`0100…00`; `eeff…ff7f`, which is y = p + 1) | RFC 8032 key; `zbase32()`; hand-made bytes |
| `identity_file.rs` | S1–S4 | modes 0700/0600, length 32, reopen, refusals leave the file unchanged | `std::fs::metadata`; RFC 8032 seed written by the test |
| `identity_windows.rs` | 4.7, 6 | private identity and reopen, exposed files and directories, hard links and reparse points | DACL from `icacls /save`; current SID from `whoami /user`; owner from .NET |
| `entry_codec.rs` | S16, S17 | golden vectors decode with the right fields and id; each refusal of section 4.6 gives its error: 65 729 bytes; 6 and 8 items; a map; trailing byte; seq as `18 05`; indefinite body; uppercase kind; kind of 33 bytes; body of 65 537 bytes (built under the size limit with a short kind); seq 2^53; seq 0 with prev; seq 1 without prev; a flipped signature bit | golden vectors; `cbor::`; `sign()` |
| `strict_verify.rs` | S18 | S + L refused; A = `0100…00`, R = `0100…00`, S = 0 refused (a cofactorless check alone accepts it); non-canonical A refused; a valid `sign()` entry accepted | hand-made bytes; little-endian addition of L in the test |
| `append.rs` | S15, S19 | seq 0..2, prev = BLAKE3 of the previous bytes, signature valid under `ed25519_compact::PublicKey::verify` over `cbor::signed`; refusals leave the head unchanged | `cbor::`, `ed25519-compact`, `blake3` |
| `ingest.rs` | S20–S25 | shuffled order, gap, duplicates, both fork forms, no store after a fork, reopen keeps the proof, append refused | entries signed with `sign()` from a known seed; expected heads written in the test |
| `corrupt.rs` | S26 | the test drops the update trigger with its own `rusqlite::Connection`, flips one byte of `raw`, and expects `CorruptStore` on `head`, `entries` and `status` | the test's own SQL |
| `backup.rs` | S7–S13 | golden vector restores to the RFC 8032 key; export then restore gives the same key; the export decrypts with `argon2` + `chacha20poly1305` called directly in the test; NFC; bounds refused fast (< 50 ms); `IdentityInUse` | golden vector; direct crate calls |
| `restore_head.rs` | S14 | `OwnHeadUnconfirmed`, ingest of the own entries, confirm, next append at seq 3 with prev = id of entry 2 | entries made by a first `Log` in another directory |
| `configuration_sign.rs` (S405) | S34, S35 | 4.4 vector, flipped signature, foreign expected key, size bounds, keyless refusal and durable `IdentityInUse` after reopen | independent Python `cryptography` vector; `ed25519-compact` verify |
| `keyless.rs` (L6) | S29–S33 | no key file after `open_keyless`; `HasIdentity` leaves the key file byte-equal; each signing path `NoIdentity`; ingest and reads as on a keyed `Log`; `drop_identity` removes the file and refuses with an entry; `channels` | entries built by hand and signed with `ed25519-compact`; `std::fs` |
| `concurrency.rs` | S27 | two `Log`s on one directory, two threads, 50 appends each; then seq 0..99 and every prev link | `cbor::` re-check of each prev with `blake3` |
| `model.rs` | S28 | proptest: random batches of valid, duplicate, gapped and forked entries of 2 authors | `model::Chain` |

## 9. Build plan

`log` needs no sibling. It can be built and finished before `dist`. Each
stage ends with `cargo test` and clippy green.

| Stage | Build | Done when | Needs | Fake until then |
|---|---|---|---|---|
| L1 Keys | `key.rs`, `PublicKey`, `EntryId`, text forms; `identity.rs` key file | `key_text.rs`, `identity_file.rs` pass | none | none |
| L2 Entries | `entry.rs`: encode, decode, strict rule | `entry_codec.rs`, `strict_verify.rs` pass | none | none |
| L3 Store | `store.rs`, `schema.sql`, `Log::open/append/ingest/entries/head/status` | `append.rs`, `ingest.rs`, `corrupt.rs`, `concurrency.rs`, `model.rs` pass | none | none |
| L4 Backup | backup format, `export_identity`, `restore_identity`, own-head confirmation | `backup.rs`, `restore_head.rs` pass | none | none |
| L5 Use | `dist` publishes and follows with `Log`; `host` verifies a release with `Entry::decode` | the tests of `dist` and `host` that use `log` pass, then J3 | `dist`, `host` | none in `log`; `dist` and `host` need no fake of `log` |
| L6 Keyless (step 8) | 5.5: `open_keyless`, `identity() -> Option<PublicKey>`, `drop_identity`, `channels`; `NoIdentity`, `HasIdentity`; the `Option` in `Inner`. `identity()` changes its type, so L6 lands in the same slice as dist S8, whose task adapts dist's calls | `keyless.rs` (S29 to S33) passes; every test of L1 to L5 passes, with `identity()` unwrapped where it is read | none | none |

Step 4 (find) needs no new stage. If `dist` later needs entries of many
channels by kind, a schema version 2 adds an index on a `kind` column; the
`user_version` check is the place for that migration. Not designed now.

## 10. Provides to other subsystems

| Item | For | Use |
|---|---|---|
| `PublicKey` and its text form (section 4.1) | `pkg`, `host`, `dist`, `app`, `dev`, `net` (step 8) | the publisher of a mod, `deps.json`, links, display. `pkg` stores the text only (it has no dependency on `log`). |
| `EntryId` and its text form (section 4.2) | `dist` | an entry of a channel names another entry of the same channel (the `withdraw` body). Outside its channel, a release is named by `pkg`'s `ReleaseRef` (spec W16). |
| `Entry::decode`, `Entry` getters, `DecodeError` | `host`, `dist`, `net` (step 8) | `host` checks the release entry that comes with a package (F-INST-6): decode, then `kind() == "release"`, then the body with `pkg`. `net` drops entries that do not decode before the holder sees them; the holder verifies again. |
| `Entry::bytes` | `dist` | the exact bytes that `dist` writes to the published folder and reads back. |
| `Log` (all of section 2) | `dist` only | the identity, the own channel, followed channels, backup and restore; from step 8 the keyless open of a replica (5.5). |
| `encode_reserved_release` (4.4.1) | isolated dist signer only | signed entry for the exact authorized reservation. The receiver decodes and verifies it as an ordinary entry. |
| `Status`, `Fork`, `Ingest`, `Head` | `dist`, through `dist` to `app` | gap and compromise reports (F-PUB-6, F-PUB-7). |
| `watane-log-windows-fs` (4.7, 6) | `net`, `dist`, `host`, `app` on Windows | Create owner-only directories and files, open handles without following reparse points, check file kind, links, ownership and ACLs, read handle-based file IDs, and publish with write-through renames. `private_dir` creates missing private directories and returns a checked handle that pins the final directory. |
| `MAX_KIND`, `MAX_BODY` | `dist`, `pkg` | `pkg` keeps an encoded `Release` body within `MAX_BODY`. |

## 11. Needs from other subsystems

`log` needs nothing to build. For use, it relies on these points:

- **host**: the home layout reserves `<home>/log/` for `log`. Only `dist`
  opens it. A preview home has no `log/` (W5).
- **dist**: opens `Log::open(&home.join("log"))`. It calls `append` only
  after the confirmation of the app (W13). The isolated dist release
  signer uses 4.4.1 only after the reservation checks in dist 5.2.1. Dist
  calls `ingest` with the
  entries of one channel at a time, from seq 0 for a new channel. It stops
  updates of a channel whose status is `Compromised` (F-PUB-7). After
  `restore_identity`, it reads the own channel from its link, ingests it and
  then calls `confirm_own_head`, or asks the participant to confirm that
  the identity never published. Its kinds (`profile`, `release`,
  `withdraw`, W15) fit the kind grammar.
- **pkg**: refers to a publisher by the text of section 4.1 and checks the
  syntax only (52 characters of the alphabet). `host` and `dist` convert
  with `PublicKey::from_str` for the full check.
- **app**: gives the passphrase, saves the 108 backup bytes to a file of the
  participant's choice, and offers restore (F-APP-6) through `dist`.

`Log` is one type for the key and the store, because the own-head
confirmation after a restore ties the key to the store.

## 12. Questions for spec/

1. **Text form of a public key.** Decided: 52-character z-base-32 (section
   4.1); spec/TECHNICAL.md section 3 names it.
2. **Name of a release.** Decided (spec W16): `<publisher key>/<slug>@<version>`
   outside its channel; the entry id only inside it.
3. **Backup format** (`spec/TECHNICAL.md` section 9, step 3). Proposal used:
   section 4.9, format `watanek1`.
4. **Restore after the first start.** F-APP-2 creates an identity at the
   first start, and F-APP-6 restores one. Proposal used: a restore replaces
   the current identity only if it signed no entry (LOG-F-6). F-APP-6 should
   say so.
5. **Restore and the own head.** After a restore, `log` does not know the
   newest own entry. An append would fork the own channel and mark it
   compromised for every follower (F-PUB-7). Proposal used: no append until
   the caller confirms the head (LOG-F-8). J3 or F-APP-6 should name this
   step; `dist` and `app` need a flow for it.
6. **"The same position" in F-PUB-7.** Proposal used: two entries cannot
   both be in one chain (same seq and other id, or the next seq with another
   prev). Both need the key, so both prove a fork. F-PUB-7 should use this
   wording.
7. **Keychain.** spec/ is silent. Proposal used: a 0600 file, by the threat
   model of section 6; the keychain is a later hardening.
8. **Signature domain.** Proposal used: each signature covers the prefix
   `watane/entry/1` and a zero byte (section 4.4), so a later signature kind
   cannot be confused with an entry. No conflict; record it as a decision.
9. **Unfollow keeps entries.** F-PUB-6 is silent. Proposal used: `log` keeps
   every stored entry and proof (LOG-F-18); `dist` only stops reading.
10. **Range of seq and time.** Proposal used: at most 2^53 − 1, so a JSON
    reader (`watane.js`, the app) never loses precision.

11. **Exposed diagnostic (log).** Include "exposed" in `Error::Exposed` so the message names the refusal required by S2.

12. **Status read check (log).** Clarified section 5.3: status validates the stored channel entries as well as its fork proof, so S26 cannot report a corrupt channel as healthy.

13. **A home with no identity (step 8, spec W33).** Decided (S59): stage
    L6, section 5.5. `Log::open_keyless(dir)` opens or creates the store
    and creates no key, and refuses a directory with a key file
    (`HasIdentity`); every signing path gives `NoIdentity`; `identity()`
    is `Option<PublicKey>`. `drop_identity` deletes a key that signed
    nothing, so an app home can join as a replica (`node` 5.5), and
    `channels` lists the stored authors for `dist`'s holder (`dist`
    5.12). No format changes.
14. **Forgetting (`PEERS.md` D5).** `Log::forget(key)` removes a channel
    that no reader needs. Not before D5; until then stored channels only
    grow (`dist` Q12). A later forget keeps the channel's head entry and its
    fork rows (S200 option B).
15. **Invalid stored authors (L6).** `channels` cannot report an invalid
    key through `CorruptStore { author: PublicKey, .. }`. It uses `Storage`
    with an explicit corrupt-store diagnostic instead. The public error
    shape stays unchanged. The L6 oracle uses section 8.1, not another
    `Log`, so it checks the reader independently of the writer.
