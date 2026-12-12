use crate::support;
use std::sync::Arc;
use support::{RecordingConfirm, SignRequestExt};
use watane_dist::*;

#[test]
fn s428_enrolled_app_still_asks_for_release_listing_and_withdrawal() {
    let home = tempfile::tempdir().unwrap();
    let confirmations = Arc::new(RecordingConfirm::new([
        Decision::Approve,
        Decision::Refuse,
        Decision::Refuse,
    ]));
    let dist = Dist::open(
        home.path(),
        Arc::clone(&confirmations) as Arc<dyn Confirm>,
        Options::default(),
    )
    .unwrap();
    dist.fence_app_publication().unwrap();
    dist.set_app_slot_verifier(Arc::new(|_| Ok(true)));
    dist.grant_app_slot(AppSlot {
        controller_repo: "owner/controller".into(),
        state_ref: "refs/heads/state".into(),
        holder: "device".into(),
        generation: 1,
        granted_head: None,
    })
    .unwrap();
    let published = dist.publish(support::fixture("1.0.0", false)).unwrap();

    let foreign_home = tempfile::tempdir().unwrap();
    let foreign = Dist::open(
        foreign_home.path(),
        Arc::new(RecordingConfirm::new([Decision::Approve])),
        Options::default(),
    )
    .unwrap();
    let foreign_release = foreign.publish(support::fixture("1.0.0", false)).unwrap();
    let foreign_key = foreign.identity().unwrap();
    dist.ingest(&foreign_key, vec![foreign_release.entry], Reason::Asked);
    let slug: Slug = "reading-list".parse().unwrap();
    let link = Link::new(foreign_key, "https://foreign.example/", Some(&slug)).unwrap();
    assert!(matches!(dist.list(&link, "good"), Err(DistError::Refused)));
    assert!(matches!(
        dist.withdraw(&published.info.reference, "bad"),
        Err(DistError::Refused)
    ));
    assert_eq!(dist.own().unwrap().head, Some(0));
    let requests = confirmations.requests.lock().unwrap();
    assert_eq!(requests.len(), 3);
    assert!(matches!(
        &requests[0],
        SignRequest::Statement {
            statement: Statement::Release { .. },
            ..
        }
    ));
    assert!(matches!(
        &requests[1],
        SignRequest::Statement {
            statement: Statement::List(_),
            ..
        }
    ));
    assert!(matches!(
        &requests[2],
        SignRequest::Statement {
            statement: Statement::Withdraw { .. },
            ..
        }
    ));
}
#[test]
fn ac6_own_refuse_set_name_dist_f_6() {
    // DIST-F-6 (part): checks no signed statement, not that no site file changed.
    let home = tempfile::tempdir().unwrap();
    let c = Arc::new(RecordingConfirm::new([Decision::Refuse]));
    let dist = Dist::open(
        home.path(),
        Arc::<RecordingConfirm>::clone(&c),
        Options::default(),
    )
    .unwrap();
    let key = dist.identity().unwrap();
    assert!(matches!(dist.set_name("Alice"), Err(DistError::Refused)));
    assert_eq!(c.requests.lock().unwrap().len(), 1);
    drop(dist);
    let log = watane_log::Log::open(&home.path().join("log")).unwrap();
    assert_eq!(log.head(&key).unwrap(), None);
}

