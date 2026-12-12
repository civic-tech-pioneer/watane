#![allow(clippy::unwrap_used, reason = "tests may panic")]
use crate::support;
use std::sync::Arc;
use support::*;
use watane_dist::*;

#[test]
fn ac2_fetch_changed_package_never_cached_dist_f_31_dist_f_32_dist_f_37() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let bob = open(b.path());
    let p = alice.publish(fixture("1.0.0", false)).unwrap();
    let host = TestHost::serve(&alice.site_dir());
    bob.follow(&Link::new(alice.identity().unwrap(), &host.url, None).unwrap())
        .unwrap();
    let id = p.info.release.package;
    let path = alice.site_dir().join("packages").join(id.to_string());
    let mut bytes = std::fs::read(&path).unwrap();
    bytes[0] ^= 1;
    std::fs::write(path, bytes).unwrap();
    // DIST-F-31 (part): the hash of the bytes must equal the package id of the release, checked
    // with one changed byte; the withdrawn and compromised checks are in the two tests below.
    // DIST-F-32 (part): a hash that differs is refused and none of its bytes is kept; a differing
    // slug or version is checked by
    // `ac1_package_of_another_slug_or_version_is_refused_dist_f_32`.
    let error = bob.fetch(&p.info.reference).unwrap_err();
    assert!(
        matches!(&error, DistError::HashMismatch {url,..} if *url == format!("{}packages/{id}",host.url))
    );
    assert!(!b.path().join("dist/packages").join(id.to_string()).exists());
    // DIST-F-37 (part): the text of this one refusal names its cause and its address, and the
    // statement involved by the package id of the release; other failures are not checked here.
    let text = error.to_string();
    assert!(text.contains("hash mismatch"), "{text}");
    assert!(
        text.contains(&format!("{}packages/{id}", host.url)),
        "{text}"
    );
    assert!(text.contains(&format!("expected {id}")), "{text}");
}
#[test]
fn ac9_fetch_limits_and_timeout_dist_f_35_dist_f_37() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let bob = open(b.path());
    let p = alice.publish(fixture("1.0.0", false)).unwrap();
    let host = TestHost::serve(&alice.site_dir());
    bob.follow(&Link::new(alice.identity().unwrap(), &host.url, None).unwrap())
        .unwrap();
    let expected = format!("{}packages/{}", host.url, p.info.release.package);
    *host.mode.lock().unwrap() = Mode::Oversize(p.info.release.size as usize + 1);
    // DIST-F-35 (part): one reading limit of the package read (size) and the whole-request
    // timeout of the same read; the size limit of a head read is checked by
    // ac3_follow_wrong_seq_and_read_limits_dist_f_24_dist_f_35, the size limit of an entry read
    // and the time limits of head and entry reads by
    // ac14_entry_read_size_and_head_and_entry_read_times_dist_f_35.
    // DIST-F-37 (part): both failures carry the address as a field; their text is not checked.
    assert!(
        matches!(bob.fetch(&p.info.reference), Err(DistError::TooLarge {url,..}) if url == expected)
    );
    drop(bob);
    // Only this fetch proves a timeout; ordinary requests use the shared limits.
    let bob = Dist::open(
        b.path(),
        std::sync::Arc::new(RecordingConfirm::new([])),
        Options {
            package_timeout: std::time::Duration::from_millis(300),
            ..fast_options()
        },
    )
    .unwrap();
    // The host worker is joined on drop; one second stays above the 300 ms deadline.
    *host.mode.lock().unwrap() = Mode::Stall(std::time::Duration::from_secs(1));
    assert!(
        matches!(bob.fetch(&p.info.reference), Err(DistError::Timeout {url}) if url == expected)
    );
    assert!(
        !b.path()
            .join("dist/packages")
            .join(p.info.release.package.to_string())
            .exists()
    );
}
#[test]
fn ac10_fetch_cached_offline_without_request_dist_f_34_dist_f_36() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let bob = open(b.path());
    let bytes = fixture("1.0.0", false);
    let p = alice.publish(bytes.clone()).unwrap();
    let host = TestHost::serve(&alice.site_dir());
    bob.follow(&Link::new(alice.identity().unwrap(), &host.url, None).unwrap())
        .unwrap();
    bob.fetch(&p.info.reference).unwrap();
    let requests = Arc::clone(&host.requests);
    let count = host.count();
    drop(host);
    // DIST-F-34: the verified package stays on the device, so the second fetch of the same
    // release gives the same bytes with the host gone.
    assert_eq!(
        bob.fetch(&p.info.reference).unwrap().package.as_bytes(),
        bytes
    );
    // DIST-F-36 (part): this fetch from the store makes no request; the other functions with no
    // network are checked only by `ac5_search_offline_dist_f_36_dist_f_45`.
    assert_eq!(requests.lock().unwrap().len(), count);
}
#[test]
fn ac13_fetch_reference_from_literal_text() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    // RFC 8032 test vector 1: a fixed publisher makes the entire reference literal.
    let seed = "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60";
    let seed: Vec<u8> = (0..64)
        .step_by(2)
        .map(|i| u8::from_str_radix(&seed[i..i + 2], 16).unwrap())
        .collect();
    let dir = a.path().join("log");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::create_dir(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        let key = dir.join("identity.key");
        std::fs::write(&key, seed).unwrap();
        std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600)).unwrap()
    };
    #[cfg(windows)]
    {
        use std::io::Write;
        watane_log_windows_fs::create_dir(&dir).unwrap();
        watane_log_windows_fs::create_file(&dir.join("identity.key"))
            .unwrap()
            .write_all(&seed)
            .unwrap()
    };
    let alice = open(a.path());
    let bob = open(b.path());
    let bytes = fixture("1.0.0", false);
    alice.publish(bytes.clone()).unwrap();
    let host = TestHost::serve(&alice.site_dir());
    bob.follow(&Link::new(alice.identity().unwrap(), &host.url, None).unwrap())
        .unwrap();
    let reference: ReleaseRef =
        "47pjoycnsrfmxikm95jh13y88e8qnhzu5kungjpxyepgt7a8krpy/reading-list@1.0.0"
            .parse()
            .unwrap();
    assert_eq!(bob.fetch(&reference).unwrap().package.as_bytes(), bytes);
}
/// A fetch whose bytes match their hash but whose local temp directory is unusable.
fn fetch_with_broken_tmp() -> (DistError, std::path::PathBuf) {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let bob = open(b.path());
    let p = alice.publish(fixture("1.0.0", false)).unwrap();
    let host = TestHost::serve(&alice.site_dir());
    bob.follow(&Link::new(alice.identity().unwrap(), &host.url, None).unwrap())
        .unwrap();
    // A file where the temp directory should be: creating a temp dir in it fails on every
    // platform, also as root, with no real full disk.
    let tmp = b.path().join("dist/tmp");
    std::fs::remove_dir_all(&tmp).unwrap();
    std::fs::write(&tmp, b"x").unwrap();
    let error = bob.fetch(&p.info.reference).map(|_| ()).unwrap_err();
    (error, tmp)
}
#[test]
fn ac1_local_unpack_failure_is_io_not_bad_package() {
    let (error, tmp) = fetch_with_broken_tmp();
    assert!(
        matches!(&error, DistError::Io { path, .. } if *path == tmp),
        "{error:?}"
    );
}
#[test]
fn ac2_local_write_failure_names_temp_path_once() {
    let (error, tmp) = fetch_with_broken_tmp();
    let mut text = error.to_string();
    let mut source = std::error::Error::source(&error);
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    // a message escapes its path (3.1): on Windows each `\` reads `\\`
    let named = tmp.display().to_string().escape_debug().to_string();
    assert_eq!(text.matches(&*named).count(), 1, "{text}");
    assert!(!text.contains("invalid package"), "{text}");
}
#[test]
fn ac1_fetch_refuses_withdrawn_release_dist_f_31() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let bob = open(b.path());
    let p = alice.publish(fixture("1.0.0", false)).unwrap();
    let host = TestHost::serve(&alice.site_dir());
    bob.follow(&Link::new(alice.identity().unwrap(), &host.url, None).unwrap())
        .unwrap();
    alice.withdraw(&p.info.reference, "bug").unwrap();
    bob.refresh();
    let count = host.count();
    // DIST-F-31 (part): a withdrawn release is refused with its reason, before any request for
    // the package and with no file kept; the compromised-channel check and the hash check are
    // in sibling tests.
    assert!(
        matches!(bob.fetch(&p.info.reference), Err(DistError::Withdrawn { reason, .. }) if reason == "bug")
    );
    assert_eq!(host.count(), count);
    assert!(
        !b.path()
            .join("dist/packages")
            .join(p.info.release.package.to_string())
            .exists()
    );
}
#[test]
fn ac1_fetch_refuses_compromised_channel_dist_f_31() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let f = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let bob = open(b.path());
    let backup = alice.backup("passphrase").unwrap();
    let zero = alice.set_name("Alice").unwrap();
    let release = alice.publish(fixture("1.0.0", false)).unwrap();
    alice.set_name("Alice two").unwrap();
    let key = alice.identity().unwrap();
    let host = TestHost::serve(&alice.site_dir());
    bob.follow(&Link::new(key, &host.url, None).unwrap())
        .unwrap();
    // A second statement at seq 1, signed with Alice's key by another home.
    let fork = open(f.path());
    fork.restore(&backup, "passphrase").unwrap();
    fork.ingest(&key, vec![zero.clone()], Reason::Asked);
    fork.confirm_own_head(0, &zero.id()).unwrap();
    let other = fork.set_name("Other").unwrap();
    std::fs::write(alice.site_dir().join("head"), other.bytes()).unwrap();
    std::fs::write(alice.site_dir().join("entries/1"), other.bytes()).unwrap();
    assert!(matches!(
        bob.refresh()[0].outcome,
        Outcome::Compromised { seq: 1 }
    ));
    let count = host.count();
    // DIST-F-31 (part): a release of a compromised channel is refused with no request for the
    // package and no file kept; the withdrawn check and the hash check are in sibling tests.
    assert!(matches!(
        bob.fetch(&release.info.reference),
        Err(DistError::Compromised { seq: 1, .. })
    ));
    assert_eq!(host.count(), count);
    assert!(
        !b.path()
            .join("dist/packages")
            .join(release.info.release.package.to_string())
            .exists()
    );
}
#[test]
fn ac1_package_of_another_slug_or_version_is_refused_dist_f_32() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/reading-list");
    let package = watane_pkg::pack(&dir, false).unwrap();
    let m = watane_pkg::Mod::read(&dir).unwrap();
    for field in ["slug", "version"] {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let f = tempfile::tempdir().unwrap();
        let site = tempfile::tempdir().unwrap();
        let alice = open(a.path());
        let backup = alice.backup("passphrase").unwrap();
        let zero = alice.set_name("Alice").unwrap();
        let key = alice.identity().unwrap();
        // A signed release that names the package's hash but another slug or version than the
        // package holds: only the signer of the channel can make it, here with log alone.
        let mut release = Release::new(&m, &package).unwrap();
        match field {
            "slug" => release.slug = "other".parse().unwrap(),
            _ => release.version = "9.9.9".parse().unwrap(),
        }
        let fork = watane_log::Log::open(&f.path().join("log")).unwrap();
        fork.restore_identity(&backup, "passphrase").unwrap();
        fork.ingest(&key, std::slice::from_ref(&zero)).unwrap();
        fork.confirm_own_head().unwrap();
        let entry = fork.append("release", &release.encode()).unwrap();
        std::fs::create_dir_all(site.path().join("entries")).unwrap();
        std::fs::create_dir_all(site.path().join("packages")).unwrap();
        std::fs::write(site.path().join("head"), entry.bytes()).unwrap();
        std::fs::write(site.path().join("entries/0"), zero.bytes()).unwrap();
        std::fs::write(site.path().join("entries/1"), entry.bytes()).unwrap();
        let id = package.id();
        std::fs::write(
            site.path().join(format!("packages/{id}")),
            package.as_bytes(),
        )
        .unwrap();
        let host = TestHost::serve(site.path());
        let bob = open(b.path());
        bob.follow(&Link::new(key, &host.url, None).unwrap())
            .unwrap();
        let reference = ReleaseRef {
            publisher: PublisherKey::from_bytes(*key.as_bytes()),
            slug: release.slug.clone(),
            version: release.version.clone(),
        };
        // DIST-F-32 (part): bytes whose hash equals the release but whose slug or version
        // differs are refused as a package mismatch naming the field and the address, and none
        // is kept; the differing hash is checked by the hash-mismatch test above.
        let error = bob.fetch(&reference).unwrap_err();
        assert!(
            matches!(&error, DistError::PackageMismatch { url, cause: ReleaseError::Mismatch { field: f } }
                if *url == format!("{}packages/{id}", host.url) && *f == field),
            "{field}: {error:?}"
        );
        assert!(error.to_string().contains(field), "{error}");
        assert!(!b.path().join("dist/packages").join(id.to_string()).exists());
    }
}
#[test]
fn ac1_open_link_follows_refreshes_and_fetches_newest_live_release_dist_f_33() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let bob = open(b.path());
    alice.publish(fixture("1.0.0", false)).unwrap();
    let host = TestHost::serve(&alice.site_dir());
    let link = Link::new(
        alice.identity().unwrap(),
        &host.url,
        Some(&"reading-list".parse().unwrap()),
    )
    .unwrap();
    // DIST-F-33: a link of an unfollowed channel is followed, then its newest live release comes.
    assert!(bob.followed().unwrap().is_empty());
    let first = bob.open_link(&link).unwrap();
    assert_eq!(first.info.reference.version.to_string(), "1.0.0");
    assert_eq!(bob.followed().unwrap().len(), 1);
    // A channel that is already followed is refreshed first: 1.1.0 is new to Bob, 1.2.0 is new
    // and withdrawn, so 1.1.0 is the newest release that is not withdrawn.
    alice.publish(fixture("1.1.0", false)).unwrap();
    let newest = alice.publish(fixture("1.2.0", false)).unwrap();
    alice.withdraw(&newest.info.reference, "bug").unwrap();
    let second = bob.open_link(&link).unwrap();
    assert_eq!(second.info.reference.version.to_string(), "1.1.0");
    assert_eq!(second.package.as_bytes(), fixture("1.1.0", false));
    assert_eq!(bob.followed().unwrap().len(), 1);
}
#[test]
fn ac3_refusals_name_cause_address_and_statement_dist_f_37() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let alice = open(a.path());
    let p = alice.publish(fixture("1.0.0", false)).unwrap();
    let host = TestHost::serve(&alice.site_dir());
    let link = Link::new(alice.identity().unwrap(), &host.url, None).unwrap();
    // A statement file with one changed byte: the follow fails and the text names the cause
    // and the address of the file.
    let path = alice.site_dir().join("entries/0");
    let good = std::fs::read(&path).unwrap();
    let mut bad = good.clone();
    bad[10] ^= 1;
    std::fs::write(&path, bad).unwrap();
    let bob = open(b.path());
    let text = bob.follow(&link).unwrap_err().to_string();
    assert!(text.contains(&format!("{}entries/0", host.url)), "{text}");
    assert!(text.contains("differs from head"), "{text}");
    std::fs::write(&path, good).unwrap();
    bob.follow(&link).unwrap();
    // A withdrawn release: the text names the cause, the statement (the release) and the reason.
    alice.withdraw(&p.info.reference, "found a bug").unwrap();
    bob.refresh();
    let text = bob.fetch(&p.info.reference).unwrap_err().to_string();
    assert!(text.contains("withdrawn"), "{text}");
    assert!(text.contains(&p.info.reference.to_string()), "{text}");
    assert!(text.contains("found a bug"), "{text}");
    // DIST-F-37 (part): the text of a changed statement file and of a withdrawn release is
    // checked here, and of a changed package in the first test of this file; the text of the
    // other refusals (limits, wrong channel, compromised channel, refused confirmation) is not.
}
