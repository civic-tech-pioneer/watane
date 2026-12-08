//! Protected channel writer state. The state ref is advanced by the trusted
//! controller with an exact Git tip compare and swap, never by a release job.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeadRecord {
    pub seq: u64,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppSlot {
    pub controller_repo: String,
    pub state_ref: String,
    pub holder: String,
    pub generation: u64,
    pub granted_head: Option<crate::ChannelHead>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClosedAppSlot {
    pub slot: AppSlot,
    pub final_head: Option<crate::ChannelHead>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandoffProof {
    pub public_key: [u8; 32],
    pub signature: [u8; 64],
}

pub type PublishedPrefixVerifier = dyn Fn(&str, &[crate::Entry]) -> Result<(), WriterStateError>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum WriterMode {
    Unattended,
    Paused,
    App {
        holder: String,
        generation: u64,
        granted_head: Option<HeadRecord>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PendingRelease {
    pub request_id: String,
    pub source_repo: String,
    pub source_commit: String,
    pub mod_path: String,
    pub artifact_id: String,
    pub run_id: u64,
    pub run_attempt: u64,
    pub artifact_digest: String,
    pub package_digest: String,
    pub body_hex: String,
    pub seq: u64,
    pub prev: Option<String>,
    pub time: u64,
    pub site: String,
    pub signed_entry_hex: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WriterState {
    pub version: u64,
    pub controller_repo: String,
    pub state_ref: String,
    pub control_ref: String,
    pub channel: String,
    pub site: String,
    pub participant_actor_id: u64,
    pub handoff_key: String,
    pub revision: u64,
    pub last_generation: u64,
    pub head: Option<HeadRecord>,
    pub mode: WriterMode,
    pub pending: Option<PendingRelease>,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum WriterStateError {
    #[error("stale protected state tip or revision")]
    Stale,
    #[error("the control request is not from the enrolled participant")]
    Unauthorized,
    #[error("writer state cannot make this transition: {0}")]
    Invalid(&'static str),
    #[error("protected state store refused the non-force compare and swap")]
    Store,
}

/// Values taken from protected GitHub event context, not request JSON.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrustedControlContext {
    pub controller_repo: String,
    pub control_ref: String,
    pub initiating_actor_id: u64,
    pub triggering_actor_id: u64,
}

/// The trusted controller writes a new child commit and advances the ref only
/// if its current tip is `expected_tip`. Implementations must not force-push.
pub trait StateRef {
    fn read(&self) -> Result<(String, Option<WriterState>), WriterStateError>;
    fn compare_and_swap(
        &mut self,
        expected_tip: &str,
        next: &WriterState,
    ) -> Result<String, WriterStateError>;
}

impl WriterState {
    pub fn validate(&self) -> Result<(), WriterStateError> {
        if self.version != 1
            || self.controller_repo.split('/').count() != 2
            || self.controller_repo.split('/').any(|p| p.is_empty())
            || !self.state_ref.starts_with("refs/heads/")
            || !self.control_ref.starts_with("refs/heads/")
            || self.state_ref == self.control_ref
            || self.participant_actor_id == 0
            || self.channel.parse::<crate::PublicKey>().is_err()
            || url::Url::parse(&self.site)
                .map_or(true, |u| u.scheme() != "https" || u.host_str().is_none())
            || decode_hex(&self.handoff_key)
                .is_none_or(|b| b.len() != 32 || encode_hex(&b) != self.handoff_key)
        {
            return Err(WriterStateError::Invalid(
                "invalid protected writer identity or refs",
            ));
        }
        if let Some(head) = &self.head
            && (head.seq > watane_log::MAX_SEQ || head.id.parse::<crate::EntryId>().is_err())
        {
            return Err(WriterStateError::Invalid("invalid protected head"));
        }
        if let WriterMode::App {
            holder,
            generation,
            granted_head,
        } = &self.mode
            && (holder.is_empty()
                || *generation == 0
                || *generation != self.last_generation
                || *granted_head != self.head
                || self.pending.is_some())
        {
            return Err(WriterStateError::Invalid("invalid app slot"));
        }
        if let Some(pending) = &self.pending
            && (!matches!(self.mode, WriterMode::Unattended)
                || pending.seq > watane_log::MAX_SEQ
                || pending.seq != self.head.as_ref().map_or(0, |h| h.seq.saturating_add(1))
                || pending.prev != self.head.as_ref().map(|h| h.id.clone())
                || pending.site != self.site
                || decode_hex(&pending.package_digest)
                    .is_none_or(|b| b.len() != 32 || encode_hex(&b) != pending.package_digest)
                || pending
                    .artifact_digest
                    .strip_prefix("sha256:")
                    .and_then(decode_hex)
                    .is_none_or(|b| {
                        b.len() != 32
                            || format!("sha256:{}", encode_hex(&b)) != pending.artifact_digest
                    })
                || decode_hex(&pending.body_hex).is_none_or(|b| encode_hex(&b) != pending.body_hex)
                || pending.run_id == 0
                || pending.run_attempt == 0)
        {
            return Err(WriterStateError::Invalid("invalid pending reservation"));
        }
        if let Some(pending) = &self.pending
            && let Some(signed) = &pending.signed_entry_hex
        {
            let raw =
                decode_hex(signed).ok_or(WriterStateError::Invalid("invalid signed entry hex"))?;
            let entry = crate::Entry::decode(&raw)
                .map_err(|_| WriterStateError::Invalid("invalid signed entry"))?;
            if encode_hex(&raw) != *signed
                || entry.kind() != "release"
                || entry.author().to_string() != self.channel
                || entry.seq() != pending.seq
                || entry.prev().map(|id| id.to_string()) != pending.prev
                || entry.time() != pending.time
                || encode_hex(entry.body()) != pending.body_hex
            {
                return Err(WriterStateError::Invalid(
                    "signed entry differs from reservation",
                ));
            }
        }
        Ok(())
    }
    /// Begin an enrollment using an app export already fenced under its own
    /// append mutex. `previous` is the authoritative protected record, if any.
    #[allow(
        clippy::too_many_arguments,
        reason = "protected enrollment binds all named identities and refs"
    )]
    pub fn enroll(
        previous: Option<&Self>,
        context: &TrustedControlContext,
        controller_repo: &str,
        state_ref: &str,
        control_ref: &str,
        channel: &str,
        site: &str,
        participant_actor_id: u64,
        export: &[crate::Entry],
        proof: &HandoffProof,
        published_prefix: &PublishedPrefixVerifier,
    ) -> Result<Self, WriterStateError> {
        if context.controller_repo != controller_repo
            || context.control_ref != control_ref
            || context.initiating_actor_id != participant_actor_id
            || context.triggering_actor_id != participant_actor_id
            || state_ref == control_ref
        {
            return Err(WriterStateError::Unauthorized);
        }
        let exported_head = verified_continuation(channel, None, export)?;
        published_prefix(site, export)?;
        let revision = match previous {
            None => None,
            Some(state) => {
                state.check_control(context)?;
                if !matches!(state.mode, WriterMode::Paused)
                    || state.pending.is_some()
                    || state.head != exported_head
                    || state.channel != channel
                    || state.site != site
                    || state.controller_repo != controller_repo
                    || state.state_ref != state_ref
                {
                    return Err(WriterStateError::Invalid(
                        "enrollment requires paused state at the exported head",
                    ));
                }
                Some(state.revision)
            }
        };
        let message = enroll_bytes(controller_repo, channel, revision, exported_head.as_ref());
        if !verify_handoff(proof, &message) {
            return Err(WriterStateError::Invalid("invalid enrollment attestation"));
        }
        let handoff_key = encode_hex(&proof.public_key);
        Ok(Self {
            version: 1,
            controller_repo: controller_repo.into(),
            state_ref: state_ref.into(),
            control_ref: control_ref.into(),
            channel: channel.into(),
            site: site.into(),
            participant_actor_id,
            handoff_key,
            revision: match revision {
                Some(r) => r
                    .checked_add(1)
                    .ok_or(WriterStateError::Invalid("revision exhausted"))?,
                None => 0,
            },
            last_generation: previous.map_or(0, |s| s.last_generation),
            head: exported_head,
            mode: WriterMode::Unattended,
            pending: None,
        })
    }

    pub fn return_app_slot(
        &mut self,
        context: &TrustedControlContext,
        continuation: &[crate::Entry],
        proof: &HandoffProof,
    ) -> Result<(), WriterStateError> {
        self.check_control(context)?;
        let WriterMode::App {
            holder,
            generation,
            granted_head,
        } = &self.mode
        else {
            return Err(WriterStateError::Invalid("no app slot to return"));
        };
        if self.pending.is_some() || self.head != *granted_head {
            return Err(WriterStateError::Invalid(
                "app slot does not match protected head",
            ));
        }
        let final_head = verified_continuation(&self.channel, self.head.as_ref(), continuation)?;
        let message = return_bytes(
            &self.controller_repo,
            &self.channel,
            holder,
            *generation,
            granted_head.as_ref(),
            final_head.as_ref(),
        );
        if encode_hex(&proof.public_key) != self.handoff_key || !verify_handoff(proof, &message) {
            return Err(WriterStateError::Invalid("invalid app return attestation"));
        }
        self.head = final_head;
        self.mode = WriterMode::Unattended;
        self.bump()
    }
    pub fn check_control(&self, context: &TrustedControlContext) -> Result<(), WriterStateError> {
        if context.controller_repo != self.controller_repo
            || context.control_ref != self.control_ref
            || context.initiating_actor_id != self.participant_actor_id
            || context.triggering_actor_id != self.participant_actor_id
        {
            return Err(WriterStateError::Unauthorized);
        }
        Ok(())
    }

    pub fn pause(&mut self, context: &TrustedControlContext) -> Result<(), WriterStateError> {
        self.check_control(context)?;
        if self.pending.is_some() {
            return Err(WriterStateError::Invalid(
                "pending reservation must be reconciled",
            ));
        }
        if !matches!(self.mode, WriterMode::Unattended) {
            return Err(WriterStateError::Invalid("writer is not unattended"));
        }
        self.mode = WriterMode::Paused;
        self.bump()
    }

    pub fn take_app_slot(
        &mut self,
        context: &TrustedControlContext,
        holder: String,
        generation: u64,
    ) -> Result<(), WriterStateError> {
        self.check_control(context)?;
        if !matches!(self.mode, WriterMode::Paused) || self.pending.is_some() {
            return Err(WriterStateError::Invalid(
                "writer is not drained and paused",
            ));
        }
        if holder.is_empty() || generation <= self.last_generation {
            return Err(WriterStateError::Invalid(
                "invalid app holder or generation",
            ));
        }
        self.mode = WriterMode::App {
            holder,
            generation,
            granted_head: self.head.clone(),
        };
        self.last_generation = generation;
        self.bump()
    }

    pub fn reserve(
        &mut self,
        reservation: PendingRelease,
        preflight: &dyn Fn(&PendingRelease) -> Result<(), WriterStateError>,
    ) -> Result<(), WriterStateError> {
        if !matches!(self.mode, WriterMode::Unattended) || self.pending.is_some() {
            return Err(WriterStateError::Invalid(
                "writer is not free for a release",
            ));
        }
        let next = match &self.head {
            Some(h) => h
                .seq
                .checked_add(1)
                .ok_or(WriterStateError::Invalid("channel sequence exhausted"))?,
            None => 0,
        };
        if reservation.seq != next || reservation.prev != self.head.as_ref().map(|h| h.id.clone()) {
            return Err(WriterStateError::Invalid(
                "reservation is not the exact next entry",
            ));
        }
        if reservation.signed_entry_hex.is_some() {
            return Err(WriterStateError::Invalid(
                "reservation already contains a signature",
            ));
        }
        if reservation.site != self.site {
            return Err(WriterStateError::Invalid(
                "reservation site differs from configured site",
            ));
        }
        if reservation.request_id.is_empty()
            || reservation.source_repo.is_empty()
            || reservation.source_commit.is_empty()
            || reservation.mod_path.is_empty()
            || reservation.artifact_id.is_empty()
            || reservation.run_id == 0
            || reservation.run_attempt == 0
            || reservation.artifact_digest.is_empty()
            || reservation.package_digest.is_empty()
            || reservation.body_hex.is_empty()
            || reservation.site.is_empty()
        {
            return Err(WriterStateError::Invalid(
                "reservation provenance is incomplete",
            ));
        }
        let mut candidate = self.clone();
        candidate.pending = Some(reservation.clone());
        candidate.validate()?;
        preflight(&reservation)?;
        self.pending = Some(reservation);
        self.bump()
    }

    pub fn record_signature(&mut self, signed_entry_hex: String) -> Result<(), WriterStateError> {
        let pending = self
            .pending
            .as_ref()
            .ok_or(WriterStateError::Invalid("no reservation"))?;
        let raw = decode_hex(&signed_entry_hex)
            .ok_or(WriterStateError::Invalid("invalid signed entry hex"))?;
        let entry = crate::Entry::decode(&raw)
            .map_err(|_| WriterStateError::Invalid("invalid signed entry"))?;
        if entry.kind() != "release"
            || entry.author().to_string() != self.channel
            || entry.seq() != pending.seq
            || entry.prev().map(|id| id.to_string()) != pending.prev
            || entry.time() != pending.time
            || encode_hex(entry.body()) != pending.body_hex
        {
            return Err(WriterStateError::Invalid(
                "signed entry differs from reservation",
            ));
        }
        let pending = self
            .pending
            .as_mut()
            .ok_or(WriterStateError::Invalid("no reservation"))?;
        match &pending.signed_entry_hex {
            Some(existing) if existing == &signed_entry_hex => return Ok(()),
            Some(_) => {
                return Err(WriterStateError::Invalid(
                    "signed entry differs from reservation",
                ));
            }
            None => {}
        }
        pending.signed_entry_hex = Some(signed_entry_hex);
        self.bump()
    }

    pub fn commit_release(&mut self, entry: &crate::Entry) -> Result<(), WriterStateError> {
        let pending = self
            .pending
            .as_ref()
            .ok_or(WriterStateError::Invalid("no reservation"))?;
        let signed = pending
            .signed_entry_hex
            .as_ref()
            .ok_or(WriterStateError::Invalid("reservation is unsigned"))?;
        if signed != &encode_hex(entry.bytes())
            || entry.kind() != "release"
            || entry.author().to_string() != self.channel
            || entry.seq() != pending.seq
            || entry.prev().map(|id| id.to_string()) != pending.prev
            || entry.time() != pending.time
            || encode_hex(entry.body()) != pending.body_hex
        {
            return Err(WriterStateError::Invalid(
                "signed entry differs from reservation",
            ));
        }
        self.head = Some(HeadRecord {
            seq: entry.seq(),
            id: entry.id().to_string(),
        });
        self.pending = None;
        self.bump()
    }

    fn bump(&mut self) -> Result<(), WriterStateError> {
        self.revision = self
            .revision
            .checked_add(1)
            .ok_or(WriterStateError::Invalid("revision exhausted"))?;
        Ok(())
    }
}

fn encode_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn decode_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    s.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let text = std::str::from_utf8(pair).ok()?;
            u8::from_str_radix(text, 16).ok()
        })
        .collect()
}

fn field(out: &mut Vec<u8>, value: &[u8]) {
    out.extend_from_slice(&(value.len() as u32).to_be_bytes());
    out.extend_from_slice(value);
}

fn optional(out: &mut Vec<u8>, value: Option<&str>) {
    match value {
        None => out.push(0),
        Some(value) => {
            out.push(1);
            field(out, value.as_bytes());
        }
    }
}

fn head_text(head: &HeadRecord) -> String {
    format!("{}:{}", head.seq, head.id)
}

fn enroll_bytes(
    controller: &str,
    channel: &str,
    revision: Option<u64>,
    head: Option<&HeadRecord>,
) -> Vec<u8> {
    let mut out = b"watane/channel-handoff/1\0".to_vec();
    field(&mut out, b"enroll");
    field(&mut out, controller.as_bytes());
    field(&mut out, channel.as_bytes());
    optional(&mut out, revision.map(|r| r.to_string()).as_deref());
    optional(&mut out, head.map(head_text).as_deref());
    out
}

fn return_bytes(
    controller: &str,
    channel: &str,
    holder: &str,
    generation: u64,
    granted: Option<&HeadRecord>,
    final_head: Option<&HeadRecord>,
) -> Vec<u8> {
    let mut out = b"watane/channel-handoff/1\0".to_vec();
    field(&mut out, b"return");
    field(&mut out, controller.as_bytes());
    field(&mut out, channel.as_bytes());
    field(&mut out, holder.as_bytes());
    field(&mut out, &generation.to_be_bytes());
    optional(&mut out, granted.map(head_text).as_deref());
    optional(&mut out, final_head.map(head_text).as_deref());
    out
}

fn verify_handoff(proof: &HandoffProof, bytes: &[u8]) -> bool {
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, proof.public_key)
        .verify(bytes, &proof.signature)
        .is_ok()
}

