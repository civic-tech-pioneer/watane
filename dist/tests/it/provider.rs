#![allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::support;
use support::*;
use watane_dist::*;

fn reference(home: &SearchHome, slug: &str) -> ReleaseRef {
    format!("{}/{slug}@0.1.0", home.dist.identity().unwrap())
        .parse()
        .unwrap()
}
fn records(home: &SearchHome) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(home.dir.path().join("dist/follows.json")).unwrap())
        .unwrap()
}
fn setup() -> (SearchHome, SearchHome, SearchHome, PackageId) {
    let carol = SearchHome::new("Carol");
    let dave = SearchHome::new("Dave");
    let eve = SearchHome::new("Eve");
    let bytes = named_fixture("ratings", "Ratings");
    let id = PackageId::of(&bytes);
    carol.dist.publish(bytes).unwrap();
    dave.dist
        .list(&carol.link(Some("ratings")), "provider")
        .unwrap();
    eve.dist.follow(&dave.link(None)).unwrap();
    (carol, dave, eve, id)
}
#[test]
fn ac1_provider_from_listing_dist_f_50_dist_f_52() {
    let (carol, dave, eve, id) = setup();
    // DIST-F-50 (part): a channel with no record is read from the base that a followed channel's
    // listing names for its key, and the package is given; the channel of the release that
    // needs it is checked by ac4_provider_trust_order_dist_f_50, the own channel by
    // ac4_cache_hit_no_record_skips_dead_base_dist_f_50; a chosen index and a listed channel as
    // the source of the base that serves are checked by
    // ac1_provider_from_index_or_listed_channel_dist_f_50.
    // DIST-F-52: the fetched release comes with the link of its publisher's channel at the base
    // it was read from, with the slug of the release.
    let got = eve.dist.fetch(&reference(&carol, "ratings")).unwrap();
    assert_eq!(got.package.id(), id);
    assert_eq!(got.link, Some(carol.link(Some("ratings"))));
    assert!(
        records(&eve)["channels"]
            .get(carol.dist.identity().unwrap().to_string())
            .is_none()
    );
    assert_eq!(
        eve.dist
            .followed()
            .unwrap()
            .iter()
            .map(|v| v.channel)
            .collect::<Vec<_>>(),
        [dave.dist.identity().unwrap()]
    );
    assert!(
        eve.dist
            .search(&Query {
                text: "ratings".into(),
                ..Default::default()
            })
            .unwrap()
            .is_empty()
    );
    let host = carol.host.as_ref().unwrap();
    let paths = host.requests.lock().unwrap();
    assert_eq!(
        paths
            .iter()
            .filter(|p| *p == &format!("/packages/{id}"))
            .count(),
        1
    );
}
#[test]
fn ac2_provider_wrong_channel_dist_f_50() {
    let carol = SearchHome::new("Carol");
    let mallory = SearchHome::new("Mallory");
    let dave = SearchHome::new("Dave");
    let eve = SearchHome::new("Eve");
    carol
        .dist
        .publish(named_fixture("ratings", "Ratings"))
        .unwrap();
    dave.dist.follow(&carol.link(None)).unwrap();
    let wrong = Link::new(
        carol.dist.identity().unwrap(),
        &mallory.url,
        Some(&"ratings".parse().unwrap()),
    )
    .unwrap();
    dave.dist.list(&wrong, "provider").unwrap();
    eve.dist.follow(&dave.link(None)).unwrap();
    // DIST-F-50 (part): the channel read from a listed base is verified against the key of the
    // release: a base that serves another key's channel fails the fetch as `WrongChannel`, with
    // no package and no head of the other key kept.
    assert!(
        matches!(eve.dist.fetch(&reference(&carol, "ratings")), Err(DistError::WrongChannel { expected, found, .. }) if expected == carol.dist.identity().unwrap() && found == mallory.dist.identity().unwrap())
    );
    assert_eq!(
        std::fs::read_dir(eve.dir.path().join("dist/packages"))
            .unwrap()
            .count(),
        0
    );
    assert!(
        eve.dist
            .channel(&mallory.dist.identity().unwrap())
            .unwrap()
            .head
            .is_none()
    );
}
#[test]
fn ac3_provider_no_hint_dist_f_50_dist_f_51() {
    let carol = SearchHome::new("Carol");
    let dave = SearchHome::new("Dave");
    let eve = SearchHome::new("Eve");
    eve.dist.follow(&dave.link(None)).unwrap();
    // DIST-F-51: when no base is named for the key, the fetch is refused, the text says that
    // no followed channel, chosen index or listing names where the key publishes, and no
    // request is made; a listed base on the local machine is refused the same way, with the
    // text naming the local address, and gets no request.
    let error = eve.dist.fetch(&reference(&carol, "ratings")).unwrap_err();
    assert!(
        matches!(error, DistError::NotFollowed { channel, local_only: false } if channel == carol.dist.identity().unwrap())
    );
    let text = error.to_string();
    assert!(text.contains("no followed channel, chosen index or listing names a base"));
    assert!(text.contains("follow the publisher's link"));
    assert_eq!(carol.host.as_ref().unwrap().count(), 0);
    carol
        .dist
        .publish(named_fixture("ratings", "Ratings"))
        .unwrap();
    dave.dist
        .list(&carol.link(Some("ratings")), "provider")
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let restricted = open(dir.path());
    restricted.follow(&dave.link(None)).unwrap();
    let before = carol.host.as_ref().unwrap().count();
    // DIST-F-50 (part): the local-address rule of a listed channel: a base on the local machine
    // that a followed channel lists gets no request; the order and the limit are checked by the
    // trust-order and cap tests.
    let error = restricted.fetch(&reference(&carol, "ratings")).unwrap_err();
    assert!(
        matches!(error, DistError::NotFollowed { channel, local_only: true } if channel == carol.dist.identity().unwrap())
    );
    let text = error.to_string();
    assert!(text.contains("local address"));
    assert!(!text.contains("no followed channel, chosen index or listing names a base"));
    assert!(text.contains("follow the publisher's link"));
    assert_eq!(carol.host.as_ref().unwrap().count(), before);
}
#[test]
fn ac4_provider_trust_order_dist_f_50() {
    let carol = SearchHome::new("Carol");
    let gil = SearchHome::new("Gil");
    let first = SearchHome::new("First");
    let second = SearchHome::new("Second");
    let (dave, zed) = if first.dist.identity().unwrap() > second.dist.identity().unwrap() {
        (first, second)
    } else {
        (second, first)
    };
    dave.dist.set_name("Dave").unwrap();
    zed.dist.set_name("Zed").unwrap();
    let eve = SearchHome::new("Eve");
    gil.dist.publish(named_fixture("tags", "Tags")).unwrap();
    carol
        .dist
        .list(&gil.link(Some("tags")), "nested provider")
        .unwrap();
    for slug in ["ratings", "one", "two", "three"] {
        carol.dist.publish(named_fixture(slug, slug)).unwrap();
    }
    zed.dist.follow(&carol.link(None)).unwrap();
    let empty = tempfile::tempdir().unwrap();
    let dead: Vec<_> = (0..4).map(|_| TestHost::serve(empty.path())).collect();
    for (host, slug) in dead.iter().zip(["ratings", "one", "two", "three"]) {
        zed.dist
            .list(
                &Link::new(
                    carol.dist.identity().unwrap(),
                    &host.url,
                    Some(&slug.parse().unwrap()),
                )
                .unwrap(),
                "dead",
            )
            .unwrap();
    }
    dave.dist
        .list(&carol.link(Some("ratings")), "real")
        .unwrap();
    eve.dist.follow(&dave.link(None)).unwrap();
    eve.dist.choose_index(&zed.link(None)).unwrap();
    let before = records(&eve)["channels"][carol.dist.identity().unwrap().to_string()].clone();
    assert_eq!(
        before["bases"],
        serde_json::json!(dead.iter().map(|h| &h.url).collect::<Vec<_>>())
    );
    assert!(before["last_attempt"].is_u64());
    assert!(before["last_success"].is_null());
    carol
        .host
        .as_ref()
        .unwrap()
        .request_times
        .lock()
        .unwrap()
        .clear();
    for h in &dead {
        h.request_times.lock().unwrap().clear();
    }
    // DIST-F-50 (part): the base that Dave lists is tried before the four dead bases of the
    // chosen index Zed (whose key sorts first), and no dead base is read. Dave is both the
    // channel of the release that needs it and followed, so the test does not tell which of the
    // two rules puts him first (ac4_provider_consumer_first_dist_f_50 does); the order among the
    // own, followed and listed channels is not checked; the limit is checked by
    // ac5_provider_cap_four_dist_f_50 and the local-address rule by
    // ac3_provider_no_hint_dist_f_50_dist_f_51.
    let got = eve
        .dist
        .fetch_for(
            &reference(&carol, "ratings"),
            Some(&dave.dist.identity().unwrap()),
        )
        .unwrap();
    assert_eq!(got.link, Some(carol.link(Some("ratings"))));
    let first = carol.host.as_ref().unwrap().request_times.lock().unwrap()[0];
    for h in &dead {
        if let Some(time) = h.request_times.lock().unwrap().first() {
            assert!(first < *time);
        }
    }
    assert_eq!(
        dead.iter()
            .filter(|h| !h.request_times.lock().unwrap().is_empty())
            .count(),
        // 5.11 step 3 amendment (DD-32): the first base serves, so no dead base is read.
        0
    );
    let after = records(&eve)["channels"][carol.dist.identity().unwrap().to_string()].clone();
    assert_eq!(after, before);
    let nested = eve
        .dist
        .fetch_for(
            &reference(&gil, "tags"),
            Some(&carol.dist.identity().unwrap()),
        )
        .unwrap();
    assert_eq!(nested.link, Some(gil.link(Some("tags"))));
}
#[test]
fn ac5_provider_cap_four_dist_f_50() {
    let carol = SearchHome::new("Carol");
    let dave = SearchHome::new("Dave");
    let eve = SearchHome::new("Eve");
    let slugs = ["ratings", "one", "two", "three", "four"];
    for slug in slugs {
        carol.dist.publish(named_fixture(slug, slug)).unwrap();
    }
    dave.dist.follow(&carol.link(None)).unwrap();
    let empty = tempfile::tempdir().unwrap();
    let hosts: Vec<_> = (0..5).map(|_| TestHost::serve(empty.path())).collect();
    for (host, slug) in hosts.iter().zip(slugs) {
        dave.dist
            .list(
                &Link::new(
                    carol.dist.identity().unwrap(),
                    &host.url,
                    Some(&slug.parse().unwrap()),
                )
                .unwrap(),
                "hint",
            )
            .unwrap();
    }
    eve.dist.follow(&dave.link(None)).unwrap();
    // DIST-F-50 (part): of five listed bases, only the first four are read (one head request
    // each) and the fifth gets none; the order and the local-address rule are checked by the
    // trust-order and no-hint tests.
    assert!(matches!(
        eve.dist.fetch(&reference(&carol, "ratings")),
        Err(DistError::NotFound { .. })
    ));
    assert!(
        hosts[..4]
            .iter()
            .all(|h| h.requests.lock().unwrap().as_slice() == ["/head"])
    );
    assert_eq!(hosts[4].count(), 0);
}
/// A home whose choices read at most `max_listed` channels because of listings.
fn limited(name: &str, max_listed: usize) -> SearchHome {
    let dir = tempfile::tempdir().unwrap();
    let dist = Dist::open(
        dir.path(),
        std::sync::Arc::new(RecordingConfirm::new(std::iter::repeat_n(
            Decision::Approve,
            50,
        ))),
        Options {
            listed_local: true,
            max_listed,
            ..fast_options()
        },
    )
    .unwrap();
    dist.set_name(name).unwrap();
    SearchHome {
        dist,
        host: None,
        dir,
        url: String::new(),
    }
}
#[test]
fn ac1_provider_from_index_or_listed_channel_dist_f_50() {
    for through_listed in [false, true] {
        let carol = SearchHome::new("Carol");
        let zed = SearchHome::new("Zed");
        let yan = SearchHome::new("Yan");
        let bytes = named_fixture("ratings", "Ratings");
        let id = PackageId::of(&bytes);
        carol.dist.publish(bytes).unwrap();
        let eve = if through_listed {
            // Zed includes Yan, Yan lists Carol: with one listed read, Yan is read and Carol not.
            yan.dist
                .list(&carol.link(Some("ratings")), "provider")
                .unwrap();
            zed.dist.include(&yan.link(None), "Yan").unwrap();
            limited("Eve", 1)
        } else {
            zed.dist
                .list(&carol.link(Some("ratings")), "provider")
                .unwrap();
            limited("Eve", 0)
        };
        eve.dist.choose_index(&zed.link(None)).unwrap();
        let channels = records(&eve)["channels"].clone();
        assert!(
            channels
                .get(carol.dist.identity().unwrap().to_string())
                .is_none()
        );
        assert_eq!(
            channels
                .get(yan.dist.identity().unwrap().to_string())
                .is_some(),
            through_listed
        );
        // DIST-F-50 (part): a channel with no record is read from the base that a chosen
        // index's `list` statement names for its key, and again from the base that a listed
        // channel's `list` statement names (Yan, read because Zed includes him), with Eve
        // following no channel; the package is given with that base and no record is made.
        let got = eve.dist.fetch(&reference(&carol, "ratings")).unwrap();
        assert_eq!(got.package.id(), id);
        assert_eq!(got.link, Some(carol.link(Some("ratings"))));
        assert!(
            records(&eve)["channels"]
                .get(carol.dist.identity().unwrap().to_string())
                .is_none()
        );
    }
}
#[test]
fn ac4_provider_consumer_first_dist_f_50() {
    let carol = SearchHome::new("Carol");
    let fay = SearchHome::new("Fay");
    let dave = SearchHome::new("Dave");
    let slugs = ["ratings", "one", "two", "three"];
    for slug in slugs {
        carol.dist.publish(named_fixture(slug, slug)).unwrap();
    }
    fay.dist.follow(&carol.link(None)).unwrap();
    let empty = tempfile::tempdir().unwrap();
    let dead: Vec<_> = (0..4).map(|_| TestHost::serve(empty.path())).collect();
    for (host, slug) in dead.iter().zip(slugs) {
        fay.dist
            .list(
                &Link::new(
                    carol.dist.identity().unwrap(),
                    &host.url,
                    Some(&slug.parse().unwrap()),
                )
                .unwrap(),
                "dead",
            )
            .unwrap();
    }
    dave.dist
        .list(&carol.link(Some("ratings")), "real")
        .unwrap();
    // Eve follows Fay (four dead bases) and chooses Dave as an index; no listed channel is read.
    let eve = limited("Eve", 0);
    eve.dist.follow(&fay.link(None)).unwrap();
    eve.dist.choose_index(&dave.link(None)).unwrap();
    assert!(
        records(&eve)["channels"]
            .get(carol.dist.identity().unwrap().to_string())
            .is_none()
    );
    for h in &dead {
        h.requests.lock().unwrap().clear();
    }
    // DIST-F-50 (part): the channel of the release that needs it comes before the followed
    // channels: Dave, only a chosen index here, names the base that serves, and none of the
    // four dead bases of the followed Fay (which fill the limit of four) gets a request.
    let got = eve
        .dist
        .fetch_for(
            &reference(&carol, "ratings"),
            Some(&dave.dist.identity().unwrap()),
        )
        .unwrap();
    assert_eq!(got.link, Some(carol.link(Some("ratings"))));
    assert!(dead.iter().all(|h| h.count() == 0));
}
#[test]
fn ac6_read_link_no_follow_dist_f_54() {
    let carol = SearchHome::new("Carol");
    let eve = SearchHome::new("Eve");
    carol
        .dist
        .publish(named_fixture("ratings", "Old ratings"))
        .unwrap();
    let bytes = origin_fixture("ratings", "0.2.0", None);
    let id = PackageId::of(&bytes);
    carol.dist.publish(bytes).unwrap();
    // DIST-F-54: a release read by its link comes verified (the newest `ratings`, not the old
    // one) with the same link, and Eve's follows file is never created: no follow and no
    // record, also for a link whose channel is followed. A link with no slug is refused, and a
    // link of a local address is refused with no request.
    let link = carol.link(Some("ratings"));
    let got = eve.dist.read_link(&link).unwrap();
    assert_eq!(got.package.id(), id);
    assert_eq!(got.link, Some(link.clone()));
    assert!(!eve.dir.path().join("dist/follows.json").exists());
    assert!(matches!(
        eve.dist.read_link(&carol.link(None)),
        Err(DistError::BadLink { .. })
    ));
    let dir = tempfile::tempdir().unwrap();
    let restricted = open(dir.path());
    let count = carol.host.as_ref().unwrap().count();
    assert!(matches!(
        restricted.read_link(&link),
        Err(DistError::BadUrl {
            cause: "local address",
            ..
        })
    ));
    assert_eq!(carol.host.as_ref().unwrap().count(), count);
    eve.dist.follow(&carol.link(None)).unwrap();
    let before = records(&eve)["channels"].as_object().unwrap().len();
    assert_eq!(eve.dist.read_link(&link).unwrap().link, Some(link));
    assert_eq!(records(&eve)["channels"].as_object().unwrap().len(), before);
    assert_eq!(eve.dist.followed().unwrap().len(), 1);
}
#[test]
fn ac7_provider_offline_dist_f_50() {
    let (mut carol, dave, eve, id) = setup();
    let reference = reference(&carol, "ratings");
    eve.dist
        .fetch_for(&reference, Some(&dave.dist.identity().unwrap()))
        .unwrap();
    drop(eve.dist);
    drop(carol.host.take());
    // DIST-F-50 (part): with every host gone, the release of a provider that was fetched once
    // comes from the store with no link; the failed read of a channel that holds the release
    // is checked by the dead-base test below.
    let offline = Dist::open(
        eve.dir.path(),
        std::sync::Arc::new(RecordingConfirm::new([])),
        Options {
            listed_local: true,
            entry_timeout: std::time::Duration::from_millis(200),
            ..fast_options()
        },
    )
    .unwrap();
    let got = offline
        .fetch_for(&reference, Some(&dave.dist.identity().unwrap()))
        .unwrap();
    assert_eq!(got.package.id(), id);
    assert_eq!(got.link, None);
}
#[test]
fn ac9_fetch_compatibility() {
    let (carol, _dave, eve, id) = setup();
    eve.dist.follow(&carol.link(None)).unwrap();
    let reference = reference(&carol, "ratings");
    let fetched = eve.dist.fetch(&reference).unwrap();
    let contextual = eve.dist.fetch_for(&reference, None).unwrap();
    assert_eq!(fetched.package.id(), id);
    assert_eq!(fetched.entry.bytes(), contextual.entry.bytes());
    assert_eq!(fetched.link, contextual.link);
    assert_eq!(fetched.link, Some(carol.link(Some("ratings"))));
    assert!(carol.dist.fetch(&reference).unwrap().link.is_none());
}
#[test]
fn provider_cached_without_hint() {
    let (carol, dave, eve, id) = setup();
    let reference = reference(&carol, "ratings");
    eve.dist.fetch(&reference).unwrap();
    eve.dist.unfollow(&dave.dist.identity().unwrap()).unwrap();
    let count = carol.host.as_ref().unwrap().count();
    let got = eve.dist.fetch(&reference).unwrap();
    assert_eq!(got.package.id(), id);
    assert_eq!(got.link, None);
    assert_eq!(carol.host.as_ref().unwrap().count(), count);
}
#[test]
fn read_link_record_uses_record_base() {
    let carol = SearchHome::new("Carol");
    let bytes = named_fixture("ratings", "Ratings");
    let id = PackageId::of(&bytes);
    carol.dist.publish(bytes).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let restricted = open(dir.path());
    restricted.follow(&carol.link(None)).unwrap();
    let empty = tempfile::tempdir().unwrap();
    let other = TestHost::serve(empty.path());
    let link = Link::new(
        carol.dist.identity().unwrap(),
        &other.url,
        Some(&"ratings".parse().unwrap()),
    )
    .unwrap();
    let got = restricted.read_link(&link).unwrap();
    assert_eq!(got.package.id(), id);
    assert_eq!(got.link, Some(carol.link(Some("ratings"))));
    assert_eq!(other.count(), 0);
}
/// S35 acceptance: the second fetch_for of the same release (a cache hit) must keep the
/// trusted base of the consumer's listing, not the dead base of an index's listed record.
#[test]
fn regress_s35_cache_hit_keeps_consumer_base() {
    let carol = SearchHome::new("Carol");
    let first = SearchHome::new("First");
    let second = SearchHome::new("Second");
    let (dave, zed) = if first.dist.identity().unwrap() > second.dist.identity().unwrap() {
        (first, second)
    } else {
        (second, first)
    };
    carol
        .dist
        .publish(named_fixture("ratings", "Ratings"))
        .unwrap();
    zed.dist.follow(&carol.link(None)).unwrap();
    let empty = tempfile::tempdir().unwrap();
    let dead = TestHost::serve(empty.path());
    zed.dist
        .list(
            &Link::new(
                carol.dist.identity().unwrap(),
                &dead.url,
                Some(&"ratings".parse().unwrap()),
            )
            .unwrap(),
            "dead",
        )
        .unwrap();
    dave.dist
        .list(&carol.link(Some("ratings")), "real")
        .unwrap();
    let eve = SearchHome::new("Eve");
    eve.dist.follow(&dave.link(None)).unwrap();
    eve.dist.choose_index(&zed.link(None)).unwrap();
    let reference = reference(&carol, "ratings");
    let once = eve
        .dist
        .fetch_for(&reference, Some(&dave.dist.identity().unwrap()))
        .unwrap();
    assert_eq!(once.link, Some(carol.link(Some("ratings"))));
    let twice = eve
        .dist
        .fetch_for(&reference, Some(&dave.dist.identity().unwrap()))
        .unwrap();
    assert_eq!(twice.link, Some(carol.link(Some("ratings"))));
}
/// 5.11 step 3 (DD-32): the first base that serves ends the reads.
#[test]
fn ac3_provider_stops_at_first_serving_base() {
    let carol = SearchHome::new("Carol");
    let dave = SearchHome::new("Dave");
    let eve = SearchHome::new("Eve");
    carol
        .dist
        .publish(named_fixture("ratings", "Ratings"))
        .unwrap();
    let second = TestHost::serve(&carol.dist.site_dir());
    let slug = "ratings".parse().unwrap();
    eve.dist.list(&carol.link(Some("ratings")), "own").unwrap();
    dave.dist
        .list(
            &Link::new(carol.dist.identity().unwrap(), &second.url, Some(&slug)).unwrap(),
            "followed",
        )
        .unwrap();
    eve.dist.follow(&dave.link(None)).unwrap();
    // The follow reads the listed channel; only the fetch must not touch the second base.
    let before = second.count();
    let got = eve
        .dist
        .fetch_for(&reference(&carol, "ratings"), None)
        .unwrap();
    assert_eq!(got.link, Some(carol.link(Some("ratings"))));
    assert_eq!(second.count(), before);
}
fn preferred_provider_mirror(
    carol: &SearchHome,
    eve: &SearchHome,
    path: &std::path::Path,
) -> TestHost {
    copy_dir(&carol.dist.site_dir(), path);
    let mirror = TestHost::serve(path);
    let mirror_link = Link::new(
        carol.dist.identity().unwrap(),
        &mirror.url,
        Some(&"ratings".parse().unwrap()),
    )
    .unwrap();
    eve.dist.list(&mirror_link, "preferred mirror").unwrap();
    mirror
}

