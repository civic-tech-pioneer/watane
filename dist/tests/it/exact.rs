//! Exact keyless reads through the shared verifier (TECHNICAL 5.7.1).
#![allow(clippy::unwrap_used, reason = "tests may panic")]
use crate::support::*;
use watane_dist::*;

#[test]
fn exact_online_then_offline_and_pin_refusals() {
    let source = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let publisher = open(source.path());
    let released = publisher.publish(fixture("1.0.0", false)).unwrap();
    let host = TestHost::serve(&publisher.site_dir());
    let link = Link::new(publisher.identity().unwrap(), &host.url, None).unwrap();
    let mut options = fast_options();
    options.listed_local = true;
    let reader = Dist::open_keyless(cache.path(), options).unwrap();
    let reference = &released.info.reference;
    let entry = released.info.entry;
    let package = &released.info.release.package;
    let online = reader
        .fetch_exact(reference, &link, entry, package, false)
        .unwrap();
    assert_eq!(online.freshness, ExactFreshness::Current);
    assert_eq!(online.fetched.info.entry, entry);
    let count = host.count();
    let offline = reader
        .fetch_exact(reference, &link, entry, package, true)
        .unwrap();
    assert_eq!(offline.freshness, ExactFreshness::Offline);
    assert_eq!(host.count(), count);
    reader
        .fetch_exact(
            reference,
            &link,
            EntryId::from_bytes([0; 32]),
            package,
            true,
        )
        .unwrap_err();
    let wrong = PackageId::of(b"wrong");
    reader
        .fetch_exact(reference, &link, entry, &wrong, true)
        .unwrap_err();
    let path = cache.path().join("dist/packages").join(package.to_string());
    std::fs::write(path, b"tampered").unwrap();
    reader
        .fetch_exact(reference, &link, entry, package, true)
        .unwrap_err();
}

#[test]
fn exact_withdrawal_and_bad_head_are_refused() {
    let source = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let publisher = open(source.path());
    let released = publisher.publish(fixture("1.0.0", false)).unwrap();
    let host = TestHost::serve(&publisher.site_dir());
    let link = Link::new(publisher.identity().unwrap(), &host.url, None).unwrap();
    let mut options = fast_options();
    options.listed_local = true;
    let reader = Dist::open_keyless(cache.path(), options).unwrap();
    let reference = &released.info.reference;
    let entry = released.info.entry;
    let package = &released.info.release.package;
    reader
        .fetch_exact(reference, &link, entry, package, false)
        .unwrap();
    publisher.withdraw(reference, "bad release").unwrap();
    assert!(matches!(
        reader.fetch_exact(reference, &link, entry, package, false),
        Err(DistError::Withdrawn { .. })
    ));
    assert!(matches!(
        reader.fetch_exact(reference, &link, entry, package, true),
        Err(DistError::Withdrawn { .. })
    ));
}

