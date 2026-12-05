use crate::support;
use std::sync::Arc;
use support::*;
use watane_dist::*;

#[test]
fn ac4_s21b_restore_rejects_another_key_without_request_dist_f_4() {
    let a = tempfile::tempdir().unwrap();
    let c = tempfile::tempdir().unwrap();
    let r = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let carol = open(c.path());
    alice.set_name("Alice").unwrap();
    let host = TestHost::serve(&alice.site_dir());
    let restored = open(r.path());
    restored
        .restore(&alice.backup("secret").unwrap(), "secret")
        .unwrap();
    let link = Link::new(carol.identity().unwrap(), &host.url, None).unwrap();
    let error = restored.confirm_own(Some(&link)).unwrap_err();
    assert!(matches!(error, DistError::NotOwnLink { found } if found == carol.identity().unwrap()));
    assert!(error.to_string().contains("this link is not your channel"));
    assert!(!restored.own_confirmed().unwrap());
    assert_eq!(host.count(), 0);
    // DIST-F-4: a channel that cannot be read stays unconfirmed, and the cause names the
    // address.
    let dead = {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        format!("http://{}/", server.server_addr())
    };
    let error = restored
        .confirm_own(Some(
            &Link::new(alice.identity().unwrap(), &dead, None).unwrap(),
        ))
        .unwrap_err();
    assert!(matches!(error, DistError::Network { .. }), "{error:?}");
    assert!(error.to_string().contains(&dead), "{error}");
    assert!(!restored.own_confirmed().unwrap());
}

#[test]
fn ac11_restore_confirms_published_head_before_signing_dist_f_3_dist_f_4_dist_f_10() {
    // DIST-F-10 (part): checks that publish and set_name after an unconfirmed restore are
    // refused and that the app is asked nothing; the compromised own channel is checked by own.rs.
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let c = tempfile::tempdir().unwrap();
    let r = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let bob = open(b.path());
    let carol = open(c.path());
    alice.set_name("Alice").unwrap();
    let p = alice.publish(fixture("1.0.0", false)).unwrap();
    let host = TestHost::serve(&alice.site_dir());
    let link = Link::new(alice.identity().unwrap(), &host.url, None).unwrap();
    bob.follow(&link).unwrap();
    let confirm = std::sync::Arc::new(RecordingConfirm::new([Decision::Approve]));
    let restored = Dist::open(
        r.path(),
        Arc::<RecordingConfirm>::clone(&confirm),
        fast_options(),
    )
    .unwrap();
    // DIST-F-3 (part): the identity is replaced, and nothing is signed until the channel is
    // read from its link; stated as never published is checked by ac6_restore_*.
    // DIST-F-4 (part): another key and a read of another channel; an unreachable host is
    // checked by ac4_s21b_restore_*.
    assert_ne!(restored.identity().unwrap(), alice.identity().unwrap());
    assert_eq!(
        restored
            .restore(&alice.backup("secret").unwrap(), "secret")
            .unwrap(),
        alice.identity().unwrap()
    );
    assert_eq!(restored.identity().unwrap(), alice.identity().unwrap());
    assert!(!restored.own_confirmed().unwrap());
    assert!(matches!(
        restored.publish(fixture("1.1.0", false)),
        Err(DistError::OwnHeadUnconfirmed)
    ));
    assert!(matches!(
        restored.set_name("Alice"),
        Err(DistError::OwnHeadUnconfirmed)
    ));
    assert!(confirm.requests.lock().unwrap().is_empty());
    let requests = host.count();
    let error = restored
        .confirm_own(Some(
            &Link::new(carol.identity().unwrap(), &host.url, None).unwrap(),
        ))
        .unwrap_err();
    assert!(matches!(error, DistError::NotOwnLink { found } if found == carol.identity().unwrap()));
    assert!(error.to_string().contains("this link is not your channel"));
    assert_eq!(host.count(), requests);
    assert!(!restored.own_confirmed().unwrap());
    // Alice's key, but the host serves Carol's channel: the read fails, so no confirmation.
    carol.set_name("Carol").unwrap();
    let carol_host = TestHost::serve(&carol.site_dir());
    assert!(matches!(
        restored.confirm_own(Some(
            &Link::new(alice.identity().unwrap(), &carol_host.url, None).unwrap()
        )),
        Err(DistError::WrongChannel { .. })
    ));
    assert!(!restored.own_confirmed().unwrap());
    restored.confirm_own(Some(&link)).unwrap();
    assert!(restored.own_confirmed().unwrap());
    let next = restored.publish(fixture("1.1.0", false)).unwrap();
    assert_eq!(next.entry.seq(), p.entry.seq() + 1);
    assert_eq!(confirm.requests.lock().unwrap().len(), 1);
    restored.export(&alice.site_dir()).unwrap();
    assert!(matches!(
        bob.refresh()[0].outcome,
        Outcome::Current { head: 2 }
    ));
    assert_eq!(
        bob.channel(&alice.identity().unwrap()).unwrap().status,
        Status::Ok
    );
    let log = watane_log::Log::open(&r.path().join("log")).unwrap();
    assert!(log.own_head_confirmed().unwrap());
    assert_eq!(
        log.head(&alice.identity().unwrap()).unwrap().unwrap().seq,
        2
    );
}

#[test]
fn ac1_backup_is_protected_by_a_passphrase_dist_f_2() {
    let a = tempfile::tempdir().unwrap();
    let r = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let backup = alice.backup("secret").unwrap();
    assert!(!backup.is_empty());
    let restored = open(r.path());
    let before = restored.identity().unwrap();
    restored.restore(&backup, "not the secret").unwrap_err();
    assert_eq!(restored.identity().unwrap(), before);
    assert_eq!(
        restored.restore(&backup, "secret").unwrap(),
        alice.identity().unwrap()
    );
    assert_eq!(restored.identity().unwrap(), alice.identity().unwrap());
}

#[test]
fn ac6_restore_stated_never_published_signs_after_the_statement_dist_f_3_dist_f_10() {
    // DIST-F-3 and DIST-F-10 (part): the never-published statement and set_name only; the
    // confirmation by link is checked by ac11_restore_*.
    let a = tempfile::tempdir().unwrap();
    let r = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let confirm = Arc::new(RecordingConfirm::new([Decision::Approve]));
    let restored = Dist::open(
        r.path(),
        Arc::<RecordingConfirm>::clone(&confirm),
        fast_options(),
    )
    .unwrap();
    restored
        .restore(&alice.backup("secret").unwrap(), "secret")
        .unwrap();
    assert!(!restored.own_confirmed().unwrap());
    assert!(matches!(
        restored.set_name("Alice"),
        Err(DistError::OwnHeadUnconfirmed)
    ));
    assert!(confirm.requests.lock().unwrap().is_empty());
    restored.confirm_own(None).unwrap();
    assert!(restored.own_confirmed().unwrap());
    assert_eq!(restored.set_name("Alice").unwrap().seq(), 0);
    assert_eq!(confirm.requests.lock().unwrap().len(), 1);
}
