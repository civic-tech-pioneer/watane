use crate::support;
use support::*;
use watane_dist::*;

#[test]
fn ac1_s21b_follow_rejects_damaged_head_entry() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let bob = open(b.path());
    alice.set_name("Alice").unwrap();
    alice.publish(fixture("1.0.0", false)).unwrap();
    alice.publish(fixture("1.1.0", false)).unwrap();
    let path = alice.site_dir().join("entries/2");
    let mut bytes = std::fs::read(&path).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    std::fs::write(path, bytes).unwrap();
    let host = TestHost::serve(&alice.site_dir());
    let link = Link::new(alice.identity().unwrap(), &host.url, None).unwrap();
    assert!(matches!(
        bob.follow(&link),
        Err(DistError::HeadMismatch { url }) if url == format!("{}entries/2", host.url)
    ));
    assert!(bob.followed().unwrap().is_empty());
    let log = watane_log::Log::open(&b.path().join("log")).unwrap();
    assert!(
        log.entries(&alice.identity().unwrap(), 2, 1)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn ac2_s21b_refresh_rejects_damaged_head_entry_dist_f_25() {
    // DIST-F-25 (part): checks a failure in a refresh report; names, releases, withdrawals
    // and unreadable statements are checked by ac6_refresh_* and ac9_refresh_*.
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let bob = open(b.path());
    alice.set_name("Alice").unwrap();
    alice.publish(fixture("1.0.0", false)).unwrap();
    let host = TestHost::serve(&alice.site_dir());
    let link = Link::new(alice.identity().unwrap(), &host.url, None).unwrap();
    bob.follow(&link).unwrap();
    alice.publish(fixture("1.1.0", false)).unwrap();
    let path = alice.site_dir().join("entries/2");
    let mut bytes = std::fs::read(&path).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    std::fs::write(path, bytes).unwrap();
    assert!(matches!(
        bob.refresh_channel(&alice.identity().unwrap()).unwrap().outcome,
        Outcome::Failed { cause: DistError::HeadMismatch { url } }
            if url == format!("{}entries/2", host.url)
    ));
    assert_eq!(
        bob.channel(&alice.identity().unwrap()).unwrap().head,
        Some(1)
    );
}

#[test]
fn ac3_s21b_undamaged_follow_and_refresh_check_new_head_file() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let bob = open(b.path());
    alice.set_name("Alice").unwrap();
    alice.publish(fixture("1.0.0", false)).unwrap();
    let host = TestHost::serve(&alice.site_dir());
    let link = Link::new(alice.identity().unwrap(), &host.url, None).unwrap();
    assert!(matches!(
        bob.follow(&link).unwrap().outcome,
        Outcome::Current { head: 1 }
    ));
    assert_eq!(
        *host.requests.lock().unwrap(),
        ["/head", "/entries/0", "/entries/1"]
    );
    host.requests.lock().unwrap().clear();
    alice.publish(fixture("1.1.0", false)).unwrap();
    assert!(matches!(
        bob.refresh_channel(&alice.identity().unwrap())
            .unwrap()
            .outcome,
        Outcome::Current { head: 2 }
    ));
    assert_eq!(*host.requests.lock().unwrap(), ["/head", "/entries/2"]);
    host.requests.lock().unwrap().clear();
    assert!(matches!(
        bob.refresh_channel(&alice.identity().unwrap())
            .unwrap()
            .outcome,
        Outcome::Current { head: 2 }
    ));
    assert_eq!(*host.requests.lock().unwrap(), ["/head"]);
}

#[test]
fn ac5_s21b_first_follow_invalid_intermediate_entry_is_err() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let bob = open(b.path());
    alice.set_name("Alice").unwrap();
    alice.publish(fixture("1.0.0", false)).unwrap();
    alice.publish(fixture("1.1.0", false)).unwrap();
    let path = alice.site_dir().join("entries/1");
    let mut bytes = std::fs::read(&path).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    std::fs::write(path, bytes).unwrap();
    let host = TestHost::serve(&alice.site_dir());
    let link = Link::new(alice.identity().unwrap(), &host.url, None).unwrap();
    assert!(
        matches!(bob.follow(&link), Err(DistError::Invalid { url, .. })
        if url == format!("{}entries/1", host.url))
    );
    assert!(bob.followed().unwrap().is_empty());
}