#[test]
fn ac1_package_not_found_tries_next_provider_base() {
    let (carol, dave, eve, id) = setup();
    let mirror_dir = tempfile::tempdir().unwrap();
    let mirror = preferred_provider_mirror(&carol, &eve, mirror_dir.path());
    std::fs::remove_file(mirror_dir.path().join("packages").join(id.to_string())).unwrap();

    let got = eve
        .dist
        .fetch_for(
            &reference(&carol, "ratings"),
            Some(&dave.dist.identity().unwrap()),
        )
        .unwrap();
    assert_eq!(got.package.id(), id);
    assert_eq!(got.link, Some(carol.link(Some("ratings"))));
    assert!(
        mirror
            .requests
            .lock()
            .unwrap()
            .contains(&format!("/packages/{id}"))
    );
}

#[test]
fn ac1_package_hash_mismatch_stops_provider_fetch() {
    let (carol, dave, eve, id) = setup();
    let mirror_dir = tempfile::tempdir().unwrap();
    let mirror = preferred_provider_mirror(&carol, &eve, mirror_dir.path());
    std::fs::write(
        mirror_dir.path().join("packages").join(id.to_string()),
        b"changed",
    )
    .unwrap();

    let live = carol.host.as_ref().unwrap();
    let before = live.count();
    let error = eve
        .dist
        .fetch_for(
            &reference(&carol, "ratings"),
            Some(&dave.dist.identity().unwrap()),
        )
        .unwrap_err();
    assert!(
        matches!(
            &error,
            DistError::HashMismatch { url, expected, .. }
                if url == &format!("{}packages/{id}", mirror.url) && expected == &id
        ),
        "{error}"
    );
    assert_eq!(live.count(), before);
    assert!(
        !eve.dir
            .path()
            .join("dist/packages")
            .join(id.to_string())
            .exists()
    );
}

