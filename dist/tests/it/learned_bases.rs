#![allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::support;
use support::*;
use watane_dist::*;

fn snapshot(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dest = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            snapshot(&e.path(), &dest);
        } else {
            std::fs::copy(e.path(), dest).unwrap();
        }
    }
}
fn record(home: &std::path::Path, key: PublicKey) -> serde_json::Value {
    let file: serde_json::Value =
        serde_json::from_slice(&std::fs::read(home.join("dist/follows.json")).unwrap()).unwrap();
    file["channels"][key.to_string()].clone()
}
fn bases(home: &std::path::Path, key: PublicKey) -> Vec<String> {
    record(home, key)["bases"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|b| b.as_str().unwrap().to_owned())
        .collect()
}

/// Alice has two entries, mirrored at A (a snapshot), then a third that only B serves.
struct World {
    _a: tempfile::TempDir,
    alice: Dist,
    mirror: tempfile::TempDir,
    host_a: Option<TestHost>,
    host_b: Option<TestHost>,
    bob_home: tempfile::TempDir,
    bob: Dist,
    key: PublicKey,
}
fn world() -> World {
    world_with_bob_options(fast_options())
}
fn world_with_bob_options(options: Options) -> World {
    let a = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    alice.set_name("Alice").unwrap();
    alice.publish(fixture("1.0.0", false)).unwrap();
    let mirror = tempfile::tempdir().unwrap();
    snapshot(&alice.site_dir(), mirror.path());
    let host_a = TestHost::serve(mirror.path());
    alice.publish(fixture("1.1.0", false)).unwrap();
    let host_b = TestHost::serve(&alice.site_dir());
    let bob_home = tempfile::tempdir().unwrap();
    let bob = open_with_options(bob_home.path(), options);
    let key = alice.identity().unwrap();
    World {
        _a: a,
        alice,
        mirror,
        host_a: Some(host_a),
        host_b: Some(host_b),
        bob_home,
        bob,
        key,
    }
}
impl World {
    fn a(&self) -> String {
        self.host_a.as_ref().unwrap().url.clone()
    }
    fn b(&self) -> String {
        self.host_b.as_ref().unwrap().url.clone()
    }
    fn link(&self, base: &str) -> Link {
        Link::new(self.key, base, None).unwrap()
    }
    fn report(&self) -> RefreshReport {
        self.bob
            .refresh()
            .into_iter()
            .find(|r| r.channel == self.key)
            .unwrap()
    }
}

#[test]
fn regress_s400_open_link_does_not_mark_explicit_followed() {
    // dist 4.4: an installed mod link never grants followed-read authority.
    let w = world();
    let b = w.b();
    let mod_link = Link::new(w.key, &b, Some(&"reading-list".parse().unwrap())).unwrap();
    w.bob.open_link(&mod_link).unwrap();
    assert!(w.bob.followed_explicit().unwrap().is_empty());
    assert!(
        record(w.bob_home.path(), w.key)
            .get("explicit_followed")
            .is_none()
    );
}

#[test]
fn regress_s400_open_link_on_followed_channel_keeps_marks() {
    let w = world();
    let (a, b) = (w.a(), w.b());
    w.bob.follow(&w.link(&a)).unwrap();
    let mod_link = Link::new(w.key, &b, Some(&"reading-list".parse().unwrap())).unwrap();
    w.bob.open_link(&mod_link).unwrap();
    assert!(bases(w.bob_home.path(), w.key).contains(&b));
    assert_eq!(w.bob.followed_explicit().unwrap(), vec![(w.key, a.clone())]);
    assert_eq!(
        record(w.bob_home.path(), w.key)["explicit_followed"],
        serde_json::json!([a])
    );
}

#[test]
fn followed_explicit_provenance_and_unfollow() {
    let w = world();
    let key = w.key;
    let a = w.a();
    let b = w.b();
    assert!(w.bob.followed_explicit().unwrap().is_empty());
    w.bob.choose_index(&w.link(&a)).unwrap();
    assert!(w.bob.followed_explicit().unwrap().is_empty());
    w.bob.follow(&w.link(&b)).unwrap();
    assert_eq!(w.bob.followed_explicit().unwrap(), vec![(key, b.clone())]);
    assert_eq!(
        record(w.bob_home.path(), key)["explicit_followed"],
        serde_json::json!([b])
    );
    w.bob.unfollow(&key).unwrap();
    assert!(w.bob.followed_explicit().unwrap().is_empty());
    // The chosen index keeps the record; a derived re-follow cannot restore
    // the explicit mark cleared by unfollow.
    w.bob.follow_derived(&w.link(&a)).unwrap();
    assert!(w.bob.followed_explicit().unwrap().is_empty());
    assert!(
        record(w.bob_home.path(), key)
            .get("explicit_followed")
            .is_none()
    );
}

