//! Isolated release signer. All request data is compared with the protected
//! reservation before the participant seed is used.

use crate::{
    Dist, Entry, Link, Options, Outcome, Package, PublicKey, Release, WriterMode, WriterState, view,
};
use std::path::Path;
use watane_log::{Head, encode_reserved_release};
use zeroize::Zeroizing;

#[derive(Debug, thiserror::Error)]
pub enum SignError {
    #[error("release reservation is missing or writer is not unattended")]
    NoReservation,
    #[error("release reservation differs from verified channel state: {0}")]
    Reservation(&'static str),
    #[error("invalid package: {0}")]
    Package(String),
    #[error("invalid channel history: {0}")]
    History(&'static str),
    #[error("release provider preflight refused: {0}")]
    Preflight(String),
    #[error("release artifact provenance refused: {0}")]
    Provenance(String),
    #[error("release signing failed: {0}")]
    Log(#[from] watane_log::Error),
}

pub fn hex_bytes(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 15) as usize] as char);
    }
    out
}

/// Sign the exact pending release; a retry produces the same bytes. `history`
/// is independently verified here, including its chain and authoritative head.
pub fn sign_reserved_release(
    state: &WriterState,
    history: &[Entry],
    package_path: &Path,
    seed: impl FnOnce() -> Result<[u8; 32], SignError>,
    preflight: &impl ReleasePreflight,
    provenance: &impl ArtifactProvenance,
) -> Result<Vec<u8>, SignError> {
    state
        .validate()
        .map_err(|_| SignError::Reservation("invalid protected writer state"))?;
    if !matches!(state.mode, WriterMode::Unattended) {
        return Err(SignError::NoReservation);
    }
    let pending = state.pending.as_ref().ok_or(SignError::NoReservation)?;
    let channel: PublicKey = state
        .channel
        .parse()
        .map_err(|_| SignError::Reservation("publisher key"))?;
    for (index, entry) in history.iter().enumerate() {
        Entry::decode(entry.bytes()).map_err(|_| SignError::History("entry does not verify"))?;
        if entry.author() != channel
            || entry.seq() != index as u64
            || (index == 0 && entry.prev().is_some())
            || (index > 0 && entry.prev() != Some(history[index - 1].id()))
        {
            return Err(SignError::History("channel chain does not continue"));
        }
    }
    let head = match (&state.head, history.last()) {
        (None, None) => None,
        (Some(record), Some(entry))
            if record.seq == entry.seq() && record.id == entry.id().to_string() =>
        {
            Some(Head {
                seq: entry.seq(),
                id: entry.id(),
            })
        }
        _ => return Err(SignError::History("authoritative head differs")),
    };
    let expected_seq = head.map_or(0, |h| h.seq.saturating_add(1));
    if pending.seq != expected_seq || pending.prev != head.map(|h| h.id.to_string()) {
        return Err(SignError::Reservation("sequence or previous entry"));
    }
    provenance.verify(pending)?;
    let metadata =
        std::fs::symlink_metadata(package_path).map_err(|e| SignError::Package(e.to_string()))?;
    if metadata.file_type().is_symlink()
        || !metadata.is_file()
        || metadata.len() > watane_pkg::MAX_PACKAGE_BYTES
    {
        return Err(SignError::Package(
            "package is not a bounded regular file".into(),
        ));
    }
    let bytes = std::fs::read(package_path).map_err(|e| SignError::Package(e.to_string()))?;
    let package = Package::from_bytes(bytes).map_err(|e| SignError::Package(e.to_string()))?;
    if pending.package_digest != package.id().to_string() {
        return Err(SignError::Reservation("package digest"));
    }
    let temp = tempfile::tempdir().map_err(|e| SignError::Package(e.to_string()))?;
    let m = package
        .unpack(&temp.path().join("mod"))
        .map_err(|e| SignError::Package(e.to_string()))?;
    let release = Release::new(&m, &package).map_err(|e| SignError::Package(e.to_string()))?;
    let body = release.encode();
    if pending.body_hex != hex_bytes(&body) {
        return Err(SignError::Reservation("canonical release body"));
    }
    for entry in history.iter().filter(|e| e.kind() == "release") {
        let old = Release::decode(entry.body())
            .map_err(|_| SignError::History("invalid prior release"))?;
        if old.slug == release.slug && old.version == release.version {
            return Err(SignError::Reservation("version already released"));
        }
    }
    preflight.verify(&release, history)?;
    let seed = Zeroizing::new(seed()?);
    let signed = encode_reserved_release(
        &seed,
        channel,
        head,
        pending.seq,
        head.map(|h| h.id),
        pending.time,
        &body,
    )?;
    if pending
        .signed_entry_hex
        .as_ref()
        .is_some_and(|old| old != &hex_bytes(&signed))
    {
        return Err(SignError::Reservation("previous signature differs"));
    }
    Ok(signed)
}

