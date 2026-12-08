//! Release-managed projects: `watane.lock`, the keyless helper, the stage and the project view
//! (TECHNICAL 10.3.1).

use crate::env::Env;
use crate::outcome::{Code, Problem};
use crate::toolchain::{executable, program_name};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use watane_pkg::{Mod, Package, PackageId, PublisherKey, ReleaseRef};

const LOCK: &str = "watane.lock";
const MAX_LOCK: u64 = 128 * 1024;
const MAX_PROVIDERS: usize = 32;

/// The running distribution that the lock pins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Platform {
    pub version: String,
    pub host_wit_sha256: String,
}
/// One locked provider release.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Record {
    pub release: ReleaseRef,
    pub base: String,
    pub entry: String,
    pub package: PackageId,
}
/// `watane.lock`, format 1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Lock {
    pub format: u64,
    pub watane: Platform,
    pub direct: Vec<ReleaseRef>,
    pub providers: Vec<Record>,
}

fn lock_path(dir: &Path) -> PathBuf {
    dir.join(LOCK)
}
fn invalid(dir: &Path, cause: impl std::fmt::Display) -> Problem {
    let path = lock_path(dir);
    Problem::new(
        Code::DepsLockInvalid,
        format!("cannot use {}: {cause}", path.display()),
    )
    .at(path.to_string_lossy(), None, None)
    .fix(format!(
        "Correct the named pin in {LOCK} (or restore it from version control), then run the command again"
    ))
}
fn is_hex64(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// SHA-256 of the host WIT that this `watane-dev` stages against, as lowercase hex.
pub(crate) fn host_wit_sha256() -> String {
    Sha256::digest(watane_host::HOST_WIT.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn check_lock(dir: &Path, lock: &Lock) -> Result<(), Problem> {
    let bad = |cause: String| Err(invalid(dir, cause));
    if lock.format != 1 {
        return bad(format!("`format` is {}, not 1", lock.format));
    }
    if lock.watane.version.is_empty() {
        return bad("`watane.version` is empty".into());
    }
    if !is_hex64(&lock.watane.host_wit_sha256) {
        return bad("`watane.host_wit_sha256` is not 64 lowercase hexadecimal characters".into());
    }
    if lock.providers.len() > MAX_PROVIDERS {
        return bad(format!(
            "`providers` holds more than {MAX_PROVIDERS} records"
        ));
    }
    let text = |r: &ReleaseRef| r.to_string();
    for pair in lock.direct.windows(2) {
        if text(&pair[0]) >= text(&pair[1]) {
            return bad(format!(
                "`direct` is not sorted and unique at {}",
                text(&pair[1])
            ));
        }
    }
    for pair in lock.providers.windows(2) {
        if text(&pair[0].release) >= text(&pair[1].release) {
            return bad(format!(
                "`providers` is not sorted and unique at {}",
                text(&pair[1].release)
            ));
        }
    }
    let mut slugs = BTreeSet::new();
    for record in &lock.providers {
        let release = &record.release;
        if !slugs.insert(release.slug.clone()) {
            return bad(format!("two records for the slug `{}`", release.slug));
        }
        let Some(rest) = record.base.strip_prefix("watane:") else {
            return bad(format!("`base` of {release} does not start with `watane:`"));
        };
        let Some((key, location)) = rest.split_once('@') else {
            return bad(format!("`base` of {release} has no `@`"));
        };
        if key.parse::<PublisherKey>().ok().as_ref() != Some(&release.publisher) {
            return bad(format!(
                "`base` of {release} names a key other than its publisher"
            ));
        }
        if location.is_empty() || location.contains('#') || record.base.len() > 2048 {
            return bad(format!(
                "`base` of {release} must be a channel link with no slug"
            ));
        }
        if !is_hex64(&record.entry) {
            return bad(format!(
                "`entry` of {release} is not 64 lowercase hexadecimal characters"
            ));
        }
    }
    for release in &lock.direct {
        if !lock.providers.iter().any(|r| &r.release == release) {
            return bad(format!(
                "`direct` names {release}, which has no provider record"
            ));
        }
    }
    Ok(())
}

/// Reads `<dir>/watane.lock`; `None` when the project has none.
pub(crate) fn read_lock(dir: &Path) -> Result<Option<Lock>, Problem> {
    let path = lock_path(dir);
    let meta = match fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(invalid(dir, e)),
    };
    if !meta.is_file() {
        return Err(invalid(dir, "it is not a regular file"));
    }
    if meta.len() > MAX_LOCK {
        return Err(invalid(dir, "it is larger than 128 KiB"));
    }
    let bytes = fs::read(&path).map_err(|e| invalid(dir, e))?;
    let lock: Lock = serde_json::from_slice(&bytes).map_err(|e| invalid(dir, e))?;
    check_lock(dir, &lock)?;
    Ok(Some(lock))
}

/// Writes the lock as canonical sorted JSON through a temporary file and a rename.
pub(crate) fn write_lock(dir: &Path, lock: &Lock) -> Result<(), Problem> {
    let mut lock = lock.clone();
    lock.direct.sort_by_key(ToString::to_string);
    lock.providers.sort_by_key(|r| r.release.to_string());
    let mut text = serde_json::to_string_pretty(&lock).map_err(Problem::internal)?;
    text.push('\n');
    let path = lock_path(dir);
    let temp = dir.join(format!(".{LOCK}.{}.tmp", std::process::id()));
    fs::write(&temp, text).map_err(|e| {
        let _ = fs::remove_file(&temp);
        Problem::internal(e)
    })?;
    fs::rename(&temp, &path).map_err(|e| {
        let _ = fs::remove_file(&temp);
        Problem::internal(e)
    })
}

const MAC_SETUP: &str = r#"v=@V@
curl -fsSL "https://github.com/civic-tech-pioneer/watane/releases/download/v$v/install.sh" |
  sh -s -- --release "$v" --no-toolchain &&
  "$HOME/.local/bin/watane-dev" @RETRY@"#;
const LINUX_SETUP: &str = r#"v=@V@
archive="watane-$v-x86_64-unknown-linux-gnu.tar.gz"
base="https://github.com/civic-tech-pioneer/watane/releases/download/v$v"
stage=$(mktemp -d) && (
  cd "$stage" &&
  curl -fsSLO "$base/SHA256SUMS" &&
  curl -fsSLO "$base/$archive" &&
  awk -v file="$archive" '$2 == file { print; n++ } END { if (n != 1) exit 1 }' \
    SHA256SUMS > archive.sha256 &&
  sha256sum --strict --check archive.sha256 &&
  tar -xzf "$archive"
) && "$stage/watane-$v-x86_64-unknown-linux-gnu/bin/watane-dev" @RETRY@"#;

/// The platform pin against the running `watane-dev` (10.3.1): version, then host WIT digest.
/// `retry` is the command and arguments that the setup block ends with.
pub(crate) fn platform(dir: &Path, lock: &Lock, retry: &str) -> Result<(), Problem> {
    let version = env!("CARGO_PKG_VERSION");
    let digest = host_wit_sha256();
    if lock.watane.version == version && lock.watane.host_wit_sha256 == digest {
        return Ok(());
    }
    Err(setup_problem(
        dir,
        format!(
            "watane-dev {version} supplies host WIT sha256 {digest}, expected watane-dev {} with host WIT sha256 {}",
            lock.watane.version, lock.watane.host_wit_sha256
        ),
        &lock.watane.version,
        retry,
    ))
}

// `env.deps_platform` whose fix is the setup block for `required`, ending in `retry`.
fn setup_problem(dir: &Path, message: String, required: &str, retry: &str) -> Problem {
    let block = if cfg!(target_os = "macos") {
        MAC_SETUP
    } else {
        LINUX_SETUP
    };
    let fix = block.replace("@V@", required).replace("@RETRY@", retry);
    Problem::new(Code::EnvDepsPlatform, message)
        .at(lock_path(dir).to_string_lossy(), None, None)
        .fix(fix)
}

/// A provider after the helper verified it.
#[derive(Debug)]
pub(crate) struct Fetched {
    pub record: Record,
    pub folder: PathBuf,
}
/// What the helper reported about one channel.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct Channel {
    pub publisher: String,
    pub head: Option<u64>,
    pub freshness: &'static str,
}
/// The verified inputs of a lock: unpacked providers and their channels.
#[derive(Debug)]
pub(crate) struct Prepared {
    pub providers: Vec<Fetched>,
    /// The stage lock, taken before the provider folders are rebuilt.
    held: fs::File,
    pub channels: Vec<Channel>,
}

fn helper() -> Result<PathBuf, Problem> {
    let missing = |path: &Path| {
        Problem::new(
            Code::EnvDepsPlatform,
            format!("the helper watane-fetch was not found at {}", path.display()),
        )
        .fix("Reinstall watane from its release, which ships watane-fetch beside watane-dev, or set WATANE_FETCH to the helper of that release")
    };
    if let Some(path) = crate::env::var_os("WATANE_FETCH") {
        let path = PathBuf::from(path);
        return if executable(&path) {
            Ok(path)
        } else {
            Err(missing(&path))
        };
    }
    let exe = std::env::current_exe().map_err(Problem::internal)?;
    let path = exe.with_file_name(program_name("watane-fetch"));
    if executable(&path) {
        Ok(path)
    } else {
        Err(missing(&path))
    }
}

#[derive(Deserialize)]
struct Report {
    reference: String,
    entry: String,
    package: String,
    path: PathBuf,
    head: Option<u64>,
    freshness: String,
}

fn fetch(
    helper: &Path,
    env: &Env,
    record: &Record,
    offline: bool,
) -> Result<(Report, Package), Problem> {
    let release = &record.release;
    let refused = |cause: String| {
        Problem::new(
            Code::DepsVerificationRefused,
            format!("cannot verify provider {release}: {cause}"),
        )
        .fix("Verify the source, or pin another published release of the provider")
    };
    let mut command = std::process::Command::new(helper);
    command
        .arg("--cache")
        .arg(env.release_inputs())
        .args(["--reference", &release.to_string()])
        .args(["--link", &record.base])
        .args(["--entry", &record.entry])
        .args(["--package", &record.package.to_string()]);
    if offline {
        command.arg("--offline");
    }
    command.stdin(std::process::Stdio::null());
    let output = command.output().map_err(|e| {
        Problem::new(
            Code::EnvDepsPlatform,
            format!("cannot run the helper {}: {e}", helper.display()),
        )
        .fix("Reinstall watane from its release, or set WATANE_FETCH to the helper of that release")
    })?;
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    match output.status.code() {
        Some(0) => {}
        Some(3) => return Err(refused(stderr)),
        Some(4) => {
            return Err(Problem::new(
                Code::EnvDepsCacheLocked,
                format!(
                    "the release-input cache at {} is locked",
                    env.release_inputs().display()
                ),
            )
            .fix("Retry after the other watane-dev or watane-fetch exits"));
        }
        other => {
            return Err(Problem::internal(format!(
                "the helper failed for {release} ({}): {stderr}",
                other.map_or("signal".to_string(), |c| format!("exit {c}"))
            )));
        }
    }
    let report: Report = serde_json::from_slice(&output.stdout)
        .map_err(|e| refused(format!("the helper's result is not understood: {e}")))?;
    if report.reference != release.to_string()
        || report.entry != record.entry
        || report.package != record.package.to_string()
    {
        return Err(refused(
            "the helper verified another release than the locked pin".into(),
        ));
    }
    let meta = fs::metadata(&report.path).map_err(|e| refused(e.to_string()))?;
    if !meta.is_file() || meta.len() > watane_pkg::MAX_PACKAGE_BYTES {
        return Err(refused("the cached package is not a package file".into()));
    }
    let bytes = fs::read(&report.path).map_err(|e| refused(e.to_string()))?;
    let package = Package::from_bytes(bytes).map_err(|e| refused(e.to_string()))?;
    if package.id() != record.package {
        return Err(refused(format!(
            "the package bytes have the id {}, not the locked package {}",
            package.id(),
            record.package
        )));
    }
    Ok((report, package))
}

fn missing_provider(release: &ReleaseRef, dir: &Path) -> Problem {
    Problem::new(
        Code::ModReleaseProviderMissing,
        format!("the provider {release} is not in the cache of watane-dev"),
    )
    .fix(format!(
        "Run: watane-dev deps sync --dir {}",
        crate::cli::quote(dir)
    ))
}

// The top-level `.wit` files of a folder, by name.
fn wit_files(folder: &Path) -> Result<BTreeMap<String, Vec<u8>>, Problem> {
    let mut files = BTreeMap::new();
    let Ok(entries) = fs::read_dir(folder) else {
        return Ok(files);
    };
    for entry in entries {
        let entry = entry.map_err(Problem::internal)?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".wit") && entry.file_type().map_err(Problem::internal)?.is_file() {
            files.insert(name, fs::read(entry.path()).map_err(Problem::internal)?);
        }
    }
    Ok(files)
}