#[test]
fn followed_explicit_selects_marked_current_base_and_legacy_empty_bases() {
    let w = world();
    let key = w.key;
    let a = w.a();
    let b = w.b();
    w.bob.follow(&w.link(&b)).unwrap();
    let home = w.bob_home.path().to_owned();
    drop(w.bob);
    let path = home.join("dist/follows.json");
    let mut file: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let row = &mut file["channels"][key.to_string()];
    row["base"] = serde_json::json!(a);
    row["bases"] = serde_json::json!([a, b]);
    std::fs::write(&path, file.to_string()).unwrap();
    let bob = open(&home);
    assert_eq!(bob.followed_explicit().unwrap(), vec![(key, b.clone())]);
    drop(bob);
    // A marked base evicted from the current base list cannot grant reach.
    file["channels"][key.to_string()]["bases"] = serde_json::json!([a]);
    std::fs::write(&path, file.to_string()).unwrap();
    let bob = open(&home);
    assert!(bob.followed_explicit().unwrap().is_empty());
    drop(bob);
    file["channels"][key.to_string()]["base"] = serde_json::json!(b);
    file["channels"][key.to_string()]["bases"] = serde_json::json!([]);
    std::fs::write(&path, file.to_string()).unwrap();
    let bob = open(&home);
    assert_eq!(bob.followed_explicit().unwrap(), vec![(key, b)]);
    drop(bob);
    file["channels"][key.to_string()]["explicit_followed"] = serde_json::json!([]);
    std::fs::write(&path, file.to_string()).unwrap();
    let bob = open(&home);
    assert!(bob.followed_explicit().unwrap().is_empty());
}

#[test]
fn ac5_follow_with_a_new_base_appends_it_and_the_newer_base_leads_dist_f_62() {
    // DIST-F-62 (part): checks that a follow keeps the new base beside the old one; that a
    // later read checks every base is checked by ac6_refresh_reads_every_base_*.
    let w = world();
    w.bob.follow(&w.link(&w.a())).unwrap();
    assert_eq!(w.bob.channel(&w.key).unwrap().head, Some(1));
    w.bob.follow(&w.link(&w.b())).unwrap();
    assert_eq!(w.bob.channel(&w.key).unwrap().head, Some(2));
    assert_eq!(bases(w.bob_home.path(), w.key), [w.b(), w.a()]);
    assert_eq!(record(w.bob_home.path(), w.key)["base"], w.b());
    assert_eq!(w.bob.channel(&w.key).unwrap().base, Some(w.b()));
}

#[test]
fn ac5_open_link_of_a_known_channel_learns_the_link_base_dist_f_62() {
    // DIST-F-62 (part): checks that an opened link keeps the new base beside the old one; that a
    // later read checks every base is checked by ac6_refresh_reads_every_base_*.
    let w = world();
    w.bob.follow(&w.link(&w.a())).unwrap();
    let slug = w.alice.channel(&w.key).unwrap().releases[0]
        .release
        .slug
        .clone();
    let link = Link::new(w.key, &w.b(), Some(&slug)).unwrap();
    w.bob.open_link(&link).unwrap();
    assert_eq!(bases(w.bob_home.path(), w.key), [w.b(), w.a()]);
    assert_eq!(w.bob.channel(&w.key).unwrap().head, Some(2));
}

fn ac6(drop_a: bool) {
    // DIST-F-62 (part): checks that a refresh reads every base, so one base down still
    // reads the channel; learning a base is checked by the ac5, ac7 and ac8 tests.
    let mut w = world_with_bob_options(down_host_options());
    w.bob.follow(&w.link(&w.a())).unwrap();
    w.bob.follow(&w.link(&w.b())).unwrap();
    // Mirror A catches up so that either base alone is current.
    snapshot(&w.alice.site_dir(), w.mirror.path());
    if drop_a {
        w.host_a = None;
    } else {
        w.host_b = None;
    }
    assert!(
        matches!(w.report().outcome, Outcome::Current { head: 2 }),
        "{:?}",
        w.report().outcome
    );
    assert_eq!(bases(w.bob_home.path(), w.key).len(), 2);
}
#[test]
fn ac6_refresh_reads_every_base_a_down_dist_f_62() {
    ac6(true);
}
#[test]
fn ac6_refresh_reads_every_base_b_down_dist_f_62() {
    ac6(false);
}