#[test]
fn ac7_own_request_set_name_dist_f_5_dist_f_7_dist_f_8() {
    // DIST-F-5 (part): checks approval of a profile, not every statement kind.
    // DIST-F-7 (part): checks profile kind, channel and name, not release size/source or list, include, unlist and withdraw requests.
    let home = tempfile::tempdir().unwrap();
    let c = Arc::new(RecordingConfirm::new([Decision::Approve]));
    let dist = Dist::open(
        home.path(),
        Arc::<RecordingConfirm>::clone(&c),
        Options::default(),
    )
    .unwrap();
    let key = dist.identity().unwrap();
    let entry = dist.set_name("Alice").unwrap();
    let expected = vec![0x81, 0x65, 0x41, 0x6c, 0x69, 0x63, 0x65];
    assert_eq!(entry.body(), expected);
    assert_eq!(
        c.requests.lock().unwrap().as_slice(),
        &[SignRequest::Statement {
            channel: key,
            fingerprint: key.to_string()[..10].into(),
            statement: Statement::Profile(Profile {
                name: "Alice".into()
            })
        }]
    );
    assert_eq!(dist.own().unwrap().name.as_deref(), Some("Alice"));
    assert_eq!(dist.channel(&key).unwrap().head, Some(0));
    drop(dist);
    let log = watane_log::Log::open(&home.path().join("log")).unwrap();
    let stored = log.entries(&key, 0, 10).unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0].body(), expected);
}

#[test]
fn ac8_own_bad_name_before_confirm_dist_f_9() {
    let home = tempfile::tempdir().unwrap();
    let c = Arc::new(RecordingConfirm::new([Decision::Approve]));
    let dist = Dist::open(
        home.path(),
        Arc::<RecordingConfirm>::clone(&c),
        Options::default(),
    )
    .unwrap();
    // DIST-F-9: an empty, too long or control or direction character name is refused
    // before the app is asked.
    for name in ["", &"x".repeat(65), "Al\nice", "Al\u{202e}ice"] {
        assert!(
            matches!(dist.set_name(name), Err(DistError::BadName { .. })),
            "{name:?}"
        );
    }
    assert!(c.requests.lock().unwrap().is_empty());
    assert_eq!(dist.own().unwrap().head, None);
    // DIST-F-9: the same for a withdrawal reason (limit 280).
    let published = dist.publish(support::fixture("1.0.0", false)).unwrap();
    assert_eq!(c.requests.lock().unwrap().len(), 1);
    for reason in ["", &"x".repeat(281), "bu\u{7}g", "bu\u{202e}g"] {
        assert!(
            matches!(
                dist.withdraw(&published.info.reference, reason),
                Err(DistError::BadReason { .. })
            ),
            "{reason:?}"
        );
    }
    assert_eq!(c.requests.lock().unwrap().len(), 1);
    assert_eq!(dist.own().unwrap().head, Some(0));
}
#[test]
fn ac9_corrupt_chain_refused_before_confirm() {
    let home = tempfile::tempdir().unwrap();
    let c = Arc::new(RecordingConfirm::new([Decision::Approve]));
    let dist = Dist::open(home.path(), c, Options::default()).unwrap();
    let entry = dist.set_name("Alice").unwrap();
    drop(dist);
    let db = rusqlite::Connection::open(home.path().join("log/channels.db")).unwrap();
    db.execute_batch("DROP TRIGGER entries_no_update").unwrap();
    let mut bytes = entry.bytes().to_vec();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    db.execute("UPDATE entries SET raw=?", [bytes]).unwrap();
    drop(db);
    let c = Arc::new(RecordingConfirm::new([]));
    let dist = Dist::open(
        home.path(),
        Arc::<RecordingConfirm>::clone(&c),
        Options::default(),
    )
    .unwrap();
    assert!(matches!(
        dist.set_name("Bob"),
        Err(DistError::Log(watane_log::Error::CorruptStore { .. }))
    ));
    assert!(c.requests.lock().unwrap().is_empty());
}