#[test]
fn ac4_cache_hit_no_record_skips_dead_base_dist_f_50() {
    let (carol, dave, eve, _id) = setup();
    let reference = reference(&carol, "ratings");
    eve.dist.fetch(&reference).unwrap();
    let empty = tempfile::tempdir().unwrap();
    let dead = TestHost::serve(empty.path());
    let dead_link = Link::new(
        carol.dist.identity().unwrap(),
        &dead.url,
        Some(&"ratings".parse().unwrap()),
    )
    .unwrap();
    eve.dist
        .list(&dead_link, "own, first in trust order")
        .unwrap();
    let live = carol.host.as_ref().unwrap();
    let count = live.count();
    // DIST-F-50 (part): when the stored channel already holds the release, the dead own-listed
    // base (a failed head read) does not stop the fetch, which also reads the live base; the
    // limits are not checked here.
    let got = eve
        .dist
        .fetch_for(&reference, Some(&dave.dist.identity().unwrap()))
        .unwrap();
    assert_eq!(got.link, Some(carol.link(Some("ratings"))));
    assert_eq!(&dead.requests.lock().unwrap()[..], ["/head"]);
    assert_eq!(&live.requests.lock().unwrap()[count..], ["/head"]);
}
#[test]
fn cache_hit_local_record_base_uses_cache() {
    let carol = SearchHome::new("Carol");
    let zed = SearchHome::new("Zed");
    let eve = SearchHome::new("Eve");
    carol
        .dist
        .publish(named_fixture("ratings", "Ratings"))
        .unwrap();
    zed.dist.list(&carol.link(Some("ratings")), "real").unwrap();
    eve.dist.choose_index(&zed.link(None)).unwrap();
    let reference = reference(&carol, "ratings");
    let id = eve.dist.fetch(&reference).unwrap().package.id();
    assert!(
        records(&eve)["channels"]
            .get(carol.dist.identity().unwrap().to_string())
            .is_some()
    );
    drop(eve.dist);
    let strict = Dist::open(
        eve.dir.path(),
        std::sync::Arc::new(RecordingConfirm::new([])),
        fast_options(),
    )
    .unwrap();
    let host = carol.host.as_ref().unwrap();
    let before = host.count();
    let got = strict.fetch(&reference).unwrap();
    assert_eq!(got.package.id(), id);
    assert_eq!(got.link, None);
    assert_eq!(host.count(), before);
}

fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}
fn stale_setup() -> (
    SearchHome,
    SearchHome,
    SearchHome,
    TestHost,
    tempfile::TempDir,
) {
    let carol = SearchHome::new("Carol");
    let dave = SearchHome::new("Dave");
    let eve = SearchHome::new("Eve");
    carol.dist.publish(named_fixture("one", "One")).unwrap();
    let old = tempfile::tempdir().unwrap();
    copy_dir(&carol.dist.site_dir(), old.path());
    let mirror = TestHost::serve(old.path());
    carol
        .dist
        .publish(named_fixture("ratings", "Ratings"))
        .unwrap();
    let stale = Link::new(
        carol.dist.identity().unwrap(),
        &mirror.url,
        Some(&"one".parse().unwrap()),
    )
    .unwrap();
    eve.dist.list(&stale, "stale mirror").unwrap();
    (carol, dave, eve, mirror, old)
}
#[test]
fn ac3_stale_first_base_falls_through() {
    let (carol, dave, eve, mirror, _old) = stale_setup();
    dave.dist
        .list(&carol.link(Some("ratings")), "provider")
        .unwrap();
    eve.dist.follow(&dave.link(None)).unwrap();
    let reference = reference(&carol, "ratings");
    let before = mirror.count();
    let got = eve
        .dist
        .fetch_for(&reference, Some(&dave.dist.identity().unwrap()))
        .unwrap();
    assert_eq!(got.link, Some(carol.link(Some("ratings"))));
    let id = got.package.id();
    assert!(
        carol
            .host
            .as_ref()
            .unwrap()
            .requests
            .lock()
            .unwrap()
            .contains(&format!("/packages/{id}"))
    );
    // The stale mirror is first in trust order (Eve's own listing) and was read.
    assert!(mirror.count() > before);
    assert!(
        !mirror
            .requests
            .lock()
            .unwrap()
            .iter()
            .any(|p| p.starts_with("/packages/"))
    );
}
#[test]
fn ac3_missing_slug_is_not_found_after_all_bases_are_read() {
    let (carol, dave, eve, mirror, old) = stale_setup();
    // A second stale mirror of the same old head, named by Dave's listing.
    let second = TestHost::serve(old.path());
    let link = Link::new(
        carol.dist.identity().unwrap(),
        &second.url,
        Some(&"one".parse().unwrap()),
    )
    .unwrap();
    dave.dist.list(&link, "second stale mirror").unwrap();
    eve.dist.follow(&dave.link(None)).unwrap();
    let before = [mirror.count(), second.count()];
    let error = eve
        .dist
        .fetch_for(
            &reference(&carol, "nowhere"),
            Some(&dave.dist.identity().unwrap()),
        )
        .unwrap_err();
    assert!(
        matches!(
            &error,
            DistError::NoRelease { channel, slug }
                if Some(*channel) == carol.dist.identity() && slug.as_str() == "nowhere"
        ),
        "{error}"
    );
    assert!(error.to_string().contains("has no release of nowhere"));
    // Both bases were read, and neither received a package request.
    for (host, before) in [&mirror, &second].into_iter().zip(before) {
        assert!(host.count() > before);
        let paths = host.requests.lock().unwrap();
        assert!(!paths.iter().any(|p| p.starts_with("/packages/")));
    }
}
#[test]
fn ac3_two_stale_mirrors_known_slug_is_stale_bases() {
    let (carol, dave, eve, mirror, old) = stale_setup();
    let second = TestHost::serve(old.path());
    let link = Link::new(
        carol.dist.identity().unwrap(),
        &second.url,
        Some(&"one".parse().unwrap()),
    )
    .unwrap();
    dave.dist.list(&link, "second stale mirror").unwrap();
    eve.dist.follow(&dave.link(None)).unwrap();
    carol
        .dist
        .publish(origin_fixture("one", "1.1.0", None))
        .unwrap();

    let newer: ReleaseRef = format!("{}/one@1.1.0", carol.dist.identity().unwrap())
        .parse()
        .unwrap();
    let before = [mirror.count(), second.count()];
    let error = eve
        .dist
        .fetch_for(&newer, Some(&dave.dist.identity().unwrap()))
        .unwrap_err();
    assert!(
        matches!(
            &error,
            DistError::StaleBases {
                release,
                bases: 2,
                slug_held: true,
            } if release == &newer
        ),
        "{error}"
    );
    assert!(
        error
            .to_string()
            .contains("2 bases hold an older copy of the channel")
    );
    for (host, before) in [&mirror, &second].into_iter().zip(before) {
        let requests = host.requests.lock().unwrap();
        assert_eq!(&requests[before..], ["/head"]);
    }
}