#[test]
fn ac1_follow_open_link_verified() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let bob = open(b.path());
    alice.set_name("Alice").unwrap();
    let bytes = fixture("1.0.0", false);
    let published = alice.publish(bytes.clone()).unwrap();
    let host = TestHost::serve(&alice.site_dir());
    let link = Link::new(
        alice.identity().unwrap(),
        &host.url,
        Some(&"reading-list".parse().unwrap()),
    )
    .unwrap();
    let fetched = bob.open_link(&link).unwrap();
    assert_eq!(fetched.package.as_bytes(), bytes);
    let log = watane_log::Log::open(&a.path().join("log")).unwrap();
    let entry = log
        .entries(&alice.identity().unwrap(), published.entry.seq(), 1)
        .unwrap()
        .remove(0);
    assert_eq!(fetched.entry.bytes(), entry.bytes());
    assert!(bob.channel(&alice.identity().unwrap()).unwrap().followed);
    assert_eq!(fetched.publisher_name.as_deref(), Some("Alice"));
    assert!(fetched.checked_at.is_some());
    drop(bob);
    let bob = open(b.path());
    assert_eq!(bob.followed().unwrap().len(), 1);
    bob.unfollow(&alice.identity().unwrap()).unwrap();
    assert!(bob.followed().unwrap().is_empty());
}

#[test]
fn ac3_follow_tampered_entry_keeps_only_verified_prefix_dist_f_24() {
    // DIST-F-24 (part): checks a file that fails verification; another key is checked by
    // ac4_follow_wrong_channel_*, another position by ac3_follow_wrong_seq_*.
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let bob = open(b.path());
    alice.set_name("Alice").unwrap();
    alice.publish(fixture("1.0.0", false)).unwrap();
    alice.set_name("Alice again").unwrap();
    let path = alice.site_dir().join("entries/1");
    let mut bytes = std::fs::read(&path).unwrap();
    let n = bytes.len() - 1;
    bytes[n] ^= 1;
    std::fs::write(path, bytes).unwrap();
    let host = TestHost::serve(&alice.site_dir());
    let link = Link::new(alice.identity().unwrap(), &host.url, None).unwrap();
    assert!(
        matches!(bob.follow(&link), Err(DistError::Invalid {url,..}) if url == format!("{}entries/1", host.url))
    );
    assert!(bob.followed().unwrap().is_empty());
    assert_eq!(
        bob.channel(&alice.identity().unwrap()).unwrap().head,
        Some(0)
    );
}

#[test]
fn ac4_follow_wrong_channel_dist_f_23_dist_f_24() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let c = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let bob = open(b.path());
    let carol = open(c.path());
    carol.set_name("Carol").unwrap();
    let host = TestHost::serve(&carol.site_dir());
    assert!(matches!(
        bob.follow(&Link::new(alice.identity().unwrap(), &host.url, None).unwrap()),
        Err(DistError::WrongChannel { .. })
    ));
    assert!(bob.followed().unwrap().is_empty());
    // DIST-F-24 (part): checks a file of another key: nothing of it is kept, under either
    // key; a failed verification and another position are checked by the ac3_follow_* tests.
    let log = watane_log::Log::open(&b.path().join("log")).unwrap();
    assert_eq!(log.head(&alice.identity().unwrap()).unwrap(), None);
    assert_eq!(log.head(&carol.identity().unwrap()).unwrap(), None);
}
#[test]
fn ac5_follow_own_channel_dist_f_30() {
    let a = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    assert!(matches!(
        alice.follow(&Link::new(alice.identity().unwrap(), "http://127.0.0.1:1/", None).unwrap()),
        Err(DistError::OwnChannel)
    ));
}

#[test]
fn ac6_refresh_releases_and_withdrawals_in_order_dist_f_25() {
    // DIST-F-25 (part): checks the new releases and withdrawals of a refresh, in order;
    // new names and unreadable statements are checked by
    // ac9_refresh_reports_a_name_and_an_unreadable_statement_dist_f_25, failures by
    // ac2_s21b_refresh_rejects_damaged_head_entry_dist_f_25.
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let bob = open(b.path());
    let old = alice.publish(fixture("1.0.0", false)).unwrap();
    let host = TestHost::serve(&alice.site_dir());
    bob.follow(&Link::new(alice.identity().unwrap(), &host.url, None).unwrap())
        .unwrap();
    alice.publish(fixture("1.1.0", false)).unwrap();
    alice.withdraw(&old.info.reference, "bug").unwrap();
    let reports = bob.refresh();
    assert_eq!(reports.len(), 1);
    let changes = &reports[0].changes;
    assert_eq!(changes.len(), 2);
    assert!(matches!(&changes[0], Change::Release(r) if r.release.version.to_string() == "1.1.0"));
    assert!(
        matches!(&changes[1], Change::Withdrawn {release,..} if release.reference == old.info.reference && release.withdrawn.as_ref().unwrap().reason == "bug")
    );
    assert!(bob.refresh()[0].changes.is_empty());
}

