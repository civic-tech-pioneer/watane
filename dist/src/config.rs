//! Saved configuration v1 (TECHNICAL 4.1.1): the canonical body and file codec, the one-confirmation
//! signature through log 4.4, the exact pin of an installed release, and the pinned fetch (5.7).

use crate::{
    ChannelView, Decision, Dist, DistError, EntryId, Fetched, Grant, Link, PackageId, PublicKey,
    PublisherKey, ReleaseRef, SignRequest, Slug,
};
use minicbor::data::Type;
use minicbor::{Decoder, Encoder};
use watane_pkg::{HttpHost, InterfaceName, Provider};

/// The largest file and body of a configuration (4.1.1).
pub const MAX_CONFIG_BYTES: usize = 1 << 20;
const MAX_ENTRIES: u64 = 256;
const MAX_GRANTS: u64 = 90;
const MAX_BINDINGS: u64 = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigPin {
    pub release: ReleaseRef,
    pub entry_id: EntryId,
    pub package_id: PackageId,
    pub base: Link,
    pub approved: Vec<Grant>,
    pub bindings: Vec<ConfigBinding>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigBinding {
    pub interface: String,
    pub provider: ReleaseRef,
    pub entry_id: EntryId,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigBody {
    pub identity: PublicKey,
    pub id: [u8; 16],
    pub created_ms: u64,
    pub entries: Vec<ConfigPin>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignedConfiguration {
    pub body: ConfigBody,
    pub file: Vec<u8>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedConfiguration {
    pub body: ConfigBody,
    pub file: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ConfigError {
    #[error("malformed saved configuration")]
    Malformed,
    #[error("saved configuration is not in canonical form")]
    NotCanonical,
    #[error("saved configuration was signed by another identity")]
    ForeignIdentity,
    #[error("saved configuration signature does not verify")]
    BadSignature,
    #[error("saved configuration entry kind {0} is not supported")]
    UnsupportedEntryKind(u8), // kind 1 is reserved for later local mods
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PinDifference {
    #[error("pinned release {} is missing: {}", pin.release, cause.escape_debug())]
    Missing { pin: ConfigPin, cause: String },
    #[error("pinned release {} is withdrawn: {}", pin.release, reason.escape_debug())]
    Withdrawn { pin: ConfigPin, reason: String },
    #[error("pinned release {} is unavailable: {}", pin.release, cause.escape_debug())]
    Unavailable { pin: ConfigPin, cause: String },
    #[error("pinned release {} differs from its pin: {}", pin.release, cause.escape_debug())]
    Mismatched { pin: ConfigPin, cause: String },
}

// ---- encoding ----

fn enc<T>(r: Result<T, minicbor::encode::Error<std::convert::Infallible>>) -> T {
    r.expect("encoding into a Vec cannot fail")
}
fn encode_release(e: &mut Encoder<Vec<u8>>, r: &ReleaseRef) {
    enc(e.array(3));
    enc(e.bytes(r.publisher.as_bytes()));
    enc(e.str(r.slug.as_str()));
    enc(e.str(&r.version.to_string()));
}
fn encode_grant(e: &mut Encoder<Vec<u8>>, grant: &Grant) {
    let simple = |e: &mut Encoder<Vec<u8>>, tag: u8| {
        enc(e.array(1));
        enc(e.u8(tag));
    };
    match grant {
        Grant::Storage => simple(e, 0),
        Grant::Manage => simple(e, 4),
        Grant::ClaudeCode => simple(e, 5),
        Grant::ClaudeCodeShell => simple(e, 6),
        Grant::FollowedKeys => simple(e, 7),
        Grant::IdentitySign => simple(e, 8),
        Grant::PickedFolder => simple(e, 9),
        Grant::FollowedRead => simple(e, 10),
        Grant::HttpAny => simple(e, 12),
        Grant::Env { prefix } => {
            enc(e.array(2));
            enc(e.u8(11));
            enc(e.str(prefix));
        }
        Grant::Http { host } => {
            enc(e.array(2));
            enc(e.u8(1));
            enc(e.str(host.as_str()));
        }
        Grant::Call {
            interface,
            provider,
        }
        | Grant::Subscribe {
            interface,
            provider,
        } => {
            enc(e.array(3));
            enc(e.u8(if matches!(grant, Grant::Call { .. }) {
                2
            } else {
                3
            }));
            enc(e.str(&interface.to_string()));
            match &provider.publisher {
                Some(key) => enc(e.bytes(key.as_bytes())),
                None => enc(e.null()),
            };
        }
    }
}
fn encode_body(body: &ConfigBody) -> Vec<u8> {
    let mut e = Encoder::new(Vec::new());
    enc(e.array(5));
    enc(e.u8(1));
    enc(e.bytes(body.identity.as_bytes()));
    enc(e.bytes(&body.id));
    enc(e.u64(body.created_ms));
    enc(e.array(body.entries.len() as u64));
    for pin in &body.entries {
        enc(e.array(7));
        enc(e.u8(0));
        encode_release(&mut e, &pin.release);
        enc(e.bytes(pin.entry_id.as_bytes()));
        enc(e.bytes(pin.package_id.as_bytes()));
        enc(e.str(&pin.base.to_string()));
        enc(e.array(pin.approved.len() as u64));
        for grant in &pin.approved {
            encode_grant(&mut e, grant);
        }
        enc(e.array(pin.bindings.len() as u64));
        for binding in &pin.bindings {
            enc(e.array(3));
            enc(e.str(&binding.interface));
            encode_release(&mut e, &binding.provider);
            enc(e.bytes(binding.entry_id.as_bytes()));
        }
    }
    e.into_writer()
}
fn encode_file(body: &[u8], signature: &[u8; 64]) -> Vec<u8> {
    let mut e = Encoder::new(Vec::new());
    enc(e.array(2));
    enc(e.bytes(body));
    enc(e.bytes(signature));
    e.into_writer()
}

// ---- decoding ----

struct Reader<'a>(Decoder<'a>);
impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self(Decoder::new(bytes))
    }
    fn indefinite(&mut self) -> bool {
        matches!(
            self.0.datatype(),
            Ok(Type::ArrayIndef | Type::BytesIndef | Type::StringIndef | Type::MapIndef)
        )
    }
    fn array(&mut self) -> Result<u64, ConfigError> {
        if self.indefinite() {
            return Err(ConfigError::NotCanonical);
        }
        self.0.array().ok().flatten().ok_or(ConfigError::Malformed)
    }
    fn exact_array(&mut self, n: u64) -> Result<(), ConfigError> {
        if self.array()? == n {
            Ok(())
        } else {
            Err(ConfigError::Malformed)
        }
    }
    fn u64(&mut self) -> Result<u64, ConfigError> {
        self.0.u64().map_err(|_| ConfigError::Malformed)
    }
    fn bytes(&mut self) -> Result<&'a [u8], ConfigError> {
        if self.indefinite() {
            return Err(ConfigError::NotCanonical);
        }
        self.0.bytes().map_err(|_| ConfigError::Malformed)
    }
    fn fixed<const N: usize>(&mut self) -> Result<[u8; N], ConfigError> {
        self.bytes()?.try_into().map_err(|_| ConfigError::Malformed)
    }
    fn str(&mut self) -> Result<&'a str, ConfigError> {
        if self.indefinite() {
            return Err(ConfigError::NotCanonical);
        }
        self.0.str().map_err(|_| ConfigError::Malformed)
    }
    fn null(&mut self) -> bool {
        matches!(self.0.datatype(), Ok(Type::Null)) && self.0.null().is_ok()
    }
    fn at_end(&self) -> bool {
        self.0.position() == self.0.input().len()
    }
    fn release(&mut self) -> Result<ReleaseRef, ConfigError> {
        self.exact_array(3)?;
        Ok(ReleaseRef {
            publisher: PublisherKey::from_bytes(self.fixed()?),
            slug: self.str()?.parse().map_err(|_| ConfigError::Malformed)?,
            version: self.str()?.parse().map_err(|_| ConfigError::Malformed)?,
        })
    }
    fn grant(&mut self, slug: &Slug) -> Result<Grant, ConfigError> {
        let len = self.array()?;
        let tag = self.u64()?;
        let want = match tag {
            0 | 4..=10 | 12 => 1,
            1 | 11 => 2,
            2 | 3 => 3,
            _ => return Err(ConfigError::Malformed),
        };
        if len != want {
            return Err(ConfigError::Malformed);
        }
        Ok(match tag {
            0 => Grant::Storage,
            4 => Grant::Manage,
            5 => Grant::ClaudeCode,
            6 => Grant::ClaudeCodeShell,
            7 => Grant::FollowedKeys,
            8 => Grant::IdentitySign,
            9 => Grant::PickedFolder,
            10 => Grant::FollowedRead,
            12 => Grant::HttpAny,
            11 => {
                let prefix = self.str()?.to_owned();
                if !watane_pkg::env::valid_prefix(&prefix) {
                    return Err(ConfigError::Malformed);
                }
                Grant::Env { prefix }
            }
            1 => Grant::Http {
                host: self
                    .str()?
                    .parse::<HttpHost>()
                    .map_err(|_| ConfigError::Malformed)?,
            },
            _ => {
                let interface: InterfaceName =
                    self.str()?.parse().map_err(|_| ConfigError::Malformed)?;
                if interface.namespace() != "mods" || interface.package() == slug.as_str() {
                    return Err(ConfigError::Malformed);
                }
                if self.null() {
                    // pkg 7.2: a null publisher is a local provider, never released.
                    return Err(ConfigError::Malformed);
                }
                let provider = Provider {
                    slug: interface
                        .package()
                        .parse()
                        .map_err(|_| ConfigError::Malformed)?,
                    publisher: Some(PublisherKey::from_bytes(self.fixed()?)),
                };
                if tag == 2 {
                    Grant::Call {
                        interface,
                        provider,
                    }
                } else {
                    Grant::Subscribe {
                        interface,
                        provider,
                    }
                }
            }
        })
    }
}

fn decode_body(bytes: &[u8]) -> Result<ConfigBody, ConfigError> {
    let mut r = Reader::new(bytes);
    r.exact_array(5)?;
    if r.u64()? != 1 {
        return Err(ConfigError::Malformed);
    }
    let identity = PublicKey::from_bytes(&r.fixed()?).map_err(|_| ConfigError::Malformed)?;
    let id = r.fixed()?;
    let created_ms = r.u64()?;
    let count = r.array()?;
    if count > MAX_ENTRIES {
        return Err(ConfigError::Malformed);
    }
    let mut entries: Vec<ConfigPin> = Vec::new();
    for _ in 0..count {
        let len = r.array()?;
        let kind = r.u64()?;
        if kind != 0 {
            return Err(u8::try_from(kind)
                .map(ConfigError::UnsupportedEntryKind)
                .unwrap_or(ConfigError::Malformed));
        }
        if len != 7 {
            return Err(ConfigError::Malformed);
        }
        let release = r.release()?;
        let entry_id = EntryId::from_bytes(r.fixed()?);
        let package_id = PackageId::from_bytes(r.fixed()?);
        let base: Link = r.str()?.parse().map_err(|_| ConfigError::Malformed)?;
        if base.channel().as_bytes() != release.publisher.as_bytes() {
            return Err(ConfigError::Malformed);
        }
        let n = r.array()?;
        if n > MAX_GRANTS {
            return Err(ConfigError::Malformed);
        }
        let mut approved: Vec<Grant> = Vec::new();
        for _ in 0..n {
            let grant = r.grant(&release.slug)?;
            if approved.last().is_some_and(|last| *last >= grant) {
                return Err(ConfigError::NotCanonical);
            }
            approved.push(grant);
        }
        let n = r.array()?;
        if n > MAX_BINDINGS {
            return Err(ConfigError::Malformed);
        }
        let mut bindings: Vec<ConfigBinding> = Vec::new();
        for _ in 0..n {
            r.exact_array(3)?;
            let interface = r.str()?.to_owned();
            let provider = r.release()?;
            let entry_id = EntryId::from_bytes(r.fixed()?);
            if bindings
                .last()
                .is_some_and(|last| last.interface >= interface)
            {
                return Err(ConfigError::NotCanonical);
            }
            bindings.push(ConfigBinding {
                interface,
                provider,
                entry_id,
            });
        }
        let key = |p: &ReleaseRef| (*p.publisher.as_bytes(), p.slug.as_str().as_bytes().to_vec());
        if entries
            .last()
            .is_some_and(|last| key(&last.release) >= key(&release))
        {
            return Err(ConfigError::NotCanonical);
        }
        entries.push(ConfigPin {
            release,
            entry_id,
            package_id,
            base,
            approved,
            bindings,
        });
    }
    if !r.at_end() {
        return Err(ConfigError::Malformed);
    }
    for binding in entries.iter().flat_map(|pin| &pin.bindings) {
        let provider = entries.iter().find(|pin| {
            pin.release.publisher == binding.provider.publisher
                && pin.release.slug == binding.provider.slug
        });
        if !provider
            .is_some_and(|pin| pin.release == binding.provider && pin.entry_id == binding.entry_id)
        {
            return Err(ConfigError::Malformed);
        }
    }
    let body = ConfigBody {
        identity,
        id,
        created_ms,
        entries,
    };
    if encode_body(&body) != bytes {
        return Err(ConfigError::NotCanonical);
    }
    Ok(body)
}

/// The outer file: the opaque body bytes and the signature. Bounded; not canonical-checked yet.
fn split_file(file: &[u8]) -> Result<(&[u8], [u8; 64]), ConfigError> {
    if file.len() > MAX_CONFIG_BYTES {
        return Err(ConfigError::Malformed);
    }
    let mut r = Reader::new(file);
    r.exact_array(2)?;
    let body = r.bytes()?;
    let signature = r.fixed()?;
    if !r.at_end() {
        return Err(ConfigError::Malformed);
    }
    Ok((body, signature))
}
fn decode_file(file: &[u8]) -> Result<(ConfigBody, Vec<u8>, [u8; 64]), ConfigError> {
    let (body_bytes, signature) = split_file(file)?;
    let body = decode_body(body_bytes)?;
    if encode_file(body_bytes, &signature) != file {
        return Err(ConfigError::NotCanonical);
    }
    Ok((body, body_bytes.to_vec(), signature))
}
/// The signer field of a body, the only part read before the signature is checked.
fn signer_of(body: &[u8]) -> Result<PublicKey, ConfigError> {
    let mut r = Reader::new(body);
    r.array()?;
    if r.u64()? != 1 {
        return Err(ConfigError::Malformed);
    }
    PublicKey::from_bytes(&r.fixed()?).map_err(|_| ConfigError::Malformed)
}

fn log_error(error: watane_log::Error) -> DistError {
    match error {
        watane_log::Error::BadConfigurationBody => ConfigError::Malformed.into(),
        watane_log::Error::BadConfigurationSignature => ConfigError::BadSignature.into(),
        watane_log::Error::ForeignConfiguration => ConfigError::ForeignIdentity.into(),
        other => other.into(),
    }
}

impl Dist {
    pub fn sign_configuration(&self, body: ConfigBody) -> Result<SignedConfiguration, DistError> {
        let _guard = self
            .own_mutex
            .lock()
            .expect("lock poisoned: another thread panicked while holding it");
        let own = self.require_identity()?;
        if body.identity != own {
            return Err(ConfigError::ForeignIdentity.into());
        }
        if let watane_log::Status::Compromised(fork) = self.log.status(&own)? {
            return Err(DistError::Compromised {
                channel: own,
                seq: fork.chain.seq(),
            });
        }
        if !self.log.own_head_confirmed()? {
            return Err(DistError::OwnHeadUnconfirmed);
        }
        // Encode once; the checked bytes are the ones asked about and the ones signed.
        let bytes = encode_body(&body);
        if encode_file(&bytes, &[0; 64]).len() > MAX_CONFIG_BYTES {
            return Err(ConfigError::Malformed.into());
        }
        if decode_body(&bytes)? != body {
            return Err(ConfigError::NotCanonical.into());
        }
        let ask = SignRequest::ConfigSave {
            identity: body.identity,
            id: body.id,
            created_ms: body.created_ms,
            entries: body.entries.len(),
            digest: blake3::hash(&bytes).to_hex().to_string(),
        };
        if self.confirm.confirm(&ask) == Decision::Refuse {
            return Err(DistError::Refused);
        }
        if self.identity() != Some(body.identity) {
            return Err(DistError::IdentityChanged);
        }
        let signature = self
            .log
            .sign_configuration(&bytes, &body.identity)
            .map_err(log_error)?;
        Ok(SignedConfiguration {
            body,
            file: encode_file(&bytes, &signature),
        })
    }

    pub fn decode_configuration(&self, file: &[u8]) -> Result<ConfigBody, ConfigError> {
        decode_file(file).map(|(body, ..)| body)
    }

    pub fn verify_configuration(&self, file: &[u8]) -> Result<VerifiedConfiguration, DistError> {
        let (body_bytes, signature) = split_file(file)?;
        let signer = signer_of(body_bytes)?;
        let own = self.require_identity()?;
        if signer != own {
            return Err(ConfigError::ForeignIdentity.into());
        }
        self.log
            .verify_configuration(body_bytes, &signature, &own)
            .map_err(log_error)?;
        let (body, ..) = decode_file(file)?;
        Ok(VerifiedConfiguration {
            body,
            file: file.to_vec(),
        })
    }

    pub fn pin_for(&self, release: &ReleaseRef) -> Result<ConfigPin, DistError> {
        let key = PublicKey::from_bytes(release.publisher.as_bytes()).map_err(|cause| {
            DistError::BadKey {
                key: release.publisher.clone(),
                cause,
            }
        })?;
        let _guard = self
            .read_mutex
            .lock()
            .expect("lock poisoned: another thread panicked while holding it");
        self.settle(true)?;
        let info = self
            .channel(&key)?
            .releases
            .into_iter()
            .find(|r| r.reference == *release)
            .ok_or_else(|| DistError::UnknownRelease {
                release: release.clone(),
            })?;
        let base = if Some(key) == self.identity() {
            self.base
                .lock()
                .expect("lock poisoned: another thread panicked while holding it")
                .clone()
                .ok_or(DistError::NoSiteUrl)?
        } else {
            self.follows
                .lock()
                .expect("lock poisoned: another thread panicked while holding it")
                .get(&key)
                .map(|record| record.base.clone())
                .filter(|base| !base.is_empty())
                .ok_or(DistError::NotFollowed {
                    channel: key,
                    local_only: false,
                })?
        };
        Ok(ConfigPin {
            release: release.clone(),
            entry_id: info.entry,
            package_id: info.release.package,
            base: Link::new(key, &base, Some(&release.slug))?,
            approved: Vec::new(),
            bindings: Vec::new(),
        })
    }

    /// The exact pinned release from the signed base (5.7), with no follow record and never a
    /// newer release.
    #[allow(
        clippy::result_large_err,
        reason = "the fixed interface (TECHNICAL 3) carries the pin inline"
    )]
    pub fn fetch_pinned(&self, pin: &ConfigPin) -> Result<Fetched, PinDifference> {
        let missing = |cause: String| PinDifference::Missing {
            pin: pin.clone(),
            cause,
        };
        let mismatched = |cause: String| PinDifference::Mismatched {
            pin: pin.clone(),
            cause,
        };
        let unavailable = |e: DistError| PinDifference::Unavailable {
            pin: pin.clone(),
            cause: e.to_string(),
        };
        // What a failed read of the channel or the package says about the pin.
        let classify = |e: DistError, package: bool| match e {
            DistError::NotFound { .. } if package => missing(e.to_string()),
            DistError::Network { .. }
            | DistError::Timeout { .. }
            | DistError::Http { .. }
            | DistError::NotFound { .. }
            | DistError::BadUrl { .. }
            | DistError::Io { .. }
            | DistError::Corrupt { .. }
            | DistError::Locked { .. } => unavailable(e),
            e => mismatched(e.to_string()),
        };
        let key = PublicKey::from_bytes(pin.release.publisher.as_bytes())
            .map_err(|e| mismatched(e.to_string()))?;
        if pin.base.channel() != key {
            return Err(mismatched("the signed base names another channel".into()));
        }
        let base = pin.base.base();
        let _guard = self
            .read_mutex
            .lock()
            .expect("lock poisoned: another thread panicked while holding it");
        self.settle(true).map_err(unavailable)?;
        if let watane_log::Status::Compromised(fork) =
            self.log.status(&key).map_err(|e| unavailable(e.into()))?
        {
            return Err(mismatched(format!(
                "channel compromised at seq {}",
                fork.chain.seq()
            )));
        }
        match self.read_channel_entries(key, base, true) {
            Err(cause) => return Err(classify(cause, false)),
            Ok(report) => match report.outcome {
                crate::Outcome::Current { .. } => {}
                crate::Outcome::Behind { served, stored } => {
                    return Err(missing(format!(
                        "the signed base is stale: it serves head {served}, this home holds {stored}"
                    )));
                }
                crate::Outcome::Compromised { seq } => {
                    return Err(mismatched(format!("channel compromised at seq {seq}")));
                }
                crate::Outcome::Failed { cause } => return Err(classify(cause, false)),
            },
        }
        let ChannelView {
            releases,
            name,
            last_success,
            ..
        } = self.channel(&key).map_err(unavailable)?;
        let info = releases
            .into_iter()
            .find(|r| r.reference == pin.release)
            .ok_or_else(|| missing("the signed base does not serve this release".into()))?;
        if info.entry != pin.entry_id {
            return Err(mismatched("the release is in another entry".into()));
        }
        if let Some(withdrawn) = &info.withdrawn {
            return Err(PinDifference::Withdrawn {
                pin: pin.clone(),
                reason: withdrawn.reason.clone(),
            });
        }
        if info.release.package != pin.package_id {
            return Err(mismatched("the release names another package".into()));
        }
        if let Some(grant) = pin
            .approved
            .iter()
            .find(|grant| !info.release.grants.contains(grant))
        {
            return Err(mismatched(format!(
                "approved grant `{grant}` is not in the release"
            )));
        }
        let package = self
            .fetch_package(&info, Some(base), true)
            .map_err(|e| classify(e, true))?;
        let entry = self
            .log
            .entries(&key, info.seq, 1)
            .map_err(|e| unavailable(e.into()))?
            .remove(0);
        Ok(Fetched {
            link: Some(Link::new(key, base, Some(&pin.release.slug)).map_err(unavailable)?),
            package,
            entry,
            info,
            publisher_name: name,
            checked_at: last_success,
        })
    }
}