#[test]
fn ac3_stale_base_holding_slug_says_older_copy() {
    let (carol, _dave, eve, _mirror, _old) = stale_setup();
    carol
        .dist
        .publish(origin_fixture("one", "1.1.0", None))
        .unwrap();
    let newer: ReleaseRef = format!("{}/one@1.1.0", carol.dist.identity().unwrap())
        .parse()
        .unwrap();
    let error = eve.dist.fetch_for(&newer, None).unwrap_err();
    assert!(
        matches!(
            error,
            DistError::StaleBases {
                bases: 1,
                slug_held: true,
                ..
            }
        ),
        "{error}"
    );
    let text = error.to_string();
    assert!(
        text.contains("1 base holds an older copy of the channel"),
        "{text}"
    );
}

fn cached_provider_with_dead_hints(
    slugs: &[&str],
) -> (SearchHome, SearchHome, PackageId, Vec<TestHost>) {
    let carol = SearchHome::new("Carol");
    let zed = SearchHome::new("Zed");
    let eve = SearchHome::new("Eve");
    let channel = carol.dist.identity().unwrap();
    for slug in slugs {
        carol.dist.publish(named_fixture(slug, slug)).unwrap();
    }
    let listing = zed
        .dist
        .list(&carol.link(Some("ratings")), "provider")
        .unwrap();
    eve.dist.choose_index(&zed.link(None)).unwrap();
    let id = PackageId::of(&named_fixture("ratings", "ratings"));
    eve.dist.fetch(&reference(&carol, "ratings")).unwrap();

    // An index-only refresh sees the unlist without rebuilding the index's read set.
    zed.dist.unlist(&listing.id()).unwrap();
    let report = eve
        .dist
        .refresh_channel(&zed.dist.identity().unwrap())
        .unwrap();
    assert!(matches!(report.outcome, Outcome::Current { .. }));
    assert_eq!(
        records(&eve)["channels"][channel.to_string()]["base"],
        carol.url
    );

    let empty = eve.dir.path().join("empty");
    std::fs::create_dir(&empty).unwrap();
    let dead: Vec<_> = slugs
        .iter()
        .map(|slug| {
            let host = TestHost::serve(&empty);
            let link = Link::new(channel, &host.url, Some(&slug.parse().unwrap())).unwrap();
            eve.dist.list(&link, "dead hint").unwrap();
            host
        })
        .collect();
    (carol, eve, id, dead)
}