// The locked graph agrees with the verified packages (10.3.1).
fn closure(dir: &Path, lock: &Lock, mods: &[(&Record, Mod)]) -> Result<(), Problem> {
    let by_slug: BTreeMap<_, _> = mods
        .iter()
        .map(|(record, m)| (record.release.slug.clone(), (record, m)))
        .collect();
    let mut reached: BTreeSet<_> = lock.direct.iter().map(|r| r.slug.clone()).collect();
    let mut queue: Vec<_> = reached.iter().cloned().collect();
    while let Some(slug) = queue.pop() {
        let (record, m) = by_slug[&slug];
        for (dep, publisher) in m.deps().iter() {
            let Some(publisher) = publisher else {
                return Err(invalid(
                    dir,
                    format!("{} requires `{dep}` with no publisher", record.release),
                ));
            };
            let required = crate::build_on::provider_release(m.dir(), dep, publisher)
                .map_err(|e| invalid(dir, format!("{}: {}", record.release, e.message)))?;
            let Some((pinned, provider)) = by_slug.get(dep).filter(|(r, _)| r.release == required)
            else {
                return Err(invalid(
                    dir,
                    format!(
                        "{} requires {required}, which the lock does not pin",
                        record.release
                    ),
                ));
            };
            if wit_files(&m.dir().join("wit/deps").join(dep.as_str()))?
                != wit_files(&provider.dir().join("wit"))?
            {
                return Err(invalid(
                    dir,
                    format!(
                        "wit/deps/{dep} of {} differs from the WIT of the pinned {}",
                        record.release, pinned.release
                    ),
                ));
            }
            if reached.insert(dep.clone()) {
                queue.push(dep.clone());
            }
        }
    }
    if let Some(record) = lock
        .providers
        .iter()
        .find(|r| !reached.contains(&r.release.slug))
    {
        return Err(invalid(
            dir,
            format!("{} is not reachable from `direct`", record.release),
        ));
    }
    Ok(())
}