#[test]
fn ac10_own_refuse_unknown_withdraw_dist_f_16() {
    let home = tempfile::tempdir().unwrap();
    let c = Arc::new(RecordingConfirm::new([Decision::Approve; 2]));
    let dist = Dist::open(
        home.path(),
        Arc::<RecordingConfirm>::clone(&c),
        Options::default(),
    )
    .unwrap();
    let reference = ReleaseRef {
        publisher: PublisherKey::from_bytes(*dist.identity().unwrap().as_bytes()),
        slug: "reading-list".parse().unwrap(),
        version: "1.0.0".parse().unwrap(),
    };
    assert!(
        matches!(dist.withdraw(&reference,"bug"),Err(DistError::NotOwnRelease { release }) if release == reference)
    );
    let foreign = ReleaseRef {
        publisher: PublisherKey::from_bytes([0x11; 32]),
        ..reference
    };
    assert!(
        matches!(dist.withdraw(&foreign,"bug"),Err(DistError::NotOwnRelease { release }) if release == foreign)
    );
    assert!(c.requests.lock().unwrap().is_empty());
    // DIST-F-16: a release already withdrawn is refused, with no new statement.
    let published = dist.publish(support::fixture("1.0.0", false)).unwrap();
    dist.withdraw(&published.info.reference, "bug").unwrap();
    assert_eq!(c.requests.lock().unwrap().len(), 2);
    assert!(matches!(
        dist.withdraw(&published.info.reference, "again"),
        Err(DistError::AlreadyWithdrawn { release, seq: 1 }) if release == published.info.reference
    ));
    assert_eq!(c.requests.lock().unwrap().len(), 2);
    assert_eq!(dist.own().unwrap().head, Some(1));
}
#[test]
fn ac11_error_text_escapes_controls() {
    let e = DistError::BadUrl {
        url: "https://example.org/\u{1b}".into(),
        cause: "invalid URL",
    };
    let text = e.to_string();
    assert!(text.contains("\\u{1b}"));
    assert!(!text.contains('\u{1b}'));
}

