#![allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::support;
use std::sync::Arc;
use support::*;
use watane_dist::*;

fn listing_body(entry: &Entry, link: &Link, note: &str) {
    // Independently decode the signed body, rather than using dist's codec.
    let mut d = minicbor::Decoder::new(entry.body());
    assert_eq!(d.array().unwrap(), Some(2));
    assert_eq!(d.str().unwrap(), link.to_string());
    assert_eq!(d.str().unwrap(), note);
    assert_eq!(d.position(), entry.body().len());
}

#[test]
fn s107_list_and_include_use_the_listed_entry_budget_before_confirmation() {
    let publisher_home = tempfile::tempdir().unwrap();
    let publisher = open(publisher_home.path());
    let published = publisher.publish(fixture("1.0.0", false)).unwrap();
    let host = TestHost::serve(&publisher.site_dir());
    for include in [false, true] {
        let home = tempfile::tempdir().unwrap();
        let confirm = Arc::new(RecordingConfirm::new([Decision::Approve]));
        let mut options = fast_options();
        options.listed_local = true;
        options.max_listed_entries = 0;
        let dist = Dist::open(
            home.path(),
            Arc::<RecordingConfirm>::clone(&confirm),
            options,
        )
        .unwrap();
        let slug = (!include).then_some(&published.info.reference.slug);
        let link = Link::new(publisher.identity().unwrap(), &host.url, slug).unwrap();
        let result = if include {
            dist.include(&link, "")
        } else {
            dist.list(&link, "")
        };
        assert!(matches!(result, Err(DistError::TooManyEntries { .. })));
        assert!(confirm.requests.lock().unwrap().is_empty());
    }
}

#[test]
fn s107_list_and_include_refuse_a_local_base_before_any_request_or_confirmation() {
    let publisher_home = tempfile::tempdir().unwrap();
    let publisher = open(publisher_home.path());
    let published = publisher.publish(fixture("1.0.0", false)).unwrap();
    let host = TestHost::serve(&publisher.site_dir());
    for include in [false, true] {
        let home = tempfile::tempdir().unwrap();
        let confirm = Arc::new(RecordingConfirm::new([Decision::Approve]));
        let dist = Dist::open(
            home.path(),
            Arc::<RecordingConfirm>::clone(&confirm),
            fast_options(),
        )
        .unwrap();
        let slug = (!include).then_some(&published.info.reference.slug);
        let link = Link::new(publisher.identity().unwrap(), &host.url, slug).unwrap();
        let before = host.count();
        let result = if include {
            dist.include(&link, "")
        } else {
            dist.list(&link, "")
        };
        assert!(
            matches!(
                result,
                Err(DistError::BadUrl {
                    cause: "local address",
                    ..
                })
            ),
            "{result:?}"
        );
        assert_eq!(host.count(), before, "a request to the local base");
        assert!(confirm.requests.lock().unwrap().is_empty());
    }
}

#[test]
fn ac4_own_listing_refuse_and_requests_dist_f_5_dist_f_7_dist_f_46() {
    let a = tempfile::tempdir().unwrap();
    let i = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    alice.publish(fixture("1.0.0", false)).unwrap();
    let host = TestHost::serve(&alice.site_dir());
    let slug = "reading-list".parse().unwrap();
    let link = Link::new(alice.identity().unwrap(), &host.url, Some(&slug)).unwrap();
    let channel = Link::new(alice.identity().unwrap(), &host.url, None).unwrap();
    let confirm = Arc::new(RecordingConfirm::new([
        Decision::Refuse,
        Decision::Approve,
        Decision::Approve,
        Decision::Approve,
        Decision::Approve,
    ]));
    let ivy = Dist::open(
        i.path(),
        Arc::<RecordingConfirm>::clone(&confirm),
        Options {
            listed_local: true,
            ..fast_options()
        },
    )
    .unwrap();
    // DIST-F-46 (part): `list`, `include` and `unlist` append a statement of their kind whose
    // body holds the link and the note (decoded here without dist's codec), and each asks for a
    // confirmation first (a refusal signs nothing); the unlist of an include is checked by
    // ac4_own_listing_invalid_before_confirm_dist_f_46_dist_f_47.
    assert!(matches!(ivy.list(&link, "books"), Err(DistError::Refused)));
    assert_eq!(ivy.own().unwrap().head, None);
    assert_eq!(confirm.requests.lock().unwrap().len(), 1);
    assert!(host.count() > 0);
    assert!(!i.path().join("dist/follows.json").exists());
    host.requests.lock().unwrap().clear();
    let listed = ivy.list(&link, "books").unwrap();
    assert_eq!(listed.kind(), "list");
    listing_body(&listed, &link, "books");
    let included = ivy.include(&channel, "").unwrap();
    assert_eq!(included.kind(), "include");
    listing_body(&included, &channel, "");
    let unlisted = ivy.unlist(&listed.id()).unwrap();
    assert_eq!(unlisted.kind(), "unlist");
    let mut d = minicbor::Decoder::new(unlisted.body());
    assert_eq!(d.array().unwrap(), Some(1));
    assert_eq!(d.bytes().unwrap(), listed.id().as_bytes());
    assert_eq!(d.position(), unlisted.body().len());
    assert_eq!(ivy.own().unwrap().head, Some(2));
    let requests = confirm.requests.lock().unwrap();
    assert_eq!(requests.len(), 4);
    // DIST-F-5 (part): list, include and unlist: the appended statements above are the ones
    // of the approved requests below, and a refused request signs nothing; the other kinds are
    // checked in own.rs.
    // DIST-F-7 (part): each request names the own channel and the kind and every body field
    // of its statement (for an unlist, also the listing it ends); the other kinds are checked
    // in own.rs.
    for request in &requests[1..] {
        assert_eq!(request.channel(), ivy.identity().unwrap());
    }
    assert_eq!(
        requests[1].statement(),
        Statement::List(Listing {
            link: link.clone(),
            note: "books".into()
        })
    );
    assert_eq!(
        requests[2].statement(),
        Statement::Include(Listing {
            link: channel.clone(),
            note: "".into()
        })
    );
    assert_eq!(
        requests[3].statement(),
        Statement::Unlist {
            entry: listed.id(),
            listing: Listing {
                link: link.clone(),
                note: "books".into()
            },
            include: false
        }
    );
    drop(requests);
    // A stored channel is not fetched again; relisting an ended mod is allowed.
    ivy.list(&link, "again").unwrap();
    assert_eq!(host.count(), 0);
    assert!(ivy.followed().unwrap().is_empty());
    // Include also reads an unstored channel without making a follow record.
    let j = tempfile::tempdir().unwrap();
    let jay = Dist::open(
        j.path(),
        Arc::new(RecordingConfirm::new([Decision::Approve])),
        Options {
            listed_local: true,
            ..fast_options()
        },
    )
    .unwrap();
    host.requests.lock().unwrap().clear();
    jay.include(&channel, "").unwrap();
    assert!(host.count() > 0);
    assert!(!j.path().join("dist/follows.json").exists());
}

