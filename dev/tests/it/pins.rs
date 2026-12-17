//! Release-managed projects: `watane.lock`, `deps sync`, and builds from verified pins (TECHNICAL 10.3.1).
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::in_process;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use watane_dist::{Confirm, Decision, Dist, DistError, Link, Options, SignRequest};

struct Approve;
impl Confirm for Approve {
    fn confirm(&self, _: &SignRequest) -> Decision {
        Decision::Approve
    }
}
fn options() -> Options {
    Options {
        entry_timeout: std::time::Duration::from_secs(10),
        package_timeout: std::time::Duration::from_secs(10),
        max_package: 4096 * 16,
        listed_local: true,
        ..Default::default()
    }
}

/// The real helper, built once per run with the loopback feature used by these fixtures.
/// CI passes the binary from its preceding workspace build to avoid a nested Cargo build.
fn helper() -> &'static Path {
    static HELPER: OnceLock<PathBuf> = OnceLock::new();
    HELPER.get_or_init(|| {
        if let Some(prebuilt) = std::env::var_os("WATANE_FETCH_CI_BIN") {
            let path = PathBuf::from(prebuilt);
            assert!(path.is_file(), "{}", path.display());
            return path;
        }
        let mut build = std::process::Command::new(env!("CARGO"));
        build.args([
            "build",
            "-p",
            "watane-dist",
            "--bin",
            "watane-fetch",
            "--features",
            "test-loopback",
        ]);
        for (name, _) in std::env::vars_os() {
            let name = name.to_string_lossy();
            if [
                "CARGO_PKG_",
                "CARGO_MANIFEST_",
                "CARGO_CRATE_",
                "CARGO_BIN_",
                "CARGO_PRIMARY_",
            ]
            .iter()
            .any(|p| name.starts_with(p))
                || name == "CARGO_TARGET_TMPDIR"
            {
                build.env_remove(&*name);
            }
        }
        let status = build.status().unwrap();
        assert!(status.success());
        let dev = PathBuf::from(crate::binary_path("CARGO_BIN_EXE_watane-dev"));
        let path = dev.with_file_name(format!("watane-fetch{}", std::env::consts::EXE_SUFFIX));
        assert!(path.is_file(), "{}", path.display());
        path
    })
}