/// The trusted signing job supplies a verifier for exact live provider releases
/// and the own channel's live listings. There is deliberately no permissive default.
pub trait ReleasePreflight {
    fn verify(&self, release: &Release, own_history: &[Entry]) -> Result<(), SignError>;
}

/// Verify that the immutable artifact came from the admitted source and exact
/// workflow run/attempt. The trusted controller supplies this implementation.
pub trait ArtifactProvenance {
    fn verify(&self, reservation: &crate::PendingRelease) -> Result<(), SignError>;
}

/// Verify that the configured site serves a signed prefix of the protected
/// history. A fresh keyless store prevents a cached head masking a bad site.
pub fn check_site_prefix(state: &WriterState, history: &[Entry]) -> Result<(), SignError> {
    let key: PublicKey = state
        .channel
        .parse()
        .map_err(|_| SignError::History("bad publisher key"))?;
    if state
        .pending
        .as_ref()
        .is_some_and(|pending| pending.site != state.site)
    {
        return Err(SignError::Reservation("site destination changed"));
    }
    let link =
        Link::new(key, &state.site, None).map_err(|e| SignError::Preflight(e.to_string()))?;
    let home = tempfile::tempdir().map_err(|e| SignError::Preflight(e.to_string()))?;
    let dist = Dist::open_keyless(
        home.path(),
        Options {
            max_listed_entries: 10_000,
            ..Options::default()
        },
    )
    .map_err(|e| SignError::Preflight(e.to_string()))?;
    #[cfg(test)]
    dist.test_local_ok
        .lock()
        .unwrap()
        .push(link.base().to_owned());
    let report = match dist.read_channel_entries(key, link.base(), true) {
        Ok(report) => report,
        Err(crate::DistError::NotFound { url })
            if empty_genesis_site(state, history, &url, link.base()) =>
        {
            return Ok(());
        }
        Err(error) => return Err(SignError::Preflight(error.to_string())),
    };
    let site_head = match report.outcome {
        Outcome::Current { head } => head,
        Outcome::Behind { .. } | Outcome::Compromised { .. } => {
            return Err(SignError::Preflight(
                "site head conflicts with protected history".into(),
            ));
        }
        Outcome::Failed { cause } => return Err(SignError::Preflight(cause.to_string())),
    };
    if site_head >= history.len() as u64 {
        return Err(SignError::Preflight(
            "site advanced beyond protected history".into(),
        ));
    }
    let site_entries = dist
        .log
        .entries(&key, 0, history.len())
        .map_err(|e| SignError::Preflight(e.to_string()))?;
    if site_entries.len() != (site_head + 1) as usize
        || site_entries
            .iter()
            .zip(history)
            .any(|(served, trusted)| served.bytes() != trusted.bytes())
    {
        return Err(SignError::Preflight(
            "site is not a protected history prefix".into(),
        ));
    }
    Ok(())
}

fn empty_genesis_site(
    state: &WriterState,
    history: &[Entry],
    missing_url: &str,
    base: &str,
) -> bool {
    history.is_empty() && state.head.is_none() && missing_url == crate::http::file_url(base, "head")
}