#[test]
fn ac7_refresh_fork_stops_fetch_and_requests_dist_f_26() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let f = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let bob = open(b.path());
    let zero = alice.set_name("Alice").unwrap();
    let release = alice.publish(fixture("1.0.0", false)).unwrap();
    alice.set_name("Alice two").unwrap();
    let host = TestHost::serve(&alice.site_dir());
    bob.follow(&Link::new(alice.identity().unwrap(), &host.url, None).unwrap())
        .unwrap();
    // The task explicitly requires a fork made with log alone.
    let fork = watane_log::Log::open(&f.path().join("log")).unwrap();
    fork.restore_identity(&alice.backup("passphrase").unwrap(), "passphrase")
        .unwrap();
    fork.ingest(&alice.identity().unwrap(), &[zero]).unwrap();
    fork.confirm_own_head().unwrap();
    let other = fork.append("profile", b"\x81\x65Other").unwrap();
    std::fs::write(alice.site_dir().join("head"), other.bytes()).unwrap();
    std::fs::write(alice.site_dir().join("entries/1"), other.bytes()).unwrap();
    assert!(matches!(
        bob.refresh()[0].outcome,
        Outcome::Compromised { seq: 1 }
    ));
    assert!(bob.followed_explicit().unwrap().is_empty());
    assert!(matches!(
        bob.fetch(&release.info.reference),
        Err(DistError::Compromised { seq: 1, .. })
    ));
    // DIST-F-26 (part): checks two valid statements at one position; a statement that does
    // not follow the one before it is checked by
    // ac7_refresh_statement_that_does_not_follow_is_a_fork_dist_f_26. Both statements are kept.
    let (first, second) = bob.fork(&alice.identity().unwrap()).unwrap().unwrap();
    let mut kept = [first.bytes().to_vec(), second.bytes().to_vec()];
    let mut expected = [release.entry.bytes().to_vec(), other.bytes().to_vec()];
    kept.sort();
    expected.sort();
    assert_eq!(kept, expected);
    let count = host.count();
    assert!(matches!(
        bob.refresh()[0].outcome,
        Outcome::Compromised { seq: 1 }
    ));
    assert_eq!(host.count(), count);
}
#[test]
fn ac7_refresh_statement_that_does_not_follow_is_a_fork_dist_f_26() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let f = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let bob = open(b.path());
    let zero = alice.set_name("Alice").unwrap();
    let release = alice.publish(fixture("1.0.0", false)).unwrap();
    let key = alice.identity().unwrap();
    let host = TestHost::serve(&alice.site_dir());
    bob.follow(&Link::new(key, &host.url, None).unwrap())
        .unwrap();
    // With log alone: another seq 1 that Bob never sees, then a seq 2 signed after it. The seq 2
    // is valid at the next position of Bob's channel but links to the unseen statement, not to
    // the seq 1 Bob holds.
    let fork = watane_log::Log::open(&f.path().join("log")).unwrap();
    fork.restore_identity(&alice.backup("passphrase").unwrap(), "passphrase")
        .unwrap();
    fork.ingest(&key, std::slice::from_ref(&zero)).unwrap();
    fork.confirm_own_head().unwrap();
    fork.append("profile", b"\x81\x65Other").unwrap();
    let next = fork.append("profile", b"\x81\x65Third").unwrap();
    assert_eq!(next.seq(), 2);
    assert_ne!(next.prev(), Some(release.entry.id()));
    std::fs::write(alice.site_dir().join("head"), next.bytes()).unwrap();
    std::fs::write(alice.site_dir().join("entries/2"), next.bytes()).unwrap();
    // DIST-F-26 (part): a statement that does not follow the one before it marks the channel
    // compromised at the held statement, both are kept as the fork, it is reported, and nothing
    // more is fetched or read; two statements at one position are checked by
    // ac7_refresh_fork_stops_fetch_and_requests_dist_f_26.
    assert!(matches!(
        bob.refresh()[0].outcome,
        Outcome::Compromised { seq: 1 }
    ));
    let (first, second) = bob.fork(&key).unwrap().unwrap();
    assert_eq!(first.bytes(), release.entry.bytes());
    assert_eq!(second.bytes(), next.bytes());
    assert_eq!(bob.channel(&key).unwrap().head, Some(1));
    let count = host.count();
    assert!(matches!(
        bob.fetch(&release.info.reference),
        Err(DistError::Compromised { seq: 1, .. })
    ));
    assert!(matches!(
        bob.refresh()[0].outcome,
        Outcome::Compromised { seq: 1 }
    ));
    assert_eq!(host.count(), count);
}
#[test]
fn ac8_refresh_behind_keeps_newer_head_dist_f_27() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let bob = open(b.path());
    alice.set_name("Alice").unwrap();
    let old = alice.publish(fixture("1.0.0", false)).unwrap();
    alice.set_name("New Alice").unwrap();
    let host = TestHost::serve(&alice.site_dir());
    bob.follow(&Link::new(alice.identity().unwrap(), &host.url, None).unwrap())
        .unwrap();
    std::fs::write(alice.site_dir().join("head"), old.entry.bytes()).unwrap();
    assert!(matches!(
        bob.refresh()[0].outcome,
        Outcome::Behind {
            served: 1,
            stored: 2
        }
    ));
    assert_eq!(
        bob.channel(&alice.identity().unwrap()).unwrap().head,
        Some(2)
    );
}