#[test]
fn ac7_a_known_base_changes_nothing_and_five_bases_keep_four_dist_f_62() {
    // DIST-F-62 (part): checks that a known base adds nothing and the limit of four bases.
    let w = world();
    w.bob.follow(&w.link(&w.a())).unwrap();
    w.bob.follow(&w.link(&w.a())).unwrap();
    assert!(bases(w.bob_home.path(), w.key).is_empty());
    w.bob.follow(&w.link(&w.b())).unwrap();
    let before = bases(w.bob_home.path(), w.key);
    w.bob.follow(&w.link(&w.a())).unwrap();
    w.bob.follow(&w.link(&w.b())).unwrap();
    assert_eq!(bases(w.bob_home.path(), w.key), before);

    let hosts: Vec<_> = (0..3)
        .map(|_| TestHost::serve(&w.alice.site_dir()))
        .collect();
    for h in &hosts {
        w.bob.follow(&w.link(&h.url)).unwrap();
    }
    let all = bases(w.bob_home.path(), w.key);
    assert_eq!(all.len(), 4);
    assert_eq!(all[0], w.b());
    // The oldest learned base after the front one (A) went.
    assert!(!all.contains(&w.a()));
    for h in &hosts {
        assert!(all.contains(&h.url));
    }
}

#[test]
fn ac8_choose_index_learns_a_new_base_of_a_chosen_or_followed_channel_dist_f_62() {
    // DIST-F-62 (part): checks that a chosen index keeps the new base beside the old one; that a
    // later read checks every base is checked by ac6_refresh_reads_every_base_*.
    let w = world();
    w.bob.choose_index(&w.link(&w.a())).unwrap();
    w.bob.choose_index(&w.link(&w.b())).unwrap();
    assert_eq!(bases(w.bob_home.path(), w.key), [w.b(), w.a()]);
    assert_eq!(w.bob.channel(&w.key).unwrap().head, Some(2));

    let w = world();
    w.bob.follow(&w.link(&w.a())).unwrap();
    w.bob.choose_index(&w.link(&w.b())).unwrap();
    let r = record(w.bob_home.path(), w.key);
    assert_eq!(bases(w.bob_home.path(), w.key), [w.b(), w.a()]);
    assert!(r["followed"] == true && r["index"] == true);
}

#[test]
fn ac9_a_step_3_record_reads_from_base_only() {
    let w = world();
    w.bob.follow(&w.link(&w.a())).unwrap();
    let home = w.bob_home.path().to_owned();
    let (key, a) = (w.key, w.a());
    drop(w.bob);
    let old = serde_json::json!({"version": 1, "channels": {key.to_string(): {
        "base": a, "given": [a], "followed_at": 1, "last_attempt": 1, "last_success": 1}}});
    std::fs::write(home.join("dist/follows.json"), old.to_string()).unwrap();
    let bob = Dist::open(
        &home,
        std::sync::Arc::new(RecordingConfirm::new([])),
        Options {
            listed_local: true,
            ..fast_options()
        },
    )
    .unwrap();
    let reports = bob.refresh();
    assert!(matches!(reports[0].outcome, Outcome::Current { head: 1 }));
    assert!(bases(&home, key).is_empty());
    assert_eq!(bob.channel(&key).unwrap().base, Some(a));
    assert!(bob.followed().unwrap()[0].followed);
}