/// Verifies every locked provider through the helper and unpacks it (10.3.1). Checks the
/// platform pin first; `offline` never lets the helper read the network.
pub(crate) fn prepare(
    dir: &Path,
    lock: &Lock,
    env: &Env,
    offline: bool,
) -> Result<Prepared, Problem> {
    platform(
        dir,
        lock,
        &format!("deps sync --dir {}", crate::cli::quote(dir)),
    )?;
    keep_host_wit(env)?;
    if offline {
        let packages = env.release_inputs().join("dist/packages");
        for record in &lock.providers {
            if !packages.join(record.package.to_string()).is_file() {
                return Err(missing_provider(&record.release, dir));
            }
        }
    }
    let helper = helper()?;
    let stage = stage_path(env, dir);
    let held = lock_stage(&stage)?;
    let unpacked = stage.with_extension("providers");
    remove_if_present(&unpacked)?;
    fs::create_dir_all(&unpacked).map_err(Problem::internal)?;
    let mut providers = Vec::new();
    let mut mods = Vec::new();
    let mut seen: BTreeMap<String, (Option<u64>, &'static str)> = BTreeMap::new();
    for record in &lock.providers {
        let (report, package) = fetch(&helper, env, record, offline)?;
        crate::build_on::store(&package, env)?;
        let folder = unpacked.join(record.package.to_string());
        package.unpack(&folder).map_err(Problem::internal)?;
        let m = Mod::read(&folder).map_err(|e| invalid(dir, format!("{}: {e}", record.release)))?;
        if m.slug() != &record.release.slug || *m.version() != record.release.version {
            return Err(invalid(
                dir,
                format!(
                    "the package of {} holds another mod or version",
                    record.release
                ),
            ));
        }
        let freshness = match report.freshness.as_str() {
            "current" => "current",
            "cached" => "unavailable",
            _ => "offline",
        };
        let rank = |f: &str| {
            ["current", "unavailable", "offline"]
                .iter()
                .position(|x| *x == f)
        };
        let entry = seen
            .entry(record.release.publisher.to_string())
            .or_insert((report.head, freshness));
        entry.0 = entry.0.max(report.head);
        if rank(freshness) > rank(entry.1) {
            entry.1 = freshness;
        }
        mods.push(m);
        providers.push(Fetched {
            record: record.clone(),
            folder,
        });
    }
    let pairs: Vec<_> = lock.providers.iter().zip(mods).collect();
    closure(dir, lock, &pairs)?;
    Ok(Prepared {
        providers,
        held,
        channels: seen
            .into_iter()
            .map(|(publisher, (head, freshness))| Channel {
                publisher,
                head,
                freshness,
            })
            .collect(),
    })
}
/// Keeps the host WIT that this dev stages at `<cache>/host-wit/<sha256>.wit` (temp file and
/// rename), so a later update can show a declaration diff against it (10.3.1).
fn keep_host_wit(env: &Env) -> Result<(), Problem> {
    let folder = env.cache.join("host-wit");
    fs::create_dir_all(&folder).map_err(Problem::internal)?;
    let path = folder.join(format!("{}.wit", host_wit_sha256()));
    if fs::read(&path).is_ok_and(|b| b == watane_host::HOST_WIT.as_bytes()) {
        return Ok(());
    }
    let temp = folder.join(format!(".{}.tmp", std::process::id()));
    fs::write(&temp, watane_host::HOST_WIT).map_err(Problem::internal)?;
    fs::rename(&temp, &path).map_err(|e| {
        let _ = fs::remove_file(&temp);
        Problem::internal(e)
    })
}

// The declarations of a host WIT by name: `interface <name>`, and each member of an interface
// by its leading name (`<interface>.<function>`, `<interface>.record <name>`) with its text,
// comments dropped; a member whose body spans lines is joined into one text.
fn declarations(wit: &str) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    let (mut current, mut depth) = (String::new(), 0usize);
    let mut open: Option<(String, String)> = None;
    for line in wit.lines() {
        let line = line.split("//").next().unwrap_or_default().trim();
        let after = (depth + line.matches('{').count()).saturating_sub(line.matches('}').count());
        if depth == 0 {
            if let Some((name, body)) = line
                .strip_prefix("interface ")
                .and_then(|r| r.split_once('{'))
            {
                current = name.trim().to_string();
                found.insert(
                    format!("interface {current}"),
                    format!("interface {current}"),
                );
                // A one-line interface: `interface i { f: func(); }`.
                for item in body.trim_end().trim_end_matches('}').split(';') {
                    if let Some(name) = member(item.trim()) {
                        found.insert(format!("{current}.{name}"), format!("{};", item.trim()));
                    }
                }
            }
        } else if let Some((_, text)) = open.as_mut() {
            text.push(' ');
            text.push_str(line);
            if after == 1 {
                let (name, text) = open.take().expect("open");
                found.insert(name, text);
            }
        } else if depth == 1
            && !current.is_empty()
            && let Some(name) = member(line)
        {
            let name = format!("{current}.{name}");
            if after > 1 {
                open = Some((name, line.to_string()));
            } else {
                found.insert(name, line.to_string());
            }
        }
        if after == 0 {
            current.clear();
        }
        depth = after;
    }
    found
}

