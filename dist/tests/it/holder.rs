#![allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::support;
use support::*;
use watane_dist::*;
fn entries(d: &Dist, seq: u64) -> Vec<Entry> {
    (0..=seq)
        .map(|n| {
            Entry::decode(&std::fs::read(d.site_dir().join(format!("entries/{n}"))).unwrap())
                .unwrap()
        })
        .collect()
}
#[test]
fn ac3_holder_stored_bytes_and_kept_record_survive_dist_f_56_dist_f_57() {
    let a = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    alice.set_name("Alice").unwrap();
    let published = alice.publish(fixture("1.0.0", false)).unwrap();
    let key = alice.identity().unwrap();
    let expected = entries(&alice, 1);
    let host = TestHost::serve(&alice.site_dir());
    let b = tempfile::tempdir().unwrap();
    let bob = open(b.path());
    bob.follow(&Link::new(key, &host.url, None).unwrap())
        .unwrap();
    assert_eq!(
        bob.heads(None)
            .unwrap()
            .iter()
            .find(|(k, _)| *k == key)
            .unwrap()
            .1
            .unwrap()
            .id,
        expected[1].id()
    );
    // DIST-F-56 (part): the heads and the entries come back as the original bytes (compared with
    // entries read from the publisher's own site files), and a channel with no fork gives no
    // proof; the fork proof of a forked channel is in the fork-proof test, the package files in
    // the packages test.
    assert_eq!(bob.entries(&key, 0, 10, usize::MAX).unwrap(), expected);
    assert!(bob.fork(&key).unwrap().is_none());
    assert_eq!(bob.entries(&key, 0, 10, 1).unwrap(), expected[..1]);
    assert!(bob.entries(&key, 0, 0, 1).unwrap().is_empty());
    let h = tempfile::tempdir().unwrap();
    let d = Dist::open_keyless(h.path(), fast_options()).unwrap();
    // DIST-F-57 (part): entries handed as `Kept` are stored, and a refresh, a follow and an
    // unfollow do not drop the channel; the verification is checked in the fork-proof test (wrong
    // author) and ac1_ac2_ac3_failed_kept_ingest_leaves_no_record_dist_f_57 (a gap), not
    // here: an entry with a changed byte does not decode, so it
    // never reaches `ingest`.
    assert!(matches!(
        d.ingest(&key, expected.clone(), Reason::Kept),
        Ingested::Stored(1)
    ));
    let record: serde_json::Value =
        serde_json::from_slice(&std::fs::read(h.path().join("dist/follows.json")).unwrap())
            .unwrap();
    let r = &record["channels"][key.to_string()];
    assert_eq!(r["kept"], true);
    assert_eq!(r["followed"], false);
    assert_eq!(r["index"], false);
    assert_eq!(r["base"], "");
    assert_eq!(r["bases"], serde_json::json!([]));
    d.refresh();
    assert!(d.channel(&key).unwrap().kept);
    d.follow(&Link::new(key, &host.url, None).unwrap()).unwrap();
    d.unfollow(&key).unwrap();
    assert!(d.channel(&key).unwrap().kept);
    let mut changed = expected[0].bytes().to_vec();
    changed[10] ^= 1;
    Entry::decode(&changed).unwrap_err();
    bob.fetch(&published.info.reference).unwrap();
    assert!(bob.package_file(&published.info.release.package).is_some());
    alice.withdraw(&published.info.reference, "ended").unwrap();
    bob.ingest(&key, entries(&alice, 2), Reason::Asked);
    assert!(bob.package_file(&published.info.release.package).is_none());
    drop(d);
    let d = Dist::open_keyless(h.path(), fast_options()).unwrap();
    assert!(d.channel(&key).unwrap().kept);
}
#[test]
fn ac4_holder_cap_and_asked_channels_dist_f_57() {
    let h = tempfile::tempdir().unwrap();
    let d = Dist::open_keyless(
        h.path(),
        Options {
            max_kept: 2,
            ..fast_options()
        },
    )
    .unwrap();
    let mut homes = Vec::new();
    let mut channels = Vec::new();
    for name in ["one", "two", "three"] {
        let h = tempfile::tempdir().unwrap();
        let a = open(h.path());
        let e = a.set_name(name).unwrap();
        channels.push((a.identity().unwrap(), e));
        homes.push((h, a));
    }
    for (k, e) in &channels[..2] {
        assert!(matches!(
            d.ingest(k, vec![e.clone()], Reason::Kept),
            Ingested::Stored(0)
        ));
    }
    let (k, e) = &channels[2];
    // DIST-F-57 (part): the keep is bounded by `max_kept`; a channel over it is not stored as
    // `Kept` and is stored as `Asked` with no record. The verification is not checked here.
    assert!(matches!(
        d.ingest(k, vec![e.clone()], Reason::Kept),
        Ingested::NotWanted
    ));
    assert!(d.entries(k, 0, 10, 10000).unwrap().is_empty());
    assert!(matches!(
        d.keep(k),
        Err(DistError::NotFollowed {
            local_only: false,
            ..
        })
    ));
    assert!(matches!(
        d.ingest(k, vec![e.clone()], Reason::Asked),
        Ingested::Stored(0)
    ));
    assert!(!d.heads(None).unwrap().iter().any(|(key, _)| key == k));
    assert!(matches!(d.keep(k), Err(DistError::TooManyKept { max: 2 })));
    let record: serde_json::Value =
        serde_json::from_slice(&std::fs::read(h.path().join("dist/follows.json")).unwrap())
            .unwrap();
    assert!(record["channels"].get(k.to_string()).is_none());
}
#[test]
fn ac5_holder_packages_verify_and_fetch_without_host_dist_f_56_dist_f_57() {
    let a = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let published = alice.publish(fixture("1.0.0", false)).unwrap();
    let key = alice.identity().unwrap();
    for reason in [Reason::Kept, Reason::Asked] {
        let h = tempfile::tempdir().unwrap();
        let d = Dist::open_keyless(h.path(), fast_options()).unwrap();
        assert!(matches!(
            d.ingest(&key, entries(&alice, 0), reason),
            Ingested::Stored(0)
        ));
        let id = &published.info.release.package;
        if reason == Reason::Kept {
            assert_eq!(
                d.missing_packages().unwrap(),
                vec![(id.clone(), published.info.release.size)]
            );
        } else {
            assert!(d.missing_packages().unwrap().is_empty());
        }
        // DIST-F-56 (part): the packages of live releases that dist lacks are listed for `Kept`
        // and not for `Asked`; the stored package files are given by `fetch` and `package_file`.
        // DIST-F-57 (part): a package whose bytes differ from the release, or that no live release
        // names, is refused and no file is stored; a package of the release is stored.
        let file = alice.site_dir().join(format!("packages/{id}"));
        let mut bad = std::fs::read(&file).unwrap();
        bad[10] ^= 1;
        let changed = a.path().join("changed");
        std::fs::write(&changed, &bad).unwrap();
        assert!(matches!(
            d.store_package(id, &changed),
            Err(DistError::HashMismatch { .. })
        ));
        assert!(!h.path().join(format!("dist/packages/{id}")).exists());
        let other = PackageId::of(&bad);
        assert!(matches!(
            d.store_package(&other, &changed),
            Err(DistError::NotNamed { .. })
        ));
        assert!(matches!(
            d.fetch(&published.info.reference),
            Err(DistError::NotFollowed {
                local_only: false,
                ..
            })
        ));
        d.store_package(id, &file).unwrap();
        let fetched = d.fetch(&published.info.reference).unwrap();
        assert!(fetched.link.is_none());
        assert_eq!(fetched.package.as_bytes(), std::fs::read(&file).unwrap());
        assert_eq!(
            d.package_file(id),
            Some(h.path().join(format!("dist/packages/{id}")))
        );
        assert!(d.missing_packages().unwrap().is_empty());
    }
}
#[test]
fn ac7_holder_confirm_exact_restored_head_dist_f_59() {
    let a = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let backup = alice.backup("passphrase").unwrap();
    for name in ["Alice", "Alice B", "Alice C"] {
        alice.set_name(name).unwrap();
    }
    let key = alice.identity().unwrap();
    let expected = entries(&alice, 2);
    let h = tempfile::tempdir().unwrap();
    let d = open(h.path());
    d.restore(&backup, "passphrase").unwrap();
    assert!(matches!(
        d.ingest(&key, expected.clone(), Reason::Asked),
        Ingested::Stored(2)
    ));
    // DIST-F-59: the own head is confirmed only for the exact stored head the participant
    // picked: a wrong id, or a seq below the stored head, gives `HeadNotStored` and the signing
    // stays refused; the exact head confirms and the next statement has the next seq.
    assert!(matches!(
        d.confirm_own_head(2, &expected[0].id()),
        Err(DistError::HeadNotStored { seq: 2 })
    ));
    assert!(matches!(
        d.confirm_own_head(1, &expected[1].id()),
        Err(DistError::HeadNotStored { seq: 1 })
    ));
    assert!(matches!(
        d.set_name("No"),
        Err(DistError::OwnHeadUnconfirmed)
    ));
    d.confirm_own_head(2, &expected[2].id()).unwrap();
    assert_eq!(d.set_name("Next").unwrap().seq(), 3);
}
#[test]
fn ac8_holder_search_stored_and_kept_refresh_dist_f_55_dist_f_56() {
    let a = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    alice.publish(fixture("1.0.0", false)).unwrap();
    let key = alice.identity().unwrap();
    let h = tempfile::tempdir().unwrap();
    let d = Dist::open_keyless(h.path(), fast_options()).unwrap();
    d.ingest(&key, entries(&alice, 0), Reason::Asked);
    // DIST-F-55 (part): a keyless home searches what it holds (`search` gives the kept channel
    // with `Via::Kept`, then the followed and chosen marks); that its hits equal those of a home
    // with an identity is not compared, and reading and verifying channels is checked in the
    // keyless tests.
    // DIST-F-56 (part): `search_stored` answers from what is stored, with no request (no host
    // exists yet at this point of the test); heads, entries and fork proofs are checked elsewhere.
    let hits = d.search_stored(&Query::default(), &[key]).unwrap();
    assert_eq!(hits.len(), 1);
    assert!(hits[0].via.is_empty());
    assert!(hits[0].link.is_none());
    assert!(d.search(&Query::default()).unwrap().is_empty());
    d.keep(&key).unwrap();
    let before = std::fs::read(h.path().join("dist/follows.json")).unwrap();
    assert!(matches!(
        d.refresh_channel(&key).unwrap().outcome,
        Outcome::Current { head: 0 }
    ));
    assert!(d.refresh().is_empty());
    assert_eq!(
        std::fs::read(h.path().join("dist/follows.json")).unwrap(),
        before
    );
    let hits = d.search(&Query::default()).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].via, vec![Via::Kept]);
    assert!(hits[0].link.is_none());
    let host = TestHost::serve(&alice.site_dir());
    let link = Link::new(key, &host.url, None).unwrap();
    d.follow(&link).unwrap();
    d.choose_index(&link).unwrap();
    let hits = d.search(&Query::default()).unwrap();
    assert_eq!(
        hits[0].via,
        vec![
            Via::Followed,
            Via::Index {
                index: key,
                through: None,
                note: String::new()
            },
            Via::Kept
        ]
    );
    assert_eq!(
        d.search_stored(&Query::default(), &[key]).unwrap()[0]
            .link
            .as_ref()
            .unwrap()
            .base(),
        host.url
    );
    assert!(
        d.search_stored(&Query::default(), &[key]).unwrap()[0]
            .via
            .is_empty()
    );
    d.unfollow(&key).unwrap();
    d.drop_index(&key).unwrap();
    assert!(d.channel(&key).unwrap().kept);
    assert!(d.channel(&key).unwrap().base.is_none());
}
#[test]
fn ac6_holder_returns_while_refresh_waits_on_host_dist_f_58() {
    use std::sync::{Arc, mpsc};
    use std::time::Duration;
    let a = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    alice.set_name("Alice").unwrap();
    let key = alice.identity().unwrap();
    let first = entries(&alice, 0);
    // Another channel with a release, kept before the refresh, for the package calls.
    let p = tempfile::tempdir().unwrap();
    let pat = open(p.path());
    let published = pat.publish(fixture("1.0.0", false)).unwrap();
    let package = published.info.release.package.clone();
    let package_path = pat.site_dir().join(format!("packages/{package}"));
    let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", server.server_addr());
    let h = tempfile::tempdir().unwrap();
    let d = Arc::new(
        Dist::open_keyless(
            h.path(),
            Options {
                entry_timeout: Duration::from_secs(30),
                ..fast_options()
            },
        )
        .unwrap(),
    );
    // The initial follow serves head and entries/0 normally; the refresh is answered only after
    // the holder calls returned.
    let bytes = first[0].bytes().to_vec();
    let (blocked_tx, blocked_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel::<()>();
    let server_thread = std::thread::spawn(move || {
        for _ in 0..2 {
            server
                .recv()
                .unwrap()
                .respond(tiny_http::Response::from_data(bytes.clone()))
                .unwrap();
        }
        let request = server.recv().unwrap();
        blocked_tx.send(()).unwrap();
        let _ = release_rx.recv();
        let _ = request.respond(tiny_http::Response::from_data(bytes));
    });
    d.follow(&Link::new(key, &url, None).unwrap()).unwrap();
    assert!(matches!(
        d.ingest(&pat.identity().unwrap(), entries(&pat, 0), Reason::Kept),
        Ingested::Stored(_)
    ));
    let reader = Arc::clone(&d);
    let refresh = std::thread::spawn(move || reader.refresh());
    blocked_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    let (tx, rx) = mpsc::channel();
    let holder = Arc::clone(&d);
    let holder_thread = std::thread::spawn(move || {
        let start = std::time::Instant::now();
        holder.heads(None).unwrap();
        tx.send(("heads", start.elapsed())).unwrap();
        let start = std::time::Instant::now();
        holder.entries(&key, 0, 10, 10000).unwrap();
        tx.send(("entries", start.elapsed())).unwrap();
        let start = std::time::Instant::now();
        assert!(matches!(
            holder.ingest(&key, first, Reason::Kept),
            Ingested::Stored(0)
        ));
        tx.send(("ingest", start.elapsed())).unwrap();
        let start = std::time::Instant::now();
        assert_eq!(holder.fork(&key).unwrap(), None);
        tx.send(("fork", start.elapsed())).unwrap();
        let start = std::time::Instant::now();
        assert_eq!(
            holder.missing_packages().unwrap(),
            [(package.clone(), published.info.release.size)]
        );
        tx.send(("missing_packages", start.elapsed())).unwrap();
        let start = std::time::Instant::now();
        holder.store_package(&package, &package_path).unwrap();
        tx.send(("store_package", start.elapsed())).unwrap();
        let start = std::time::Instant::now();
        assert!(holder.package_file(&package).is_some());
        tx.send(("package_file", start.elapsed())).unwrap();
    });
    // DIST-F-58 (part): `heads`, `entries`, `ingest`, `fork`, `missing_packages`,
    // `store_package` and `package_file` each return within a second while a refresh waits on a
    // host that answers late.
    for _ in 0..7 {
        // The channel wait includes time before the worker is scheduled on a busy CI
        // machine. The elapsed value measures only the holder call under test.
        let (operation, elapsed) = rx.recv_timeout(Duration::from_secs(30)).unwrap();
        assert!(
            elapsed < Duration::from_secs(1),
            "{operation} took {elapsed:?}"
        );
    }
    holder_thread.join().unwrap();
    release_tx.send(()).unwrap();
    refresh.join().unwrap();
    server_thread.join().unwrap();
    assert!(d.channel(&key).unwrap().kept);
}

#[test]
fn ac3_holder_fork_proof_and_rejected_batch_dist_f_56_dist_f_57() {
    let a = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let backup = alice.backup("passphrase").unwrap();
    let zero = alice.set_name("Alice").unwrap();
    let one = alice.set_name("Alice 2").unwrap();
    let key = alice.identity().unwrap();
    let f = tempfile::tempdir().unwrap();
    let fork = open(f.path());
    fork.restore(&backup, "passphrase").unwrap();
    fork.ingest(&key, vec![zero.clone()], Reason::Asked);
    fork.confirm_own_head(0, &zero.id()).unwrap();
    let other = fork.set_name("Other").unwrap();
    let h = tempfile::tempdir().unwrap();
    let d = Dist::open_keyless(h.path(), fast_options()).unwrap();
    let wrong = PublicKey::from_bytes(&[1; 32]).unwrap();
    // DIST-F-57 (part): entries of another author are refused and nothing is stored or recorded;
    // a batch that verifies is stored; an entry that forks the stored channel marks it forked.
    // DIST-F-56 (part): the fork proof of the forked channel is the two stored entries.
    assert!(matches!(
        d.ingest(&wrong, vec![zero.clone()], Reason::Kept),
        Ingested::Failed(DistError::Log(watane_log::Error::AuthorMismatch { .. }))
    ));
    assert!(d.heads(None).unwrap().is_empty());
    assert!(!h.path().join("dist/follows.json").exists());
    let mut bad = one.bytes().to_vec();
    *bad.last_mut().unwrap() ^= 1;
    Entry::decode(&bad).unwrap_err();
    assert!(d.entries(&key, 0, 10, 10000).unwrap().is_empty());
    assert!(matches!(
        d.ingest(&key, vec![zero, one.clone()], Reason::Kept),
        Ingested::Stored(1)
    ));
    assert!(matches!(
        d.ingest(&key, vec![other.clone()], Reason::Asked),
        Ingested::Compromised { seq: 1 }
    ));
    assert_eq!(d.fork(&key).unwrap(), Some((one, other)));
    assert!(d.heads(None).unwrap()[0].1.unwrap().forked);
    assert!(matches!(
        d.ingest(&key, vec![], Reason::Asked),
        Ingested::Compromised { seq: 1 }
    ));
}

#[test]
fn ac5_holder_concurrent_package_writes() {
    use std::sync::{Arc, Barrier};
    let a = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let p = alice.publish(fixture("1.0.0", false)).unwrap();
    let key = alice.identity().unwrap();
    let h = tempfile::tempdir().unwrap();
    let d = Arc::new(Dist::open_keyless(h.path(), fast_options()).unwrap());
    d.ingest(&key, entries(&alice, 0), Reason::Kept);
    let barrier = Arc::new(Barrier::new(8));
    let workers: Vec<_> = (0..8)
        .map(|_| {
            let d = Arc::clone(&d);
            let barrier = Arc::clone(&barrier);
            let id = p.info.release.package.clone();
            let file = alice.site_dir().join(format!("packages/{id}"));
            std::thread::spawn(move || {
                barrier.wait();
                d.store_package(&id, &file)
            })
        })
        .collect();
    for worker in workers {
        worker.join().unwrap().unwrap();
    }
    assert_eq!(
        std::fs::read(d.package_file(&p.info.release.package).unwrap()).unwrap(),
        fixture("1.0.0", false)
    );
}

fn follows_keys(home: &std::path::Path) -> Option<serde_json::Value> {
    let bytes = std::fs::read(home.join("dist/follows.json")).ok()?;
    Some(serde_json::from_slice::<serde_json::Value>(&bytes).unwrap()["channels"].clone())
}

#[test]
fn ac1_ac2_ac3_failed_kept_ingest_leaves_no_record_dist_f_57() {
    let a = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    alice.set_name("A").unwrap();
    alice.set_name("B").unwrap();
    alice.set_name("C").unwrap();
    let key = alice.identity().unwrap();
    let all = entries(&alice, 2);
    let h = tempfile::tempdir().unwrap();
    let d = Dist::open_keyless(h.path(), fast_options()).unwrap();
    // AC1: a gap
    // DIST-F-57 (part): handed entries that do not join the stored channel (a gap) are refused,
    // and neither the entries nor a kept record are stored; other verification failures are
    // checked by ac3_holder_fork_proof_and_rejected_batch_dist_f_56_dist_f_57.
    assert!(matches!(
        d.ingest(&key, vec![all[2].clone()], Reason::Kept),
        Ingested::Failed(DistError::Gap { .. })
    ));
    let none =
        |h: &std::path::Path| follows_keys(h).is_none_or(|c| c.get(key.to_string()).is_none());
    assert!(none(h.path()));
    assert!(!d.heads(None).unwrap().iter().any(|(k, _)| *k == key));
    // AC2: a changed byte never reaches the log as an Entry (decode checks the
    // signature), so the log-refused path is the same take-back as an ingest
    // that stores nothing: an empty list.
    let mut changed = all[0].bytes().to_vec();
    changed[10] ^= 1;
    Entry::decode(&changed).unwrap_err();
    assert!(matches!(
        d.ingest(&key, Vec::new(), Reason::Kept),
        Ingested::Failed(_)
    ));
    assert!(none(h.path()));
    assert!(!d.heads(None).unwrap().iter().any(|(k, _)| *k == key));
    // A kept record with a head is not touched by a gap (it stores nothing).
    assert!(matches!(
        d.ingest(&key, all[..1].to_vec(), Reason::Kept),
        Ingested::Stored(0)
    ));
    let before = std::fs::read(h.path().join("dist/follows.json")).unwrap();
    assert!(matches!(
        d.ingest(&key, vec![all[2].clone()], Reason::Kept),
        Ingested::Stored(0)
    ));
    assert_eq!(
        before,
        std::fs::read(h.path().join("dist/follows.json")).unwrap()
    );
}

#[test]
fn ac3_failed_kept_ingest_leaves_earlier_record_as_it_was() {
    let a = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    alice.set_name("A").unwrap();
    alice.set_name("B").unwrap();
    let key = alice.identity().unwrap();
    let gap = entries(&alice, 1)[1].clone();
    for (followed, kept) in [(false, true), (true, false), (true, true)] {
        let record = serde_json::json!({
            "base": if followed { "http://127.0.0.1:9/" } else { "" },
            "followed": followed,
            "index": false,
            "kept": kept,
            "bases": [],
            "followed_at": 1,
            "last_attempt": 0,
            "last_success": null,
        });
        let h = tempfile::tempdir().unwrap();
        drop(Dist::open_keyless(h.path(), fast_options()).unwrap());
        std::fs::write(
            h.path().join("dist/follows.json"),
            serde_json::to_vec(&serde_json::json!({
                "version": 1,
                "channels": { key.to_string(): record.clone() },
            }))
            .unwrap(),
        )
        .unwrap();
        let d = Dist::open_keyless(h.path(), fast_options()).unwrap();
        assert!(matches!(
            d.ingest(&key, vec![gap.clone()], Reason::Kept),
            Ingested::Failed(DistError::Gap { .. })
        ));
        // Reading the file adds the held base to `seen` (DD-48); the rest is as it was.
        let mut saved = follows_keys(h.path()).unwrap()[key.to_string()].clone();
        let seen = saved.as_object_mut().unwrap().remove("seen");
        // Only a save writes `seen`, and then just the held base.
        if let Some(seen) = seen {
            assert!(followed);
            assert_eq!(seen, serde_json::json!([record["base"]]));
        }
        assert_eq!(saved, record);
        assert_eq!(d.channel(&key).unwrap().kept, kept);
    }
}

/// A legacy tombstone is discarded on the next save. Failed ingests still roll back.
#[test]
fn s107_a_failed_kept_ingest_discards_legacy_provenance() {
    let a = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    alice.set_name("A").unwrap();
    alice.set_name("B").unwrap();
    let key = alice.identity().unwrap();
    let gap = entries(&alice, 1)[1].clone();
    let tomb = serde_json::json!({"seen": ["http://127.0.0.1:9/"], "given": [], "seen_full": true, "at": 1});
    // Without a tombstone, none is written.
    let h = tempfile::tempdir().unwrap();
    let d = Dist::open_keyless(h.path(), fast_options()).unwrap();
    assert!(matches!(
        d.ingest(&key, vec![gap.clone()], Reason::Kept),
        Ingested::Failed(DistError::Gap { .. })
    ));
    let saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(h.path().join("dist/follows.json")).unwrap())
            .unwrap();
    assert!(saved.get("seen").is_none());
    let h = tempfile::tempdir().unwrap();
    drop(Dist::open_keyless(h.path(), fast_options()).unwrap());
    let file = serde_json::json!({"version": 1, "channels": {}, "seen": {key.to_string(): tomb}});
    std::fs::write(h.path().join("dist/follows.json"), file.to_string()).unwrap();
    let d = Dist::open_keyless(h.path(), fast_options()).unwrap();
    assert!(matches!(
        d.ingest(&key, vec![gap], Reason::Kept),
        Ingested::Failed(DistError::Gap { .. })
    ));
    let saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(h.path().join("dist/follows.json")).unwrap())
            .unwrap();
    assert!(saved["channels"].get(key.to_string()).is_none());
    assert!(saved.get("seen").is_none());
}