#[test]
fn ac4_own_listing_invalid_before_confirm_dist_f_46_dist_f_47() {
    let a = tempfile::tempdir().unwrap();
    let i = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let release = alice.publish(fixture("1.0.0", false)).unwrap();
    let host = TestHost::serve(&alice.site_dir());
    let confirm = Arc::new(RecordingConfirm::new([
        Decision::Approve,
        Decision::Approve,
        Decision::Approve,
        Decision::Approve,
    ]));
    let ivy = Dist::open(
        i.path(),
        Arc::<RecordingConfirm>::clone(&confirm),
        Options {
            listed_local: true,
            ..fast_options()
        },
    )
    .unwrap();
    let slug = "reading-list".parse().unwrap();
    let link = Link::new(alice.identity().unwrap(), &host.url, Some(&slug)).unwrap();
    let channel = Link::new(alice.identity().unwrap(), &host.url, None).unwrap();
    let own = Link::new(ivy.identity().unwrap(), &host.url, Some(&slug)).unwrap();
    assert!(matches!(ivy.list(&own, ""), Err(DistError::OwnListing)));
    assert!(matches!(
        ivy.include(
            &Link::new(ivy.identity().unwrap(), &host.url, None).unwrap(),
            ""
        ),
        Err(DistError::OwnListing)
    ));
    assert_eq!(host.count(), 0);
    assert!(matches!(
        ivy.list(&channel, ""),
        Err(DistError::BadLink { .. })
    ));
    assert!(matches!(
        ivy.include(&link, ""),
        Err(DistError::BadLink { .. })
    ));
    assert!(matches!(
        ivy.list(&link, "a\u{202e}b"),
        Err(DistError::BadNote { .. })
    ));
    assert!(matches!(
        ivy.include(&channel, "a\u{202e}b"),
        Err(DistError::BadNote { .. })
    ));
    let missing = Link::new(
        alice.identity().unwrap(),
        &host.url,
        Some(&"missing".parse().unwrap()),
    )
    .unwrap();
    assert!(matches!(
        ivy.list(&missing, ""),
        Err(DistError::NoRelease { .. })
    ));
    // DIST-F-47: a listing of the own channel, a mod with no release (also one whose only
    // release is withdrawn), a live listing again, a note that breaks the text rules, and an
    // unlist of no live listing are each refused and no confirmation is asked.
    let unknown = EntryId::from_bytes([0x22; 32]);
    assert!(matches!(ivy.unlist(&unknown),Err(DistError::NotListed {entry}) if entry==unknown));
    assert!(confirm.requests.lock().unwrap().is_empty());
    let listed = ivy.list(&link, "").unwrap();
    let inc = ivy.include(&channel, "").unwrap();
    confirm.requests.lock().unwrap().clear();
    let mirror = Link::new(
        alice.identity().unwrap(),
        "https://mirror.example.org/",
        Some(&slug),
    )
    .unwrap();
    assert!(matches!(
        ivy.list(&mirror, ""),
        Err(DistError::AlreadyListed { seq: 0 })
    ));
    assert!(matches!(
        ivy.include(&channel, ""),
        Err(DistError::AlreadyListed { seq: 1 })
    ));
    assert!(confirm.requests.lock().unwrap().is_empty());
    ivy.unlist(&listed.id()).unwrap();
    // DIST-F-46 (part): the unlist of an include appends an `unlist` naming the include, after
    // a confirmation of that statement; list and include are checked by
    // ac4_own_listing_refuse_and_requests_dist_f_5_dist_f_7_dist_f_46.
    let ended_include = ivy.unlist(&inc.id()).unwrap();
    assert_eq!(ended_include.kind(), "unlist");
    assert_eq!(
        confirm.requests.lock().unwrap()[1].statement(),
        Statement::Unlist {
            entry: inc.id(),
            listing: Listing {
                link: channel.clone(),
                note: "".into()
            },
            include: true
        }
    );
    let mut decoded = minicbor::Decoder::new(ended_include.body());
    assert_eq!(decoded.array().unwrap(), Some(1));
    assert_eq!(decoded.bytes().unwrap(), inc.id().as_bytes());
    confirm.requests.lock().unwrap().clear();
    assert!(matches!(
        ivy.unlist(&listed.id()),
        Err(DistError::NotListed { .. })
    ));
    assert!(matches!(
        ivy.unlist(&inc.id()),
        Err(DistError::NotListed { .. })
    ));
    assert!(confirm.requests.lock().unwrap().is_empty());
    // A fresh reader sees a channel whose only release was withdrawn.
    alice.withdraw(&release.info.reference, "gone").unwrap();
    let k = tempfile::tempdir().unwrap();
    let no = Arc::new(RecordingConfirm::new([]));
    let other = Dist::open(
        k.path(),
        Arc::<RecordingConfirm>::clone(&no),
        Options {
            listed_local: true,
            ..fast_options()
        },
    )
    .unwrap();
    assert!(matches!(
        other.list(&link, ""),
        Err(DistError::NoRelease { .. })
    ));
    assert!(no.requests.lock().unwrap().is_empty());
}

#[test]
fn ac5_read_listing_changes_in_seq_order() {
    let a = tempfile::tempdir().unwrap();
    let i = tempfile::tempdir().unwrap();
    let c = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    alice.publish(fixture("1.0.0", false)).unwrap();
    let ah = TestHost::serve(&alice.site_dir());
    let link = Link::new(
        alice.identity().unwrap(),
        &ah.url,
        Some(&"reading-list".parse().unwrap()),
    )
    .unwrap();
    let channel = Link::new(alice.identity().unwrap(), &ah.url, None).unwrap();
    let ivy = Dist::open(
        i.path(),
        Arc::new(RecordingConfirm::new(std::iter::repeat_n(
            Decision::Approve,
            5,
        ))),
        Options {
            listed_local: true,
            ..fast_options()
        },
    )
    .unwrap();
    ivy.set_name("Ivy").unwrap();
    let ih = TestHost::serve(&ivy.site_dir());
    let carol = open(c.path());
    carol
        .follow(&Link::new(ivy.identity().unwrap(), &ih.url, None).unwrap())
        .unwrap();
    let listed = ivy.list(&link, "books").unwrap();
    let included = ivy.include(&channel, "").unwrap();
    ivy.unlist(&listed.id()).unwrap();
    ivy.unlist(&included.id()).unwrap();
    let report = carol.refresh_channel(&ivy.identity().unwrap()).unwrap();
    assert_eq!(report.changes.len(), 4);
    for (change, seq, id, include) in [
        (&report.changes[0], 1, listed.id(), false),
        (&report.changes[1], 2, included.id(), true),
    ] {
        let Change::Listed(info) = change else {
            panic!("expected Listed")
        };
        assert_eq!((info.seq, info.entry, info.include), (seq, id, include));
    }
    for (change, seq, id) in [
        (&report.changes[2], 3, listed.id()),
        (&report.changes[3], 4, included.id()),
    ] {
        let Change::Unlisted {
            seq: found,
            listing,
        } = change
        else {
            panic!("expected Unlisted")
        };
        assert_eq!(
            (*found, listing.entry, listing.unlisted),
            (seq, id, Some(seq))
        );
    }
    let view = carol.channel(&ivy.identity().unwrap()).unwrap();
    assert_eq!(view.listings.len(), 2);
    assert!(!view.index);
    assert!(view.listed_by.is_empty());
    assert!(
        carol
            .refresh_channel(&ivy.identity().unwrap())
            .unwrap()
            .changes
            .is_empty()
    );
}