fn verified_continuation(
    channel: &str,
    start: Option<&HeadRecord>,
    entries: &[crate::Entry],
) -> Result<Option<HeadRecord>, WriterStateError> {
    let mut head = start.cloned();
    for entry in entries {
        if entry.author().to_string() != channel
            || entry.seq() != head.as_ref().map_or(0, |h| h.seq.saturating_add(1))
            || entry.prev().map(|id| id.to_string()) != head.as_ref().map(|h| h.id.clone())
            || crate::Entry::decode(entry.bytes()).is_err()
        {
            return Err(WriterStateError::Invalid(
                "export is not a signed channel continuation",
            ));
        }
        head = Some(HeadRecord {
            seq: entry.seq(),
            id: entry.id().to_string(),
        });
    }
    Ok(head)
}

/// Recheck both the exact Git ref tip and the state revision before a mutation.
pub fn transition<S: StateRef>(
    store: &mut S,
    expected_tip: &str,
    expected_revision: u64,
    change: impl FnOnce(&mut WriterState) -> Result<(), WriterStateError>,
) -> Result<(String, WriterState), WriterStateError> {
    let (actual_tip, Some(mut state)) = store.read()? else {
        return Err(WriterStateError::Stale);
    };
    if actual_tip != expected_tip || state.revision != expected_revision {
        return Err(WriterStateError::Stale);
    }
    state.validate()?;
    let before = state.clone();
    change(&mut state)?;
    if state.revision == expected_revision && state == before {
        return Ok((actual_tip, state));
    }
    if state.revision <= expected_revision {
        return Err(WriterStateError::Invalid(
            "transition did not advance revision",
        ));
    }
    state.validate()?;
    let tip = store.compare_and_swap(expected_tip, &state)?;
    Ok((tip, state))
}