#[test]
fn ac3_follow_wrong_seq_and_read_limits_dist_f_24_dist_f_35() {
    // DIST-F-24 (part): checks a file that holds another position than its name; a failed
    // verification and another key are checked by ac3_follow_tampered_* and ac4_follow_*.
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let zero = alice.set_name("Alice").unwrap();
    alice.publish(fixture("1.0.0", false)).unwrap();
    alice.set_name("New Alice").unwrap();
    let host = TestHost::serve(&alice.site_dir());
    let link = Link::new(alice.identity().unwrap(), &host.url, None).unwrap();
    std::fs::write(alice.site_dir().join("entries/1"), zero.bytes()).unwrap();
    let bob = open(b.path());
    assert!(
        matches!(bob.follow(&link),Err(DistError::WrongSeq {expected:1,found:0,url}) if url==format!("{}entries/1",host.url))
    );
    assert_eq!(
        bob.channel(&alice.identity().unwrap()).unwrap().head,
        Some(0)
    );
    assert!(bob.followed().unwrap().is_empty());
    let c = tempfile::tempdir().unwrap();
    let mut options = fast_options();
    options.max_entry_file = 1;
    // DIST-F-35 (part): the size limit of the head read: a head over `max_entry_file` stops the
    // read as `TooLarge` naming the head address; the size limit of an entry read and the time
    // limits of head and entry reads are checked by
    // ac14_entry_read_size_and_head_and_entry_read_times_dist_f_35, the package read by
    // ac9_fetch_limits_and_timeout_dist_f_35_*.
    let limited = Dist::open(
        c.path(),
        std::sync::Arc::new(RecordingConfirm::new([])),
        options,
    )
    .unwrap();
    assert!(
        matches!(limited.follow(&link),Err(DistError::TooLarge {limit:1,url}) if url==format!("{}head",host.url))
    );
}
#[test]
fn ac6_refresh_failure_records_attempt_and_keeps_success_dist_f_28() {
    // DIST-F-28 (part): checks that a failed read keeps the last success time; that a
    // successful read records its time is checked by ac12_a_successful_read_*.
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let bob = open(b.path());
    alice.set_name("Alice").unwrap();
    let host = TestHost::serve(&alice.site_dir());
    let link = Link::new(alice.identity().unwrap(), &host.url, None).unwrap();
    bob.follow(&link).unwrap();
    let metadata = b.path().join("dist/follows.json");
    let mut file: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&metadata).unwrap()).unwrap();
    file["channels"][alice.identity().unwrap().to_string()]["last_attempt"] = 0.into();
    std::fs::write(&metadata, serde_json::to_vec(&file).unwrap()).unwrap();
    drop(bob);
    let bob = open(b.path());
    std::fs::remove_file(alice.site_dir().join("head")).unwrap();
    assert!(matches!(bob.follow(&link), Err(DistError::NotFound { .. })));
    let after: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&metadata).unwrap()).unwrap();
    let record = &after["channels"][alice.identity().unwrap().to_string()];
    assert!(record["last_attempt"].as_u64().unwrap() > 0);
    assert_eq!(
        record["last_success"],
        file["channels"][alice.identity().unwrap().to_string()]["last_success"]
    );
    assert!(bob.channel(&alice.identity().unwrap()).unwrap().followed);
}