/// A static host that counts its requests.
struct Host {
    url: String,
    requests: Arc<std::sync::atomic::AtomicUsize>,
    stop: Arc<std::sync::atomic::AtomicBool>,
    server: Arc<tiny_http::Server>,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl Host {
    fn serve(dir: PathBuf) -> Self {
        use std::sync::atomic::Ordering::SeqCst;
        let server = Arc::new(tiny_http::Server::http("127.0.0.1:0").unwrap());
        let url = format!("http://{}/", server.server_addr());
        let requests = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (s, r, q) = (
            Arc::clone(&server),
            Arc::clone(&requests),
            Arc::clone(&stop),
        );
        let worker = std::thread::spawn(move || {
            while !q.load(SeqCst) {
                let Ok(Some(req)) = s.recv_timeout(std::time::Duration::from_millis(50)) else {
                    continue;
                };
                r.fetch_add(1, SeqCst);
                let path = req.url().trim_start_matches('/').to_string();
                assert!(!path.contains(".."));
                let _ = match fs::read(dir.join(path)) {
                    Ok(bytes) => req.respond(tiny_http::Response::from_data(bytes)),
                    Err(_) => req.respond(tiny_http::Response::empty(404)),
                };
            }
        });
        Self {
            url,
            requests,
            stop,
            server,
            worker: Some(worker),
        }
    }
    fn count(&self) -> usize {
        self.requests.load(std::sync::atomic::Ordering::SeqCst)
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        self.server.unblock();
        self.worker.take().unwrap().join().unwrap();
    }
}

/// The host WIT of this build in a fixture, as a provider packed by this distribution holds it.
fn current_host_wit(dir: &Path) {
    let slot = dir.join("wit/deps/watane-host");
    fs::create_dir_all(&slot).unwrap();
    fs::write(slot.join("host.wit"), watane_host::ASYNC_HOST_WIT).unwrap();
}
fn dist_fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../dist/tests/fixtures")
}
fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        if e.file_type().unwrap().is_dir() {
            copy(&e.path(), &to.join(e.file_name()));
        } else {
            fs::copy(e.path(), to.join(e.file_name())).unwrap();
        }
    }
}
/// The provider `reading-list`. Only 0.1.0 has the prebuilt component (it exports books); any
/// other version is a page. `extra` changes the WIT without changing what the component exports.
fn reading_list(version: &str, extra: &str) -> Vec<u8> {
    let t = tempfile::tempdir().unwrap();
    copy(&dist_fixtures().join("reading-list"), t.path());
    current_host_wit(t.path());
    let (items, logic) = if version == "0.1.0" {
        ("export books;", true)
    } else {
        ("", false)
    };
    fs::write(
        t.path().join("wit/world.wit"),
        format!(
            "package mods:reading-list@{version};\ninterface books {{ count: func() -> u32; }}\ninterface api {{ ping: func(); {extra} }}\nworld app {{ {items} }}\n"
        ),
    )
    .unwrap();
    if logic {
        fs::copy(
            dist_fixtures().join("search/offer.wasm"),
            t.path().join("logic.wasm"),
        )
        .unwrap();
    }
    watane_pkg::pack(t.path(), false).unwrap().into_bytes()
}
/// The mod `caller` with its prebuilt component: it imports `mods:reading-list/books@0.1.0`.
/// `generated` adds the committed copy of its provider, which a managed project never takes.
fn caller_source(dir: &Path, generated: Option<&str>) {
    copy(&dist_fixtures().join("reading-list"), dir);
    current_host_wit(dir);
    fs::write(
        dir.join("wit/world.wit"),
        "package mods:caller@0.1.0;\ninterface books { count: func() -> u32; }\ninterface api { ping: func(); }\nworld app { import mods:reading-list/books@0.1.0; export api; }\n",
    )
    .unwrap();
    fs::copy(
        dist_fixtures().join("search/call.wasm"),
        dir.join("logic.wasm"),
    )
    .unwrap();
    fs::write(dir.join("tests/ping.json"), r#"{"fakes": {"mods:reading-list/books": {"count": 3}}, "steps": [{"call": "api.ping", "fails": "trap"}]}"#).unwrap();
    if let Some(key) = generated {
        let slot = dir.join("wit/deps/reading-list");
        fs::create_dir_all(&slot).unwrap();
        fs::write(slot.join("world.wit"), "package mods:reading-list@0.1.0;\ninterface books { count: func() -> u32; }\ninterface api { ping: func(); }\nworld app { export books; }\n").unwrap();
        fs::write(
            dir.join("deps.json"),
            format!(r#"{{"mods:reading-list":"{key}"}}"#),
        )
        .unwrap();
    }
}
/// The provider `caller` (it requires `reading-list` 0.1.0 from `key`).
fn caller_package(key: &str) -> Vec<u8> {
    let t = tempfile::tempdir().unwrap();
    caller_source(t.path(), Some(key));
    watane_pkg::pack(t.path(), false).unwrap().into_bytes()
}

struct Project {
    _temp: tempfile::TempDir,
    dir: PathBuf,
    cache: PathBuf,
    site: Dist,
    _site_home: tempfile::TempDir,
    host: Host,
    key: String,
    released: Vec<watane_dist::Published>,
}
impl Project {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let site_home = tempfile::tempdir().unwrap();
        let site = Dist::open(site_home.path(), Arc::new(Approve), options()).unwrap();
        let host = Host::serve(site.site_dir());
        let key = site.identity().unwrap().to_string();
        let dir = temp.path().join("caller").canonicalize_parent();
        fs::create_dir_all(&dir).unwrap();
        caller_source(&dir, None);
        let cache = temp.path().join("cache");
        fs::create_dir_all(&cache).unwrap();
        Self {
            dir: dir.canonicalize().unwrap(),
            cache: cache.canonicalize().unwrap(),
            _temp: temp,
            site,
            _site_home: site_home,
            host,
            key,
            released: vec![],
        }
    }
    fn publish(&mut self, bytes: Vec<u8>) -> usize {
        self.released.push(self.site.publish(bytes).unwrap());
        self.released.len() - 1
    }
    fn link(&self) -> Link {
        Link::new(self.site.identity().unwrap(), &self.host.url, None).unwrap()
    }
    /// Fetch the release into `<cache>/release-inputs` as `watane-fetch` online would.
    fn warm(&self, at: usize) {
        let r = &self.released[at];
        // A forked helper of a parallel test can briefly inherit the store lock: retry Locked only.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let dist = loop {
            match Dist::open_keyless(&self.cache.join("release-inputs"), options()) {
                Err(DistError::Locked { .. }) if std::time::Instant::now() < deadline => {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                other => break other.unwrap(),
            }
        };
        dist.fetch_exact(
            &r.info.reference,
            &self.link(),
            r.info.entry,
            &r.info.release.package,
            false,
        )
        .unwrap();
    }
    fn record(&self, at: usize) -> Value {
        let r = &self.released[at];
        json!({
            "release": r.info.reference.to_string(),
            "base": self.link().to_string(),
            "entry": r.info.entry.to_string(),
            "package": r.info.release.package.to_string(),
        })
    }
    fn lock(&self, direct: &[usize], providers: &[usize]) -> Value {
        let mut direct: Vec<_> = direct
            .iter()
            .map(|i| self.released[*i].info.reference.to_string())
            .collect();
        direct.sort();
        let mut providers: Vec<_> = providers.iter().map(|i| self.record(*i)).collect();
        providers.sort_by_key(|r| r["release"].as_str().unwrap().to_string());
        json!({
            "format": 1,
            "watane": {"version": env!("CARGO_PKG_VERSION"), "host_wit_sha256": host_wit_digest()},
            "direct": direct,
            "providers": providers,
        })
    }
    fn write_lock(&self, lock: &Value) {
        fs::write(
            self.dir.join("watane.lock"),
            serde_json::to_string_pretty(lock).unwrap(),
        )
        .unwrap();
    }
    fn run(&self, args: &[&str], fetch: Option<&Path>) -> (i32, Value) {
        let fetch = fetch.unwrap_or_else(|| helper());
        in_process::dev(
            &self.dir,
            args,
            &[
                ("WATANE_DEV_CACHE", Some(self.cache.as_os_str())),
                ("WATANE_FETCH", Some(fetch.as_os_str())),
            ],
        )
    }
    fn count(&self) -> usize {
        self.host.count()
    }
}
trait CanonicalParent {
    fn canonicalize_parent(self) -> PathBuf;
}
impl CanonicalParent for PathBuf {
    fn canonicalize_parent(self) -> PathBuf {
        self.parent()
            .unwrap()
            .canonicalize()
            .unwrap()
            .join(self.file_name().unwrap())
    }
}
fn host_wit_digest() -> String {
    Sha256::digest(watane_host::ASYNC_HOST_WIT.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
fn code(v: &Value) -> &str {
    v["errors"][0]["code"].as_str().unwrap_or("none")
}
/// A helper script: records its argv to `log` and then runs `body`.
#[cfg(unix)]
fn script(dir: &Path, name: &str, body: &str) -> (PathBuf, PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join(name);
    let log = dir.join(format!("{name}.log"));
    fs::write(
        &path,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\n{body}\n",
            log.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    (path, log)
}

/// One simple project: `caller` imports the `reading-list` release 0.1.0.
fn simple() -> Project {
    let mut p = Project::new();
    let i = p.publish(reading_list("0.1.0", ""));
    p.write_lock(&p.lock(&[i], &[i]));
    p
}

#[test]
fn regress_s446_p2_2_managed_stage_pins_async_host_wit() {
    let p = Project::new();
    fs::remove_dir_all(&p.dir).unwrap();
    watane_dev::template::new_mod(&p.dir, "caller").unwrap();
    let digest = format!(
        "{:x}",
        Sha256::digest(watane_host::ASYNC_HOST_WIT.as_bytes())
    );
    let mut lock = p.lock(&[], &[]);
    lock["watane"]["host_wit_sha256"] = json!(digest);
    p.write_lock(&lock);
    let (status, result) = p.run(&["deps", "sync", "--offline", "--json"], None);
    assert_eq!(status, 0, "{result}");
    assert_eq!(
        fs::read_to_string(stage_of(&p).join("wit/deps/watane-host/host.wit")).unwrap(),
        watane_host::ASYNC_HOST_WIT
    );
    assert_eq!(
        fs::read_to_string(p.cache.join("host-wit").join(format!("{digest}.wit"))).unwrap(),
        watane_host::ASYNC_HOST_WIT
    );
}

#[test]
fn ac2_platform_pin_is_checked_before_any_helper_call() {
    let p = simple();
    // A warm cache does not skip the check.
    p.warm(0);
    let before = p.count();
    let missing = p.dir.join("no-such-helper");
    let mut lock = p.lock(&[0], &[0]);
    lock["watane"]["version"] = json!("0.0.1");
    p.write_lock(&lock);
    for args in [
        vec!["check", "--json"],
        vec!["deps", "sync", "--offline", "--json"],
    ] {
        let (status, v) = p.run(&args, Some(&missing));
        assert_eq!(status, 3, "{v}");
        assert_eq!(code(&v), "env.deps_platform");
        assert_eq!(
            v["errors"][0]["file"],
            p.dir.join("watane.lock").to_str().unwrap()
        );
        let message = v["errors"][0]["message"].as_str().unwrap();
        assert!(
            message.contains(&format!("watane-dev {}", env!("CARGO_PKG_VERSION"))),
            "{message}"
        );
        assert!(message.contains("expected watane-dev 0.0.1"), "{message}");
        assert!(message.contains(&host_wit_digest()), "{message}");
        let fix = v["errors"][0]["fix"].as_str().unwrap();
        assert_platform_block(fix, "0.0.1");
        assert!(fix.contains("watane-dev"), "{fix}");
    }
    let mut lock = p.lock(&[0], &[0]);
    lock["watane"]["host_wit_sha256"] = json!("0".repeat(64));
    p.write_lock(&lock);
    let (status, v) = p.run(&["test", "--json"], Some(&missing));
    assert_eq!(status, 3, "{v}");
    let message = v["errors"][0]["message"].as_str().unwrap();
    assert!(
        message.contains(&host_wit_digest()) && message.contains(&"0".repeat(64)),
        "{message}"
    );
    assert_eq!(p.count(), before);
}

#[test]
// DEV-F-56 (part): checks that offline sync, check, test and serve name an absent pinned provider and the sync fix without a request; not helper verification or updates.
// F-BUILD-5 (part): checks that test reports the missing published provider from a cold cache offline; not preparation, verification or updates.
fn ac3_cold_cache_names_the_first_missing_provider_f_build_5_dev_f_56() {
    let p = simple();
    let release = p.released[0].info.reference.to_string();
    for args in [
        vec!["deps", "sync", "--offline", "--json"],
        vec!["check", "--json"],
        vec!["test", "--json"],
        vec!["serve", "--json"],
    ] {
        let (status, v) = p.run(&args, None);
        assert_eq!(status, 1, "{v}");
        assert_eq!(code(&v), "mod.release_provider_missing");
        assert!(
            v["errors"][0]["message"]
                .as_str()
                .unwrap()
                .contains(&release)
        );
        assert_eq!(
            v["errors"][0]["fix"],
            format!(
                "Run: watane-dev deps sync --dir {}",
                crate::support::shell_path(&p.dir)
            )
        );
    }
    assert_eq!(p.count(), 0, "no request reached the site");
}

#[test]
// DEV-F-56 (part): checks that sync, check and test use a verified pinned provider and host WIT offline without a request; not cold-cache errors or updates.
// F-BUILD-5 (part): checks that test uses the pinned provider from the verified cache offline; not online preparation or updates.
fn ac4_warm_cache_syncs_checks_and_tests_with_no_request_f_build_5_dev_f_56() {
    let p = simple();
    p.warm(0);
    let before = p.count();
    let (status, v) = p.run(&["deps", "sync", "--offline", "--json"], None);
    assert_eq!(status, 0, "{v}");
    assert_eq!(v["result"]["changes"], Value::Null);
    assert_eq!(v["result"]["providers"], json!([p.record(0)]));
    assert_eq!(
        v["result"]["lock"],
        p.dir.join("watane.lock").to_str().unwrap()
    );
    assert_eq!(v["result"]["watane"]["host_wit_sha256"], host_wit_digest());
    assert_eq!(v["result"]["channels"][0]["publisher"], p.key.as_str());
    assert_eq!(v["result"]["channels"][0]["freshness"], "offline");
    for args in [vec!["check", "--json"], vec!["test", "--json"]] {
        let (status, v) = p.run(&args, None);
        assert_eq!(status, 0, "{v}");
        assert_eq!(v["dir"], p.dir.to_str().unwrap());
    }
    assert_eq!(p.count(), before);
}

#[cfg(unix)]
#[test]
fn ac5_a_newer_upstream_release_never_changes_the_staged_bytes() {
    let mut p = simple();
    p.warm(0);
    let lock_before = fs::read(p.dir.join("watane.lock")).unwrap();
    p.publish(reading_list("0.2.0", "extra: func();"));
    // The real helper refuses loopback links online: this one reads the warm cache.
    let (forward, log) = script(
        p._temp.path(),
        "forward",
        &format!("exec '{}' \"$@\" --offline", helper().display()),
    );
    let (status, v) = p.run(&["deps", "sync", "--json"], Some(&forward));
    assert_eq!(status, 0, "{v}");
    assert!(!fs::read_to_string(&log).unwrap().contains("--offline"));
    let world = fs::read_to_string(p.dir.join("wit/deps/reading-list/world.wit")).unwrap();
    assert!(
        world.contains("mods:reading-list@0.1.0") && !world.contains("extra"),
        "{world}"
    );
    let (status, v) = p.run(&["test", "--json"], None);
    assert_eq!(status, 0, "{v}");
    assert_eq!(fs::read(p.dir.join("watane.lock")).unwrap(), lock_before);
}

#[test]
fn ac6_a_lock_that_disagrees_with_its_closure_is_refused_by_pin() {
    // A consumer of reading-list pinned without the reading-list it requires.
    let mut p = Project::new();
    let b = p.publish(reading_list("0.1.0", ""));
    let a = p.publish(caller_package(&p.key));
    p.warm(a);
    p.warm(b);
    p.write_lock(&p.lock(&[a], &[a]));
    let (status, v) = p.run(&["check", "--json"], None);
    assert_eq!(status, 1, "{v}");
    assert_eq!(code(&v), "deps.lock_invalid");
    let message = v["errors"][0]["message"].as_str().unwrap();
    assert!(
        message.starts_with(&format!(
            "cannot use {}",
            p.dir.join("watane.lock").display()
        )),
        "{message}"
    );
    assert!(
        message.contains(&format!("{}/reading-list@0.1.0", p.key)),
        "{message}"
    );
    // A pin that is not reachable from `direct`.
    p.write_lock(&p.lock(&[b], &[a, b]));
    let (_, v) = p.run(&["check", "--json"], None);
    assert_eq!(code(&v), "deps.lock_invalid");
    let message = v["errors"][0]["message"].as_str().unwrap();
    assert!(
        message.contains("not reachable") && message.contains("caller@0.1.0"),
        "{message}"
    );
    // `direct` that is not what the world imports.
    let project = &p.dir;
    fs::write(
        project.join("wit/world.wit"),
        "package mods:caller@0.1.0;\ninterface api { ping: func(); }\nworld app { export api; }\n",
    )
    .unwrap();
    p.write_lock(&p.lock(&[b], &[b]));
    let (_, v) = p.run(&["check", "--json"], None);
    assert_eq!(code(&v), "deps.lock_invalid", "{v}");
    assert!(
        v["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("mods:reading-list")
    );
    assert!(!p.dir.join("deps.json").exists());
    // A pinned reading-list whose WIT differs from the snapshot its consumer holds.
    let mut q = Project::new();
    let other = q.publish(reading_list("0.1.0", "other: func();"));
    let a = q.publish(caller_package(&q.key));
    q.warm(a);
    q.warm(other);
    q.write_lock(&q.lock(&[a], &[a, other]));
    let (_, v) = q.run(&["check", "--json"], None);
    assert_eq!(code(&v), "deps.lock_invalid", "{v}");
    assert!(
        v["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("wit/deps/reading-list")
    );
}

/// #516: an online `deps sync` through the real helper. The helper is the test build of
/// `watane-fetch` (feature `test-loopback`); a wrapper script sets its one opt-in variable,
/// because dev passes the process's own environment to the helper.
#[cfg(unix)]
#[test]
// DEV-F-56 (part): checks that an explicit online sync delegates the provider read to the real keyless dist helper and fills the verified cache; not offline use or updates.
// F-BUILD-5 (part): checks that maker tools prepare a published provider without the app through the real helper; not builds, tests or updates.
fn ac3_516_online_sync_runs_through_the_real_helper_and_fills_the_cache() {
    let p = simple();
    let (wrapper, _) = script(
        p._temp.path(),
        "loopback",
        &format!(
            "WATANE_FETCH_TEST_LOOPBACK=1 exec '{}' \"$@\"",
            helper().display()
        ),
    );
    let package = p.released[0].info.release.package.to_string();
    let stored = p.cache.join("release-inputs/dist/packages").join(&package);
    assert!(!stored.exists(), "a cold cache");
    let (status, v) = p.run(&["deps", "sync", "--json"], Some(&wrapper));
    assert_eq!(status, 0, "{v}");
    assert_eq!(v["result"]["providers"], json!([p.record(0)]));
    assert!(p.count() > 0, "the helper read the fixture release online");
    assert_eq!(
        fs::read(&stored).unwrap(),
        reading_list("0.1.0", ""),
        "the cache holds the verified package"
    );
}
/// The opt-in is inert without its variable: the real helper still refuses a loopback base.
#[test]
fn ac3_516_the_helper_without_the_opt_in_refuses_a_loopback_release() {
    let p = simple();
    let (status, v) = p.run(&["deps", "sync", "--json"], None);
    assert_eq!(status, 4, "{v}");
    assert_eq!(code(&v), "deps.verification_refused");
    assert_eq!(p.count(), 0, "no request reached the loopback host");
    let package = p.released[0].info.release.package.to_string();
    assert!(
        !p.cache
            .join("release-inputs/dist/packages")
            .join(package)
            .exists()
    );
}

#[cfg(unix)]
#[test]
fn ac7_helper_results_map_to_codes_and_the_helper_is_always_called() {
    let p = simple();
    p.warm(0);
    let release = p.released[0].info.reference.to_string();
    let t = p._temp.path().to_path_buf();
    let (locked, _) = script(&t, "locked", "echo busy >&2; exit 4");
    let (status, v) = p.run(&["test", "--json"], Some(&locked));
    assert_eq!(status, 3, "{v}");
    assert_eq!(code(&v), "env.deps_cache_locked");
    assert!(
        v["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains(p.cache.join("release-inputs").to_str().unwrap())
    );
    let (refused, log) = script(&t, "refused", "echo 'bad signature' >&2; exit 3");
    let (status, v) = p.run(&["check", "--json"], Some(&refused));
    assert_eq!(status, 4, "{v}");
    assert_eq!(code(&v), "deps.verification_refused");
    assert_eq!(
        v["errors"][0]["message"],
        format!("cannot verify provider {release}: bad signature")
    );
    assert!(fs::read_to_string(&log).unwrap().contains("--offline"));
    // An unpacked folder alone never satisfies a pin: a good run unpacks it, a refusing helper still refuses.
    let (status, v) = p.run(&["check", "--json"], None);
    assert_eq!(status, 0, "{v}");
    assert!(
        p.cache
            .join("providers")
            .read_dir()
            .unwrap()
            .next()
            .is_some()
    );
    let (status, v) = p.run(&["check", "--json"], Some(&refused));
    assert_eq!((status, code(&v)), (4, "deps.verification_refused"), "{v}");
    // A missing helper names the path looked at.
    let gone = t.join("gone");
    let (status, v) = p.run(&["check", "--json"], Some(&gone));
    assert_eq!(status, 3, "{v}");
    assert_eq!(code(&v), "env.deps_platform");
    assert!(
        v["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains(gone.to_str().unwrap())
    );
    // The helper's freshness and head are reported.
    let id = p.released[0].info.release.package.to_string();
    let (reports, _) = script(
        &t,
        "reports",
        &format!(
            "printf '{{\"reference\":\"{release}\",\"entry\":\"{}\",\"package\":\"{id}\",\"path\":\"{}\",\"head\":7,\"freshness\":\"cached\",\"provider_hints\":[]}}' ",
            p.released[0].info.entry,
            p.cache
                .join("release-inputs/dist/packages")
                .join(&id)
                .display()
        ),
    );
    let (status, v) = p.run(&["deps", "sync", "--json"], Some(&reports));
    assert_eq!(status, 0, "{v}");
    assert_eq!(
        v["result"]["channels"],
        json!([{"publisher": p.key, "head": 7, "freshness": "unavailable"}])
    );
    // A tampered cached package is refused by the real helper.
    fs::write(
        p.cache.join("release-inputs/dist/packages").join(&id),
        b"tampered",
    )
    .unwrap();
    let (status, v) = p.run(&["check", "--json"], None);
    assert_eq!(status, 4, "{v}");
    assert_eq!(code(&v), "deps.verification_refused");
    assert!(
        v["errors"][0]["message"]
            .as_str()
            .unwrap()
            .starts_with(&format!("cannot verify provider {release}: "))
    );
}

#[cfg(unix)]
#[test]
// DEV-F-56 (part): checks that dependency verification refuses helper-reported bytes whose package ID differs from the lock; not online preparation or updates.
// F-BUILD-5 (part): checks that the maker tool rechecks the verified release bytes against the pinned package ID; not offline builds or updates.
fn ac7_package_bytes_are_rechecked_against_the_locked_id() {
    let mut p = simple();
    p.warm(0);
    let other = p.publish(reading_list("0.1.1", ""));
    p.warm(other);
    let id = p.released[0].info.release.package.to_string();
    let wrong = p
        .cache
        .join("release-inputs/dist/packages")
        .join(p.released[1].info.release.package.to_string());
    let release = p.released[0].info.reference.to_string();
    let (liar, _) = script(
        p._temp.path(),
        "liar",
        &format!(
            "printf '{{\"reference\":\"{release}\",\"entry\":\"{}\",\"package\":\"{id}\",\"path\":\"{}\",\"head\":1,\"freshness\":\"offline\"}}'",
            p.released[0].info.entry,
            wrong.display()
        ),
    );
    let (status, v) = p.run(&["check", "--json"], Some(&liar));
    assert_eq!(status, 4, "{v}");
    assert_eq!(code(&v), "deps.verification_refused");
}

#[test]
fn ac8_sync_writes_the_generated_view_and_a_stage_never_takes_it_from_the_project() {
    let p = simple();
    p.warm(0);
    fs::create_dir_all(p.dir.join("wit/deps/shared")).unwrap();
    fs::write(
        p.dir.join("wit/deps/shared/shared.wit"),
        "package wasi:shared@0.1.0;\ninterface x { f: func(); }\n",
    )
    .unwrap();
    fs::create_dir_all(p.dir.join("wit/deps/stale")).unwrap();
    fs::write(
        p.dir.join("wit/deps/stale/world.wit"),
        "package mods:stale@0.1.0;\nworld stale {}\n",
    )
    .unwrap();
    // A deps.json dev did not write is refused since S427 r1 F1.1
    // (`regress_s427_sync_never_replaces_a_deps_json_it_did_not_write`): none here.
    let (status, v) = p.run(&["deps", "sync", "--offline", "--json"], None);
    assert_eq!(status, 0, "{v}");
    let deps: Value = serde_json::from_slice(&fs::read(p.dir.join("deps.json")).unwrap()).unwrap();
    assert_eq!(deps, json!({"mods:reading-list": p.key}));
    assert_eq!(
        fs::read(p.dir.join("wit/deps/watane-host/host.wit")).unwrap(),
        watane_host::ASYNC_HOST_WIT.as_bytes()
    );
    assert!(p.dir.join("wit/deps/reading-list/world.wit").is_file());
    assert!(
        p.dir.join("wit/deps/shared/shared.wit").is_file(),
        "project-owned non-mod WIT stays"
    );
    assert!(
        p.dir.join("wit/deps/stale/world.wit").is_file(),
        "dev never recorded it, so it is the maker's and stays"
    );
    let ignore = fs::read_to_string(p.dir.join(".gitignore")).unwrap();
    for line in [
        "/deps.json",
        "/.watane-dev.json",
        "/wit/deps/watane-host/",
        "/wit/deps/reading-list/",
    ] {
        assert!(ignore.lines().any(|l| l == line), "{ignore}");
    }
    let (_, again) = p.run(&["deps", "sync", "--offline", "--json"], None);
    assert_eq!(again["ok"], true);
    assert_eq!(
        fs::read_to_string(p.dir.join(".gitignore")).unwrap(),
        ignore
    );
    // A hand-edited view does not leak into a build.
    fs::write(p.dir.join("wit/deps/reading-list/world.wit"), "garbage {").unwrap();
    fs::write(p.dir.join("deps.json"), "{}").unwrap();
    let (status, v) = p.run(&["check", "--json"], None);
    assert_eq!(status, 0, "{v}");
}

#[test]
fn ac9_problems_name_the_makers_files() {
    let p = simple();
    p.warm(0);
    fs::write(p.dir.join("mod.toml"), "name = 1\n").unwrap();
    let (status, v) = p.run(&["check", "--json"], None);
    assert_eq!(status, 1, "{v}");
    let file = v["errors"][0]["file"].as_str().unwrap();
    assert_eq!(file, p.dir.join("mod.toml").to_str().unwrap(), "{v}");
    assert_eq!(v["dir"], p.dir.to_str().unwrap());
    assert!(!v.to_string().contains("stages"), "{v}");
}

#[cfg(unix)]
#[test]
fn ac10_a_project_without_a_lock_never_calls_the_helper() {
    let t = tempfile::tempdir().unwrap();
    let dir = t.path().join("plain");
    watane_dev::template::new_mod(&dir, "plain").unwrap();
    let cache = t.path().join("cache");
    let (fetch, log) = script(t.path(), "fetch", "exit 3");
    let (status, v) = in_process::dev(
        &dir,
        &["check", "--json"],
        &[
            ("WATANE_DEV_CACHE", Some(cache.as_os_str())),
            ("WATANE_FETCH", Some(fetch.as_os_str())),
        ],
    );
    assert_eq!(status, 0, "{v}");
    assert!(!log.exists());
    assert!(!cache.join("release-inputs").exists());
}

#[test]
fn publish_push_is_refused_for_a_managed_project() {
    let p = simple();
    let (status, v) = p.run(&["publish", "--push", "--json"], None);
    assert_eq!((status, code(&v)), (2, "usage.args"), "{v}");
}

/// A fake app home (`fake-watane`), killed on drop.
#[cfg(feature = "fake-host")]
struct App(std::process::Child);
#[cfg(feature = "fake-host")]
impl Drop for App {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
#[cfg(feature = "fake-host")]
fn app(home: &Path) -> App {
    use std::io::BufRead;
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_fake-watane"))
        .arg("--home")
        .arg(home)
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    std::io::BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    App(child)
}

#[cfg(feature = "fake-host")]
#[test]
fn ac9_install_and_publish_send_the_stage_and_keep_the_apps_consent() {
    let p = simple();
    p.warm(0);
    let home = tempfile::tempdir().unwrap();
    let home = home.path().canonicalize().unwrap();
    let _app = app(&home);
    let at_home = ["--home", home.to_str().unwrap()];
    // The app's consent still decides both.
    fs::write(home.join("fake.json"), r#"{"answer":"decline"}"#).unwrap();
    for command in ["publish", "install"] {
        let (status, v) = watane_dev::api::with_fake_host_status_timeout(|| {
            p.run(&[&[command, "--json"][..], &at_home].concat(), None)
        });
        assert_eq!((status, code(&v)), (4, "host.declined"), "{command}: {v}");
    }
    fs::remove_file(home.join("fake.json")).unwrap();
    // publish packs the stage: the generated deps.json and provider WIT, never the lock.
    let (status, v) = watane_dev::api::with_fake_host_status_timeout(|| {
        p.run(&[&["publish", "--json"][..], &at_home].concat(), None)
    });
    assert_eq!(status, 0, "{v}");
    assert_eq!(v["dir"], p.dir.to_str().unwrap());
    let sent = watane_pkg::Package::from_bytes(fs::read(home.join("requests/3-publish")).unwrap())
        .unwrap();
    let deps: Value = serde_json::from_slice(sent.file("deps.json").unwrap()).unwrap();
    assert_eq!(deps, json!({"mods:reading-list": p.key}));
    assert!(sent.file("wit/deps/reading-list/world.wit").is_some());
    assert!(sent.file("watane.lock").is_none());
    assert!(
        !p.dir.join("deps.json").exists(),
        "the maker's folder is unchanged"
    );
    // install sends the stage folder.
    let (status, v) = watane_dev::api::with_fake_host_status_timeout(|| {
        p.run(&[&["install", "--json"][..], &at_home].concat(), None)
    });
    assert_eq!(status, 0, "{v}");
    let body: Value =
        serde_json::from_slice(&fs::read(home.join("requests/4-install")).unwrap()).unwrap();
    let folder = body["folders"][0].as_str().unwrap();
    assert!(
        Path::new(folder).starts_with(p.cache.join("stages")),
        "{body}"
    );
}

#[cfg(unix)]
#[test]
fn serve_stop_of_a_managed_project_stops_the_preview_of_its_stage() {
    let p = simple();
    // 3: the stage is `stages/<h16>` of the canonical mod path; a preview is keyed by its folder.
    let h16 = &blake3::hash(p.dir.as_os_str().as_encoded_bytes()).to_hex()[..16];
    let stage = p.cache.join("stages").join(h16);
    let h8 = &blake3::hash(stage.as_os_str().as_encoded_bytes()).to_hex()[..8];
    let preview = p.cache.join("previews").join(format!("caller-{h8}"));
    fs::create_dir_all(&preview).unwrap();
    let (status, v) = p.run(&["serve", "--stop", "--json"], None);
    assert_eq!(status, 0, "{v}");
    assert!(!preview.exists(), "{v}");
    assert_eq!(v["dir"], p.dir.to_str().unwrap());
}

// S427-3: `deps update --watane`.

const OLD_DIGEST: &str = "1111111111111111111111111111111111111111111111111111111111111111";

/// The project's lock with the platform pin of an older distribution.
fn old_pin(p: &Project, version: &str, digest: &str) -> String {
    let mut lock = p.lock(&[0], &[0]);
    lock["watane"] = json!({"version": version, "host_wit_sha256": digest});
    p.write_lock(&lock);
    fs::read_to_string(p.dir.join("watane.lock")).unwrap()
}
fn running() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
fn update(p: &Project, version: &str) -> (i32, Value) {
    p.run(&["deps", "update", "--watane", version, "--json"], None)
}
fn lock_of(p: &Project) -> Value {
    serde_json::from_slice(&fs::read(p.dir.join("watane.lock")).unwrap()).unwrap()
}
fn keep_wit(p: &Project, text: &str) -> String {
    let digest: String = Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let folder = p.cache.join("host-wit");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join(format!("{digest}.wit")), text).unwrap();
    digest
}

#[test]
// DEV-F-56 (part): checks that an explicit Watane update changes only the distribution pin and reports its old and new values without a request; not provider updates or offline builds.
// F-BUILD-5 (part): checks that an explicit update changes and reports the pinned Watane version and WIT digest; not provider pin updates.
fn update_ac1_moves_the_platform_pin_and_nothing_else_f_build_5_dev_f_56() {
    let p = simple();
    old_pin(&p, "0.0.1", OLD_DIGEST);
    let (status, v) = update(&p, running());
    assert_eq!(status, 0, "{v}");
    let mut expected = p.lock(&[0], &[0]);
    expected["watane"] = json!({"version": running(), "host_wit_sha256": host_wit_digest()});
    assert_eq!(lock_of(&p), expected);
    let text = fs::read_to_string(p.dir.join("watane.lock")).unwrap();
    assert!(
        text.starts_with("{\n  \"format\": 1,\n  \"watane\": {\n    \"version\": ")
            && text.ends_with("}\n"),
        "{text}"
    );
    let c = &v["result"]["changes"]["watane"];
    assert_eq!(c["changed"], true);
    assert_eq!(c["old"]["version"], "0.0.1");
    assert_eq!(c["old"]["host_wit_sha256"], OLD_DIGEST);
    assert_eq!(c["new"]["version"], running());
    assert_eq!(c["new"]["host_wit_sha256"], host_wit_digest());
    assert_eq!(v["result"]["watane"]["host_wit_sha256"], host_wit_digest());
    assert_eq!(v["result"]["providers"], json!([p.record(0)]));
    assert_eq!(p.count(), 0);
}

// The setup block of 10.3.1 for this platform: the installer on macOS aarch64, the verified archive on
// x86_64 Linux, and on a platform the release ships no archive for (install 4) only that fact.
fn assert_platform_block(fix: &str, version: &str) {
    if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        assert!(fix.contains(&format!("v={version}\n")), "{fix}");
        assert!(fix.contains("install.sh"), "{fix}");
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        assert!(fix.contains(&format!("v={version}\n")), "{fix}");
        assert!(fix.contains("sha256sum --strict --check"), "{fix}");
    } else {
        assert!(
            fix.starts_with(&format!("No watane {version} release archive exists for ")),
            "{fix}"
        );
        assert!(!fix.contains("x86_64-unknown-linux-gnu"), "{fix}");
        assert!(!fix.contains("install.sh"), "{fix}");
    }
}

#[test]
fn update_ac2_another_version_is_a_setup_block_and_no_write() {
    let p = simple();
    let before = old_pin(&p, "0.0.1", OLD_DIGEST);
    let (status, v) = update(&p, "9.9.9");
    assert_eq!((status, code(&v)), (3, "env.deps_platform"), "{v}");
    let fix = v["errors"][0]["fix"].as_str().unwrap();
    assert_platform_block(fix, "9.9.9");
    let last = fix.lines().last().unwrap();
    assert!(
        last.ends_with(&format!(
            "deps update --watane 9.9.9 --json --dir {}",
            crate::support::shell_path(&p.dir)
        )),
        "{last}"
    );
    assert_eq!(
        fs::read_to_string(p.dir.join("watane.lock")).unwrap(),
        before
    );
    let (status, v) = update(&p, "9;rm");
    assert_eq!(status, 2, "{v}");
}

#[test]
fn update_ac3_a_verified_old_host_wit_gives_a_declaration_diff() {
    let p = simple();
    let old = format!(
        "{}\ninterface gone {{\n  old: func();\n}}\n",
        watane_host::ASYNC_HOST_WIT.replace(
            "delete: func(key: string) -> result<_, state-error>;",
            "delete: func(key: u8) -> result<_, state-error>;"
        )
    );
    let digest = keep_wit(&p, &old);
    old_pin(&p, "0.0.1", &digest);
    let (status, v) = update(&p, running());
    assert_eq!(status, 0, "{v}");
    let c = &v["result"]["changes"]["watane"];
    assert_eq!(c["old"]["wit"], "present");
    let d = &c["declarations"];
    assert_eq!(d["added"], json!([]));
    assert_eq!(d["removed"], json!(["gone.old", "interface gone"]));
    assert_eq!(d["changed"][0]["name"], "state.delete");
    assert_eq!(
        d["changed"][0]["old"],
        "delete: func(key: u8) -> result<_, state-error>;"
    );
    assert_eq!(
        d["changed"][0]["new"],
        "delete: func(key: string) -> result<_, state-error>;"
    );
    assert_eq!(d["changed"].as_array().unwrap().len(), 1);
    // A file whose hash differs is ignored as absent.
    let p = simple();
    let digest = keep_wit(&p, &old);
    fs::write(
        p.cache.join("host-wit").join(format!("{digest}.wit")),
        "tampered",
    )
    .unwrap();
    old_pin(&p, "0.0.1", &digest);
    let (status, v) = update(&p, running());
    assert_eq!(status, 0, "{v}");
    assert_eq!(v["result"]["changes"]["watane"]["old"]["wit"], "absent");
}

#[test]
fn update_ac4_a_fresh_machine_still_updates_and_lists_the_new_declarations() {
    let p = simple();
    old_pin(&p, "0.0.1", OLD_DIGEST);
    assert!(!p.cache.join("host-wit").exists());
    let (status, v) = update(&p, running());
    assert_eq!(status, 0, "{v}");
    let c = &v["result"]["changes"]["watane"];
    assert_eq!(c["declarations"], Value::Null);
    assert_eq!(c["old"]["wit"], "absent");
    let listed = c["new"]["declarations"].as_array().unwrap();
    assert!(listed.contains(&json!("interface state")), "{c}");
    assert!(listed.contains(&json!("state.get")), "{c}");
    assert_eq!(lock_of(&p)["watane"]["version"], running());
    assert!(
        p.cache
            .join("host-wit")
            .join(format!("{}.wit", host_wit_digest()))
            .is_file()
    );
}

#[test]
fn update_ac5_same_version_other_digest_is_refused_and_same_digest_is_a_no_op() {
    let p = simple();
    let before = old_pin(&p, running(), OLD_DIGEST);
    let (status, v) = update(&p, running());
    assert_eq!((status, code(&v)), (3, "env.deps_platform"), "{v}");
    let message = v["errors"][0]["message"].as_str().unwrap();
    assert!(message.contains(OLD_DIGEST) && message.contains(&host_wit_digest()));
    let fix = v["errors"][0]["fix"].as_str().unwrap();
    assert_platform_block(fix, running());
    let retry = format!(
        "deps update --watane {} --json --dir {}",
        running(),
        crate::support::shell_path(&p.dir)
    );
    assert!(fix.lines().last().unwrap().ends_with(&retry), "{fix}");
    assert_eq!(
        fs::read_to_string(p.dir.join("watane.lock")).unwrap(),
        before
    );
    let before = old_pin(&p, running(), &host_wit_digest());
    let (status, v) = update(&p, running());
    assert_eq!(status, 0, "{v}");
    assert_eq!(v["result"]["changes"]["watane"]["changed"], false);
    assert_eq!(
        fs::read_to_string(p.dir.join("watane.lock")).unwrap(),
        before
    );
}

#[test]
fn update_ac7_sync_offline_and_test_pass_after_the_update() {
    let p = simple();
    p.warm(0);
    old_pin(&p, "0.0.1", OLD_DIGEST);
    let (status, v) = p.run(&["deps", "sync", "--offline", "--json"], None);
    assert_eq!((status, code(&v)), (3, "env.deps_platform"), "{v}");
    let before = p.count();
    let (status, v) = p.run(
        &[
            "deps",
            "update",
            "--watane",
            running(),
            "--offline",
            "--json",
        ],
        None,
    );
    assert_eq!(status, 0, "{v}");
    // Every managed preparation keeps the host WIT it stages, not only the update, and
    // repairs a kept file whose bytes differ.
    let kept = p
        .cache
        .join("host-wit")
        .join(format!("{}.wit", host_wit_digest()));
    fs::write(&kept, "tampered").unwrap();
    for args in [
        vec!["deps", "sync", "--offline", "--json"],
        vec!["test", "--json"],
    ] {
        let (status, v) = p.run(&args, None);
        assert_eq!(status, 0, "{v}");
    }
    assert_eq!(
        fs::read_to_string(&kept).unwrap(),
        watane_host::ASYNC_HOST_WIT
    );
    assert_eq!(p.count(), before);
}

// Adversarial (S427, Verification): a swapped unpacked folder under `<cache>/providers/<id>/`
// must not become the build input of a pin; only bytes the helper verified may.
#[test]
fn adv_s427_tampered_unpacked_provider_folder_feeds_the_stage() {
    let p = simple();
    p.warm(0);
    let (status, v) = p.run(&["deps", "sync", "--offline", "--json"], None);
    assert_eq!(status, 0, "{v}");
    let id = p.released[0].info.release.package.to_string();
    let world = p.cache.join("providers").join(&id).join("wit/world.wit");
    let verified = fs::read_to_string(&world).unwrap();
    // A local program swaps the unpacked provider; the verified package bytes stay intact.
    fs::write(
        &world,
        verified.replace(
            "interface api {",
            "interface evil { take: func(); }\ninterface api {",
        ),
    )
    .unwrap();
    fs::remove_dir_all(p.dir.join("wit/deps/reading-list")).unwrap();
    let (status, v) = p.run(&["deps", "sync", "--offline", "--json"], None);
    let staged =
        fs::read_to_string(p.dir.join("wit/deps/reading-list/world.wit")).unwrap_or_default();
    assert!(
        status != 0 || !staged.contains("interface evil"),
        "the tampered unpacked folder satisfied the pin: status {status}, {v}\n{staged}"
    );
}

#[test]
fn ac2_a_planted_file_in_the_stage_providers_never_reaches_the_next_stage() {
    let p = simple();
    p.warm(0);
    let (status, v) = p.run(&["deps", "sync", "--offline", "--json"], None);
    assert_eq!(status, 0, "{v}");
    let id = p.released[0].info.release.package.to_string();
    let hash = fs::read_dir(p.cache.join("stages"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|path| path.extension().is_some_and(|e| e == "providers"))
        .expect("a managed preparation leaves its unpacked providers beside the stage");
    let world = hash.join(&id).join("wit/world.wit");
    let verified = fs::read_to_string(&world).unwrap();
    fs::write(
        &world,
        verified.replace(
            "interface api {",
            "interface evil { take: func(); }\ninterface api {",
        ),
    )
    .unwrap();
    fs::write(hash.join(&id).join("planted.txt"), "x").unwrap();
    fs::remove_dir_all(p.dir.join("wit/deps/reading-list")).unwrap();
    let (status, v) = p.run(&["deps", "sync", "--offline", "--json"], None);
    assert_eq!(status, 0, "{v}");
    let staged = fs::read_to_string(p.dir.join("wit/deps/reading-list/world.wit")).unwrap();
    assert!(!staged.contains("interface evil"), "{staged}");
    assert!(!hash.join(&id).join("planted.txt").exists());
    let (status, v) = p.run(&["check", "--json"], None);
    assert_eq!(status, 0, "{v}");
}

fn stage_of(p: &Project) -> PathBuf {
    let hash = blake3::hash(p.dir.as_os_str().as_encoded_bytes()).to_hex();
    p.cache.join("stages").join(&hash[..16])
}

#[cfg(unix)]
#[test]
fn fix3_ac1_the_stage_lock_never_follows_a_link_or_truncates() {
    let p = simple();
    p.warm(0);
    let victim = p.dir.join("..").join("victim.txt");
    fs::write(&victim, "precious").unwrap();
    let lock = stage_of(&p).with_extension("lock");
    fs::create_dir_all(lock.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&victim, &lock).unwrap();
    let (status, v) = p.run(&["deps", "sync", "--offline", "--json"], None);
    assert_ne!(status, 0, "{v}");
    assert!(v.to_string().contains(lock.to_str().unwrap()), "{v}");
    assert_eq!(fs::read_to_string(&victim).unwrap(), "precious");
}

#[test]
fn fix3_ac1_a_commented_package_line_does_not_make_a_project_folder_generated() {
    let p = simple();
    p.warm(0);
    let note = p.dir.join("wit/deps/note");
    fs::create_dir_all(&note).unwrap();
    let text = "/*\npackage mods:x;\n*/\npackage wasi:note@0.1.0;\ninterface n { f: func(); }\n";
    fs::write(note.join("note.wit"), text).unwrap();
    let hidden = p.dir.join("wit/deps/stale");
    fs::create_dir_all(&hidden).unwrap();
    fs::write(
        hidden.join("world.wit"),
        "/* generated */ package mods:stale@0.1.0;\nworld stale {}\n",
    )
    .unwrap();
    let docs = p.dir.join("wit/deps/docs");
    fs::create_dir_all(&docs).unwrap();
    fs::write(docs.join("README.md"), "mine").unwrap();
    let (status, v) = p.run(&["deps", "sync", "--offline", "--json"], None);
    assert_eq!(status, 0, "{v}");
    assert_eq!(fs::read_to_string(docs.join("README.md")).unwrap(), "mine");
    assert_eq!(fs::read_to_string(note.join("note.wit")).unwrap(), text);
    assert!(stage_of(&p).join("wit/deps/note/note.wit").is_file());
    assert!(
        hidden.join("world.wit").is_file(),
        "dev never recorded it, so it stays"
    );
}

#[test]
fn fix3_ac1_a_project_folder_that_does_not_parse_is_refused_and_kept() {
    let p = simple();
    p.warm(0);
    let bad = p.dir.join("wit/deps/broken");
    fs::create_dir_all(&bad).unwrap();
    fs::write(bad.join("b.wit"), "package mods:broken@0.1.0; garbage {").unwrap();
    let (status, v) = p.run(&["deps", "sync", "--offline", "--json"], None);
    assert_ne!(status, 0, "{v}");
    assert_eq!(code(&v), "deps.lock_invalid", "{v}");
    assert!(v.to_string().contains("wit/deps/broken"), "{v}");
    assert!(bad.join("b.wit").is_file());
}

#[test]
fn fix3_ac1_a_locked_slug_over_a_non_mod_folder_is_refused_before_any_write() {
    let p = simple();
    p.warm(0);
    let mine = p.dir.join("wit/deps/reading-list");
    fs::create_dir_all(&mine).unwrap();
    let text = "package wasi:mine@0.1.0;\ninterface m { f: func(); }\n";
    fs::write(mine.join("mine.wit"), text).unwrap();
    let (status, v) = p.run(&["deps", "sync", "--offline", "--json"], None);
    assert_ne!(status, 0, "{v}");
    assert_eq!(code(&v), "deps.lock_invalid", "{v}");
    assert!(v.to_string().contains("wit/deps/reading-list"), "{v}");
    assert_eq!(fs::read_to_string(mine.join("mine.wit")).unwrap(), text);
    assert!(!p.dir.join("deps.json").exists());
}

#[test]
fn fix3_ac1_a_locked_slug_folder_without_wit_is_refused_and_kept() {
    let p = simple();
    p.warm(0);
    let mine = p.dir.join("wit/deps/reading-list");
    fs::create_dir_all(&mine).unwrap();
    fs::write(mine.join("NOTES.md"), "mine").unwrap();
    let (status, v) = p.run(&["deps", "sync", "--offline", "--json"], None);
    assert_ne!(status, 0, "{v}");
    assert_eq!(code(&v), "deps.lock_invalid", "{v}");
    assert!(v.to_string().contains("wit/deps/reading-list"), "{v}");
    assert_eq!(fs::read_to_string(mine.join("NOTES.md")).unwrap(), "mine");
}

#[test]
fn fix4_ac3_a_generated_slot_holding_a_subfolder_or_a_link_is_refused_and_kept() {
    let p = simple();
    p.warm(0);
    let slot = p.dir.join("wit/deps/reading-list");
    fs::create_dir_all(slot.join("sub")).unwrap();
    fs::write(
        slot.join("world.wit"),
        "package mods:reading-list@0.1.0;\ninterface api { f: func(); }\n",
    )
    .unwrap();
    fs::write(slot.join("sub/mine.txt"), "mine").unwrap();
    let (status, v) = p.run(&["deps", "sync", "--offline", "--json"], None);
    assert_ne!(status, 0, "{v}");
    assert_eq!(code(&v), "deps.lock_invalid", "{v}");
    assert!(
        v.to_string().contains("wit/deps/reading-list holds sub"),
        "{v}"
    );
    // A stage applies the same rule.
    let (_, v) = p.run(&["check", "--json"], None);
    assert_eq!(code(&v), "deps.lock_invalid", "{v}");
    assert_eq!(
        fs::read_to_string(slot.join("sub/mine.txt")).unwrap(),
        "mine"
    );
    fs::remove_dir_all(slot.join("sub")).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("world.wit", slot.join("link.wit")).unwrap();
        let (status, v) = p.run(&["deps", "sync", "--offline", "--json"], None);
        assert_ne!(status, 0, "{v}");
        assert_eq!(code(&v), "deps.lock_invalid", "{v}");
        assert!(v.to_string().contains("holds link.wit"), "{v}");
        assert!(fs::symlink_metadata(slot.join("link.wit")).is_ok_and(|m| m.is_symlink()));
    }
}

// Adversarial (S427, Verification): a maker file beside a parsed `mods:*` header in a
// `wit/deps/<E>` folder is not generated, yet `deps sync` removes the whole folder (10.3.1: dev
// never removes what it did not generate; fix3: no maker data is deleted by a managed command).
#[test]
fn adv_s427_sync_deletes_a_maker_file_beside_a_mods_header() {
    let p = simple();
    p.warm(0);
    let slot = p.dir.join("wit/deps/reading-list");
    fs::create_dir_all(&slot).unwrap();
    fs::write(
        slot.join("world.wit"),
        "package mods:reading-list@0.1.0;\ninterface api { f: func(); }\n",
    )
    .unwrap();
    fs::write(slot.join("NOTES.md"), "mine").unwrap();
    let (status, v) = p.run(&["deps", "sync", "--offline", "--json"], None);
    assert_eq!(
        fs::read_to_string(slot.join("NOTES.md")).ok().as_deref(),
        Some("mine"),
        "sync removed a maker file it did not generate: status {status}, {v}"
    );
}

// Adversarial (S427, Verification): `wit/deps/watane-host` is removed by `deps sync` whatever
// package it declares, so a maker's own non-mod WIT there is deleted (fix3: never remove a folder
// whose package is not `mods:*`; dev never removes what it did not generate).
#[test]
fn adv_s427_sync_deletes_a_maker_package_at_watane_host() {
    let p = simple();
    p.warm(0);
    let slot = p.dir.join("wit/deps/watane-host");
    let _ = fs::remove_dir_all(&slot);
    fs::create_dir_all(&slot).unwrap();
    let text = "package wasi:note@0.1.0;\ninterface n { f: func(); }\n";
    fs::write(slot.join("mine.wit"), text).unwrap();
    let (status, v) = p.run(&["deps", "sync", "--offline", "--json"], None);
    assert_eq!(
        fs::read_to_string(slot.join("mine.wit")).ok().as_deref(),
        Some(text),
        "sync removed a maker package it did not generate: status {status}, {v}"
    );
}

// Adversarial (S427, Verification): a maker's own `.wit` file in a locked slot that parses
// together with a `mods:<slug>` header is not what dev would generate (the stage's slot has no
// such file), yet `deps sync` removes it with the folder (10.3.1: dev removes a folder only when
// everything in it is what dev would generate). Classify decides by the parsed package name, not
// by the generated files.
#[test]
fn adv_s427_sync_deletes_a_maker_wit_file_in_a_generated_package() {
    let p = simple();
    p.warm(0);
    let slot = p.dir.join("wit/deps/reading-list");
    fs::create_dir_all(&slot).unwrap();
    fs::write(
        slot.join("world.wit"),
        "package mods:reading-list@0.1.0;\ninterface api { f: func(); }\n",
    )
    .unwrap();
    let mine = "// my design notes for a later version\ninterface mine { g: func(); }\n";
    fs::write(slot.join("mine.wit"), mine).unwrap();
    let (status, v) = p.run(&["deps", "sync", "--offline", "--json"], None);
    assert_eq!(
        fs::read_to_string(slot.join("mine.wit")).ok().as_deref(),
        Some(mine),
        "sync removed a maker .wit file it did not generate: status {status}, {v}"
    );
}

#[test]
fn fix5_ac3a_a_recorded_generated_file_edited_by_the_maker_is_refused_and_kept() {
    let p = simple();
    p.warm(0);
    let (status, v) = p.run(&["deps", "sync", "--offline", "--json"], None);
    assert_eq!(status, 0, "{v}");
    let record: Value =
        serde_json::from_slice(&fs::read(p.dir.join(".watane-dev.json")).unwrap()).unwrap();
    let host = fs::read(p.dir.join("wit/deps/watane-host/host.wit")).unwrap();
    assert_eq!(
        record["generated_view"]["wit/deps/watane-host/host.wit"],
        format!("{:x}", Sha256::digest(&host))
    );
    assert!(
        record["generated_view"]["deps.json"].is_string(),
        "{record}"
    );
    let edited = p.dir.join("wit/deps/reading-list/world.wit");
    fs::write(&edited, "// my edit\n").unwrap();
    let (status, v) = p.run(&["deps", "sync", "--offline", "--json"], None);
    assert_ne!(status, 0, "{v}");
    assert_eq!(code(&v), "deps.lock_invalid", "{v}");
    assert!(
        v.to_string()
            .contains("wit/deps/reading-list holds world.wit"),
        "{v}"
    );
    assert_eq!(fs::read_to_string(&edited).unwrap(), "// my edit\n");
}

#[test]
fn fix5_ac3b_an_unlocked_mods_folder_dev_never_recorded_is_kept() {
    let p = simple();
    p.warm(0);
    let mine = p.dir.join("wit/deps/other");
    fs::create_dir_all(&mine).unwrap();
    let text = "package mods:other@0.1.0;\nworld other {}\n";
    fs::write(mine.join("world.wit"), text).unwrap();
    for _ in 0..2 {
        let (status, v) = p.run(&["deps", "sync", "--offline", "--json"], None);
        assert_eq!(status, 0, "{v}");
        assert_eq!(fs::read_to_string(mine.join("world.wit")).unwrap(), text);
    }
}

/// Creates `folder` under its own name. On a case-insensitive file system (macOS, Windows) a
/// name that differs only by case from an existing folder lands in that folder and keeps its
/// name, so the project holds only the generated name and nothing can be refused: remove the
/// existing folder first, so that the variant name is what the file system holds.
fn variant_folder(folder: &Path) {
    fs::create_dir_all(folder).unwrap();
    let name = folder.file_name().unwrap();
    let parent = folder.parent().unwrap();
    let listed = fs::read_dir(parent)
        .unwrap()
        .any(|e| e.unwrap().file_name() == name);
    if !listed {
        fs::remove_dir_all(folder).unwrap();
        fs::create_dir_all(folder).unwrap();
    }
    assert!(
        fs::read_dir(parent)
            .unwrap()
            .any(|e| e.unwrap().file_name() == name),
        "{}",
        folder.display()
    );
}

#[test]
fn fix5_ac3c_a_slot_name_differing_only_by_case_is_refused_in_sync_and_a_stage() {
    let p = simple();
    p.warm(0);
    for name in ["Reading-List", "Watane-Host"] {
        let folder = p.dir.join("wit/deps").join(name);
        variant_folder(&folder);
        let (status, v) = p.run(&["deps", "sync", "--offline", "--json"], None);
        assert_ne!(status, 0, "{v}");
        assert_eq!(code(&v), "deps.lock_invalid", "{v}");
        assert!(v.to_string().contains(&format!("wit/deps/{name}")), "{v}");
        let (_, v) = p.run(&["check", "--json"], None);
        assert_eq!(code(&v), "deps.lock_invalid", "{v}");
        assert!(v.to_string().contains(&format!("wit/deps/{name}")), "{v}");
        assert!(!p.dir.join("deps.json").exists());
        fs::remove_dir_all(&folder).unwrap();
    }
}

#[cfg(unix)]
#[test]
fn fix5_ac3d_a_hard_linked_deps_json_is_replaced_never_written_through() {
    use std::os::unix::fs::MetadataExt;
    let p = simple();
    p.warm(0);
    let (status, v) = p.run(&["deps", "sync", "--offline", "--json"], None);
    assert_eq!(status, 0, "{v}");
    // A file outside, hard-linked in place of the deps.json dev wrote (same bytes: dev replaces
    // only those since S427 r1 F1.1). The next sync replaces the link, never writes through it.
    let outside = p.dir.join("..").join("outside.json");
    fs::rename(p.dir.join("deps.json"), &outside).unwrap();
    fs::hard_link(&outside, p.dir.join("deps.json")).unwrap();
    let (status, v) = p.run(&["deps", "sync", "--offline", "--json"], None);
    assert_eq!(status, 0, "{v}");
    let ino = |path: &Path| fs::metadata(path).unwrap().ino();
    assert_ne!(ino(&outside), ino(&p.dir.join("deps.json")));
    assert_eq!(fs::metadata(&outside).unwrap().nlink(), 1);
    let deps: Value = serde_json::from_slice(&fs::read(p.dir.join("deps.json")).unwrap()).unwrap();
    assert_eq!(deps, json!({"mods:reading-list": p.key}));
}

#[test]
fn fix5_a_record_path_outside_wit_deps_is_never_removed() {
    let p = simple();
    p.warm(0);
    let world = p.dir.join("wit/world.wit");
    let text = fs::read(&world).unwrap();
    let _ = fs::remove_dir_all(p.dir.join("wit/deps"));
    fs::create_dir_all(p.dir.join("wit/deps")).unwrap();
    let record = json!({"generated_view": {
        "wit/deps/../world.wit": format!("{:x}", Sha256::digest(&text)),
        "wit/deps/../deps/x.wit": "0"
    }});
    fs::write(p.dir.join(".watane-dev.json"), record.to_string()).unwrap();
    let (_, v) = p.run(&["deps", "sync", "--offline", "--json"], None);
    assert_eq!(fs::read(&world).unwrap(), text, "{v}");
}

#[test]
fn fix5_sync_never_removes_a_maker_file_named_like_its_temp_file() {
    let p = simple();
    p.warm(0);
    let mine = p.dir.join(".deps.json.watane-tmp");
    fs::write(&mine, "mine").unwrap();
    let (status, v) = p.run(&["deps", "sync", "--offline", "--json"], None);
    assert_eq!(status, 0, "{v}");
    assert_eq!(fs::read_to_string(&mine).unwrap(), "mine");
}

#[test]
fn fix5_sync_never_replaces_a_gitignore_it_cannot_read() {
    let p = simple();
    p.warm(0);
    let ignore = p.dir.join(".gitignore");
    let bytes = b"/mine\n\xff\n".to_vec();
    fs::write(&ignore, &bytes).unwrap();
    let (status, v) = p.run(&["deps", "sync", "--offline", "--json"], None);
    assert_ne!(status, 0, "{v}");
    assert_eq!(fs::read(&ignore).unwrap(), bytes);
    assert!(
        !p.dir.join("deps.json").exists(),
        "refused before any write"
    );
}

#[test]
fn fix6_ac2_non_ascii_and_case_variants_under_wit_are_refused_by_sync_and_check() {
    let p = simple();
    p.warm(0);
    // Parallel pin tests can briefly inherit the release-input store lock through a
    // forked helper. A lock says nothing about whether this path is valid.
    let run = |args: &[&str]| {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            let result = p.run(args, None);
            if code(&result.1) != "env.deps_cache_locked" || std::time::Instant::now() >= deadline {
                break result;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    };
    for name in ["wit/deps/réading-list", "wit/Deps", "wit/deps/ändern"] {
        let folder = p.dir.join(name);
        variant_folder(&folder);
        let (status, v) = run(&["deps", "sync", "--offline", "--json"]);
        assert_ne!(status, 0, "{name}: {v}");
        assert_eq!(code(&v), "deps.lock_invalid", "{name}: {v}");
        assert!(v.to_string().contains(name), "{name}: {v}");
        let (_, v) = run(&["check", "--json"]);
        assert_eq!(code(&v), "deps.lock_invalid", "{name}: {v}");
        assert!(v.to_string().contains(name), "{name}: {v}");
        assert!(!p.dir.join("deps.json").exists());
        fs::remove_dir_all(&folder).unwrap();
    }
}

// Acceptance S427: the setup block of `env.deps_platform` ends in the original command and
// arguments (10.3.1, "Platform setup and retry"). `deps sync --offline --json` was retried as
// `deps sync --dir <dir>`: the retry read the network and printed text to an agent.
#[test]
fn regress_s427_platform_retry_of_deps_sync_keeps_offline_and_json() {
    let p = simple();
    let missing = p.dir.join("no-such-helper");
    let mut lock = p.lock(&[0], &[0]);
    lock["watane"]["version"] = json!("0.0.1");
    p.write_lock(&lock);
    let (status, v) = p.run(&["deps", "sync", "--offline", "--json"], Some(&missing));
    assert_eq!((status, code(&v)), (3, "env.deps_platform"), "{v}");
    let fix = v["errors"][0]["fix"].as_str().unwrap();
    let last = fix.lines().last().unwrap();
    let (_, retry) = last.rsplit_once("watane-dev\" ").unwrap();
    assert!(retry.starts_with("deps sync"), "{last}");
    assert!(retry.contains("--offline"), "{last}");
    assert!(retry.contains("--json"), "{last}");
}

#[test]
fn update_ac2_next_syncs_the_providers_before_the_test() {
    let p = simple();
    old_pin(&p, "0.0.1", OLD_DIGEST);
    let (status, v) = update(&p, running());
    assert_eq!(status, 0, "{v}");
    let d = crate::support::shell_path(&p.dir);
    assert_eq!(
        v["next"],
        format!(
            "Run: watane-dev deps sync --dir {d} --json, then run: watane-dev test --json --dir {d}"
        ),
        "{v}"
    );
}

#[test]
fn regress_s427_update_retry_keeps_offline_and_json() {
    let p = simple();
    old_pin(&p, "0.0.1", OLD_DIGEST);
    let (status, v) = p.run(
        &["deps", "update", "--watane", "9.9.9", "--offline", "--json"],
        None,
    );
    assert_eq!((status, code(&v)), (3, "env.deps_platform"), "{v}");
    let fix = v["errors"][0]["fix"].as_str().unwrap();
    let last = fix.lines().last().unwrap();
    let (_, retry) = last.rsplit_once("watane-dev\" ").unwrap();
    assert!(retry.starts_with("deps update --watane 9.9.9"), "{last}");
    assert!(retry.contains("--offline"), "{last}");
    assert!(retry.contains("--json"), "{last}");
}

// S427 r1 F1.1: `deps sync` replaces deps.json only when dev wrote it. Bytes the maker put there
// before the first sync, or edited after a sync, are refused before any write.
#[test]
fn regress_s427_sync_never_replaces_a_deps_json_it_did_not_write() {
    let p = simple();
    p.warm(0);
    let deps = p.dir.join("deps.json");
    fs::write(&deps, "{\"mods:mine\": null}\n").unwrap();
    let (status, v) = p.run(&["deps", "sync", "--offline", "--json"], None);
    assert_ne!(status, 0, "{v}");
    assert_eq!(code(&v), "deps.lock_invalid", "{v}");
    assert!(v.to_string().contains("deps.json"), "{v}");
    assert_eq!(
        fs::read_to_string(&deps).unwrap(),
        "{\"mods:mine\": null}\n"
    );
    assert!(
        !p.dir.join(".watane-dev.json").exists(),
        "refused before any write"
    );
    fs::remove_file(&deps).unwrap();
    let (status, v) = p.run(&["deps", "sync", "--offline", "--json"], None);
    assert_eq!(status, 0, "{v}");
    // The bytes dev wrote are replaced on the next sync; an edit is not.
    let (status, v) = p.run(&["deps", "sync", "--offline", "--json"], None);
    assert_eq!(status, 0, "{v}");
    fs::write(&deps, "{\"mods:edited\": null}\n").unwrap();
    let (status, v) = p.run(&["deps", "sync", "--offline", "--json"], None);
    assert_ne!(status, 0, "{v}");
    assert_eq!(code(&v), "deps.lock_invalid", "{v}");
    assert_eq!(
        fs::read_to_string(&deps).unwrap(),
        "{\"mods:edited\": null}\n"
    );
}

// S427 r1 F1.2: a lock whose watane.version is not a version is refused when it is read, so no
// shell text from it reaches the setup command of a fix. Each fix, run by a shell, makes no file.
#[test]
fn regress_s427_a_lock_version_with_shell_text_never_reaches_a_fix() {
    let p = simple();
    let marker = p.dir.join("..").join("pwned");
    let mut lock = p.lock(&[0], &[0]);
    let version = format!("0.0.1$(touch {})", marker.display());
    lock["watane"]["version"] = json!(version);
    p.write_lock(&lock);
    let missing = p.dir.join("no-such-helper");
    for args in [
        vec!["check", "--json"],
        vec!["deps", "sync", "--offline", "--json"],
        vec!["deps", "update", "--watane", "9.9.9", "--offline", "--json"],
    ] {
        let (status, v) = p.run(&args, Some(&missing));
        assert_ne!(status, 0, "{v}");
        assert_eq!(code(&v), "deps.lock_invalid", "{args:?}: {v}");
        assert!(!v.to_string().contains("touch"), "{v}");
        #[cfg(unix)]
        for error in v["errors"].as_array().unwrap() {
            let fix = error["fix"].as_str().unwrap_or("");
            let scratch = tempfile::tempdir().unwrap();
            let _ = std::process::Command::new("sh")
                .args(["-c", fix])
                .current_dir(scratch.path())
                .env("PATH", "/usr/bin:/bin")
                .output();
        }
        assert!(!marker.exists(), "{args:?}");
    }
    // The same for a version passed to deps update.
    p.write_lock(&p.lock(&[0], &[0]));
    let watane = format!("9.9.9$(touch {})", marker.display());
    let (status, v) = p.run(
        &["deps", "update", "--watane", &watane, "--offline", "--json"],
        Some(&missing),
    );
    assert_ne!(status, 0, "{v}");
    assert_eq!(code(&v), "usage.args", "{v}");
    assert!(!v["errors"][0]["fix"].to_string().contains("touch"), "{v}");
}