// The name of an interface member: `<function>` or `<kind> <name>`; none for a `use`.
fn member(line: &str) -> Option<String> {
    let kind = ["record", "enum", "variant", "flags", "resource", "type"];
    match line.split_once(": func") {
        Some((name, _)) => Some(name.trim().trim_start_matches('%').to_string()),
        None if kind.iter().any(|k| line.starts_with(&format!("{k} "))) => Some(
            line.split_whitespace()
                .take(2)
                .map(|w| w.trim_start_matches('%').trim_end_matches('{'))
                .collect::<Vec<_>>()
                .join(" "),
        ),
        None => None,
    }
}

fn diff_declarations(old: &str, new: &str) -> serde_json::Value {
    let (old, new) = (declarations(old), declarations(new));
    let added: Vec<_> = new.keys().filter(|k| !old.contains_key(*k)).collect();
    let removed: Vec<_> = old.keys().filter(|k| !new.contains_key(*k)).collect();
    let changed: Vec<_> = old
        .iter()
        .filter(|(k, v)| new.get(*k).is_some_and(|n| n != *v))
        .map(|(k, v)| serde_json::json!({"name": k, "old": v, "new": new[k]}))
        .collect();
    serde_json::json!({"added": added, "removed": removed, "changed": changed})
}

/// `deps update --watane <version>`: moves the platform pin to the running dev (10.3.1). No
/// network read happens, with or without `--offline`.
pub(crate) fn update_watane(dir: &Path, version: &str) -> Result<serde_json::Value, Problem> {
    let Some(mut lock) = read_lock(dir)? else {
        return Err(Problem::new(
            Code::UsageArgs,
            format!(
                "{} has no {LOCK}: deps update needs a release-managed project",
                dir.display()
            ),
        )
        .fix(format!(
            "Commit a {LOCK} in the mod folder (format 1, TECHNICAL 10.3.1)"
        )));
    };
    let running = env!("CARGO_PKG_VERSION");
    if version != running {
        return Err(setup_problem(
            dir,
            format!("watane-dev {running}, expected watane-dev {version}"),
            version,
            &format!(
                "deps update --watane {version} --dir {}",
                crate::cli::quote(dir)
            ),
        ));
    }
    let env = Env::from_process()?;
    let digest = host_wit_sha256();
    let old = lock.watane.clone();
    let unchanged = old.version == running;
    if unchanged {
        // The same version with another digest is refused with no rewrite.
        platform(
            dir,
            &lock,
            &format!(
                "deps update --watane {version} --dir {}",
                crate::cli::quote(dir)
            ),
        )?;
    }
    let old_text = fs::read(
        env.cache
            .join("host-wit")
            .join(format!("{}.wit", old.host_wit_sha256)),
    )
    .ok()
    .filter(|bytes| format!("{:x}", Sha256::digest(bytes)) == old.host_wit_sha256)
    .and_then(|bytes| String::from_utf8(bytes).ok());
    keep_host_wit(&env)?;
    let new = Platform {
        version: running.to_string(),
        host_wit_sha256: digest,
    };
    let (declarations, listed) = match (&old_text, unchanged) {
        (_, true) => (None, None),
        (Some(text), false) => (Some(diff_declarations(text, watane_host::HOST_WIT)), None),
        (None, false) => (
            None,
            Some(
                declarations(watane_host::HOST_WIT)
                    .into_keys()
                    .collect::<Vec<_>>(),
            ),
        ),
    };
    if !unchanged {
        lock.watane = new.clone();
        write_lock(dir, &lock)?;
    }
    Ok(serde_json::json!({
        "lock": lock_path(dir),
        "watane": new,
        "providers": lock.providers,
        "channels": [],
        "changes": {"watane": {
            "changed": !unchanged,
            "old": {"version": old.version, "host_wit_sha256": old.host_wit_sha256,
                    "wit": if old_text.is_some() { "present" } else { "absent" }},
            "new": {"version": new.version, "host_wit_sha256": new.host_wit_sha256,
                    "declarations": listed},
            "declarations": declarations,
        }},
    }))
}