struct Home {
    dist: Dist,
    host: TestHost,
    dir: tempfile::TempDir,
}
impl Home {
    fn new() -> Self {
        Self::with_options(Options {
            listed_local: true,
            ..fast_options()
        })
    }
    fn with_options(options: Options) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let dist = Dist::open(
            dir.path(),
            Arc::new(RecordingConfirm::new(std::iter::repeat_n(
                Decision::Approve,
                50,
            ))),
            options,
        )
        .unwrap();
        dist.set_name("Owner").unwrap();
        let host = TestHost::serve(&dist.site_dir());
        Self { dist, host, dir }
    }
    fn link(&self) -> Link {
        Link::new(self.dist.identity().unwrap(), &self.host.url, None).unwrap()
    }
    fn mod_link(&self) -> Link {
        Link::new(
            self.dist.identity().unwrap(),
            &self.host.url,
            Some(&"reading-list".parse().unwrap()),
        )
        .unwrap()
    }
    fn records(&self) -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(self.dir.path().join("dist/follows.json")).unwrap())
            .unwrap()
    }
}
#[test]
fn ac1_index_choose_dist_f_40() {
    let alice = Home::new();
    let ivy = Home::new();
    let carol = Home::new();
    alice.dist.publish(fixture("1.0.0", false)).unwrap();
    ivy.dist.list(&alice.mod_link(), "reading").unwrap();
    // DIST-F-40 (part): choosing an index reads the index as a channel and then the channels
    // of its read set (Ivy, then Alice), records the index as an index and Alice as listed and
    // not followed; a link of a mod and the own channel are refused, and an unreachable index
    // leaves the records unchanged. The verification of a read-set channel is checked by
    // ac2_index_wrong_channel_dist_f_40_dist_f_48, that of the index itself by
    // ac2_index_own_channel_verified_dist_f_40; the includes are checked by
    // ac3_index_one_level_dist_f_40_dist_f_43.
    let reports = carol.dist.choose_index(&ivy.link()).unwrap();
    assert_eq!(
        reports.iter().map(|r| r.channel).collect::<Vec<_>>(),
        [ivy.dist.identity().unwrap(), alice.dist.identity().unwrap()]
    );
    assert_eq!(
        carol
            .dist
            .channel(&alice.dist.identity().unwrap())
            .unwrap()
            .releases
            .len(),
        1
    );
    let records = carol.records();
    let i = &records["channels"][ivy.dist.identity().unwrap().to_string()];
    assert_eq!(i["index"], true);
    assert_eq!(i["followed"], false);
    let a = &records["channels"][alice.dist.identity().unwrap().to_string()];
    assert_eq!(a["index"], false);
    assert_eq!(a["followed"], false);
    assert_eq!(a["bases"], serde_json::json!([alice.host.url]));
    assert!(carol.dist.followed().unwrap().is_empty());
    assert_eq!(
        carol
            .dist
            .channel(&alice.dist.identity().unwrap())
            .unwrap()
            .listed_by,
        [ivy.dist.identity().unwrap()]
    );
    let indexes = carol.dist.indexes().unwrap();
    assert_eq!(indexes.len(), 1);
    assert_eq!(indexes[0].mods, 1);
    assert!(indexes[0].skipped.is_empty());
    assert!(matches!(
        carol.dist.choose_index(&alice.mod_link()),
        Err(DistError::BadLink { .. })
    ));
    assert!(matches!(
        carol.dist.choose_index(&carol.link()),
        Err(DistError::OwnChannel)
    ));
    let down = Home::new();
    let down_link = down.link();
    drop(down.host);
    let before = std::fs::read(carol.dir.path().join("dist/follows.json")).unwrap();
    carol.dist.choose_index(&down_link).unwrap_err();
    assert_eq!(
        std::fs::read(carol.dir.path().join("dist/follows.json")).unwrap(),
        before
    );
}

#[test]
fn ac2_index_wrong_channel_dist_f_40_dist_f_48() {
    let alice = Home::new();
    let ivy = Home::new();
    let carol = Home::new();
    let mallory = Home::new();
    alice.dist.publish(fixture("1.0.0", false)).unwrap();
    ivy.dist.list(&alice.mod_link(), "").unwrap();
    // Replace the listed site's bytes after Ivy has signed the valid listing.
    std::fs::copy(
        mallory.dist.site_dir().join("head"),
        alice.dist.site_dir().join("head"),
    )
    .unwrap();
    // DIST-F-48 (part): a listing that names Alice's key with a base serving another key's
    // channel gives no head for Alice, and the other key's channel is not stored either; that a
    // listing never decides the withdrawals is checked by the stale-mirror test, the version and
    // the bytes by ac2_index_listing_no_version_or_bytes_dist_f_48.
    // DIST-F-40 (part): a channel of the read set is verified against the key its listing names;
    // the verification of the index channel itself is checked by
    // ac2_index_own_channel_verified_dist_f_40.
    let reports = carol.dist.choose_index(&ivy.link()).unwrap();
    assert!(matches!(
        &reports[1].outcome,
        Outcome::Failed {
            cause: DistError::WrongChannel { .. }
        }
    ));
    assert_eq!(
        carol
            .dist
            .channel(&mallory.dist.identity().unwrap())
            .unwrap()
            .head,
        None
    );
    assert_eq!(
        carol
            .dist
            .channel(&alice.dist.identity().unwrap())
            .unwrap()
            .head,
        None
    );
}

#[test]
fn ac2_index_own_channel_verified_dist_f_40() {
    for tampered in [false, true] {
        let ivy = Home::new();
        let mallory = Home::new();
        let alice = Home::new();
        let carol = Home::new();
        alice.dist.publish(fixture("1.0.0", false)).unwrap();
        ivy.dist.list(&alice.mod_link(), "").unwrap();
        let link = if tampered {
            // Flip the last byte of Ivy's first entry, in its entry file and in the head.
            let mut bytes = std::fs::read(ivy.dist.site_dir().join("entries/1")).unwrap();
            *bytes.last_mut().unwrap() ^= 1;
            std::fs::write(ivy.dist.site_dir().join("entries/1"), &bytes).unwrap();
            ivy.link()
        } else {
            // Ivy's key at a base that serves Mallory's channel.
            Link::new(ivy.dist.identity().unwrap(), &mallory.host.url, None).unwrap()
        };
        alice.host.requests.lock().unwrap().clear();
        // DIST-F-40 (part): the chosen index is read with the same verification as a followed
        // channel: a base serving another key's channel fails `choose_index` as `WrongChannel`,
        // an entry whose bytes were changed fails it too (only the entries before it may be
        // kept); either way no record is written, no index is chosen, the other key gets no
        // head, and no channel of the read set is read.
        let path = carol.dir.path().join("dist/follows.json");
        let before = std::fs::read(&path).ok();
        let result = carol.dist.choose_index(&link);
        if tampered {
            assert!(result.is_err(), "{result:?}");
        } else {
            assert!(
                matches!(&result, Err(DistError::WrongChannel { expected, found, .. }) if *expected == ivy.dist.identity().unwrap() && *found == mallory.dist.identity().unwrap()),
                "{result:?}"
            );
        }
        assert_eq!(std::fs::read(&path).ok(), before);
        assert!(carol.dist.indexes().unwrap().is_empty());
        assert_eq!(alice.host.count(), 0);
        let ivy_view = carol.dist.channel(&ivy.dist.identity().unwrap()).unwrap();
        if tampered {
            // The entries before the changed one verify and may be kept; the changed one not.
            assert!(ivy_view.head < Some(1), "{:?}", ivy_view.head);
            assert!(ivy_view.listings.is_empty());
        } else {
            assert_eq!(ivy_view.head, None);
        }
        assert_eq!(
            carol
                .dist
                .channel(&mallory.dist.identity().unwrap())
                .unwrap()
                .head,
            None
        );
    }
}