/// Live own-channel links as established by the verified signed history.
pub fn live_listings_for_signing(history: &[Entry]) -> Result<Vec<Link>, SignError> {
    let first = history
        .first()
        .ok_or(SignError::History("no own channel for foreign providers"))?;
    let channel = first.author();
    if history.iter().any(|entry| entry.author() != channel) {
        return Err(SignError::History("mixed channel authors"));
    }
    let view = view::derive(channel, history);
    Ok(view
        .listings
        .into_iter()
        .filter(|listing| listing.unlisted.is_none())
        .map(|listing| listing.listing.link)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PendingRelease;
    struct Approved;
    impl ReleasePreflight for Approved {
        fn verify(&self, _: &Release, _: &[Entry]) -> Result<(), SignError> {
            Ok(())
        }
    }
    impl ArtifactProvenance for Approved {
        fn verify(&self, _: &PendingRelease) -> Result<(), SignError> {
            Ok(())
        }
    }
    struct RejectProvenance;
    impl ArtifactProvenance for RejectProvenance {
        fn verify(&self, _: &PendingRelease) -> Result<(), SignError> {
            Err(SignError::Provenance("rejected".into()))
        }
    }
    #[test]
    fn signed_release_retries_exactly_and_rejects_changed_package() {
        // RFC 8032 test vector 1.
        const SEED: [u8; 32] = [
            0x9d, 0x61, 0xb1, 0x9d, 0xef, 0xfd, 0x5a, 0x60, 0xba, 0x84, 0x4a, 0xf4, 0x92, 0xec,
            0x2c, 0xc4, 0x44, 0x49, 0xc5, 0x69, 0x7b, 0x32, 0x69, 0x19, 0x70, 0x3b, 0xac, 0x03,
            0x1c, 0xae, 0x7f, 0x60,
        ];
        let channel = PublicKey::from_bytes(&[
            0xd7, 0x5a, 0x98, 0x01, 0x82, 0xb1, 0x0a, 0xb7, 0xd5, 0x4b, 0xfe, 0xd3, 0xc9, 0x64,
            0x07, 0x3a, 0x0e, 0xe1, 0x72, 0xf3, 0xda, 0xa6, 0x23, 0x25, 0xaf, 0x02, 0x1a, 0x68,
            0xf7, 0x07, 0x51, 0x1a,
        ])
        .unwrap();
        let package = watane_pkg::pack(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/reading-list"),
            false,
        )
        .unwrap();
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("package.watane");
        std::fs::write(&path, package.as_bytes()).unwrap();
        let m = package.unpack(&temp.path().join("mod")).unwrap();
        let release = Release::new(&m, &package).unwrap();
        let mut state = WriterState {
            version: 1,
            controller_repo: "owner/controller".into(),
            state_ref: "refs/heads/state".into(),
            control_ref: "refs/heads/control".into(),
            site: "https://example.test/".into(),
            channel: channel.to_string(),
            participant_actor_id: 1,
            handoff_key: "0".repeat(64),
            revision: 1,
            last_generation: 0,
            head: None,
            mode: WriterMode::Unattended,
            pending: Some(PendingRelease {
                request_id: "r".into(),
                source_repo: "o/s".into(),
                source_commit: "a".repeat(40),
                mod_path: "mod".into(),
                run_id: 1,
                run_attempt: 1,
                artifact_id: "1".into(),
                artifact_digest: format!("sha256:{}", "0".repeat(64)),
                package_digest: package.id().to_string(),
                body_hex: hex_bytes(&release.encode()),
                seq: 0,
                prev: None,
                time: 123,
                site: "https://example.test/".into(),
                signed_entry_hex: None,
            }),
        };
        let signed =
            sign_reserved_release(&state, &[], &path, || Ok(SEED), &Approved, &Approved).unwrap();
        assert!(matches!(
            sign_reserved_release(
                &state,
                &[],
                &path,
                || panic!("seed loaded before provenance"),
                &Approved,
                &RejectProvenance
            ),
            Err(SignError::Provenance(_))
        ));
        assert_eq!(
            signed,
            sign_reserved_release(&state, &[], &path, || Ok(SEED), &Approved, &Approved).unwrap()
        );
        assert_eq!(Entry::decode(&signed).unwrap().kind(), "release");
        state.pending.as_mut().unwrap().package_digest = "0".repeat(64);
        assert!(matches!(
            sign_reserved_release(&state, &[], &path, || Ok(SEED), &Approved, &Approved),
            Err(SignError::Reservation("package digest"))
        ));
        state.pending.as_mut().unwrap().package_digest = package.id().to_string();
        let genesis = Entry::decode(&signed).unwrap();
        let other_seed = [7u8; 32];
        let refused = |state: &WriterState, history: &[Entry], want: &str| {
            let err =
                sign_reserved_release(state, history, &path, || Ok(SEED), &Approved, &Approved)
                    .unwrap_err();
            assert!(err.to_string().contains(want), "{err} !~ {want}");
        };
        let mut next = state.clone();
        next.head = Some(crate::HeadRecord {
            seq: 0,
            id: genesis.id().to_string(),
        });
        let p = next.pending.as_mut().unwrap();
        p.seq = 1;
        p.prev = Some(genesis.id().to_string());
        refused(
            &next,
            std::slice::from_ref(&genesis),
            "version already released",
        );
        let mut wrong_head = next.clone();
        wrong_head.head.as_mut().unwrap().id = crate::EntryId::from_bytes([1; 32]).to_string();
        wrong_head.pending.as_mut().unwrap().prev =
            Some(crate::EntryId::from_bytes([1; 32]).to_string());
        refused(
            &wrong_head,
            std::slice::from_ref(&genesis),
            "authoritative head differs",
        );
        let foreign_key = PublicKey::from_bytes(
            &ring::signature::KeyPair::public_key(
                &ring::signature::Ed25519KeyPair::from_seed_unchecked(&other_seed).unwrap(),
            )
            .as_ref()
            .try_into()
            .unwrap(),
        )
        .unwrap();
        let foreign = Entry::decode(
            &encode_reserved_release(&other_seed, foreign_key, None, 0, None, 1, b"x").unwrap(),
        )
        .unwrap();
        let mut foreign_head = next.clone();
        foreign_head.head.as_mut().unwrap().id = foreign.id().to_string();
        foreign_head.pending.as_mut().unwrap().prev = Some(foreign.id().to_string());
        refused(
            &foreign_head,
            std::slice::from_ref(&foreign),
            "channel chain does not continue",
        );
        let mut resigned = state.clone();
        resigned.pending.as_mut().unwrap().signed_entry_hex = Some(hex_bytes(&signed));
        assert_eq!(
            sign_reserved_release(&resigned, &[], &path, || Ok(SEED), &Approved, &Approved)
                .unwrap(),
            signed
        );
        let mut wrong_seed = state.clone();
        wrong_seed.pending.as_mut().unwrap().signed_entry_hex = None;
        sign_reserved_release(
            &wrong_seed,
            &[],
            &path,
            || Ok(other_seed),
            &Approved,
            &Approved,
        )
        .unwrap_err();
        state.pending.as_mut().unwrap().package_digest = "0".repeat(64);
        assert!(empty_genesis_site(
            &state,
            &[],
            "https://example.test/head",
            "https://example.test/"
        ));
        assert!(!empty_genesis_site(
            &state,
            &[],
            "https://example.test/entries/0",
            "https://example.test/"
        ));
    }
    #[test]
    fn empty_genesis_site_404_head_is_allowed() {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let base = format!("http://{}/", server.server_addr());
        let worker = std::thread::spawn(move || {
            let request = server
                .recv_timeout(std::time::Duration::from_secs(3))
                .unwrap()
                .unwrap();
            assert_eq!(request.url(), "/head");
            request.respond(tiny_http::Response::empty(404)).unwrap();
        });
        let state = WriterState {
            version: 1,
            controller_repo: "owner/controller".into(),
            state_ref: "refs/heads/state".into(),
            control_ref: "refs/heads/control".into(),
            channel: PublicKey::from_bytes(&[
                0xd7, 0x5a, 0x98, 0x01, 0x82, 0xb1, 0x0a, 0xb7, 0xd5, 0x4b, 0xfe, 0xd3, 0xc9, 0x64,
                0x07, 0x3a, 0x0e, 0xe1, 0x72, 0xf3, 0xda, 0xa6, 0x23, 0x25, 0xaf, 0x02, 0x1a, 0x68,
                0xf7, 0x07, 0x51, 0x1a,
            ])
            .unwrap()
            .to_string(),
            site: base,
            participant_actor_id: 1,
            handoff_key: "0".repeat(64),
            revision: 1,
            last_generation: 0,
            head: None,
            mode: WriterMode::Unattended,
            pending: None,
        };
        check_site_prefix(&state, &[]).unwrap();
        worker.join().unwrap();
    }
}