/// A stage that is held (file lock) until it is dropped.
#[derive(Debug)]
pub(crate) struct Staged {
    pub path: PathBuf,
    _lock: fs::File,
}

/// Takes the lock of a stage, creating its parent folder; it is held until the file is dropped.
fn lock_stage(stage: &Path) -> Result<fs::File, Problem> {
    fs::create_dir_all(stage.parent().expect("a stage has a parent")).map_err(Problem::internal)?;
    let path = stage.with_extension("lock");
    let refused = |what: &str| Problem::internal(format!("{} {what}", path.display()));
    // `create_new` never follows a link; an existing file is opened for reading only (a lock
    // needs no write), so nothing is ever truncated or written through a link.
    let held = match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
    {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let link = fs::symlink_metadata(&path).map_err(Problem::internal)?;
            if !link.file_type().is_file() {
                return Err(refused("is not a regular file"));
            }
            let file = fs::File::open(&path).map_err(Problem::internal)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                let (open, now) = (
                    file.metadata().map_err(Problem::internal)?,
                    fs::symlink_metadata(&path).map_err(Problem::internal)?,
                );
                if (open.dev(), open.ino()) != (now.dev(), now.ino()) {
                    return Err(refused("changed while it was opened"));
                }
            }
            file
        }
        Err(e) => return Err(Problem::internal(e)),
    };
    held.lock().map_err(Problem::internal)?;
    Ok(held)
}

fn remove_if_present(path: &Path) -> Result<(), Problem> {
    match fs::remove_dir_all(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(Problem::internal(e)),
        _ => Ok(()),
    }
}

/// Where the stage of a project lives: one folder per canonical project path.
pub(crate) fn stage_path(env: &Env, dir: &Path) -> PathBuf {
    let hash = blake3::hash(dir.as_os_str().as_encoded_bytes()).to_hex();
    env.cache.join("stages").join(&hash[..16])
}

// What dev may do with a project path it would write (10.3.1): replace it, skip it as a stale view,
// or leave it to the maker.
#[derive(PartialEq)]
enum Slot {
    Replace,
    Stale,
    Maker,
}

// Decides by content, never by a line of text: a folder at a path dev would write (`watane-host`
// or a locked slug) is replaceable only when it is empty or holds only regular `.wit` files whose
// parsed package is the one dev generates there (`watane:host`, `mods:<slot>`). Any other content
// there is refused, naming the folder and the entry. An unparseable folder at a locked slug is a
// stale view: a stage skips it, `check_slots` refuses it before `deps sync` writes.
fn classify(root: &Path, relative: &str, lock: &Lock) -> Result<Slot, Problem> {
    if relative == "deps.json" {
        return Ok(Slot::Replace);
    }
    let Some(slot) = relative
        .strip_prefix("wit/deps/")
        .filter(|slot| !slot.contains('/'))
    else {
        return Ok(Slot::Maker);
    };
    let (expected, locked) = if slot == "watane-host" {
        ("watane:host".to_string(), true)
    } else {
        (
            format!("mods:{slot}"),
            lock.providers
                .iter()
                .any(|r| r.release.slug.as_str() == slot),
        )
    };
    let path = root.join(relative);
    let meta = fs::symlink_metadata(&path).map_err(Problem::internal)?;
    let mut offending = (!meta.is_dir()).then(|| slot.to_string());
    if offending.is_none() {
        let mut names = Vec::new();
        for entry in fs::read_dir(&path).map_err(Problem::internal)? {
            let entry = entry.map_err(Problem::internal)?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if !(name.ends_with(".wit") && entry.file_type().map_err(Problem::internal)?.is_file())
            {
                names.push(name);
            }
        }
        names.sort();
        offending = names.into_iter().next();
    }
    let empty = offending.is_none() && fs::read_dir(&path).is_ok_and(|mut e| e.next().is_none());
    if empty {
        return Ok(Slot::Replace);
    }
    let package = watane_pkg::wit_package_name(root, relative);
    if offending.is_none() && package.as_deref() == Some(expected.as_str()) {
        return Ok(Slot::Replace);
    }
    if !locked {
        return Ok(Slot::Maker);
    }
    match (offending, package) {
        (None, None) => Ok(Slot::Stale),
        (Some(entry), _) => Err(invalid(
            root,
            format!(
                "{relative} holds {entry}, which dev did not generate; dev replaces that folder only when it holds just the .wit files of {expected}; move it out of wit/deps"
            ),
        )),
        (None, Some(found)) => Err(invalid(
            root,
            format!(
                "{relative} is the maker's folder ({found}), not the package {expected} that dev generates there; move or rename it"
            ),
        )),
    }
}

/// Refuses, before `deps sync` writes anything, a project folder that dev would remove or replace
/// although it did not generate it, and WIT that does not parse.
fn check_slots(dir: &Path, lock: &Lock) -> Result<(), Problem> {
    let Ok(entries) = fs::read_dir(dir.join("wit/deps")) else {
        return Ok(());
    };
    for entry in entries {
        let name = entry.map_err(Problem::internal)?.file_name();
        let relative = format!("wit/deps/{}", name.to_string_lossy());
        let path = dir.join(&relative);
        let kind = classify(dir, &relative, lock)?;
        if kind != Slot::Replace
            && watane_pkg::wit_package_name(dir, &relative).is_none()
            && (kind == Slot::Stale || !wit_files(&path)?.is_empty())
        {
            return Err(invalid(
                dir,
                format!(
                    "{relative} does not parse as one WIT package; fix it or move it out of wit/deps"
                ),
            ));
        }
    }
    Ok(())
}