#[test]
fn ac1_own_refuse_publish_dist_f_6() {
    let home = tempfile::tempdir().unwrap();
    let c = Arc::new(RecordingConfirm::new([Decision::Refuse]));
    let dist = Dist::open(
        home.path(),
        Arc::<RecordingConfirm>::clone(&c),
        Options::default(),
    )
    .unwrap();
    let bytes = support::fixture("1.0.0", false);
    let id = blake3::hash(&bytes).to_hex().to_string();
    let key = dist.identity().unwrap();
    assert!(matches!(dist.publish(bytes), Err(DistError::Refused)));
    assert_eq!(c.requests.lock().unwrap().len(), 1);
    assert_eq!(std::fs::read_dir(dist.site_dir()).unwrap().count(), 0);
    assert!(!home.path().join("dist/packages").join(id).exists());
    drop(dist);
    assert_eq!(
        watane_log::Log::open(&home.path().join("log"))
            .unwrap()
            .head(&key)
            .unwrap(),
        None
    );
}
#[test]
fn ac2_own_request_publish_dist_f_5_dist_f_7_dist_f_11() {
    // DIST-F-5 (part): checks that the signed release body equals the release of the
    // approved request; a profile is checked by ac7_own_request_set_name_dist_f_5_*, a
    // withdraw by ac12_own_withdraw_*, list, include and unlist by index.rs
    // ac4_own_listing_refuse_and_requests_dist_f_5_dist_f_7_dist_f_46.
    // DIST-F-7 (part): checks the release request's kind, channel, size and source; the
    // requests of the other kinds are checked by the same three tests.
    for source in [false, true] {
        let home = tempfile::tempdir().unwrap();
        let c = Arc::new(RecordingConfirm::new([Decision::Approve]));
        let dist = Dist::open(
            home.path(),
            Arc::<RecordingConfirm>::clone(&c),
            Options::default(),
        )
        .unwrap();
        let bytes = support::fixture("1.2.3", source);
        let size = bytes.len() as u64;
        let id = blake3::hash(&bytes).to_hex().to_string();
        let published = dist.publish(bytes).unwrap();
        let release = Release::decode(published.entry.body()).unwrap();
        assert_eq!(release.size, size);
        assert_eq!(release.source, source);
        assert_eq!(release.package.to_string(), id);
        assert_eq!(release.name, "Reading list");
        assert_eq!(release.version.to_string(), "1.2.3");
        assert_eq!(release.slug.to_string(), "reading-list");
        let requests = c.requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].channel(), dist.identity().unwrap());
        let statement = requests[0].statement();
        let Statement::Release {
            reference,
            release: recorded,
        } = &statement
        else {
            panic!()
        };
        assert_eq!(recorded, &release);
        assert_eq!(
            reference.publisher.as_bytes(),
            dist.identity().unwrap().as_bytes()
        );
        assert_eq!(reference.slug.to_string(), "reading-list");
        assert_eq!(reference.version.to_string(), "1.2.3");
        drop(dist);
        let log = watane_log::Log::open(&home.path().join("log")).unwrap();
        assert_eq!(
            log.entries(&requests[0].channel(), 0, 10).unwrap()[0].body(),
            published.entry.body()
        );
    }
}
#[test]
fn ac3_own_request_version_exists_before_confirm_dist_f_12() {
    let home = tempfile::tempdir().unwrap();
    let c = Arc::new(RecordingConfirm::new([Decision::Approve; 2]));
    let dist = Dist::open(
        home.path(),
        Arc::<RecordingConfirm>::clone(&c),
        Options::default(),
    )
    .unwrap();
    let first = dist.publish(support::fixture("1.0.0", false)).unwrap();
    assert!(matches!(
        dist.publish(support::fixture("1.0.0", true)),
        Err(DistError::VersionExists { seq: 0, .. })
    ));
    assert_eq!(c.requests.lock().unwrap().len(), 1);
    // DIST-F-12: also when the release is withdrawn.
    dist.withdraw(&first.info.reference, "bug").unwrap();
    assert_eq!(c.requests.lock().unwrap().len(), 2);
    assert!(matches!(
        dist.publish(support::fixture("1.0.0", false)),
        Err(DistError::VersionExists { seq: 0, .. })
    ));
    assert_eq!(c.requests.lock().unwrap().len(), 2);
    assert_eq!(dist.own().unwrap().head, Some(1));
}
#[test]
fn ac4_own_request_unreleased_provider_before_confirm_dist_f_13() {
    let home = tempfile::tempdir().unwrap();
    let c = Arc::new(RecordingConfirm::new([]));
    let dist = Dist::open(
        home.path(),
        Arc::<RecordingConfirm>::clone(&c),
        Options::default(),
    )
    .unwrap();
    let tmp = tempfile::tempdir().unwrap();
    support::copy_fixture("recommendations", tmp.path());
    let bytes = watane_pkg::pack(tmp.path(), false).unwrap().into_bytes();
    assert!(
        matches!(dist.publish(bytes), Err(DistError::UnreleasedProvider { provider }) if provider.to_string()=="reading-list")
    );
    assert!(c.requests.lock().unwrap().is_empty());
}
#[test]
fn ac5_own_request_package_too_large_before_parsing_dist_f_14() {
    let home = tempfile::tempdir().unwrap();
    let c = Arc::new(RecordingConfirm::new([]));
    let dist = Dist::open(
        home.path(),
        Arc::<RecordingConfirm>::clone(&c),
        Options {
            max_package: 3,
            ..Options::default()
        },
    )
    .unwrap();
    assert!(matches!(
        dist.publish(vec![0; 4]),
        Err(DistError::PackageTooLarge { size: 4, max: 3 })
    ));
    assert!(c.requests.lock().unwrap().is_empty());
    // DIST-F-14: with the default options, a package one byte over 64 MiB is refused too.
    let home = tempfile::tempdir().unwrap();
    let c = Arc::new(RecordingConfirm::new([]));
    let dist = Dist::open(
        home.path(),
        Arc::<RecordingConfirm>::clone(&c),
        Options::default(),
    )
    .unwrap();
    let max = 64 * 1024 * 1024;
    assert!(matches!(
        dist.publish(vec![0; max as usize + 1]),
        Err(DistError::PackageTooLarge { size, max: limit }) if size == max + 1 && limit == max
    ));
    assert!(c.requests.lock().unwrap().is_empty());
}