#[test]
fn helper_reads_prepared_cache_without_network_and_reports_lock() {
    use std::process::Command;
    let source = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let publisher = open(source.path());
    let released = publisher.publish(fixture("1.0.0", false)).unwrap();
    let host = TestHost::serve(&publisher.site_dir());
    let link = Link::new(publisher.identity().unwrap(), &host.url, None).unwrap();
    let mut options = fast_options();
    options.listed_local = true;
    let reader = Dist::open_keyless(cache.path(), options).unwrap();
    let reference = &released.info.reference;
    let entry = released.info.entry;
    let package = &released.info.release.package;
    reader
        .fetch_exact(reference, &link, entry, package, false)
        .unwrap();
    let helper = std::env::var("CARGO_BIN_EXE_watane-fetch").expect("Cargo helper executable");
    let command = || {
        let mut c = Command::new(&helper);
        c.args([
            "--cache",
            cache.path().to_str().unwrap(),
            "--reference",
            &reference.to_string(),
            "--link",
            &link.to_string(),
            "--entry",
            &entry.to_string(),
            "--package",
            &package.to_string(),
            "--offline",
        ]);
        c
    };
    let locked = command().output().unwrap();
    assert_eq!(locked.status.code(), Some(4));
    drop(reader);
    let count = host.count();
    let output = command().output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let result: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["freshness"], "offline");
    assert_eq!(result["entry"], entry.to_string());
    assert_eq!(result["provider_hints"], serde_json::json!([]));
    assert_eq!(host.count(), count);
    assert!(!cache.path().join("log/identity.key").exists());
    let version = Command::new(&helper).arg("--version").output().unwrap();
    assert!(version.status.success());
    let help = Command::new(&helper).arg("--help").output().unwrap();
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).starts_with("usage: watane-fetch "));
    assert_eq!(
        String::from_utf8_lossy(&version.stdout),
        format!("watane-fetch {}\n", env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(
        Command::new(&helper)
            .arg("--unknown")
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
    assert_eq!(
        Command::new(&helper)
            .args(["--cache", "a", "--cache", "b"])
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
    let conflict = command().arg("--require-live").output().unwrap();
    assert_eq!(conflict.status.code(), Some(2));
    let missing = Command::new(&helper)
        .args([
            "--cache",
            cache.path().to_str().unwrap(),
            "--reference",
            &reference.to_string(),
            "--link",
            &link.to_string(),
            "--entry",
            &entry.to_string(),
            "--package",
            &PackageId::of(b"missing").to_string(),
            "--offline",
        ])
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(3));
}

#[test]
fn exact_live_rechecks_package_on_warm_cache() {
    let source = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let publisher = open(source.path());
    let released = publisher.publish(fixture("1.0.0", false)).unwrap();
    let host = TestHost::serve(&publisher.site_dir());
    let link = Link::new(publisher.identity().unwrap(), &host.url, None).unwrap();
    let mut options = fast_options();
    options.listed_local = true;
    let reader = Dist::open_keyless(cache.path(), options).unwrap();
    let reference = &released.info.reference;
    let entry = released.info.entry;
    let package = &released.info.release.package;
    reader
        .fetch_exact(reference, &link, entry, package, false)
        .unwrap();
    let requests = host.count();
    reader
        .fetch_exact_live(reference, &link, entry, package)
        .unwrap();
    assert!(host.count() >= requests + 2, "head and package requested");
    std::fs::write(
        publisher
            .site_dir()
            .join("packages")
            .join(package.to_string()),
        b"bad bytes",
    )
    .unwrap();
    assert!(matches!(
        reader.fetch_exact_live(reference, &link, entry, package),
        Err(DistError::HashMismatch { .. })
    ));
}

#[test]
fn exact_guarded_link_is_refused_without_request() {
    let source = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let publisher = open(source.path());
    let released = publisher.publish(fixture("1.0.0", false)).unwrap();
    let host = TestHost::serve(&publisher.site_dir());
    let link = Link::new(publisher.identity().unwrap(), &host.url, None).unwrap();
    let reader = Dist::open_keyless(cache.path(), fast_options()).unwrap();
    assert!(matches!(
        reader.fetch_exact(
            &released.info.reference,
            &link,
            released.info.entry,
            &released.info.release.package,
            false
        ),
        Err(DistError::BadUrl { .. })
    ));
    assert_eq!(host.count(), 0);
    let wrong = Link::new(PublicKey::from_bytes(&[1; 32]).unwrap(), &host.url, None).unwrap();
    assert!(matches!(
        reader.fetch_exact(
            &released.info.reference,
            &wrong,
            released.info.entry,
            &released.info.release.package,
            true
        ),
        Err(DistError::BadLink { .. })
    ));
    assert_eq!(host.count(), 0);
    let other_slug: Slug = "another-mod".parse().unwrap();
    let wrong_slug =
        Link::new(publisher.identity().unwrap(), &host.url, Some(&other_slug)).unwrap();
    assert!(matches!(
        reader.fetch_exact(
            &released.info.reference,
            &wrong_slug,
            released.info.entry,
            &released.info.release.package,
            true
        ),
        Err(DistError::BadLink { .. })
    ));
    let unknown: ReleaseRef = format!("{}/reading-list@9.0.0", publisher.identity().unwrap())
        .parse()
        .unwrap();
    assert!(matches!(
        reader.fetch_exact(
            &unknown,
            &link,
            released.info.entry,
            &released.info.release.package,
            true
        ),
        Err(DistError::UnknownRelease { .. })
    ));
}

#[test]
fn exact_unavailable_site_falls_back_to_verified_cache() {
    let source = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let publisher = open(source.path());
    let released = publisher.publish(fixture("1.0.0", false)).unwrap();
    let host = TestHost::serve(&publisher.site_dir());
    let link = Link::new(publisher.identity().unwrap(), &host.url, None).unwrap();
    let mut options = down_host_options();
    options.listed_local = true;
    let reader = Dist::open_keyless(cache.path(), options).unwrap();
    let reference = &released.info.reference;
    let entry = released.info.entry;
    let package = &released.info.release.package;
    reader
        .fetch_exact(reference, &link, entry, package, false)
        .unwrap();
    drop(host);
    let cached = reader
        .fetch_exact(reference, &link, entry, package, false)
        .unwrap();
    assert_eq!(cached.freshness, ExactFreshness::Cached);
    reader
        .fetch_exact_live(reference, &link, entry, package)
        .unwrap_err();
}

#[test]
fn exact_and_app_read_reject_tampered_signed_head() {
    let source = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let app_home = tempfile::tempdir().unwrap();
    let publisher = open(source.path());
    let released = publisher.publish(fixture("1.0.0", false)).unwrap();
    let head_path = publisher.site_dir().join("head");
    let mut head = std::fs::read(&head_path).unwrap();
    let last = head.len() - 1;
    head[last] ^= 1;
    std::fs::write(&head_path, head).unwrap();
    let host = TestHost::serve(&publisher.site_dir());
    let link = Link::new(
        publisher.identity().unwrap(),
        &host.url,
        Some(&released.info.reference.slug),
    )
    .unwrap();
    let mut options = fast_options();
    options.listed_local = true;
    let reader = Dist::open_keyless(cache.path(), options.clone()).unwrap();
    let app = Dist::open(
        app_home.path(),
        std::sync::Arc::new(RecordingConfirm::new([])),
        options,
    )
    .unwrap();
    assert!(matches!(
        reader.fetch_exact(
            &released.info.reference,
            &link,
            released.info.entry,
            &released.info.release.package,
            false
        ),
        Err(DistError::Invalid { .. })
    ));
    assert!(matches!(
        app.read_link(&link),
        Err(DistError::Invalid { .. })
    ));
}

#[test]
fn exact_fork_stops_even_with_cached_package() {
    let source = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let fork_home = tempfile::tempdir().unwrap();
    let publisher = open(source.path());
    let zero = publisher.set_name("Alice").unwrap();
    let released = publisher.publish(fixture("1.0.0", false)).unwrap();
    let host = TestHost::serve(&publisher.site_dir());
    let key = publisher.identity().unwrap();
    let link = Link::new(key, &host.url, None).unwrap();
    let mut options = fast_options();
    options.listed_local = true;
    let reader = Dist::open_keyless(cache.path(), options).unwrap();
    let reference = &released.info.reference;
    let entry = released.info.entry;
    let package = &released.info.release.package;
    reader
        .fetch_exact(reference, &link, entry, package, false)
        .unwrap();
    let fork = watane_log::Log::open(&fork_home.path().join("log")).unwrap();
    fork.restore_identity(&publisher.backup("passphrase").unwrap(), "passphrase")
        .unwrap();
    fork.ingest(&key, &[zero]).unwrap();
    fork.confirm_own_head().unwrap();
    let other = fork.append("profile", b"\x81\x65Other").unwrap();
    std::fs::write(publisher.site_dir().join("head"), other.bytes()).unwrap();
    std::fs::write(publisher.site_dir().join("entries/1"), other.bytes()).unwrap();
    assert!(matches!(
        reader.fetch_exact(reference, &link, entry, package, false),
        Err(DistError::Compromised { .. })
    ));
    let count = host.count();
    assert!(matches!(
        reader.fetch_exact(reference, &link, entry, package, true),
        Err(DistError::Compromised { .. })
    ));
    assert_eq!(host.count(), count);
}

#[test]
fn exact_stale_site_reports_cached_head() {
    let source = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let publisher = open(source.path());
    let released = publisher.publish(fixture("1.0.0", false)).unwrap();
    publisher.set_name("new name").unwrap();
    let host = TestHost::serve(&publisher.site_dir());
    let link = Link::new(publisher.identity().unwrap(), &host.url, None).unwrap();
    let mut options = fast_options();
    options.listed_local = true;
    let reader = Dist::open_keyless(cache.path(), options).unwrap();
    let reference = &released.info.reference;
    let entry = released.info.entry;
    let package = &released.info.release.package;
    reader
        .fetch_exact(reference, &link, entry, package, false)
        .unwrap();
    std::fs::write(publisher.site_dir().join("head"), released.entry.bytes()).unwrap();
    let stale = reader
        .fetch_exact(reference, &link, entry, package, false)
        .unwrap();
    assert_eq!(stale.freshness, ExactFreshness::Cached);
    assert_eq!(stale.head, Some(1));
    reader
        .fetch_exact_live(reference, &link, entry, package)
        .unwrap_err();
}

#[test]
fn exact_live_refuses_site_without_entries() {
    let source = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let publisher = open(source.path());
    let released = publisher.publish(fixture("1.0.0", false)).unwrap();
    let host = TestHost::serve(&publisher.site_dir());
    let link = Link::new(publisher.identity().unwrap(), &host.url, None).unwrap();
    let mut options = fast_options();
    options.listed_local = true;
    let reader = Dist::open_keyless(cache.path(), options).unwrap();
    let reference = &released.info.reference;
    let (entry, package) = (released.info.entry, &released.info.release.package);
    reader
        .fetch_exact(reference, &link, entry, package, false)
        .unwrap();
    std::fs::remove_dir_all(publisher.site_dir().join("entries")).unwrap();
    reader
        .fetch_exact_live(reference, &link, entry, package)
        .unwrap_err();
}

#[test]
fn regress_s426_tampered_cache_heals_online_like_app() {
    let source = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let publisher = open(source.path());
    let released = publisher.publish(fixture("1.0.0", false)).unwrap();
    let host = TestHost::serve(&publisher.site_dir());
    let link = Link::new(publisher.identity().unwrap(), &host.url, None).unwrap();
    let mut options = fast_options();
    options.listed_local = true;
    let reader = Dist::open_keyless(cache.path(), options).unwrap();
    let reference = &released.info.reference;
    let entry = released.info.entry;
    let package = &released.info.release.package;
    reader
        .fetch_exact(reference, &link, entry, package, false)
        .unwrap();
    let path = cache.path().join("dist/packages").join(package.to_string());
    std::fs::write(&path, b"tampered").unwrap();
    reader
        .fetch_exact_live(reference, &link, entry, package)
        .unwrap();
    std::fs::write(&path, b"tampered").unwrap();
    reader
        .fetch_exact(reference, &link, entry, package, false)
        .unwrap();
    let want = std::fs::read(
        publisher
            .site_dir()
            .join("packages")
            .join(package.to_string()),
    )
    .unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), want);
}