fn copy_project(root: &Path, relative: &str, to: &Path, lock: &Lock) -> Result<(), Problem> {
    let from = if relative.is_empty() {
        root.to_path_buf()
    } else {
        root.join(relative)
    };
    for entry in fs::read_dir(&from).map_err(Problem::internal)? {
        let entry = entry.map_err(Problem::internal)?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = if relative.is_empty() {
            name.clone()
        } else {
            format!("{relative}/{name}")
        };
        let kind = entry.file_type().map_err(Problem::internal)?;
        if kind.is_symlink() {
            return Err(
                Problem::new(Code::ModSymlink, format!("{path} is a symbolic link"))
                    .at(&path, None, None)
                    .fix("Replace it with a file"),
            );
        }
        let skipped = matches!(
            path.as_str(),
            ".git" | "logic/target" | "watane.lock" | ".watane-dev.json"
        ) || classify(root, &path, lock)? != Slot::Maker;
        if skipped {
            continue;
        }
        let target = to.join(&path);
        if kind.is_dir() {
            fs::create_dir_all(&target).map_err(Problem::internal)?;
            copy_project(root, &path, to, lock)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), &target).map_err(Problem::internal)?;
        }
    }
    Ok(())
}

// The direct providers must be the `mods:*` imports of the maker's world.
fn direct_matches_world(dir: &Path, lock: &Lock, stage: &Path) -> Result<(), Problem> {
    let m = match Mod::read(stage) {
        Ok(m) => m,
        // pkg's own refusals about `deps.json` against the world are the lock's disagreement.
        Err(watane_pkg::ModError::Invalid(violations)) => {
            return match violations
                .iter()
                .find(|v| v.rule == watane_pkg::Rule::Provider && v.file == "deps.json")
            {
                Some(v) => Err(invalid(
                    dir,
                    format!("`direct` and wit/world.wit disagree: {}", v.message),
                )),
                None => Ok(()),
            };
        }
        Err(_) => return Ok(()),
    };
    let world = m.world();
    let used: BTreeSet<String> = world
        .calls
        .iter()
        .chain(&world.collects)
        .chain(&world.subscriptions)
        .filter(|i| i.namespace() == "mods" && i.package() != m.slug().as_str())
        .map(|i| format!("{}@{}", i.package(), i.version()))
        .collect();
    let pinned: BTreeSet<String> = lock
        .direct
        .iter()
        .map(|r| format!("{}@{}", r.slug, r.version))
        .collect();
    if used == pinned {
        return Ok(());
    }
    let unpinned: Vec<_> = used.difference(&pinned).cloned().collect();
    let unused: Vec<_> = pinned.difference(&used).cloned().collect();
    Err(invalid(
        dir,
        format!(
            "`direct` differs from the mods:* imports of wit/world.wit (imported, not in `direct`: {}; in `direct`, not imported: {})",
            if unpinned.is_empty() {
                "none".into()
            } else {
                unpinned.join(", ")
            },
            if unused.is_empty() {
                "none".into()
            } else {
                unused.join(", ")
            },
        ),
    ))
}

/// Builds the stage of `dir`: a copy of the maker's mod plus the generated inputs (10.3.1).
pub(crate) fn stage(
    dir: &Path,
    lock: &Lock,
    prepared: &Prepared,
    env: &Env,
) -> Result<Staged, Problem> {
    let path = stage_path(env, dir);
    remove_if_present(&path)?;
    fs::create_dir_all(&path).map_err(Problem::internal)?;
    copy_project(dir, "", &path, lock)?;
    let mut config = crate::deps::Local::default();
    let mut mods = Vec::new();
    for fetched in &prepared.providers {
        let release = &fetched.record.release;
        config.release_providers.insert(
            release.slug.to_string(),
            crate::build_on::ReleaseProvider {
                release: release.clone(),
                package: fetched.record.package.clone(),
                link: None,
                folder: Some(fetched.folder.clone()),
            },
        );
        mods.push(Mod::read(&fetched.folder).map_err(|e| invalid(dir, format!("{release}: {e}")))?);
    }
    crate::deps::write_config(&path, &config)?;
    let direct: Vec<(&Mod, PublisherKey)> = lock
        .direct
        .iter()
        .map(|release| {
            let at = lock
                .providers
                .iter()
                .position(|r| &r.release == release)
                .expect("read_lock checked that direct has records");
            (&mods[at], release.publisher.clone())
        })
        .collect();
    let all: Vec<&Mod> = mods.iter().collect();
    watane_pkg::materialize_inputs(&path, &direct, &all, watane_host::HOST_WIT)
        .map_err(|e| crate::check::mod_problems(e).remove(0))?;
    direct_matches_world(dir, lock, &path)?;
    Ok(Staged {
        path,
        _lock: prepared.held.try_clone().map_err(Problem::internal)?,
    })
}

/// Replaces the generated paths of the project with those of its stage, and adds them to
/// `.gitignore` (AC8).
pub(crate) fn write_view(dir: &Path, lock: &Lock, staged: &Staged) -> Result<(), Problem> {
    let stage = &staged.path;
    let deps = dir.join("wit/deps");
    if deps.is_dir() {
        for entry in fs::read_dir(&deps).map_err(Problem::internal)? {
            let name = entry.map_err(Problem::internal)?.file_name();
            let relative = format!("wit/deps/{}", name.to_string_lossy());
            if classify(dir, &relative, lock)? == Slot::Replace {
                fs::remove_dir_all(dir.join(&relative)).map_err(Problem::internal)?;
            }
        }
    }
    let mut ignored = vec!["/deps.json".to_string()];
    fs::copy(stage.join("deps.json"), dir.join("deps.json")).map_err(Problem::internal)?;
    fs::create_dir_all(&deps).map_err(Problem::internal)?;
    for entry in fs::read_dir(stage.join("wit/deps")).map_err(Problem::internal)? {
        let name = entry.map_err(Problem::internal)?.file_name();
        let name = name.to_string_lossy().into_owned();
        let relative = format!("wit/deps/{name}");
        if dir.join(&relative).exists() {
            continue;
        }
        copy_project_dir(&stage.join(&relative), &dir.join(&relative))?;
        ignored.push(format!("/{relative}/"));
    }
    let file = dir.join(".gitignore");
    let mut text = fs::read_to_string(&file).unwrap_or_default();
    let mut changed = false;
    for line in ignored {
        if !text.lines().any(|l| l.trim() == line) {
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text.push_str(&line);
            text.push('\n');
            changed = true;
        }
    }
    if changed {
        fs::write(file, text).map_err(Problem::internal)?;
    }
    Ok(())
}