#[test]
fn ac2_index_listing_no_version_or_bytes_dist_f_48() {
    let alice = Home::new();
    let bob = Home::new();
    let ivy = Home::new();
    let jay = Home::new();
    let carol = Home::new();
    // Version: Ivy lists a copy of Alice's site taken before her 1.1.0; Jay lists her real base.
    alice.dist.publish(fixture("1.0.0", false)).unwrap();
    let copy = tempfile::tempdir().unwrap();
    let copy_dir = crate::support::export_dir(copy.path());
    alice.dist.export(&copy_dir).unwrap();
    let stale = TestHost::serve(&copy_dir);
    alice.dist.publish(fixture("1.1.0", false)).unwrap();
    let slug: Slug = "reading-list".parse().unwrap();
    ivy.dist
        .list(
            &Link::new(alice.dist.identity().unwrap(), &stale.url, Some(&slug)).unwrap(),
            "old copy",
        )
        .unwrap();
    jay.dist.list(&alice.mod_link(), "current").unwrap();
    // Bytes: Ivy lists a copy of Bob's site whose package file was changed.
    let release = bob.dist.publish(fixture("1.0.0", false)).unwrap();
    let mirror = tempfile::tempdir().unwrap();
    let mirror_dir = crate::support::export_dir(mirror.path());
    bob.dist.export(&mirror_dir).unwrap();
    let package = mirror_dir.join(format!("packages/{}", release.info.release.package));
    let mut bytes = std::fs::read(&package).unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    std::fs::write(&package, &bytes).unwrap();
    let mirror_host = TestHost::serve(&mirror_dir);
    ivy.dist
        .list(
            &Link::new(bob.dist.identity().unwrap(), &mirror_host.url, Some(&slug)).unwrap(),
            "changed copy",
        )
        .unwrap();
    // A link holds only a key, a base and a slug (TECHNICAL 4.2): a listing cannot name a
    // version or a package. DIST-F-48 (part): what a listing's base serves does not decide
    // them either: with Ivy (the old copy) chosen first and Jay second, Alice's mod is found at
    // 1.1.0, the version of her channel; the package that Ivy's base serves for Bob's release
    // fails its BLAKE3 against the hash of Bob's signed release (`HashMismatch`), and no
    // package is kept.
    carol.dist.choose_index(&ivy.link()).unwrap();
    carol.dist.choose_index(&jay.link()).unwrap();
    let hits = carol
        .dist
        .search(&Query {
            text: "reading".into(),
            publisher: Some(alice.dist.identity().unwrap()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(
        hits.iter()
            .map(|h| h.info.reference.version.to_string())
            .collect::<Vec<_>>(),
        ["1.1.0"]
    );
    let result = carol.dist.fetch(&release.info.reference);
    assert!(
        matches!(&result, Err(DistError::HashMismatch { expected, .. }) if *expected == release.info.release.package),
        "{:?}",
        result.as_ref().map(|f| f.package.id())
    );
    assert!(
        std::fs::read_dir(carol.dir.path().join("dist/packages"))
            .map(|d| d.count())
            .unwrap_or(0)
            == 0
    );
}

#[test]
fn ac3_index_one_level_dist_f_40_dist_f_43() {
    let ivy = Home::new();
    let jay = Home::new();
    let ken = Home::new();
    let lou = Home::new();
    let carol = Home::new();
    ken.dist.publish(fixture("1.0.0", false)).unwrap();
    jay.dist.list(&ken.mod_link(), "Ken").unwrap();
    jay.dist.include(&lou.link(), "Lou").unwrap();
    ivy.dist.include(&jay.link(), "Jay").unwrap();
    lou.host.requests.lock().unwrap().clear();
    // DIST-F-43: Jay's listings count (Ken is read), Jay's own include does not (Lou gets no
    // request and is not in the reports).
    // DIST-F-40 (part): the read set of a chosen index holds the channels it includes and their
    // listings, and each is read.
    let reports = carol.dist.choose_index(&ivy.link()).unwrap();
    assert_eq!(
        reports.iter().map(|r| r.channel).collect::<Vec<_>>(),
        [
            ivy.dist.identity().unwrap(),
            jay.dist.identity().unwrap(),
            ken.dist.identity().unwrap()
        ]
    );
    assert_eq!(lou.host.count(), 0);
    assert_eq!(
        carol.dist.indexes().unwrap()[0].included,
        [jay.dist.identity().unwrap()]
    );
    assert_eq!(
        carol
            .dist
            .channel(&ken.dist.identity().unwrap())
            .unwrap()
            .listed_by,
        [ivy.dist.identity().unwrap()]
    );
}

#[test]
fn ac4_index_unlist() {
    for followed in [false, true] {
        let alice = Home::new();
        let ivy = Home::new();
        let carol = Home::new();
        alice.dist.publish(fixture("1.0.0", false)).unwrap();
        let listed = ivy.dist.list(&alice.mod_link(), "").unwrap();
        carol.dist.choose_index(&ivy.link()).unwrap();
        if followed {
            carol.dist.follow(&alice.link()).unwrap();
        }
        ivy.dist.unlist(&listed.id()).unwrap();
        carol.dist.refresh();
        let records = carol.records();
        let a = &records["channels"][alice.dist.identity().unwrap().to_string()];
        if followed {
            assert_eq!(a["followed"], true);
        } else {
            assert!(a.is_null());
        }
        assert!(
            carol
                .dist
                .channel(&alice.dist.identity().unwrap())
                .unwrap()
                .listed_by
                .is_empty()
        );
    }
}

#[test]
fn ac5_index_compromised() {
    let alice = Home::new();
    let ivy = Home::new();
    let carol = Home::new();
    alice.dist.publish(fixture("1.0.0", false)).unwrap();
    let f = tempfile::tempdir().unwrap();
    let fork = Dist::open(
        f.path(),
        Arc::new(RecordingConfirm::new([Decision::Approve])),
        fast_options(),
    )
    .unwrap();
    fork.restore(&ivy.dist.backup("secret").unwrap(), "secret")
        .unwrap();
    fork.confirm_own(Some(&ivy.link())).unwrap();
    ivy.dist.list(&alice.mod_link(), "").unwrap();
    carol.dist.choose_index(&ivy.link()).unwrap();
    let other = fork.set_name("Fork").unwrap();
    std::fs::write(ivy.dist.site_dir().join("head"), other.bytes()).unwrap();
    std::fs::write(ivy.dist.site_dir().join("entries/1"), other.bytes()).unwrap();
    let reports = carol.dist.refresh();
    assert!(matches!(
        reports[0].outcome,
        Outcome::Compromised { seq: 1 }
    ));
    assert!(carol.records()["channels"][alice.dist.identity().unwrap().to_string()].is_null());
    let count = alice.host.count();
    carol.dist.refresh();
    assert_eq!(alice.host.count(), count);
    assert!(carol.dist.indexes().unwrap()[0].included.is_empty());
    assert_eq!(carol.dist.indexes().unwrap()[0].mods, 0);
}

#[test]
fn ac1_index_cap_dist_f_44_dist_f_49() {
    for per_index in [false, true] {
        let ivy = Home::new();
        let publishers: Vec<_> = (0..3).map(|_| Home::new()).collect();
        for p in &publishers {
            p.dist.publish(fixture("1.0.0", false)).unwrap();
            ivy.dist.list(&p.mod_link(), "").unwrap();
            p.host.requests.lock().unwrap().clear();
        }
        let carol = Home::with_options(Options {
            listed_local: true,
            max_listed: if per_index { 512 } else { 2 },
            max_listed_per_index: if per_index { 2 } else { 128 },
            ..fast_options()
        });
        // DIST-F-44: three listed channels with `max_listed` 2 (all indexes), and again with
        // `max_listed_per_index` 2 (one index), give two read and one reported as skipped; the
        // left-out channel gets no request and no record. The other limits are not checked here.
        // DIST-F-49 (part): the listed channels read are within the channel limits; the limit on
        // the bases of a listed channel is checked by ac1_index_listed_base_limit_dist_f_49.
        let reports = carol.dist.choose_index(&ivy.link()).unwrap();
        assert_eq!(reports.len(), 3);
        assert_eq!(
            publishers
                .iter()
                .map(|p| p.host.count())
                .collect::<Vec<_>>(),
            [3, 3, 0]
        );
        let index = carol.dist.indexes().unwrap().remove(0);
        assert_eq!(index.mods, 2);
        assert_eq!(
            index.skipped,
            vec![Skipped {
                channel: publishers[2].dist.identity().unwrap(),
                cause: "over the listing limit"
            }]
        );
        assert!(
            carol.records()["channels"][publishers[2].dist.identity().unwrap().to_string()]
                .is_null()
        );
    }
}

#[test]
fn ac7_index_stale_mirror_dist_f_48_dist_f_49() {
    let alice = Home::new();
    let ivy = Home::new();
    let jay = Home::new();
    let carol = Home::new();
    let release = alice.dist.publish(fixture("1.0.0", false)).unwrap();
    let copy = tempfile::tempdir().unwrap();
    let copy_dir = crate::support::export_dir(copy.path());
    alice.dist.export(&copy_dir).unwrap();
    let stale = TestHost::serve(&copy_dir);
    let stale_link = Link::new(
        alice.dist.identity().unwrap(),
        &stale.url,
        Some(&"reading-list".parse().unwrap()),
    )
    .unwrap();
    ivy.dist.list(&stale_link, "old mirror").unwrap();
    jay.dist.list(&alice.mod_link(), "current").unwrap();
    carol.dist.choose_index(&ivy.link()).unwrap();
    alice
        .dist
        .withdraw(&release.info.reference, "gone")
        .unwrap();
    carol.dist.choose_index(&jay.link()).unwrap();
    // DIST-F-48 (part): the stale copy that Ivy's listing names does not decide the withdrawal:
    // the channel of Alice, read from her real base through Jay, does; the version and the bytes
    // are checked by ac2_index_listing_no_version_or_bytes_dist_f_48.
    // DIST-F-49 (part): the record keeps both bases of the listings, the real one first.
    let a = carol.dist.channel(&alice.dist.identity().unwrap()).unwrap();
    assert!(a.releases[0].withdrawn.is_some());
    assert!(a.last_success.is_some());
    assert_eq!(a.last_attempt, a.last_success);
    let records = carol.records();
    let a = &records["channels"][alice.dist.identity().unwrap().to_string()];
    assert_eq!(a["base"], alice.host.url);
    assert_eq!(a["bases"][0], alice.host.url);
    assert!(
        a["bases"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!(stale.url))
    );
    carol.dist.refresh();
    assert!(
        carol
            .dist
            .channel(&alice.dist.identity().unwrap())
            .unwrap()
            .releases[0]
            .withdrawn
            .is_some()
    );
}

#[test]
fn ac8_index_no_local_dist_f_49() {
    let alice = Home::new();
    let ivy = Home::new();
    alice.dist.publish(fixture("1.0.0", false)).unwrap();
    ivy.dist.list(&alice.mod_link(), "").unwrap();
    alice.host.requests.lock().unwrap().clear();
    // DIST-F-49 (part): a listed base on the local machine gets no request and is reported as
    // skipped with `listed_local` off; the local network is checked by
    // ac8_index_no_local_network_dist_f_49; a redirect of a listed read to a local address is
    // checked by the unit test s112_listed_redirects_to_local_ranges_stop_before_the_next_hop_dist_f_49
    // in src/http.rs (every test host here is on 127.0.0.1, itself local).
    let carol = Home::with_options(fast_options());
    let reports = carol.dist.choose_index(&ivy.link()).unwrap();
    assert_eq!(reports.len(), 1);
    assert_eq!(alice.host.count(), 0);
    assert_eq!(
        carol.dist.indexes().unwrap()[0].skipped,
        vec![Skipped {
            channel: alice.dist.identity().unwrap(),
            cause: "local address"
        }]
    );
    assert!(carol.records()["channels"][alice.dist.identity().unwrap().to_string()].is_null());
}

#[test]
fn ac8_index_no_local_network_dist_f_49() {
    let alice = Home::new();
    let bob = Home::new();
    let ivy = Home::new();
    alice.dist.publish(fixture("1.0.0", false)).unwrap();
    bob.dist.publish(fixture("1.0.0", false)).unwrap();
    let slug: Slug = "reading-list".parse().unwrap();
    // Ivy holds both channels already, so she signs the listings without reading their bases.
    for (home, base) in [(&alice, "http://192.168.0.1/"), (&bob, "http://10.0.0.1/")] {
        ivy.dist.follow(&home.link()).unwrap();
        ivy.dist
            .list(
                &Link::new(home.dist.identity().unwrap(), base, Some(&slug)).unwrap(),
                "",
            )
            .unwrap();
    }
    // DIST-F-49 (part): a listed base on the local network (192.168.0.1, 10.0.0.1) is skipped
    // like one on the local machine: with `listed_local` off it is reported as a local address
    // and gets no record (a request would have failed as a network error instead).
    let carol = Home::with_options(Options {
        connect_timeout: std::time::Duration::from_millis(300),
        ..fast_options()
    });
    let reports = carol.dist.choose_index(&ivy.link()).unwrap();
    assert_eq!(reports.len(), 1);
    let mut skipped = carol.dist.indexes().unwrap()[0].skipped.clone();
    skipped.sort_by_key(|s| s.channel);
    let mut expected = vec![
        Skipped {
            channel: alice.dist.identity().unwrap(),
            cause: "local address",
        },
        Skipped {
            channel: bob.dist.identity().unwrap(),
            cause: "local address",
        },
    ];
    expected.sort_by_key(|s| s.channel);
    assert_eq!(skipped, expected);
    for home in [&alice, &bob] {
        assert!(carol.records()["channels"][home.dist.identity().unwrap().to_string()].is_null());
    }
}

#[test]
fn ac1_index_listed_base_limit_dist_f_49() {
    let alice = Home::new();
    let ivy = Home::new();
    let carol = Home::new();
    let slugs = ["reading-list", "one", "two", "three", "four"];
    alice.dist.publish(fixture("1.0.0", false)).unwrap();
    for slug in &slugs[1..] {
        alice.dist.publish(named_fixture(slug, slug)).unwrap();
    }
    let hosts: Vec<_> = (0..5)
        .map(|_| TestHost::serve(&alice.dist.site_dir()))
        .collect();
    for (host, slug) in hosts.iter().zip(slugs) {
        ivy.dist
            .list(
                &Link::new(
                    alice.dist.identity().unwrap(),
                    &host.url,
                    Some(&slug.parse().unwrap()),
                )
                .unwrap(),
                "",
            )
            .unwrap();
    }
    for host in &hosts {
        host.requests.lock().unwrap().clear();
    }
    // DIST-F-49 (part): the base limit of a listed channel: of five bases that Ivy's listings
    // give for Alice, the record keeps four, each is read, and the fifth gets no request.
    carol.dist.choose_index(&ivy.link()).unwrap();
    let mut bases: Vec<String> = carol.records()["channels"]
        [alice.dist.identity().unwrap().to_string()]["bases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b.as_str().unwrap().to_owned())
        .collect();
    bases.sort();
    let mut first: Vec<_> = hosts[..4].iter().map(|h| h.url.clone()).collect();
    first.sort();
    assert_eq!(bases, first);
    assert!(hosts[..4].iter().all(|h| h.count() > 0));
    assert_eq!(hosts[4].count(), 0);
}

#[test]
fn ac9_index_own_skipped() {
    let ivy = Home::new();
    let carol = Home::new();
    carol.dist.publish(fixture("1.0.0", false)).unwrap();
    ivy.dist.list(&carol.mod_link(), "").unwrap();
    carol.host.requests.lock().unwrap().clear();
    let reports = carol.dist.choose_index(&ivy.link()).unwrap();
    assert_eq!(
        carol.dist.indexes().unwrap()[0].skipped,
        vec![Skipped {
            channel: carol.dist.identity().unwrap(),
            cause: "own channel"
        }]
    );
    assert_eq!(carol.host.count(), 0);
    assert_eq!(reports.len(), 1);
    assert!(carol.records()["channels"][carol.dist.identity().unwrap().to_string()].is_null());
    assert!(carol.dist.own().unwrap().listed_by.is_empty());
}

#[test]
fn ac10_index_base_followed_wins() {
    let alice = Home::new();
    let ivy = Home::new();
    let carol = Home::new();
    alice.dist.publish(fixture("1.0.0", false)).unwrap();
    let mirror_dir = tempfile::tempdir().unwrap();
    let mirror_dir_dir = crate::support::export_dir(mirror_dir.path());
    alice.dist.export(&mirror_dir_dir).unwrap();
    let mirror = TestHost::serve(&mirror_dir_dir);
    ivy.dist
        .list(
            &Link::new(
                alice.dist.identity().unwrap(),
                &mirror.url,
                Some(&"reading-list".parse().unwrap()),
            )
            .unwrap(),
            "",
        )
        .unwrap();
    carol.dist.follow(&alice.link()).unwrap();
    mirror.requests.lock().unwrap().clear();
    carol.dist.choose_index(&ivy.link()).unwrap();
    carol.dist.refresh();
    assert_eq!(
        carol.records()["channels"][alice.dist.identity().unwrap().to_string()]["base"],
        alice.host.url
    );
    assert_eq!(mirror.count(), 0);
    assert_eq!(carol.dist.followed().unwrap().len(), 1);
}

#[test]
fn ac11_index_drop() {
    for followed in [false, true] {
        let alice = Home::new();
        let ivy = Home::new();
        let carol = Home::new();
        alice.dist.publish(fixture("1.0.0", false)).unwrap();
        ivy.dist.list(&alice.mod_link(), "").unwrap();
        carol.dist.choose_index(&ivy.link()).unwrap();
        if followed {
            carol.dist.follow(&ivy.link()).unwrap();
        }
        carol
            .dist
            .drop_index(&ivy.dist.identity().unwrap())
            .unwrap();
        assert!(carol.dist.indexes().unwrap().is_empty());
        let records = carol.records();
        assert!(records["channels"][alice.dist.identity().unwrap().to_string()].is_null());
        if followed {
            assert_eq!(
                records["channels"][ivy.dist.identity().unwrap().to_string()]["followed"],
                true
            );
        } else {
            assert!(records["channels"][ivy.dist.identity().unwrap().to_string()].is_null());
        }
        for key in [
            ivy.dist.identity().unwrap(),
            alice.dist.identity().unwrap(),
            carol.dist.identity().unwrap(),
        ] {
            assert!(
                matches!(carol.dist.drop_index(&key), Err(DistError::NotIndex {channel}) if channel == key)
            );
        }
    }
}

#[test]
fn ac12_refresh_pass_order() {
    let ivy = Home::new();
    let jay = Home::new();
    let alice = Home::new();
    let ken = Home::new();
    let carol = Home::new();
    alice.dist.publish(fixture("1.0.0", false)).unwrap();
    ken.dist.publish(fixture("1.0.0", false)).unwrap();
    jay.dist.list(&ken.mod_link(), "Ken").unwrap();
    ivy.dist.list(&alice.mod_link(), "Alice").unwrap();
    ivy.dist.include(&jay.link(), "Jay").unwrap();
    // Ken occurs in both an include's list and Carol's own list: one read in pass b.
    carol.dist.list(&ken.mod_link(), "Ken too").unwrap();
    carol.dist.choose_index(&ivy.link()).unwrap();
    let mut pass_b = vec![
        alice.dist.identity().unwrap(),
        jay.dist.identity().unwrap(),
        ken.dist.identity().unwrap(),
    ];
    pass_b.sort();
    let mut expected = vec![ivy.dist.identity().unwrap()];
    expected.extend(pass_b);
    for p in [&ivy, &jay, &alice, &ken] {
        p.host.requests.lock().unwrap().clear();
    }
    assert_eq!(
        carol
            .dist
            .refresh()
            .iter()
            .map(|r| r.channel)
            .collect::<Vec<_>>(),
        expected
    );
    for p in [&ivy, &jay, &alice, &ken] {
        assert_eq!(*p.host.requests.lock().unwrap(), ["/head"]);
    }
    carol
        .dist
        .unlist(&carol.dist.own().unwrap().listings[0].entry)
        .unwrap();
    carol.dist.follow(&alice.link()).unwrap();
    let mut pass_a = vec![ivy.dist.identity().unwrap(), alice.dist.identity().unwrap()];
    pass_a.sort();
    let mut expected = pass_a;
    expected.extend([jay.dist.identity().unwrap(), ken.dist.identity().unwrap()]);
    assert_eq!(
        carol
            .dist
            .refresh()
            .iter()
            .map(|r| r.channel)
            .collect::<Vec<_>>(),
        expected
    );
}

#[test]
fn ac13_step3_records_and_unfollow() {
    let alice = Home::new();
    let ivy = Home::new();
    let carol = Home::new();
    alice.dist.publish(fixture("1.0.0", false)).unwrap();
    let key = alice.dist.identity().unwrap().to_string();
    let path = carol.dir.path().join("dist/follows.json");
    let legacy = serde_json::json!({"version":1,"channels":{key.clone():{"base":alice.host.url,"followed_at":1,"last_attempt":2,"last_success":2}}});
    std::fs::write(&path, serde_json::to_vec(&legacy).unwrap()).unwrap();
    drop(carol.dist);
    let dist = Dist::open(
        carol.dir.path(),
        Arc::new(RecordingConfirm::new([])),
        Options {
            listed_local: true,
            ..fast_options()
        },
    )
    .unwrap();
    assert_eq!(dist.followed().unwrap().len(), 1);
    assert!(dist.indexes().unwrap().is_empty());
    assert_eq!(dist.refresh().len(), 1);
    ivy.dist.list(&alice.mod_link(), "").unwrap();
    dist.choose_index(&ivy.link()).unwrap();
    dist.follow(&ivy.link()).unwrap();
    dist.unfollow(&ivy.dist.identity().unwrap()).unwrap();
    assert_eq!(dist.indexes().unwrap().len(), 1);
    dist.unfollow(&alice.dist.identity().unwrap()).unwrap();
    let records: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(records["channels"][&key]["followed"], false);
    assert!(matches!(
        dist.unfollow(&alice.dist.identity().unwrap()),
        Err(DistError::NothingToUnfollow { channel }) if channel == alice.dist.identity().unwrap()
    ));
    let stranger = PublicKey::from_bytes(&[9; 32]).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    assert!(matches!(
        dist.unfollow(&stranger),
        Err(DistError::NothingToUnfollow { channel }) if channel == stranger
    ));
    assert!(matches!(
        dist.unfollow(&alice.dist.identity().unwrap()),
        Err(DistError::NothingToUnfollow { .. })
    ));
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert_eq!(dist.refresh().len(), 2);
}

#[test]
fn ac6_index_entry_cap() {
    let alice = Home::new();
    let ivy = Home::new();
    alice.dist.publish(fixture("1.0.0", false)).unwrap();
    alice.dist.set_name("New name").unwrap();
    ivy.dist.list(&alice.mod_link(), "").unwrap();
    alice.host.requests.lock().unwrap().clear();
    let carol = Home::with_options(Options {
        listed_local: true,
        max_listed_entries: 1,
        ..fast_options()
    });
    let reports = carol.dist.choose_index(&ivy.link()).unwrap();
    assert!(matches!(
        reports[1].outcome,
        Outcome::Failed {
            cause: DistError::TooManyEntries { .. }
        }
    ));
    assert_eq!(
        *alice.host.requests.lock().unwrap(),
        ["/head", "/entries/0"]
    );
    assert_eq!(
        carol
            .dist
            .channel(&alice.dist.identity().unwrap())
            .unwrap()
            .head,
        Some(0)
    );
    assert_eq!(
        carol
            .dist
            .channel(&alice.dist.identity().unwrap())
            .unwrap()
            .last_success,
        None
    );
    alice.host.requests.lock().unwrap().clear();
    let r = carol
        .dist
        .refresh_channel(&alice.dist.identity().unwrap())
        .unwrap();
    assert!(matches!(
        r.outcome,
        Outcome::Failed {
            cause: DistError::TooManyEntries { .. }
        }
    ));
    assert_eq!(
        *alice.host.requests.lock().unwrap(),
        ["/head", "/entries/1"]
    );
}

#[test]
fn ac7_index_behind_falls_back() {
    let alice = Home::new();
    let ivy = Home::new();
    let jay = Home::new();
    let carol = Home::new();
    let release = alice.dist.publish(fixture("1.0.0", false)).unwrap();
    let copy = tempfile::tempdir().unwrap();
    let copy_dir = crate::support::export_dir(copy.path());
    alice.dist.export(&copy_dir).unwrap();
    let stale = TestHost::serve(&copy_dir);
    ivy.dist
        .list(
            &Link::new(
                alice.dist.identity().unwrap(),
                &stale.url,
                Some(&"reading-list".parse().unwrap()),
            )
            .unwrap(),
            "",
        )
        .unwrap();
    jay.dist.list(&alice.mod_link(), "").unwrap();
    alice
        .dist
        .withdraw(&release.info.reference, "gone")
        .unwrap();
    carol.dist.choose_index(&jay.link()).unwrap();
    carol.dist.choose_index(&ivy.link()).unwrap();
    let path = carol.dir.path().join("dist/follows.json");
    let mut records = carol.records();
    let a = &mut records["channels"][alice.dist.identity().unwrap().to_string()];
    a["base"] = serde_json::json!(stale.url);
    a["bases"] = serde_json::json!([stale.url, alice.host.url]);
    std::fs::write(&path, serde_json::to_vec(&records).unwrap()).unwrap();
    drop(carol.dist);
    let dist = Dist::open(
        carol.dir.path(),
        Arc::new(RecordingConfirm::new([])),
        Options {
            listed_local: true,
            ..fast_options()
        },
    )
    .unwrap();
    let old_count = stale.count();
    let current_count = alice.host.count();
    assert!(matches!(
        dist.refresh_channel(&alice.dist.identity().unwrap())
            .unwrap()
            .outcome,
        Outcome::Current { head: 2 }
    ));
    assert_eq!(stale.count(), old_count + 1);
    assert_eq!(alice.host.count(), current_count + 1);
    let view = dist.channel(&alice.dist.identity().unwrap()).unwrap();
    assert_eq!(view.last_attempt, view.last_success);
    assert_eq!(view.base.as_deref(), Some(alice.host.url.as_str()));
}

#[test]
fn ac3_index_mod_count_includes_whole_channels() {
    let ivy = Home::new();
    let jay = Home::new();
    let carol = Home::new();
    ivy.dist.publish(fixture("1.0.0", false)).unwrap();
    ivy.dist.publish(fixture("1.1.0", false)).unwrap();
    let jr = jay.dist.publish(fixture("1.0.0", false)).unwrap();
    ivy.dist.include(&jay.link(), "").unwrap();
    ivy.dist.list(&jay.mod_link(), "same mod").unwrap();
    carol.dist.choose_index(&ivy.link()).unwrap();
    assert_eq!(carol.dist.indexes().unwrap()[0].mods, 2);
    jay.dist.withdraw(&jr.info.reference, "gone").unwrap();
    carol.dist.refresh();
    assert_eq!(carol.dist.indexes().unwrap()[0].mods, 1);
}

#[test]
fn ac1_index_skipped_once() {
    let alice = Home::new();
    let ivy = Home::new();
    let carol = Home::with_options(fast_options());
    alice.dist.publish(fixture("1.0.0", false)).unwrap();
    ivy.dist.list(&alice.mod_link(), "").unwrap();
    ivy.dist.include(&alice.link(), "").unwrap();
    alice.host.requests.lock().unwrap().clear();
    carol.dist.choose_index(&ivy.link()).unwrap();
    assert_eq!(alice.host.count(), 0);
    assert_eq!(
        carol.dist.indexes().unwrap()[0].skipped,
        vec![Skipped {
            channel: alice.dist.identity().unwrap(),
            cause: "local address"
        }]
    );
}

#[test]
fn ac6_index_cap_across_passes() {
    let ivy = Home::new();
    let other = Home::new();
    let jay = Home::new();
    let lou = Home::new();
    let alice = Home::new();
    let (first, second) = if ivy.dist.identity().unwrap() < other.dist.identity().unwrap() {
        (&ivy, &other)
    } else {
        (&other, &ivy)
    };
    first.dist.include(&jay.link(), "").unwrap();
    second.dist.include(&lou.link(), "").unwrap();
    let carol = Home::with_options(Options {
        listed_local: true,
        max_listed: 2,
        ..fast_options()
    });
    carol.dist.choose_index(&first.link()).unwrap();
    carol.dist.choose_index(&second.link()).unwrap();
    alice.dist.publish(fixture("1.0.0", false)).unwrap();
    jay.dist.list(&alice.mod_link(), "new").unwrap();
    for h in [&jay, &lou, &alice] {
        h.host.requests.lock().unwrap().clear();
    }
    let reports = carol.dist.refresh();
    assert_eq!(reports.len(), 4);
    assert_eq!(
        jay.host
            .requests
            .lock()
            .unwrap()
            .iter()
            .filter(|p| p.as_str() == "/head")
            .count(),
        1
    );
    assert_eq!(lou.host.count(), 1);
    assert_eq!(alice.host.count(), 0);
    assert!(carol.records()["channels"][alice.dist.identity().unwrap().to_string()].is_null());
    // The new listing is eligible on the next refresh, still within the cap.
    let reports = carol.dist.refresh();
    assert_eq!(reports.len(), 4);
    assert!(
        carol
            .dist
            .channel(&alice.dist.identity().unwrap())
            .unwrap()
            .head
            .is_some()
    );
}

#[test]
fn ac8_index_local_check_after_reopen() {
    let alice = Home::new();
    let ivy = Home::new();
    let carol = Home::new();
    alice.dist.publish(fixture("1.0.0", false)).unwrap();
    ivy.dist.list(&alice.mod_link(), "").unwrap();
    carol.dist.choose_index(&ivy.link()).unwrap();
    drop(carol.dist);
    let dist = open(carol.dir.path());
    alice.host.requests.lock().unwrap().clear();
    let report = dist
        .refresh_channel(&alice.dist.identity().unwrap())
        .unwrap();
    assert!(matches!(report.outcome, Outcome::Failed { .. }));
    assert_eq!(alice.host.count(), 0);
    dist.refresh();
    assert_eq!(alice.host.count(), 0);
}

/// Participant links use the regular cap for both new and already listed bases.
#[test]
fn ac6_explicit_links_use_regular_entry_cap() {
    for (choose, at_listed) in [(false, false), (true, false), (false, true), (true, true)] {
        let alice = Home::new();
        let ivy = Home::new();
        alice.dist.publish(fixture("1.0.0", false)).unwrap();
        alice.dist.set_name("Alice").unwrap();
        let copy = tempfile::tempdir().unwrap();
        let copy_dir = crate::support::export_dir(copy.path());
        alice.dist.export(&copy_dir).unwrap();
        let mirror = TestHost::serve(&copy_dir);
        let key = alice.dist.identity().unwrap();
        let listed = if at_listed {
            alice.mod_link()
        } else {
            Link::new(key, &mirror.url, Some(&"reading-list".parse().unwrap())).unwrap()
        };
        ivy.dist.list(&listed, "").unwrap();
        let carol = Home::with_options(Options {
            listed_local: true,
            max_listed_entries: 0,
            ..fast_options()
        });
        carol.dist.choose_index(&ivy.link()).unwrap();
        let got = if choose {
            carol.dist.choose_index(&alice.link()).map(|_| ())
        } else {
            carol.dist.follow(&alice.link()).map(|_| ())
        };
        got.unwrap();
        assert_eq!(carol.dist.channel(&key).unwrap().head, Some(2));
    }
}

#[test]
fn ac13_record_bases_validated_on_open() {
    let alice = Home::new();
    let ivy = Home::new();
    let carol = Home::new();
    alice.dist.publish(fixture("1.0.0", false)).unwrap();
    ivy.dist.list(&alice.mod_link(), "").unwrap();
    carol.dist.choose_index(&ivy.link()).unwrap();
    let path = carol.dir.path().join("dist/follows.json");
    let mut records = carol.records();
    records["channels"][alice.dist.identity().unwrap().to_string()]["bases"] =
        serde_json::json!(["file:///tmp/"]);
    std::fs::write(&path, serde_json::to_vec(&records).unwrap()).unwrap();
    drop(carol.dist);
    assert!(matches!(
        Dist::open(
            carol.dir.path(),
            Arc::new(RecordingConfirm::new([])),
            fast_options()
        ),
        Err(DistError::Corrupt { .. })
    ));
}

#[test]
fn ac7_index_stale_mirror_after_outage_dist_f_49() {
    let alice = Home::new();
    let jay = Home::new();
    let ivy = Home::new();
    let carol = Home::new();
    let release = alice.dist.publish(fixture("1.0.0", false)).unwrap();
    let copy = tempfile::tempdir().unwrap();
    let copy_dir = crate::support::export_dir(copy.path());
    alice.dist.export(&copy_dir).unwrap();
    let mirror = TestHost::serve(&copy_dir);
    jay.dist.list(&alice.mod_link(), "real").unwrap();
    ivy.dist
        .list(
            &Link::new(
                alice.dist.identity().unwrap(),
                &mirror.url,
                Some(&"reading-list".parse().unwrap()),
            )
            .unwrap(),
            "mirror",
        )
        .unwrap();
    carol.dist.choose_index(&jay.link()).unwrap();
    carol.dist.choose_index(&ivy.link()).unwrap();
    let head = std::fs::read(alice.dist.site_dir().join("head")).unwrap();
    std::fs::remove_file(alice.dist.site_dir().join("head")).unwrap();
    let reports = carol.dist.refresh();
    assert!(matches!(
        reports
            .iter()
            .find(|r| r.channel == alice.dist.identity().unwrap())
            .unwrap()
            .outcome,
        Outcome::Current { head: 1 }
    ));
    assert_eq!(
        carol.records()["channels"][alice.dist.identity().unwrap().to_string()]["bases"][0],
        mirror.url
    );
    std::fs::write(alice.dist.site_dir().join("head"), head).unwrap();
    alice
        .dist
        .withdraw(&release.info.reference, "gone")
        .unwrap();
    alice.host.requests.lock().unwrap().clear();
    mirror.requests.lock().unwrap().clear();
    for _ in 0..3 {
        carol.dist.refresh();
    }
    // DIST-F-49 (part): each of three refreshes reads the head from both listed bases (the real
    // one and the mirror); the channel limits are checked by ac1_index_cap_dist_f_44_dist_f_49,
    // the base limit of a listed channel by ac1_index_listed_base_limit_dist_f_49.
    let view = carol.dist.channel(&alice.dist.identity().unwrap()).unwrap();
    assert!(view.releases[0].withdrawn.is_some());
    assert_eq!(view.last_attempt, view.last_success);
    assert_eq!(view.base.as_deref(), Some(alice.host.url.as_str()));
    assert_eq!(
        alice
            .host
            .requests
            .lock()
            .unwrap()
            .iter()
            .filter(|p| p.as_str() == "/head")
            .count(),
        3
    );
    assert_eq!(
        mirror
            .requests
            .lock()
            .unwrap()
            .iter()
            .filter(|p| p.as_str() == "/head")
            .count(),
        3
    );
}

#[test]
fn ac12_refresh_listed_failure_has_listed_key() {
    let alice = Home::new();
    let ivy = Home::new();
    let carol = Home::new();
    alice.dist.publish(fixture("1.0.0", false)).unwrap();
    ivy.dist.list(&alice.mod_link(), "").unwrap();
    carol.dist.choose_index(&ivy.link()).unwrap();
    // An unwritable record destination makes the listed-record sync fail.
    let path = carol.dir.path().join("dist/follows.json");
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    let reports = carol.dist.refresh();
    assert_eq!(
        reports.iter().map(|r| r.channel).collect::<Vec<_>>(),
        [ivy.dist.identity().unwrap(), alice.dist.identity().unwrap()]
    );
    assert!(
        matches!(&reports[1].outcome, Outcome::Failed {cause: DistError::ExportConflict {path: failed, ..}} if failed == &path)
    );
    assert!(
        reports
            .iter()
            .all(|r| r.channel != carol.dist.identity().unwrap())
    );
}

#[test]
fn ac7_index_equal_heads_keep_first_base() {
    let alice = Home::new();
    let ivy = Home::new();
    let jay = Home::new();
    let carol = Home::new();
    alice.dist.publish(fixture("1.0.0", false)).unwrap();
    let copy = tempfile::tempdir().unwrap();
    let copy_dir = crate::support::export_dir(copy.path());
    alice.dist.export(&copy_dir).unwrap();
    let mirror = TestHost::serve(&copy_dir);
    let slug = "reading-list".parse().unwrap();
    let mirror_link = Link::new(alice.dist.identity().unwrap(), &mirror.url, Some(&slug)).unwrap();
    ivy.dist.list(&mirror_link, "").unwrap();
    jay.dist.list(&alice.mod_link(), "").unwrap();
    carol.dist.choose_index(&ivy.link()).unwrap();
    carol.dist.choose_index(&jay.link()).unwrap();
    let key = alice.dist.identity().unwrap().to_string();
    let bases = carol.records()["channels"][&key]["bases"].clone();
    assert_eq!(bases.as_array().unwrap().len(), 2);
    let (a, m) = (alice.host.count(), mirror.count());
    for _ in 0..2 {
        carol.dist.refresh();
        // Both bases serve head 1: every base is read, the first read keeps the front.
        assert_eq!(carol.records()["channels"][&key]["bases"], bases);
    }
    assert!(alice.host.count() > a && mirror.count() > m);
}

#[test]
fn ac1_skipped_walk_order() {
    let ivy = Home::new();
    let alice = Home::new();
    let bob = Home::new();
    let carol = Home::with_options(fast_options());
    for home in [&alice, &bob, &carol] {
        home.dist.publish(fixture("1.0.0", false)).unwrap();
    }
    let (first, second) = if alice.dist.identity().unwrap() > bob.dist.identity().unwrap() {
        (&alice, &bob)
    } else {
        (&bob, &alice)
    };
    ivy.dist.list(&first.mod_link(), "first").unwrap();
    ivy.dist.list(&carol.mod_link(), "own").unwrap();
    ivy.dist.list(&second.mod_link(), "second").unwrap();
    ivy.dist.include(&first.link(), "duplicate").unwrap();
    for home in [&alice, &bob, &carol] {
        home.host.requests.lock().unwrap().clear();
    }
    carol.dist.choose_index(&ivy.link()).unwrap();
    assert_eq!(
        carol.dist.indexes().unwrap()[0].skipped,
        vec![
            Skipped {
                channel: first.dist.identity().unwrap(),
                cause: "local address"
            },
            Skipped {
                channel: carol.dist.identity().unwrap(),
                cause: "own channel"
            },
            Skipped {
                channel: second.dist.identity().unwrap(),
                cause: "local address"
            },
        ]
    );
    for home in [&alice, &bob, &carol] {
        assert_eq!(home.host.count(), 0);
    }
}