/// Initial or paused enrollment with the same exact-tip guard as other state writes.
#[allow(
    clippy::too_many_arguments,
    reason = "protected enrollment binds all named identities and refs"
)]
pub fn transition_enroll<S: StateRef>(
    store: &mut S,
    expected_tip: &str,
    expected_revision: Option<u64>,
    context: &TrustedControlContext,
    controller_repo: &str,
    state_ref: &str,
    control_ref: &str,
    channel: &str,
    site: &str,
    participant_actor_id: u64,
    export: &[crate::Entry],
    proof: &HandoffProof,
    published_prefix: &PublishedPrefixVerifier,
) -> Result<(String, WriterState), WriterStateError> {
    let (actual_tip, previous) = store.read()?;
    if actual_tip != expected_tip || previous.as_ref().map(|s| s.revision) != expected_revision {
        return Err(WriterStateError::Stale);
    }
    if let Some(state) = &previous {
        state.validate()?;
    }
    let next = WriterState::enroll(
        previous.as_ref(),
        context,
        controller_repo,
        state_ref,
        control_ref,
        channel,
        site,
        participant_actor_id,
        export,
        proof,
        published_prefix,
    )?;
    next.validate()?;
    let tip = store.compare_and_swap(expected_tip, &next)?;
    Ok((tip, next))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    fn context(actor: u64) -> TrustedControlContext {
        TrustedControlContext {
            controller_repo: "owner/controller".into(),
            control_ref: "refs/heads/control".into(),
            initiating_actor_id: actor,
            triggering_actor_id: actor,
        }
    }

    fn proof(bytes: &[u8]) -> HandoffProof {
        let pair = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        HandoffProof {
            public_key: pair.public_key().as_ref().try_into().unwrap(),
            signature: pair.sign(bytes).as_ref().try_into().unwrap(),
        }
    }

    fn enrolled() -> WriterState {
        let pair = Ed25519KeyPair::from_seed_unchecked(&[9u8; 32]).unwrap();
        let channel = crate::PublicKey::from_bytes(pair.public_key().as_ref().try_into().unwrap())
            .unwrap()
            .to_string();
        let bytes = enroll_bytes("owner/controller", &channel, None, None);
        WriterState::enroll(
            None,
            &context(42),
            "owner/controller",
            "refs/heads/state",
            "refs/heads/control",
            &channel,
            "https://example.test/",
            42,
            &[],
            &proof(&bytes),
            &|_, _| Ok(()),
        )
        .unwrap()
    }

    #[test]
    fn conflicting_reservation_is_refused_while_pending() {
        let reservation = || PendingRelease {
            request_id: "request".into(),
            source_repo: "owner/source".into(),
            source_commit: "a".repeat(40),
            mod_path: "mod".into(),
            artifact_id: "17".into(),
            run_id: 18,
            run_attempt: 1,
            artifact_digest: format!("sha256:{}", "a".repeat(64)),
            package_digest: "b".repeat(64),
            body_hex: "010203".into(),
            seq: 0,
            prev: None,
            time: 12,
            site: "https://example.test/".into(),
            signed_entry_hex: None,
        };
        let mut state = enrolled();
        state.reserve(reservation(), &|_| Ok(())).unwrap();
        let before = state.clone();
        assert_eq!(
            state.reserve(
                PendingRelease {
                    request_id: "other".into(),
                    package_digest: "c".repeat(64),
                    ..reservation()
                },
                &|_| Ok(())
            ),
            Err(WriterStateError::Invalid(
                "writer is not free for a release"
            ))
        );
        assert_eq!(state, before);
    }

    #[test]
    fn participant_only_pause_take_return_and_replay_refusal() {
        let mut state = enrolled();
        assert_eq!(state.revision, 0);
        assert_eq!(
            state.pause(&context(7)),
            Err(WriterStateError::Unauthorized)
        );
        state.pause(&context(42)).unwrap();
        state
            .take_app_slot(&context(42), "device".into(), 1)
            .unwrap();
        let bytes = return_bytes("owner/controller", &state.channel, "device", 1, None, None);
        let return_proof = proof(&bytes);
        state
            .return_app_slot(&context(42), &[], &return_proof)
            .unwrap();
        assert!(matches!(state.mode, WriterMode::Unattended));
        assert!(
            state
                .return_app_slot(&context(42), &[], &return_proof)
                .is_err()
        );
        state.pause(&context(42)).unwrap();
        assert!(
            state
                .take_app_slot(&context(42), "device".into(), 1)
                .is_err()
        );
    }

    struct FakeRef {
        tip: String,
        state: WriterState,
    }
    impl StateRef for FakeRef {
        fn read(&self) -> Result<(String, Option<WriterState>), WriterStateError> {
            Ok((self.tip.clone(), Some(self.state.clone())))
        }
        fn compare_and_swap(
            &mut self,
            expected_tip: &str,
            next: &WriterState,
        ) -> Result<String, WriterStateError> {
            if self.tip != expected_tip {
                return Err(WriterStateError::Stale);
            }
            self.tip = format!("tip-{}", next.revision);
            self.state = next.clone();
            Ok(self.tip.clone())
        }
    }

    #[test]
    fn exact_tip_and_revision_both_required() {
        let mut store = FakeRef {
            tip: "tip-0".into(),
            state: enrolled(),
        };
        assert_eq!(
            transition(&mut store, "wrong", 0, |s| s.pause(&context(42))).unwrap_err(),
            WriterStateError::Stale
        );
        let (_, paused) = transition(&mut store, "tip-0", 0, |s| s.pause(&context(42))).unwrap();
        assert_eq!(paused.revision, 1);
        assert_eq!(
            transition(&mut store, "tip-0", 0, |s| s.take_app_slot(
                &context(42),
                "device".into(),
                1
            ))
            .unwrap_err(),
            WriterStateError::Stale
        );
        assert_eq!(
            transition(&mut store, "tip-1", 0, |s| s.take_app_slot(
                &context(42),
                "device".into(),
                1
            ))
            .unwrap_err(),
            WriterStateError::Stale
        );
    }

    #[test]
    fn dispatch_actor_cannot_manage_or_replay_enrollment() {
        let state = enrolled();
        let bytes = enroll_bytes(
            "owner/controller",
            &state.channel,
            Some(state.revision),
            None,
        );
        assert_eq!(
            WriterState::enroll(
                Some(&state),
                &context(7),
                "owner/controller",
                "refs/heads/state",
                "refs/heads/control",
                &state.channel,
                "https://example.test/",
                42,
                &[],
                &proof(&bytes),
                &|_, _| Ok(()),
            )
            .unwrap_err(),
            WriterStateError::Unauthorized
        );
        assert!(matches!(
            WriterState::enroll(
                Some(&state),
                &context(42),
                "owner/controller",
                "refs/heads/state",
                "refs/heads/control",
                &state.channel,
                "https://example.test/",
                42,
                &[],
                &proof(&bytes),
                &|_, _| Ok(()),
            ),
            Err(WriterStateError::Invalid(
                "enrollment requires paused state at the exported head"
            ))
        ));
        let mut state = state;
        assert_eq!(
            state.pause(&context(7)),
            Err(WriterStateError::Unauthorized)
        );
        state.pause(&context(42)).unwrap();
        assert_eq!(
            state.take_app_slot(&context(7), "device".into(), 1),
            Err(WriterStateError::Unauthorized)
        );
        state
            .take_app_slot(&context(42), "device".into(), 1)
            .unwrap();
        let bytes = return_bytes("owner/controller", &state.channel, "device", 1, None, None);
        assert_eq!(
            state.return_app_slot(&context(7), &[], &proof(&bytes)),
            Err(WriterStateError::Unauthorized)
        );
        assert!(
            state
                .return_app_slot(&context(42), &[], &proof(b"replay"))
                .is_err()
        );
    }

    #[test]
    fn reservation_and_signature_resume_only_exact_bytes() {
        let seed = [9u8; 32];
        let pair = Ed25519KeyPair::from_seed_unchecked(&seed).unwrap();
        let channel =
            crate::PublicKey::from_bytes(pair.public_key().as_ref().try_into().unwrap()).unwrap();
        let mut state = enrolled();
        state.channel = channel.to_string();
        let reservation = PendingRelease {
            request_id: "request".into(),
            source_repo: "owner/source".into(),
            source_commit: "a".repeat(40),
            mod_path: "mod".into(),
            artifact_id: "17".into(),
            run_id: 18,
            run_attempt: 1,
            artifact_digest: format!("sha256:{}", "a".repeat(64)),
            package_digest: "b".repeat(64),
            body_hex: "010203".into(),
            seq: 0,
            prev: None,
            time: 12,
            site: "https://example.test/".into(),
            signed_entry_hex: None,
        };
        state.reserve(reservation.clone(), &|_| Ok(())).unwrap();
        let after_reservation = state.clone();
        let signed =
            watane_log::encode_reserved_release(&seed, channel, None, 0, None, 12, &[1, 2, 3])
                .unwrap();
        let signed_hex = encode_hex(&signed);
        state.record_signature(signed_hex.clone()).unwrap();
        let after_signature = state.clone();
        assert_eq!(after_reservation.pending.as_ref().unwrap(), &reservation);
        assert_eq!(state.record_signature(signed_hex.clone()), Ok(()));
        state.record_signature("00".into()).unwrap_err();
        let other_signed =
            watane_log::encode_reserved_release(&seed, channel, None, 0, None, 13, &[1, 2, 3])
                .unwrap();
        state
            .record_signature(encode_hex(&other_signed))
            .unwrap_err();
        let other_entry = crate::Entry::decode(&other_signed).unwrap();
        state.commit_release(&other_entry).unwrap_err();
        let entry = crate::Entry::decode(&signed).unwrap();
        state.commit_release(&entry).unwrap();
        assert!(state.pending.is_none());
        assert!(
            after_signature
                .pending
                .as_ref()
                .unwrap()
                .signed_entry_hex
                .is_some()
        );
        state.commit_release(&entry).unwrap_err();
    }

    #[test]
    fn initial_enrollment_cas_and_revision_replay() {
        struct EmptyRef {
            tip: String,
            state: Option<WriterState>,
        }
        impl StateRef for EmptyRef {
            fn read(&self) -> Result<(String, Option<WriterState>), WriterStateError> {
                Ok((self.tip.clone(), self.state.clone()))
            }
            fn compare_and_swap(
                &mut self,
                expected_tip: &str,
                next: &WriterState,
            ) -> Result<String, WriterStateError> {
                if self.tip != expected_tip {
                    return Err(WriterStateError::Stale);
                }
                self.tip = "enrolled-tip".into();
                self.state = Some(next.clone());
                Ok(self.tip.clone())
            }
        }
        let state = enrolled();
        let bytes = enroll_bytes("owner/controller", &state.channel, None, None);
        let proof = proof(&bytes);
        let mut store = EmptyRef {
            tip: "empty-tip".into(),
            state: None,
        };
        assert_eq!(
            transition_enroll(
                &mut store,
                "stale",
                None,
                &context(42),
                "owner/controller",
                "refs/heads/state",
                "refs/heads/control",
                &state.channel,
                "https://example.test/",
                42,
                &[],
                &proof,
                &|_, _| Ok(()),
            )
            .unwrap_err(),
            WriterStateError::Stale
        );
        let (_, enrolled) = transition_enroll(
            &mut store,
            "empty-tip",
            None,
            &context(42),
            "owner/controller",
            "refs/heads/state",
            "refs/heads/control",
            &state.channel,
            "https://example.test/",
            42,
            &[],
            &proof,
            &|_, _| Ok(()),
        )
        .unwrap();
        assert_eq!(enrolled.revision, 0);
        assert_eq!(
            transition_enroll(
                &mut store,
                "enrolled-tip",
                None,
                &context(42),
                "owner/controller",
                "refs/heads/state",
                "refs/heads/control",
                &state.channel,
                "https://example.test/",
                42,
                &[],
                &proof,
                &|_, _| Ok(()),
            )
            .unwrap_err(),
            WriterStateError::Stale
        );
    }

    #[test]
    fn enrollment_refuses_unverified_site_prefix() {
        let state = enrolled();
        let bytes = enroll_bytes("owner/controller", &state.channel, None, None);
        let result = WriterState::enroll(
            None,
            &context(42),
            "owner/controller",
            "refs/heads/state",
            "refs/heads/control",
            &state.channel,
            "https://example.test/",
            42,
            &[],
            &proof(&bytes),
            &|_, _| Err(WriterStateError::Invalid("site head differs")),
        );
        assert_eq!(
            result.unwrap_err(),
            WriterStateError::Invalid("site head differs")
        );
    }

    #[test]
    fn handoff_enroll_wire_golden_vector() {
        let payload = enroll_bytes("me/controller", "abc", None, None);
        assert_eq!(
            encode_hex(&payload),
            "776174616e652f6368616e6e656c2d68616e646f66662f310000000006656e726f6c6c0000000d6d652f636f6e74726f6c6c6572000000036162630000"
        );
        let public: [u8; 32] =
            decode_hex("ea4a6c63e29c520abef5507b132ec5f9954776aebebe7b92421eea691446d22c")
                .unwrap()
                .try_into()
                .unwrap();
        let signature: [u8;64] = decode_hex("60b49513620f53ef8fa56727fc79c11f9cd1214fdb6d4cda6f0723ffc30f90ffd24b27d9f70d76df5145caae6783c2f94734db0a36b34cafa8f58587e2d5ae08").unwrap().try_into().unwrap();
        assert!(verify_handoff(
            &HandoffProof {
                public_key: public,
                signature
            },
            &payload
        ));
    }

    #[test]
    fn protected_state_json_golden_order_and_nulls() {
        let state = enrolled();
        let bytes = serde_json::to_vec(&state).unwrap();
        let expected = r#"{"version":1,"controller_repo":"owner/controller","state_ref":"refs/heads/state","control_ref":"refs/heads/control","channel":"9wm1eqn4wddis385xdgsym7b5ge9549zpcjhmdszymicopxj6acy","site":"https://example.test/","participant_actor_id":42,"handoff_key":"ea4a6c63e29c520abef5507b132ec5f9954776aebebe7b92421eea691446d22c","revision":0,"last_generation":0,"head":null,"mode":{"kind":"unattended"},"pending":null}"#;
        assert_eq!(std::str::from_utf8(&bytes).unwrap(), expected);
    }

    #[test]
    fn protected_state_validate_rejects_bad_record_shapes() {
        let valid = enrolled();
        valid.validate().unwrap();
        let mut bad = valid.clone();
        bad.version = 2;
        bad.validate().unwrap_err();
        let mut bad = valid.clone();
        bad.state_ref = bad.control_ref.clone();
        bad.validate().unwrap_err();
        let mut bad = valid.clone();
        bad.participant_actor_id = 0;
        bad.validate().unwrap_err();
        let mut bad = valid.clone();
        bad.site = "http://example.test/".into();
        bad.validate().unwrap_err();
        let mut bad = valid.clone();
        bad.handoff_key = "not-a-key".into();
        bad.validate().unwrap_err();
        let mut bad = valid.clone();
        bad.mode = WriterMode::App {
            holder: "device".into(),
            generation: 1,
            granted_head: None,
        };
        bad.validate().unwrap_err();
        let mut bad = valid.clone();
        bad.mode = WriterMode::App {
            holder: "device".into(),
            generation: 1,
            granted_head: Some(HeadRecord {
                seq: 0,
                id: "0".repeat(64),
            }),
        };
        bad.last_generation = 1;
        bad.validate().unwrap_err();
        let reservation = PendingRelease {
            request_id: "r".into(),
            source_repo: "me/mod".into(),
            source_commit: "a".repeat(40),
            mod_path: "mod".into(),
            artifact_id: "1".into(),
            run_id: 1,
            run_attempt: 1,
            artifact_digest: format!("sha256:{}", "0".repeat(64)),
            package_digest: "0".repeat(64),
            body_hex: "0102".into(),
            seq: 0,
            prev: None,
            time: 1,
            site: valid.site.clone(),
            signed_entry_hex: None,
        };
        let mut bad = valid.clone();
        bad.mode = WriterMode::Paused;
        bad.pending = Some(reservation.clone());
        bad.validate().unwrap_err();
        let mut bad = valid.clone();
        bad.mode = WriterMode::App {
            holder: "device".into(),
            generation: 1,
            granted_head: None,
        };
        bad.last_generation = 1;
        bad.pending = Some(reservation.clone());
        bad.validate().unwrap_err();
        let mut bad = valid;
        bad.pending = Some(PendingRelease {
            signed_entry_hex: Some("00".into()),
            ..reservation
        });
        bad.validate().unwrap_err();
    }

    #[test]
    fn control_ref_repo_and_retry_actor_must_match() {
        let state = enrolled();
        for context in [
            TrustedControlContext {
                controller_repo: "other/controller".into(),
                ..context(42)
            },
            TrustedControlContext {
                control_ref: "refs/heads/other".into(),
                ..context(42)
            },
            TrustedControlContext {
                triggering_actor_id: 7,
                ..context(42)
            },
            TrustedControlContext {
                initiating_actor_id: 7,
                ..context(42)
            },
        ] {
            assert_eq!(
                state.check_control(&context),
                Err(WriterStateError::Unauthorized)
            );
        }
    }

    #[test]
    fn return_requires_enrolled_handoff_key_and_signed_continuation() {
        let mut state = enrolled();
        state.pause(&context(42)).unwrap();
        state
            .take_app_slot(&context(42), "device".into(), 1)
            .unwrap();
        let seed = [9u8; 32];
        let channel: crate::PublicKey = state.channel.parse().unwrap();
        let bytes =
            watane_log::encode_reserved_release(&seed, channel, None, 0, None, 1, b"body").unwrap();
        let entry = crate::Entry::decode(&bytes).unwrap();
        let final_head = HeadRecord {
            seq: 0,
            id: entry.id().to_string(),
        };
        let payload = return_bytes(
            "owner/controller",
            &state.channel,
            "device",
            1,
            None,
            Some(&final_head),
        );
        let foreign = Ed25519KeyPair::from_seed_unchecked(&[8; 32]).unwrap();
        let foreign_proof = HandoffProof {
            public_key: foreign.public_key().as_ref().try_into().unwrap(),
            signature: foreign.sign(&payload).as_ref().try_into().unwrap(),
        };
        assert_eq!(
            state.return_app_slot(&context(42), std::slice::from_ref(&entry), &foreign_proof),
            Err(WriterStateError::Invalid("invalid app return attestation"))
        );
        let valid_proof = proof(&payload);
        assert_eq!(
            state.return_app_slot(&context(42), &[], &valid_proof),
            Err(WriterStateError::Invalid("invalid app return attestation"))
        );
        state
            .return_app_slot(&context(42), &[entry], &valid_proof)
            .unwrap();
        assert_eq!(state.head, Some(final_head));
    }

    #[test]
    fn reservation_refuses_failed_admission_without_pending_state() {
        let mut state = enrolled();
        let reservation = PendingRelease {
            request_id: "request".into(),
            source_repo: "owner/source".into(),
            source_commit: "a".repeat(40),
            mod_path: "mod".into(),
            artifact_id: "17".into(),
            run_id: 18,
            run_attempt: 1,
            artifact_digest: format!("sha256:{}", "a".repeat(64)),
            package_digest: "b".repeat(64),
            body_hex: "010203".into(),
            seq: 0,
            prev: None,
            time: 12,
            site: state.site.clone(),
            signed_entry_hex: None,
        };
        let before = state.clone();
        assert_eq!(
            state.reserve(
                PendingRelease {
                    seq: 1,
                    ..reservation.clone()
                },
                &|_| Ok(())
            ),
            Err(WriterStateError::Invalid(
                "reservation is not the exact next entry"
            ))
        );
        assert_eq!(
            state.reserve(
                PendingRelease {
                    prev: Some("0".repeat(64)),
                    ..reservation.clone()
                },
                &|_| Ok(())
            ),
            Err(WriterStateError::Invalid(
                "reservation is not the exact next entry"
            ))
        );
        assert_eq!(
            state.reserve(reservation, &|_| Err(WriterStateError::Invalid(
                "artifact rejected"
            ))),
            Err(WriterStateError::Invalid("artifact rejected"))
        );
        assert_eq!(state, before);
    }

    #[test]
    fn app_slot_excludes_concurrent_ci_reservation() {
        let mut state = enrolled();
        state.pause(&context(42)).unwrap();
        state
            .take_app_slot(&context(42), "device".into(), 1)
            .unwrap();
        let reservation = PendingRelease {
            request_id: "request".into(),
            source_repo: "owner/source".into(),
            source_commit: "a".repeat(40),
            mod_path: "mod".into(),
            artifact_id: "17".into(),
            run_id: 18,
            run_attempt: 1,
            artifact_digest: format!("sha256:{}", "a".repeat(64)),
            package_digest: "b".repeat(64),
            body_hex: "010203".into(),
            seq: 0,
            prev: None,
            time: 12,
            site: state.site.clone(),
            signed_entry_hex: None,
        };
        assert!(matches!(
            state.reserve(reservation, &|_| Ok(())),
            Err(WriterStateError::Invalid(
                "writer is not free for a release"
            ))
        ));
        assert!(state.pending.is_none());
    }
}