fn copy_project_dir(from: &Path, to: &Path) -> Result<(), Problem> {
    fs::create_dir_all(to).map_err(Problem::internal)?;
    for entry in fs::read_dir(from).map_err(Problem::internal)? {
        let entry = entry.map_err(Problem::internal)?;
        let target = to.join(entry.file_name());
        if entry.file_type().map_err(Problem::internal)?.is_dir() {
            copy_project_dir(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target).map_err(Problem::internal)?;
        }
    }
    Ok(())
}

/// `deps sync [--offline]`: verify, stage, write the project view, and report (2.4).
pub(crate) fn sync(dir: &Path, offline: bool) -> Result<serde_json::Value, Problem> {
    let Some(lock) = read_lock(dir)? else {
        return Err(Problem::new(
            Code::UsageArgs,
            format!(
                "{} has no {LOCK}: deps sync needs a release-managed project",
                dir.display()
            ),
        )
        .fix(format!(
            "Commit a {LOCK} in the mod folder (format 1, TECHNICAL 10.3.1)"
        )));
    };
    check_slots(dir, &lock)?;
    let env = Env::from_process()?;
    let prepared = prepare(dir, &lock, &env, offline)?;
    let staged = stage(dir, &lock, &prepared, &env)?;
    write_view(dir, &lock, &staged)?;
    Ok(serde_json::json!({
        "lock": lock_path(dir),
        "watane": lock.watane,
        "providers": lock.providers,
        "channels": prepared.channels,
        "changes": null,
    }))
}