#[test]
fn ac4_cached_provider_links_distinct_listed_base_after_dead_hint() {
    let (carol, eve, id, dead) = cached_provider_with_dead_hints(&["ratings"]);
    let live = carol.host.as_ref().unwrap();
    let before = live.count();

    let got = eve.dist.fetch(&reference(&carol, "ratings")).unwrap();

    assert_eq!(got.package.id(), id);
    assert_eq!(got.link, Some(carol.link(Some("ratings"))));
    assert_eq!(dead[0].requests.lock().unwrap().as_slice(), ["/head"]);
    assert_eq!(&live.requests.lock().unwrap()[before..], ["/head"]);

    // Once the record base is also a hint, a failed read must not be repeated.
    eve.dist.include(&carol.link(None), "same base").unwrap();
    std::fs::remove_file(carol.dist.site_dir().join("head")).unwrap();
    let before = live.count();
    let got = eve.dist.fetch(&reference(&carol, "ratings")).unwrap();
    assert_eq!(got.package.id(), id);
    assert_eq!(got.link, None);
    assert_eq!(&live.requests.lock().unwrap()[before..], ["/head"]);
}

#[test]
fn ac4_cached_provider_with_four_hints_does_not_read_listed_base() {
    let (carol, eve, id, dead) =
        cached_provider_with_dead_hints(&["ratings", "one", "two", "three"]);
    let live = carol.host.as_ref().unwrap();
    let before = live.count();

    let got = eve.dist.fetch(&reference(&carol, "ratings")).unwrap();

    assert_eq!(got.package.id(), id);
    assert_eq!(got.link, None);
    for host in &dead {
        assert_eq!(host.requests.lock().unwrap().as_slice(), ["/head"]);
    }
    assert_eq!(live.count(), before);
}