fn given(home: &std::path::Path, key: PublicKey) -> Vec<String> {
    record(home, key)["explicit_given"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|b| b.as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn ac1_follow_choose_and_a_learned_link_mark_the_base_given() {
    let w = world();
    w.bob.follow(&w.link(&w.a())).unwrap();
    assert_eq!(given(w.bob_home.path(), w.key), [w.a()]);
    w.bob.choose_index(&w.link(&w.b())).unwrap();
    assert_eq!(given(w.bob_home.path(), w.key), [w.a(), w.b()]);

    let w = world();
    w.bob.choose_index(&w.link(&w.a())).unwrap();
    assert_eq!(given(w.bob_home.path(), w.key), [w.a()]);

    // An explicitly opened link can give a base already held by the record.
    let w = world();
    w.bob.follow(&w.link(&w.a())).unwrap();
    let home = w.bob_home.path().to_owned();
    let (key, a, b) = (w.key, w.a(), w.b());
    drop(w.bob);
    let old = serde_json::json!({"version": 1, "channels": {key.to_string(): {
        "base": a, "bases": [a, b], "followed_at": 1, "last_attempt": 1, "last_success": 1}}});
    std::fs::write(home.join("dist/follows.json"), old.to_string()).unwrap();
    let bob = open(&home);
    assert!(given(&home, key).is_empty());
    let link = Link::new(key, &b, Some(&"reading-list".parse().unwrap())).unwrap();
    let _ = bob.open_link(&link);
    assert_eq!(given(&home, key), std::slice::from_ref(&b));

    // open_link at a base the record does not hold still learns and gives it.
    drop(bob);
    let dead = "http://127.0.0.1:9/";
    let old = serde_json::json!({"version": 1, "channels": {key.to_string(): {
        "base": a, "bases": [a, dead], "followed_at": 1, "last_attempt": 1, "last_success": 1}}});
    std::fs::write(home.join("dist/follows.json"), old.to_string()).unwrap();
    let bob = open(&home);
    let _ = bob.open_link(&link);
    assert_eq!(given(&home, key), [b]);
}

/// S107 user-sim: Bob's pre-S107 home follows Alice at a LAN base (127.0.0.1 here). The base
/// now reads as listed and is refused; the failure must name the reason, not call his
/// followed channel "listed" or blame a link he never gave.
#[test]
fn regress_s107_legacy_local_base_failure_names_local_address() {
    let w = world();
    w.bob.follow(&w.link(&w.b())).unwrap();
    let home = w.bob_home.path().to_owned();
    let (key, b) = (w.key, w.b());
    drop(w.bob);
    let legacy = serde_json::json!({"version": 1, "channels": {key.to_string(): {
        "base": b, "given": [b], "seen": [b], "followed_at": 1, "last_attempt": 1,
        "last_success": 1}}});
    std::fs::write(home.join("dist/follows.json"), legacy.to_string()).unwrap();
    let bob = open(&home);
    let report = bob
        .refresh()
        .into_iter()
        .find(|r| r.channel == key)
        .unwrap();
    let Outcome::Failed { cause } = report.outcome else {
        panic!("a legacy local base must not be read: {:?}", report.outcome);
    };
    let text = cause.to_string();
    assert!(
        text.contains("local address") && !text.contains("listed channel"),
        "Bob's followed channel fails with: {text}"
    );
}

/// open_link at a base given before and since evicted by the 4-base cap holds it again;
/// opening a chosen index learns the base but does not follow it.
#[test]
fn s107_open_link_relearns_an_evicted_given_base_and_keeps_an_index_unfollowed() {
    let w = world();
    w.bob.follow(&w.link(&w.a())).unwrap();
    let home = w.bob_home.path().to_owned();
    let (key, a, b) = (w.key, w.a(), w.b());
    drop(w.bob);
    let dead = "http://127.0.0.1:9/";
    let old = serde_json::json!({"version": 1, "channels": {key.to_string(): {
        "base": a, "bases": [a, dead], "explicit_given": [a, b],
        "followed_at": 1, "last_attempt": 1, "last_success": 1}}});
    std::fs::write(home.join("dist/follows.json"), old.to_string()).unwrap();
    let bob = open(&home);
    let link = Link::new(key, &b, Some(&"reading-list".parse().unwrap())).unwrap();
    let _ = bob.open_link(&link);
    assert!(bases(&home, key).contains(&b), "{:?}", bases(&home, key));

    let w = world();
    w.bob.choose_index(&w.link(&w.a())).unwrap();
    let link = Link::new(w.key, &w.b(), Some(&"reading-list".parse().unwrap())).unwrap();
    let _ = w.bob.open_link(&link);
    assert_eq!(given(w.bob_home.path(), w.key), [w.a(), w.b()]);
    let r = record(w.bob_home.path(), w.key);
    assert_eq!(
        (&r["index"], &r["followed"]),
        (&serde_json::json!(true), &serde_json::json!(false)),
        "{r}"
    );
}