/// The managed preparation of a command: `None` for a project without `watane.lock`.
pub(crate) fn managed(dir: &Path, retry: &str) -> Result<Option<Staged>, Problem> {
    if !dir.join("mod.toml").is_file() {
        return Ok(None);
    }
    let Some(lock) = read_lock(dir)? else {
        return Ok(None);
    };
    platform(dir, &lock, retry)?;
    let env = Env::from_process()?;
    let prepared = prepare(dir, &lock, &env, true)?;
    stage(dir, &lock, &prepared, &env).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    const KEY: &str = "yryonyebyryonyebyryonyebyryonyebyryonyebyryonyebyryo";
    const KEY2: &str = "ybndrfg8ejkmcpqxot1uwisza345h769ybndrfg8ejkmcpqxot1";

    fn record(key: &str, slug: &str) -> Value {
        json!({
            "release": format!("{key}/{slug}@0.1.0"),
            "base": format!("watane:{key}@https://example.org/"),
            "entry": "a".repeat(64),
            "package": "b".repeat(64),
        })
    }
    fn good() -> Value {
        json!({
            "format": 1,
            "watane": {"version": "0.1.5", "host_wit_sha256": "c".repeat(64)},
            "direct": [format!("{KEY}/a@0.1.0")],
            "providers": [record(KEY, "a"), record(KEY, "b")],
        })
    }
    fn read(value: &str) -> Result<Option<Lock>, Problem> {
        let t = tempfile::tempdir().unwrap();
        fs::write(t.path().join(LOCK), value).unwrap();
        read_lock(t.path())
    }
    fn refused(text: &str, cause: &str) {
        let problem = read(text).unwrap_err();
        assert_eq!(problem.code, Code::DepsLockInvalid, "{text}");
        assert!(
            problem.message.starts_with("cannot use "),
            "{}",
            problem.message
        );
        assert!(
            problem.message.contains(cause),
            "{}: wanted {cause}",
            problem.message
        );
    }
    fn with(edit: impl FnOnce(&mut Value)) -> String {
        let mut value = good();
        edit(&mut value);
        value.to_string()
    }

    #[test]
    fn ac1_the_lock_format_is_accepted_and_each_violation_names_its_cause() {
        let lock = read(&good().to_string()).unwrap().unwrap();
        assert_eq!(lock.providers.len(), 2);
        assert!(
            read_lock(tempfile::tempdir().unwrap().path())
                .unwrap()
                .is_none()
        );
        refused(&with(|v| v["extra"] = json!(1)), "unknown field `extra`");
        refused(
            &good()
                .to_string()
                .replacen("\"format\":1", "\"format\":1,\"format\":1", 1),
            "duplicate field `format`",
        );
        refused(&with(|v| v["format"] = json!(2)), "`format` is 2");
        refused(
            &with(|v| v["watane"]["host_wit_sha256"] = json!("ABC")),
            "host_wit_sha256",
        );
        refused(
            &with(|v| v["providers"][0]["entry"] = json!("xyz")),
            "`entry`",
        );
        refused(
            &with(|v| v["providers"][0]["package"] = json!("xyz")),
            "package",
        );
        refused(
            &with(|v| v["providers"] = json!([record(KEY, "b"), record(KEY, "a")])),
            "`providers` is not sorted",
        );
        refused(
            &with(|v| v["providers"] = json!([record(KEY, "a"), record(KEY, "a")])),
            "`providers` is not sorted",
        );
        refused(
            &with(|v| v["direct"] = json!([format!("{KEY}/b@0.1.0"), format!("{KEY}/a@0.1.0")])),
            "`direct` is not sorted",
        );
        refused(
            &with(|v| v["direct"] = json!([format!("{KEY}/c@0.1.0")])),
            "no provider record",
        );
        refused(
            &with(|v| {
                let mut r = record(KEY, "a");
                r["release"] = json!(format!("{KEY}/a@0.2.0"));
                v["providers"] = json!([record(KEY, "a"), r]);
            }),
            "two records for the slug `a`",
        );
        refused(
            &with(|v| {
                v["providers"][0]["base"] = json!(format!("watane:{KEY2}@https://example.org/"))
            }),
            "other than its publisher",
        );
        refused(
            &with(|v| {
                v["providers"][0]["base"] = json!(format!("watane:{KEY}@https://example.org/#a"))
            }),
            "no slug",
        );
        let many: Vec<Value> = (0..33).map(|i| record(KEY, &format!("m{i:02}"))).collect();
        refused(&with(|v| v["providers"] = json!(many)), "more than 32");
        let big = with(|v| v["direct"] = json!(["x".repeat(130 * 1024)]));
        refused(&big, "larger than 128 KiB");
        refused(
            &with(|v| v["direct"] = json!([format!("{KEY}/a@0.1.0"), format!("{KEY}/a@0.1.0")])),
            "`direct` is not sorted",
        );
    }

    #[test]
    fn write_lock_is_sorted_indented_json_that_reads_back() {
        let t = tempfile::tempdir().unwrap();
        let mut lock: Lock = serde_json::from_value(good()).unwrap();
        lock.providers.reverse();
        write_lock(t.path(), &lock).unwrap();
        let text = fs::read_to_string(t.path().join(LOCK)).unwrap();
        let (a, b) = (record(KEY, "a"), record(KEY, "b"));
        let expected = format!(
            "{{\n  \"format\": 1,\n  \"watane\": {{\n    \"version\": \"0.1.5\",\n    \"host_wit_sha256\": \"{c}\"\n  }},\n  \"direct\": [\n    \"{KEY}/a@0.1.0\"\n  ],\n  \"providers\": [\n{}{}  ]\n}}\n",
            entry(&a, ","),
            entry(&b, ""),
            c = "c".repeat(64),
        );
        assert_eq!(text, expected);
        assert_eq!(read_lock(t.path()).unwrap().unwrap(), {
            lock.providers.reverse();
            lock
        });
        assert_eq!(
            fs::read_dir(t.path()).unwrap().count(),
            1,
            "no temporary file stays"
        );
    }
    #[test]
    fn update_ac3_declarations_cover_every_interface_of_the_host_wit() {
        let found = declarations(watane_host::HOST_WIT);
        // After a trailing comment, a multi-line record, and in a one-line interface.
        for name in [
            "interface streams",
            "streams.open",
            "streams.variant outcome",
            "manage.record mod-info",
            "manage.mods",
            "picked-folder.list",
            "claude-code.start",
            "interface timer-sink",
            "timer-sink.fired",
        ] {
            assert!(found.contains_key(name), "{name}: {:?}", found.keys());
        }
        assert!(
            !found
                .keys()
                .any(|k| k.contains("use ") || k.contains("version-need {"))
        );
        assert_eq!(found["timer-sink.fired"], "fired: func(id: string);");
        // A field change inside a multi-line record is a changed declaration.
        let old = watane_host::HOST_WIT.replace("enabled: bool, has-page", "enabled: u8, has-page");
        let diff = diff_declarations(&old, watane_host::HOST_WIT);
        assert_eq!(diff["changed"][0]["name"], "manage.record mod-info");
        assert_eq!(diff["changed"].as_array().unwrap().len(), 1);
        assert_eq!(
            (diff["added"].clone(), diff["removed"].clone()),
            (json!([]), json!([]))
        );
    }
    #[cfg(unix)]
    #[test]
    fn update_ac2_the_setup_block_retry_keeps_a_hostile_folder_one_argument() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("it's $(touch x) `id`; \"m\"\nnext");
        fs::create_dir(&dir).unwrap();
        write_lock(&dir, &serde_json::from_value(good()).unwrap()).unwrap();
        let fix = update_watane(&dir, "9.9.9").unwrap_err().fix.unwrap();
        let (_, retry) = fix.split_once("watane-dev\" ").unwrap();
        // The shell splits the retry into the exact argv, and runs nothing.
        let out = std::process::Command::new("sh")
            .current_dir(t.path())
            .arg("-c")
            .arg(format!("set -- {retry}; printf '%s\\0' \"$@\""))
            .output()
            .unwrap();
        let argv: Vec<_> = out.stdout.split(|b| *b == 0).collect();
        let want = ["deps", "update", "--watane", "9.9.9", "--dir"];
        assert_eq!(&argv[..5], want.map(str::as_bytes), "{fix}");
        assert_eq!(argv[5], dir.as_os_str().as_encoded_bytes(), "{fix}");
        assert!(!t.path().join("x").exists());
    }
    #[test]
    fn update_ac6_a_failed_write_leaves_the_old_lock() {
        let t = tempfile::tempdir().unwrap();
        let mut lock: Lock = serde_json::from_value(good()).unwrap();
        write_lock(t.path(), &lock).unwrap();
        let before = fs::read(t.path().join(LOCK)).unwrap();
        // The temporary name is taken by a folder: the write fails before the rename.
        fs::create_dir(t.path().join(format!(".{LOCK}.{}.tmp", std::process::id()))).unwrap();
        lock.watane.version = "0.2.0".into();
        assert!(write_lock(t.path(), &lock).is_err());
        assert_eq!(fs::read(t.path().join(LOCK)).unwrap(), before);
    }
    fn entry(record: &Value, comma: &str) -> String {
        format!(
            "    {{\n      \"release\": \"{}\",\n      \"base\": \"{}\",\n      \"entry\": \"{}\",\n      \"package\": \"{}\"\n    }}{comma}\n",
            record["release"].as_str().unwrap(),
            record["base"].as_str().unwrap(),
            record["entry"].as_str().unwrap(),
            record["package"].as_str().unwrap(),
        )
    }
}