/// S105 AC5: a listed record's base is tried first on a cache miss; when it is dead the
/// 5.11 bases follow, and the record keeps its bases and times.
#[test]
fn ac5_listed_record_dead_base_falls_to_provider_bases() {
    let carol = SearchHome::new("Carol");
    let zed = SearchHome::new("Zed");
    let eve = SearchHome::new("Eve");
    let bytes = named_fixture("ratings", "Ratings");
    let id = PackageId::of(&bytes);
    carol.dist.publish(bytes).unwrap();
    let mirror_dir = tempfile::tempdir().unwrap();
    copy_dir(&carol.dist.site_dir(), mirror_dir.path());
    let mirror = TestHost::serve(mirror_dir.path());
    let mirror_link = Link::new(
        carol.dist.identity().unwrap(),
        &mirror.url,
        Some(&"ratings".parse().unwrap()),
    )
    .unwrap();
    zed.dist.list(&mirror_link, "mirror").unwrap();
    eve.dist.choose_index(&zed.link(None)).unwrap();
    let carol_key = carol.dist.identity().unwrap().to_string();
    let record = records(&eve)["channels"][&carol_key].clone();
    assert_eq!(record["followed"], false);
    // Eve's own channel lists Carol at the record's base too (one try only), then at the
    // live base; the record's base dies.
    let mirror_channel = Link::new(carol.dist.identity().unwrap(), &mirror.url, None).unwrap();
    eve.dist.include(&mirror_channel, "mirror").unwrap();
    eve.dist.list(&carol.link(Some("ratings")), "live").unwrap();
    std::fs::remove_file(mirror_dir.path().join("head")).unwrap();
    let reference = reference(&carol, "ratings");
    let live = carol.host.as_ref().unwrap();
    let before = live.count();
    let mirror_before = mirror.count();
    let got = eve.dist.fetch(&reference).unwrap();
    assert_eq!(got.package.id(), id);
    assert_eq!(got.link, Some(carol.link(Some("ratings"))));
    assert_eq!(
        mirror.requests.lock().unwrap()[mirror_before..],
        ["/head"],
        "the record base is tried first, once"
    );
    assert!(live.count() > before);
    assert_eq!(records(&eve)["channels"][&carol_key], record);
}