#[test]
fn ac9_refresh_reports_a_name_and_an_unreadable_statement_dist_f_25() {
    // DIST-F-25 (part): checks a new name and an unreadable statement; releases and
    // withdrawals are checked by ac6_refresh_*, failures by ac2_s21b_refresh_*.
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let f = tempfile::tempdir().unwrap();
    let site = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let bob = open(b.path());
    let zero = alice.set_name("Alice").unwrap();
    let write = |dir: &std::path::Path, entries: &[&watane_dist::Entry]| {
        std::fs::create_dir_all(dir.join("entries")).unwrap();
        for e in entries {
            std::fs::write(dir.join("entries").join(e.seq().to_string()), e.bytes()).unwrap();
        }
        std::fs::write(dir.join("head"), entries.last().unwrap().bytes()).unwrap();
    };
    write(site.path(), &[&zero]);
    let host = TestHost::serve(site.path());
    bob.follow(&Link::new(alice.identity().unwrap(), &host.url, None).unwrap())
        .unwrap();
    // Two more statements of Alice's key, made with log alone: a profile that does not
    // decode, and a profile with a new name.
    let fork = watane_log::Log::open(&f.path().join("log")).unwrap();
    fork.restore_identity(&alice.backup("passphrase").unwrap(), "passphrase")
        .unwrap();
    fork.ingest(&alice.identity().unwrap(), std::slice::from_ref(&zero))
        .unwrap();
    fork.confirm_own_head().unwrap();
    let bad = fork.append("profile", b"not a profile").unwrap();
    let named = fork.append("profile", b"\x81\x69Alice Two").unwrap();
    write(site.path(), &[&zero, &bad, &named]);
    let report = bob.refresh().remove(0);
    assert!(matches!(report.outcome, Outcome::Current { head: 2 }));
    assert_eq!(report.changes.len(), 2);
    assert!(matches!(&report.changes[0], Change::Bad(b) if b.seq == 1 && b.kind == "profile"));
    assert!(matches!(&report.changes[1], Change::Name { seq: 2, name } if name == "Alice Two"));
}

#[test]
fn ac10_follow_stores_verified_statements_and_adds_the_channel_dist_f_22() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let bob = open(b.path());
    alice.set_name("Alice").unwrap();
    alice.publish(fixture("1.0.0", false)).unwrap();
    let key = alice.identity().unwrap();
    let host = TestHost::serve(&alice.site_dir());
    let link = Link::new(key, &host.url, None).unwrap();
    assert!(bob.followed().unwrap().is_empty());
    assert!(matches!(
        bob.follow(&link).unwrap().outcome,
        Outcome::Current { head: 1 }
    ));
    let followed = bob.followed().unwrap();
    assert_eq!(followed.len(), 1);
    assert_eq!(followed[0].channel, key);
    assert_eq!(followed[0].name.as_deref(), Some("Alice"));
    drop(bob);
    let log = watane_log::Log::open(&b.path().join("log")).unwrap();
    let kept: Vec<Vec<u8>> = log
        .entries(&key, 0, 10)
        .unwrap()
        .iter()
        .map(|e| e.bytes().to_vec())
        .collect();
    let served: Vec<Vec<u8>> = (0..2)
        .map(|n| std::fs::read(alice.site_dir().join(format!("entries/{n}"))).unwrap())
        .collect();
    assert_eq!(kept, served);
    assert_eq!(open(b.path()).followed().unwrap().len(), 1);
}

#[test]
fn ac11_first_read_failure_does_not_add_the_channel_and_names_the_cause_dist_f_23() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let bob = open(b.path());
    alice.set_name("Alice").unwrap();
    let key = alice.identity().unwrap();
    std::fs::remove_file(alice.site_dir().join("head")).unwrap();
    let host = TestHost::serve(&alice.site_dir());
    let error = bob
        .follow(&Link::new(key, &host.url, None).unwrap())
        .unwrap_err();
    assert!(matches!(&error, DistError::NotFound { url } if *url == format!("{}head", host.url)));
    assert!(error.to_string().contains(&format!("{}head", host.url)));
    assert!(bob.followed().unwrap().is_empty());
    let dead = {
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        format!("http://{}/", server.server_addr())
    };
    let error = bob
        .follow(&Link::new(key, &dead, None).unwrap())
        .unwrap_err();
    assert!(matches!(error, DistError::Network { .. }), "{error:?}");
    assert!(error.to_string().contains(&dead), "{error}");
    assert!(bob.followed().unwrap().is_empty());
}