#[test]
fn ac12_own_withdraw_request_and_statement_dist_f_5_dist_f_7_dist_f_15() {
    let home = tempfile::tempdir().unwrap();
    let c = Arc::new(RecordingConfirm::new([Decision::Approve; 2]));
    let dist = Dist::open(
        home.path(),
        Arc::<RecordingConfirm>::clone(&c),
        Options::default(),
    )
    .unwrap();
    let key = dist.identity().unwrap();
    let published = dist.publish(support::fixture("1.0.0", false)).unwrap();
    let entry = dist
        .withdraw(&published.info.reference, "found a bug")
        .unwrap();
    // DIST-F-15: the appended statement is a withdraw of that release with that reason.
    assert_eq!(entry.kind(), "withdraw");
    assert_eq!(entry.seq(), 1);
    let view = dist.own().unwrap();
    let withdrawn = view.releases[0].withdrawn.as_ref().unwrap();
    assert_eq!(
        (withdrawn.seq, withdrawn.reason.as_str()),
        (1, "found a bug")
    );
    drop(dist);
    let log = watane_log::Log::open(&home.path().join("log")).unwrap();
    assert_eq!(log.entries(&key, 1, 1).unwrap()[0].bytes(), entry.bytes());
    // DIST-F-5 and DIST-F-7 (part): withdraw only; the approved request is that statement, with the
    // key of the own channel, the release it names and the reason.
    let requests = c.requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[1].channel(), key);
    let statement = requests[1].statement();
    let Statement::Withdraw {
        withdraw,
        reference,
        release,
    } = &statement
    else {
        panic!()
    };
    assert_eq!(withdraw.release, published.entry.id());
    assert_eq!(withdraw.reason, "found a bug");
    assert_eq!(reference, &published.info.reference);
    assert_eq!(release, &published.info.release);
}

#[test]
fn ac13_own_compromised_channel_refuses_before_confirm_dist_f_10() {
    let home = tempfile::tempdir().unwrap();
    let c = Arc::new(RecordingConfirm::new([Decision::Approve; 2]));
    let dist = Dist::open(
        home.path(),
        Arc::<RecordingConfirm>::clone(&c),
        Options::default(),
    )
    .unwrap();
    let key = dist.identity().unwrap();
    let zero = dist.set_name("Alice").unwrap();
    let published = dist.publish(support::fixture("1.0.0", false)).unwrap();
    // A second statement at seq 1, made with the same key by an independent log.
    let tmp = tempfile::tempdir().unwrap();
    let fork = watane_log::Log::open(&tmp.path().join("log")).unwrap();
    fork.restore_identity(&dist.backup("passphrase").unwrap(), "passphrase")
        .unwrap();
    fork.ingest(&key, &[zero]).unwrap();
    fork.confirm_own_head().unwrap();
    let other = fork.append("profile", b"\x81\x65Other").unwrap();
    assert!(matches!(
        dist.ingest(&key, vec![other], Reason::Asked),
        Ingested::Compromised { seq: 1 }
    ));
    assert_eq!(dist.own().unwrap().status, Status::Compromised { seq: 1 });
    // DIST-F-10 (part): checks the compromised own channel for a name, a publish and a
    // withdrawal; the unconfirmed restore is checked by restore.rs.
    assert!(matches!(
        dist.set_name("Bob"),
        Err(DistError::Compromised { seq: 1, .. })
    ));
    assert!(matches!(
        dist.publish(support::fixture("1.1.0", false)),
        Err(DistError::Compromised { seq: 1, .. })
    ));
    assert!(matches!(
        dist.withdraw(&published.info.reference, "bug"),
        Err(DistError::Compromised { seq: 1, .. })
    ));
    assert_eq!(c.requests.lock().unwrap().len(), 2);
}