/// S105 AC5: the record's base and then the 5.11 bases, at most 4 in all; when every
/// base fails, the first channel error (5.11 step 4).
#[test]
fn ac5_listed_record_bases_capped_first_error() {
    let carol = SearchHome::new("Carol");
    let zed = SearchHome::new("Zed");
    let eve = SearchHome::new("Eve");
    for slug in ["ratings", "c", "d"] {
        carol.dist.publish(named_fixture(slug, slug)).unwrap();
    }
    let mirror_dir = tempfile::tempdir().unwrap();
    let mirror = TestHost::serve(mirror_dir.path());
    // One listing per slug: each base of Eve's own channel names another slug.
    let at = |path: &str, slug: Option<&str>| {
        copy_dir(&carol.dist.site_dir(), &mirror_dir.path().join(path));
        let slug = slug.map(|s| s.parse().unwrap());
        Link::new(
            carol.dist.identity().unwrap(),
            &format!("{}{path}", mirror.url),
            slug.as_ref(),
        )
        .unwrap()
    };
    zed.dist.list(&at("", Some("ratings")), "mirror").unwrap();
    eve.dist.choose_index(&zed.link(None)).unwrap();
    for (path, slug) in [
        ("a/", None),
        ("b/", Some("ratings")),
        ("c/", Some("c")),
        ("d/", Some("d")),
    ] {
        if slug.is_some() {
            eve.dist.list(&at(path, slug), "mirror").unwrap();
        } else {
            eve.dist.include(&at(path, slug), "mirror").unwrap();
        }
    }
    for path in ["", "a/", "b/", "c/", "d/"] {
        std::fs::remove_file(mirror_dir.path().join(path).join("head")).unwrap();
    }
    let before = mirror.count();
    let got = eve.dist.fetch(&reference(&carol, "ratings"));
    assert!(
        matches!(&got, Err(DistError::NotFound { url }) if *url == format!("{}head", mirror.url)),
        "{got:?}"
    );
    assert_eq!(
        mirror.requests.lock().unwrap()[before..],
        ["/head", "/a/head", "/b/head", "/c/head"]
    );
}