#[test]
fn ac12_a_successful_read_records_its_time_dist_f_28() {
    // DIST-F-28 (part): checks the time recorded by a follow and a refresh that succeed;
    // that a failure keeps it is checked by ac6_refresh_failure_*.
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let bob = open(b.path());
    alice.set_name("Alice").unwrap();
    let key = alice.identity().unwrap();
    let host = TestHost::serve(&alice.site_dir());
    let now = || {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64
    };
    let start = now();
    bob.follow(&Link::new(key, &host.url, None).unwrap())
        .unwrap();
    let first = bob.channel(&key).unwrap().last_success.unwrap();
    assert!((start..=now()).contains(&first), "{first}");
    drop(bob);
    let metadata = b.path().join("dist/follows.json");
    let mut file: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&metadata).unwrap()).unwrap();
    file["channels"][key.to_string()]["last_success"] = 1.into();
    std::fs::write(&metadata, serde_json::to_vec(&file).unwrap()).unwrap();
    let bob = open(b.path());
    assert_eq!(bob.channel(&key).unwrap().last_success, Some(1));
    assert!(matches!(
        bob.refresh()[0].outcome,
        Outcome::Current { head: 0 }
    ));
    let second = bob.channel(&key).unwrap().last_success.unwrap();
    assert!((start..=now()).contains(&second), "{second}");
}

#[test]
fn ac13_unfollow_stops_reading_the_channel_dist_f_29() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let bob = open(b.path());
    alice.set_name("Alice").unwrap();
    let key = alice.identity().unwrap();
    let host = TestHost::serve(&alice.site_dir());
    bob.follow(&Link::new(key, &host.url, None).unwrap())
        .unwrap();
    assert_eq!(bob.refresh().len(), 1);
    bob.unfollow(&key).unwrap();
    let count = host.count();
    assert!(bob.refresh().iter().all(|r| r.channel != key));
    assert_eq!(host.count(), count);
}

#[test]
fn ac14_entry_read_size_and_head_and_entry_read_times_dist_f_35() {
    let a = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    alice.set_name("Alice").unwrap();
    alice.publish(fixture("1.0.0", false)).unwrap();
    alice.set_name("New Alice").unwrap();
    let host = TestHost::serve(&alice.site_dir());
    let link = Link::new(alice.identity().unwrap(), &host.url, None).unwrap();
    let entry = format!("{}entries/1", host.url);
    let only_entry = |mode| Mode::At("/entries/1".into(), Box::new(mode));
    // DIST-F-35 (part): an entry file over `max_entry_file` stops the read as `TooLarge` naming
    // the entry address, while the head is served whole; the head's size limit is checked by
    // ac3_follow_wrong_seq_and_read_limits_dist_f_24_dist_f_35, the package read by
    // ac9_fetch_limits_and_timeout_dist_f_35_*.
    let max = fast_options().max_entry_file;
    *host.mode.lock().unwrap() = only_entry(Mode::Oversize(max as usize + 1));
    let b = tempfile::tempdir().unwrap();
    assert!(matches!(
        open(b.path()).follow(&link),
        Err(DistError::TooLarge { limit, url }) if limit == max && url == entry
    ));
    // DIST-F-35 (part): an entry read, then a head read, that stalls longer than `entry_timeout`
    // stops as `Timeout` naming its address. The entry stall goes first: the host answers one
    // request at a time, so the head read queued behind it stalls too.
    let c = tempfile::tempdir().unwrap();
    let short = Dist::open(
        c.path(),
        std::sync::Arc::new(RecordingConfirm::new([])),
        Options {
            entry_timeout: std::time::Duration::from_millis(300),
            ..fast_options()
        },
    )
    .unwrap();
    // The 300 ms deadline is the assertion; one second keeps the fake host stalled
    // while its worker is joined on drop.
    let stall = std::time::Duration::from_secs(1);
    *host.mode.lock().unwrap() = only_entry(Mode::Stall(stall));
    assert!(matches!(
        short.follow(&link),
        Err(DistError::Timeout { url }) if url == entry
    ));
    *host.mode.lock().unwrap() = Mode::Stall(stall);
    assert!(matches!(
        short.follow(&link),
        Err(DistError::Timeout { url }) if url == format!("{}head", host.url)
    ));
    assert!(short.followed().unwrap().is_empty());
}
