//! Unix preview process groups and state (TECHNICAL 9.1, 9.3, 9.4).

use super::{find_fake_claude, find_watane};
use crate::api::Client;
use crate::env::Env;
use crate::outcome::{Code, Problem};
use crate::{check, deps};
use serde_json::{Value, json};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use watane_host::{Ready, RunInfo};
use watane_pkg::Grant;

#[path = "openai.rs"]
mod openai;
use openai::{OpenAi, Refusal, unavailable_warning};
pub(crate) use openai::{ScriptInput, read_script};
const DEFAULT_SCRIPT: &str = r#"{"steps":[{"do":"expect-user"},{"do":"delta","text":"This is the fake claude."},{"do":"message","text":"This is the fake claude."},{"do":"result"},{"do":"idle"}]}"#;
/// Links the fake into `<P>/claude/` (a copy where links fail), keeps the maker's script (TECHNICAL 18.4).
fn link_fake_claude(folder: &Path, program: &Path) -> Result<PathBuf, Problem> {
    let claude = folder.join("claude");
    fs::create_dir_all(&claude).map_err(Problem::internal)?;
    let link = claude.join("fake-claude");
    place(program, &link, |p, l| std::os::unix::fs::symlink(p, l))?;
    let script = claude.join("fake-claude.json");
    if !script.exists() {
        fs::write(&script, DEFAULT_SCRIPT).map_err(Problem::internal)?;
    }
    Ok(link)
}

/// `link` as a link to `program`, or a copy where `symlink` fails.
fn place(
    program: &Path,
    link: &Path,
    symlink: fn(&Path, &Path) -> std::io::Result<()>,
) -> Result<(), Problem> {
    let _ = fs::remove_file(link);
    if symlink(program, link).is_err() {
        fs::copy(program, link).map_err(Problem::internal)?;
    }
    Ok(())
}
fn folder(dir: &Path, env: &Env, slug: &str) -> PathBuf {
    let hash = blake3::hash(dir.as_os_str().as_encoded_bytes()).to_hex();
    env.cache
        .join("previews")
        .join(format!("{slug}-{}", &hash[..8]))
}
/// A private, immutable copy of the validated fixture bytes. Replace a partial or unsafe
/// cache entry without following it, so an interrupted earlier serve cannot wedge this one.
fn snapshot_path(folder: &Path, hash: &str) -> PathBuf {
    folder.join(format!("env-snapshot-{hash}.json"))
}
fn env_snapshot(folder: &Path, hash: &str, bytes: &[u8]) -> Result<PathBuf, Problem> {
    snapshot_named(folder, snapshot_path(folder, hash), bytes)
}
fn caller_scope_snapshot_path(folder: &Path, hash: &str) -> PathBuf {
    folder.join(format!("caller-scope-snapshot-{hash}.json"))
}
fn snapshot_named(folder: &Path, path: PathBuf, bytes: &[u8]) -> Result<PathBuf, Problem> {
    let valid = fs::symlink_metadata(&path).is_ok_and(|metadata| {
        metadata.file_type().is_file()
            && metadata.permissions().mode() & 0o777 == 0o600
            && fs::read(&path).is_ok_and(|existing| existing == bytes)
    });
    if !valid {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let (temp, mut file) = loop {
            let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = folder.join(format!(".env-snapshot-{}-{sequence}", std::process::id()));
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&path)
            {
                Ok(file) => break (TempSnapshot(path), file),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(error) => return Err(Problem::internal(error)),
            }
        };
        file.write_all(bytes).map_err(Problem::internal)?;
        fs::rename(&temp.0, &path)
            .map_err(|error| Problem::internal(format!("{}: {error}", path.display())))?;
    }
    Ok(path)
}

struct TempSnapshot(PathBuf);
impl Drop for TempSnapshot {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Reliability limit: concurrent serves of one slug can remove the other's
/// private temporary snapshot while it is being written. That serve fails;
/// fixture bytes are not exposed.
fn remove_old_env_snapshots(folder: &Path, keep: Option<&Path>) -> Result<(), Problem> {
    for entry in fs::read_dir(folder).map_err(Problem::internal)? {
        let entry = entry.map_err(Problem::internal)?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if ((name.starts_with("env-snapshot-") && name.ends_with(".json"))
            || name.starts_with(".env-snapshot-"))
            && keep != Some(entry.path().as_path())
            && !entry.file_type().map_err(Problem::internal)?.is_dir()
        {
            fs::remove_file(entry.path()).map_err(Problem::internal)?;
        }
    }
    Ok(())
}
fn answers_match(folder: &Path, answers: &[Option<String>; 5]) -> bool {
    fs::read(folder.join("profile-answers.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<[Option<String>; 5]>(&bytes).ok())
        .is_some_and(|saved| saved == *answers)
}
/// The last twenty log lines, prefixed only when the log has content.
fn log_tail(log: &Path) -> String {
    let tail = fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .rev()
        .take(20)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect::<Vec<_>>()
        .join("\n");
    if tail.is_empty() {
        String::new()
    } else {
        format!("\n{tail}")
    }
}
/// The arguments of the preview host: `--fake-claude` after `--preview` when the fake was linked.
fn spawn_args(
    home: &Path,
    fake_claude: Option<&Path>,
    answers: &[Option<String>; 5],
) -> Vec<std::ffi::OsString> {
    let mut args = vec!["--preview".into(), home.into()];
    if let Some(fake) = fake_claude {
        args.extend(["--fake-claude".into(), fake.into()]);
    }
    for (kind, answer) in [
        "profile-manager",
        "profile-access",
        "profile-change",
        "skill-store",
        "skill-remove",
    ]
    .into_iter()
    .zip(answers)
    {
        if let Some(answer) = answer {
            args.extend([format!("--fake-{kind}-answer").into(), answer.into()]);
        }
    }
    args
}
struct StartFailure {
    problem: Problem,
    refusal: Option<Refusal>,
}

impl From<Problem> for StartFailure {
    fn from(problem: Problem) -> Self {
        Self {
            problem,
            refusal: None,
        }
    }
}

#[derive(serde::Deserialize)]
struct HostStartError {
    watane: u32,
    error: HostErrorDetail,
}

#[derive(serde::Deserialize)]
struct HostErrorDetail {
    code: String,
    message: String,
}

/// What the preview host printed instead of its ready line, and what was expected.
fn not_ready(line: &str) -> String {
    let printed = line.trim();
    let printed: String = printed.chars().take(200).collect();
    format!(
        "the preview host printed {printed:?} where its one-line JSON ready message was expected (with watane, mode, home and port)"
    )
}

type PreviewInputs<'a> = (
    Option<&'a Path>,
    Option<&'a Path>,
    Option<&'a Path>,
    Option<&'a Path>,
    Option<&'a Path>,
);

fn start(
    home: &Path,
    folder: &Path,
    log: &Path,
    preview_inputs: PreviewInputs<'_>,
    answers: &[Option<String>; 5],
    setting: Option<(&OpenAi, Option<Refusal>)>,
    cause: Option<&str>,
) -> Result<Ready, StartFailure> {
    let (
        fake_claude,
        followed_keys_fixture,
        followed_read_fixture,
        env_fixture,
        caller_scope_fixture,
    ) = preview_inputs;
    let binary = find_watane()?;
    fs::create_dir_all(folder).map_err(Problem::internal)?;
    let stderr = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
        .map_err(Problem::internal)?;
    let failure = |detail: String| {
        Problem::new(
            Code::EnvPreviewStart,
            format!("the preview did not start: {detail}{}", log_tail(log)),
        )
        .fix(format!("Read {}", log.display()))
    };
    let mut command = Command::new(binary);
    command.args(spawn_args(home, fake_claude, answers));
    if let Some(file) = followed_keys_fixture {
        command.arg("--followed-keys").arg(file);
    }
    if let Some(file) = followed_read_fixture {
        command.arg("--followed-read").arg(file);
    }
    if let Some(file) = env_fixture {
        command.arg("--env-fixture").arg(file);
    }
    if let Some(file) = caller_scope_fixture {
        command.arg("--caller-scope-fixture").arg(file);
    }
    let openai = setting.and_then(|(openai, refusal)| refusal.is_none().then_some(openai));
    let _snapshot = match openai {
        Some(openai) => openai.configure(&mut command, folder)?,
        None => None,
    };
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(stderr)
        .process_group(0)
        .spawn()
        .map_err(|e| failure(e.to_string()))?;
    let stdout = child.stdout.take().expect("piped stdout");
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let result = BufReader::new(stdout).read_line(&mut line).map(|_| line);
        let _ = tx.send(result);
    });
    let ready = rx
        .recv_timeout(Duration::from_secs(30))
        .map_err(|err| err.to_string())
        .and_then(|result| result.map_err(|err| err.to_string()))
        .map_err(|detail| StartFailure::from(failure(detail)))
        .and_then(|line| {
            if let Ok(reported) = serde_json::from_str::<HostStartError>(&line)
                && reported.watane == 1
            {
                let problem = Problem::new(
                    if reported.error.message.starts_with("followed keys fixture") {
                        Code::PreviewFollowedKeysFixture
                    } else {
                        Code::EnvPreviewStart
                    },
                    format!("the preview did not start: {}", reported.error.message),
                )
                .fix(format!("Read {}", log.display()));
                if let Some(openai) = openai
                    && (reported.error.code == "usage"
                        || reported.error.message.starts_with("scripted OpenAI:"))
                {
                    return Err(StartFailure {
                        problem: openai.start_failure(problem),
                        refusal: Some(if reported.error.code == "usage" {
                            Refusal::Usage
                        } else {
                            Refusal::Scripted
                        }),
                    });
                }
                return Err(problem.into());
            }
            serde_json::from_str::<Ready>(&line).map_err(|_| failure(not_ready(&line)).into())
        });
    let ready = match ready {
        Ok(r) if r.watane == 1 && r.mode == "preview" && r.home == home && r.port != 0 => r,
        invalid => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(invalid
                .err()
                .unwrap_or_else(|| failure("invalid ready line".into()).into()));
        }
    };
    if let Err(error) = OpenAi::remember(setting, folder, ready.port, cause)
        .and_then(|()| save_ready(folder, &ready))
    {
        let _ = stop_home(home);
        let _ = child.kill();
        let _ = child.wait();
        return Err(error.into());
    }
    // Reap this child if dev remains alive long enough; the host itself outlives dev.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(ready)
}
fn save_ready(folder: &Path, ready: &Ready) -> Result<(), Problem> {
    let path = folder.join("ready.json");
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&path)
        .map_err(Problem::internal)?;
    file.set_permissions(fs::Permissions::from_mode(0o600))
        .map_err(Problem::internal)?;
    file.write_all(&serde_json::to_vec(&ready).map_err(Problem::internal)?)
        .map_err(Problem::internal)?;
    Ok(())
}
fn running_preview(folder: &Path) -> Result<(Option<Client>, Option<Ready>), Problem> {
    let home = folder.join("home");
    let running = Client::for_home(&home)?;
    let cached = fs::read(folder.join("ready.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<Ready>(&b).ok())
        .filter(|r| {
            running.is_some()
                && r.watane == 1
                && r.mode == "preview"
                && r.home == home
                && RunInfo::read(&home)
                    .ok()
                    .flatten()
                    .is_some_and(|run| run.port == r.port)
        });
    Ok((running, cached))
}

pub(crate) fn previous_warning(dir: &Path, env: &Env, args: &str) -> Option<Problem> {
    preview_folders(dir, env).ok()?.iter().find_map(|folder| {
        let (_, ready) = running_preview(folder).ok()?;
        let ready = ready?;
        Some(
            Problem::new(
                Code::PreviewPrevious,
                format!(
                    "the preview at {} still serves the previous build",
                    previous_url(&ready)
                ),
            )
            .fix(format!(
                "Fix the errors, then run: watane-dev serve --json{args}"
            )),
        )
    })
}

pub(crate) fn serve_with_script(
    dir: &Path,
    env: &Env,
    rerun: &str,
    script: Option<ScriptInput>,
    answers: [Option<String>; 5],
    warnings: &mut Vec<Problem>,
) -> Result<Value, Vec<Problem>> {
    serve_with_fixture(dir, env, rerun, script, None, answers, warnings)
}

pub(crate) fn serve_with_fixture(
    dir: &Path,
    env: &Env,
    rerun: &str,
    script: Option<ScriptInput>,
    fixture: Option<PathBuf>,
    answers: [Option<String>; 5],
    warnings: &mut Vec<Problem>,
) -> Result<Value, Vec<Problem>> {
    serve_with_fixtures(
        dir,
        env,
        rerun,
        script,
        (fixture, None, None),
        answers,
        warnings,
    )
}

pub(crate) fn serve_with_fixtures(
    dir: &Path,
    env: &Env,
    rerun: &str,
    script: Option<ScriptInput>,
    fixtures: (Option<PathBuf>, Option<PathBuf>, Option<PathBuf>),
    answers: [Option<String>; 5],
    warnings: &mut Vec<Problem>,
) -> Result<Value, Vec<Problem>> {
    let (keys, read, env_fixture) = fixtures;
    serve_with_caller_fixture(
        dir,
        env,
        rerun,
        script,
        (keys, read, env_fixture, None),
        answers,
        warnings,
    )
}

pub(crate) fn serve_with_caller_fixture(
    dir: &Path,
    env: &Env,
    rerun: &str,
    script: Option<ScriptInput>,
    fixtures: (
        Option<PathBuf>,
        Option<PathBuf>,
        Option<PathBuf>,
        Option<PathBuf>,
    ),
    answers: [Option<String>; 5],
    warnings: &mut Vec<Problem>,
) -> Result<Value, Vec<Problem>> {
    let (fixture, read_fixture, env_fixture, caller_scope_fixture) = fixtures;
    let caller_scope_fixture = caller_scope_fixture
        .map(|file| -> Result<(PathBuf, String, Vec<u8>), Problem> {
            let problem = |reason: String| {
                Problem::new(
                    Code::PreviewCallerScopeFixture,
                    format!("{}: {reason}", file.display()),
                )
                .fix(format!(
                    "Correct the caller-scope fixture, then run: {rerun}"
                ))
            };
            let path = file.canonicalize().map_err(|e| problem(e.to_string()))?;
            let bytes = fs::read(&path).map_err(|e| problem(e.to_string()))?;
            watane_host::validate_caller_scope_fixture(&bytes)
                .map_err(|e| problem(e.to_string()))?;
            Ok((path, blake3::hash(&bytes).to_hex().to_string(), bytes))
        })
        .transpose()
        .map_err(|e| vec![e])?;
    let caller_scope_bytes = caller_scope_fixture
        .as_ref()
        .map(|(_, _, bytes)| bytes.clone());
    let caller_scope_fixture = caller_scope_fixture.map(|(path, hash, _)| (path, hash));
    let env_fixture = env_fixture.map(|file| -> Result<(PathBuf, String, Vec<u8>), Problem> {
        let problem = |reason: String| Problem::new(Code::PreviewEnvFixture, format!("{}: {reason}", file.display()))
            .fix(format!("Create or correct the environment fixture as a JSON object of valid names to string values without duplicates, then run: {rerun}"));
        let path = file.canonicalize().map_err(|e| problem(e.to_string()))?;
        let bytes = fs::read(&path).map_err(|e| problem(e.to_string()))?;
        let mut decoder = serde_json::Deserializer::from_slice(&bytes);
        let _: watane_host::EnvFixture = serde::Deserialize::deserialize(&mut decoder).map_err(|e| problem(e.to_string()))?;
        decoder.end().map_err(|e| problem(e.to_string()))?;
        Ok((path, blake3::hash(&bytes).to_hex().to_string(), bytes))
    }).transpose().map_err(|e| vec![e])?;
    let env_fixture_bytes = env_fixture.as_ref().map(|(_, _, bytes)| bytes.clone());
    let env_fixture = env_fixture.map(|(path, hash, _)| (path, hash));
    let read_fixture = read_fixture
        .map(|file| -> Result<(PathBuf, String), Problem> {
            let problem = |reason: String| {
                Problem::new(
                    Code::PreviewFollowedReadFixture,
                    format!("{}: {reason}", file.display()),
                )
                .fix(format!(
                    "Correct the followed-read fixture, then run: {rerun}"
                ))
            };
            let path = file.canonicalize().map_err(|e| problem(e.to_string()))?;
            let bytes = fs::read(&path).map_err(|e| problem(e.to_string()))?;
            let rows: Vec<serde_json::Value> =
                serde_json::from_slice(&bytes).map_err(|e| problem(e.to_string()))?;
            let mut seen = std::collections::BTreeSet::new();
            for row in rows {
                let key = row
                    .get("key")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| problem("fixture row has no key".into()))?;
                if !seen.insert(key.to_string()) {
                    return Err(problem(format!("fixture has duplicate key {key:?}")));
                }
                for field in ["base", "explicit_followed", "compromised", "files"] {
                    if row.get(field).is_none() {
                        return Err(problem(format!("fixture row is missing {field}")));
                    }
                }
            }
            Ok((path, blake3::hash(&bytes).to_hex().to_string()))
        })
        .transpose()
        .map_err(|e| vec![e])?;
    let fixture = fixture
        .map(|file| -> Result<(PathBuf, String), Problem> {
            let fix = || format!(
                "Correct {}: a JSON array of {{key, location?, compromised}} with unique non-empty keys, then run: {rerun}",
                file.display()
            );
            let problem = |reason: String| Problem::new(
                Code::PreviewFollowedKeysFixture,
                format!("{}: {reason}", file.display()),
            ).fix(fix());
            let path = file.canonicalize().map_err(|e| {
                problem(e.to_string())
            })?;
            let bytes = fs::read(&path).map_err(|e| {
                problem(e.to_string())
            })?;
            let keys: Vec<watane_host::FollowedKey> =
                serde_json::from_slice(&bytes).map_err(|e| {
                    problem(e.to_string())
                })?;
            let mut seen = std::collections::BTreeSet::new();
            for key in &keys {
                if key.key.is_empty() {
                    return Err(problem("fixture has an empty key".into()));
                }
                if !seen.insert(&key.key) {
                    return Err(problem(format!("fixture has duplicate key {:?}", key.key)));
                }
            }
            Ok((path, blake3::hash(&bytes).to_hex().to_string()))
        })
        .transpose()
        .map_err(|e| vec![e])?;
    let (m, _) = check::check(dir)?;
    let folders = deps::local_order(dir).map_err(|e| vec![e])?;

    let work = || -> Result<Value, Problem> {
        let folder = folder(dir, env, m.slug().as_str());
        let home = folder.join("home");
        let log = folder.join("watane.log");
        let openai = OpenAi::select(dir, &m, &folders, script, warnings)?;
        let (running, cached) = running_preview(&folder)?;
        let cached = cached.filter(|ready| {
            answers_match(&folder, &answers)
                && match fs::read(folder.join("followed-read-fixture.json")) {
                    Ok(bytes) => {
                        serde_json::from_slice::<Option<(PathBuf, String)>>(&bytes).ok()
                            == Some(read_fixture.clone())
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                        read_fixture.is_none()
                    }
                    Err(_) => false,
                }
                && match fs::read(folder.join("followed-keys-fixture.json")) {
                    Ok(bytes) => {
                        serde_json::from_slice::<Option<(PathBuf, String)>>(&bytes).ok()
                            == Some(fixture.clone())
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => fixture.is_none(),
                    Err(_) => false,
                }
                && match fs::read(folder.join("env-fixture.json")) {
                    Ok(bytes) => {
                        serde_json::from_slice::<Option<(PathBuf, String)>>(&bytes).ok()
                            == Some(env_fixture.clone())
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                        env_fixture.is_none()
                    }
                    Err(_) => false,
                }
                && match fs::read(folder.join("caller-scope-fixture.json")) {
                    Ok(bytes) => {
                        serde_json::from_slice::<Option<(PathBuf, String)>>(&bytes).ok()
                            == Some(caller_scope_fixture.clone())
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                        caller_scope_fixture.is_none()
                    }
                    Err(_) => false,
                }
                && {
                    if let Some(reason) = openai
                        .as_ref()
                        .and_then(|setting| setting.fallback(&folder, ready.port))
                    {
                        warnings.push(reason.warning_with(OpenAi::cause(&folder).as_deref()));
                        true
                    } else {
                        OpenAi::matches(openai.as_ref(), &folder, ready.port)
                    }
                }
        });
        let fake_claude = match find_fake_claude() {
            Ok(program) => Some(link_fake_claude(&folder, &program)?),
            Err(_) => None,
        };
        let reuse = cached.is_some();
        let mut ready = if let Some(ready) = cached {
            ready
        } else {
            // A failed restart must not leave answers that make a later run reuse
            // a preview with the wrong consent defaults.
            for name in [
                "profile-answers.json",
                "followed-keys-fixture.json",
                "followed-read-fixture.json",
                "env-fixture.json",
                "caller-scope-fixture.json",
            ] {
                match fs::remove_file(folder.join(name)) {
                    Ok(()) => (),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                    Err(e) => return Err(Problem::internal(e)),
                }
            }
            if running.is_some() {
                stop_home(&home)?;
            }
            // Pass the exact validated bytes to the host, even if the maker edits the source file now.
            let env_snapshot =
                if let (Some((_, hash)), Some(bytes)) = (&env_fixture, &env_fixture_bytes) {
                    fs::create_dir_all(&folder).map_err(Problem::internal)?;
                    Some(env_snapshot(&folder, hash, bytes)?)
                } else {
                    None
                };
            let caller_scope_snapshot = if let (Some((_, hash)), Some(bytes)) =
                (&caller_scope_fixture, &caller_scope_bytes)
            {
                fs::create_dir_all(&folder).map_err(Problem::internal)?;
                Some(snapshot_named(
                    &folder,
                    caller_scope_snapshot_path(&folder, hash),
                    bytes,
                )?)
            } else {
                None
            };
            let ready = match start(
                &home,
                &folder,
                &log,
                (
                    fake_claude.as_deref(),
                    fixture.as_ref().map(|(path, _)| path.as_path()),
                    read_fixture.as_ref().map(|(path, _)| path.as_path()),
                    env_snapshot.as_deref(),
                    caller_scope_snapshot.as_deref(),
                ),
                &answers,
                openai.as_ref().map(|setting| (setting, None)),
                None,
            ) {
                Ok(ready) => ready,
                Err(error) => {
                    let Some((reason, setting)) = error
                        .refusal
                        .zip(openai.as_ref().filter(|setting| setting.automatic()))
                    else {
                        return Err(error.problem);
                    };
                    let cause = error.problem.message.clone();
                    warnings.push(match reason {
                        Refusal::Usage => reason.warning(),
                        Refusal::Scripted => unavailable_warning(error.problem),
                    });
                    start(
                        &home,
                        &folder,
                        &log,
                        (
                            fake_claude.as_deref(),
                            fixture.as_ref().map(|(path, _)| path.as_path()),
                            read_fixture.as_ref().map(|(path, _)| path.as_path()),
                            env_snapshot.as_deref(),
                            caller_scope_snapshot.as_deref(),
                        ),
                        &answers,
                        Some((setting, Some(reason))),
                        Some(&cause),
                    )
                    .map_err(|error| error.problem)?
                }
            };
            fs::write(
                folder.join("profile-answers.json"),
                serde_json::to_vec(&answers).map_err(Problem::internal)?,
            )
            .map_err(Problem::internal)?;
            fs::write(
                folder.join("followed-keys-fixture.json"),
                serde_json::to_vec(&fixture).map_err(Problem::internal)?,
            )
            .map_err(Problem::internal)?;
            fs::write(
                folder.join("followed-read-fixture.json"),
                serde_json::to_vec(&read_fixture).map_err(Problem::internal)?,
            )
            .map_err(Problem::internal)?;
            fs::write(
                folder.join("env-fixture.json"),
                serde_json::to_vec(&env_fixture).map_err(Problem::internal)?,
            )
            .map_err(Problem::internal)?;
            fs::write(
                folder.join("caller-scope-fixture.json"),
                serde_json::to_vec(&caller_scope_fixture).map_err(Problem::internal)?,
            )
            .map_err(Problem::internal)?;
            ready
        };
        let client = Client::for_home(&home)?
            .ok_or_else(|| {
                Problem::new(
                    Code::EnvPreviewStart,
                    "the preview stopped before installation",
                )
                .fix(format!("Read {}", log.display()))
            })?
            .with_rerun(rerun);
        let installed = client.install(&folders)?;
        if let Some(origin) = ready.judge_origin.as_deref()
            && let Some(host) = origin.strip_prefix("https://")
            && !installed.iter().flat_map(|m| &m.grants).any(|state| {
                state.granted && matches!(&state.grant, Grant::Http { host: granted } if granted.as_str() == host)
            })
        {
            warnings.push(
                Problem::new(
                    Code::PreviewJudgeGrantMissing,
                    format!("the preview judge is at {origin}, but no served mod has an HTTP grant for {host}"),
                )
                .fix(format!(
                    "In the mod that calls the judge, add {host} to [http].hosts in mod.toml and import watane:host/accounts@0.2.0 in wit/world.wit, then run: {rerun}"
                )),
            );
        }
        ready.mods = installed
            .iter()
            .map(|m| watane_host::ReadyMod {
                local: m.local.clone(),
                page: m.page.clone(),
            })
            .collect();
        save_ready(&folder, &ready)?;
        remove_old_env_snapshots(
            &folder,
            env_fixture
                .as_ref()
                .map(|(_, hash)| snapshot_path(&folder, hash))
                .as_deref(),
        )?;
        for entry in fs::read_dir(&folder).map_err(Problem::internal)? {
            let entry = entry.map_err(Problem::internal)?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let keep = caller_scope_fixture
                .as_ref()
                .map(|(_, hash)| caller_scope_snapshot_path(&folder, hash));
            if name.starts_with("caller-scope-snapshot-")
                && name.ends_with(".json")
                && keep.as_deref() != Some(entry.path().as_path())
                && !entry.file_type().map_err(Problem::internal)?.is_dir()
            {
                fs::remove_file(entry.path()).map_err(Problem::internal)?;
            }
        }
        let pages = installed
            .into_iter()
            .map(|m| json!({"slug":m.slug,"local":m.local,"url":m.page}))
            .collect::<Vec<_>>();
        // Construct loopback URLs from the host's port, never follow URLs supplied by files.
        let mut result = json!({"home":home,"api":api_url(&ready),"reused":reuse,"pages":pages,"mcp":mcp(&ready),"log":log,"followed_keys_fixture":fixture.as_ref().map(|(path, _)| path),"followed_read_fixture":read_fixture.as_ref().map(|(path, _)| path),"env_fixture":env_fixture.as_ref().map(|(path, _)| path),"caller_scope_fixture":caller_scope_fixture.as_ref().map(|(path, _)| path)});
        if let Some(origin) = ready.judge_origin {
            result["judge_origin"] = json!(origin);
        }
        Ok(result)
    };
    work().map_err(|e| vec![e])
}
fn api_url(ready: &Ready) -> String {
    format!("http://localhost:{}/api/", ready.port)
}
fn previous_url(ready: &Ready) -> String {
    ready.mods.last().filter(|m| m.page.is_some()).map_or_else(
        || api_url(ready),
        |m| format!("http://{}.localhost:{}/", m.local, ready.port),
    )
}
fn mcp(ready: &Ready) -> Value {
    ready.token.as_ref().map_or(Value::Null, |token| {
        json!({"url":format!("http://localhost:{}/mcp/preview", ready.port),"toolset":"preview","token":token})
    })
}
fn stoppable_pid(pid: u32) -> bool {
    pid > 1 && pid <= i32::MAX as u32 && pid != std::process::id()
}
fn stop_home(home: &Path) -> Result<bool, Problem> {
    if Client::for_home(home)?.is_none() {
        return Ok(false);
    }
    let Some(run) = RunInfo::read(home).ok().flatten() else {
        return Ok(false);
    };
    if !stoppable_pid(run.pid) {
        return Err(Problem::internal(format!(
            "refusing to stop pid {} as a preview",
            run.pid
        )));
    }
    let status = Command::new("/bin/kill")
        .arg("-TERM")
        .arg(run.pid.to_string())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(Problem::internal)?;
    if !status.success() {
        return Err(Problem::internal("could not stop the preview"));
    }
    let deadline = Instant::now() + Duration::from_secs(10);
    while home.join("run.json").exists() {
        // An exited child may remain a zombie until its parent reaps it, so
        // kill -0 alone cannot tell us whether the preview has stopped.
        if Client::for_home(home)?.is_none() {
            break;
        }
        let alive = Command::new("/bin/kill")
            .arg("-0")
            .arg(run.pid.to_string())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(Problem::internal)?;
        if !alive.success() {
            break;
        }
        wait_for_shutdown(deadline)?;
    }
    // The server removes its marker before the host drops the home lock.
    while !home_unlocked(home)? {
        wait_for_shutdown(deadline)?;
    }
    Ok(true)
}

fn wait_for_shutdown(deadline: Instant) -> Result<(), Problem> {
    let now = Instant::now();
    if now >= deadline {
        return Err(
            Problem::new(Code::EnvPreviewStart, "preview did not stop in 10 seconds")
                .fix("Read the preview watane.log and stop the host before trying again"),
        );
    }
    std::thread::sleep((deadline - now).min(Duration::from_millis(100)));
    Ok(())
}

fn home_unlocked(home: &Path) -> Result<bool, Problem> {
    let lock = match fs::File::open(home.join("lock")) {
        Ok(lock) => lock,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(true),
        Err(err) => return Err(Problem::internal(err)),
    };
    match lock.try_lock() {
        Ok(()) => Ok(true),
        Err(fs::TryLockError::WouldBlock) => Ok(false),
        Err(err) => Err(Problem::internal(err)),
    }
}
fn preview_folders(dir: &Path, env: &Env) -> Result<Vec<PathBuf>, Problem> {
    let hash = blake3::hash(dir.as_os_str().as_encoded_bytes()).to_hex();
    let suffix = format!("-{}", &hash[..8]);
    let entries = match fs::read_dir(env.cache.join("previews")) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(vec![]);
        }
        Err(e) => return Err(Problem::internal(e)),
    };
    let mut folders = Vec::new();
    for entry in entries {
        let entry = entry.map_err(Problem::internal)?;
        if entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.ends_with(&suffix))
            && entry.file_type().map_err(Problem::internal)?.is_dir()
        {
            folders.push(entry.path());
        }
    }
    folders.sort();
    Ok(folders)
}

pub fn stop(dir: &Path, env: &Env) -> Result<Value, Vec<Problem>> {
    let work = || -> Result<Value, Problem> {
        // A deleted mod folder keeps its absolute path, so its preview can still stop.
        let dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
        let folders = preview_folders(&dir, env)?;
        let mut home = None;
        let mut stopped = false;
        for folder in folders {
            let preview_home = folder.join("home");
            stopped |= stop_home(&preview_home)?;
            home.get_or_insert(preview_home);
            fs::remove_dir_all(&folder).map_err(Problem::internal)?;
        }
        Ok(json!({"stopped":stopped,"home":home}))
    };
    work().map_err(|e| vec![e])
}

#[cfg(test)]
mod tests {
    #[test]
    fn damaged_env_snapshot_is_repaired_privately_and_old_copies_are_removed() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path();
        let bytes = br#"{"WATANE_VAULT_A":"fixture"}"#;
        let hash = blake3::hash(bytes).to_hex();
        let path = super::snapshot_path(folder, hash.as_str());

        std::fs::write(&path, &bytes[..5]).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        let saved = super::env_snapshot(folder, hash.as_str(), bytes).unwrap();
        assert_eq!(saved, path);
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let kept_inode = std::fs::metadata(&path).unwrap().ino();
        super::env_snapshot(folder, hash.as_str(), bytes).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().ino(), kept_inode);

        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
        super::env_snapshot(folder, hash.as_str(), bytes).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );

        let outside = folder.join("outside");
        std::fs::write(&outside, b"maker bytes").unwrap();
        std::fs::remove_file(&path).unwrap();
        symlink(&outside, &path).unwrap();
        super::env_snapshot(folder, hash.as_str(), bytes).unwrap();
        assert_eq!(std::fs::read(&outside).unwrap(), b"maker bytes");
        assert!(
            std::fs::symlink_metadata(&path)
                .unwrap()
                .file_type()
                .is_file()
        );

        let old = folder.join("env-snapshot-old.json");
        std::fs::write(&old, b"old secret").unwrap();
        let stray = folder.join(".env-snapshot-1-42");
        std::fs::write(&stray, b"partial secret").unwrap();
        super::remove_old_env_snapshots(folder, Some(&path)).unwrap();
        assert!(!old.exists());
        assert!(!stray.exists());
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
    }

    #[test]
    fn snapshot_destination_directory_names_path_and_cleans_temp() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path();
        let hash = "directory";
        let path = super::snapshot_path(folder, hash);
        std::fs::create_dir(&path).unwrap();
        let error = super::env_snapshot(folder, hash, b"fixture").unwrap_err();
        assert!(error.message.contains(path.to_str().unwrap()), "{error:?}");
        assert!(std::fs::read_dir(folder).unwrap().all(|entry| {
            !entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".env-snapshot-")
        }));
    }

    #[test]
    fn followed_read_fixture_refuses_invalid_input_before_serve() {
        let temp = tempfile::tempdir().unwrap();
        let env = super::Env {
            cache: temp.path().join("cache"),
            unit_seconds: 30,
        };
        let file = temp.path().join("read.json");
        for body in [
            None,
            Some("not json"),
            Some(
                r#"[{"key":"a","base":"https://example.org/","explicit_followed":true,"compromised":false,"files":{}},{"key":"a","base":"https://example.org/","explicit_followed":true,"compromised":false,"files":{}}]"#,
            ),
        ] {
            let _ = std::fs::remove_file(&file);
            if let Some(body) = body {
                std::fs::write(&file, body).unwrap();
            }
            let error = super::serve_with_fixtures(
                temp.path(),
                &env,
                "rerun",
                None,
                (None, Some(file.clone()), None),
                [None, None, None, None, None],
                &mut Vec::new(),
            )
            .unwrap_err();
            assert_eq!(error[0].code.as_str(), "preview.followed_read_fixture");
            assert_eq!(error[0].code.class(), crate::outcome::Class::Usage);
            assert!(error[0].fix.is_some());
            if body.is_some_and(|body| body.contains("\"a\"")) {
                assert!(error[0].message.contains("duplicate key"));
            }
        }
    }
    #[test]
    fn env_fixture_refuses_invalid_input_before_serve() {
        let temp = tempfile::tempdir().unwrap();
        let env = super::Env {
            cache: temp.path().join("cache"),
            unit_seconds: 30,
        };
        let file = temp.path().join("env.json");
        for body in [
            None,
            Some("[]"),
            Some(r#"{"lower":"x"}"#),
            Some(r#"{"WATANE_VAULT_A":"a","WATANE_VAULT_A":"b"}"#),
        ] {
            let _ = std::fs::remove_file(&file);
            if let Some(body) = body {
                std::fs::write(&file, body).unwrap();
            }
            let error = super::serve_with_fixtures(
                temp.path(),
                &env,
                "rerun",
                None,
                (None, None, Some(file.clone())),
                [None, None, None, None, None],
                &mut Vec::new(),
            )
            .unwrap_err();
            assert_eq!(error[0].code.as_str(), "preview.env_fixture");
            assert_eq!(error[0].code.class(), crate::outcome::Class::Usage);
            assert!(error[0].fix.as_deref().unwrap().contains("rerun"));
        }
        std::fs::write(&file, r#"{"WATANE_VAULT_A":"a","WATANE_VAULT_B":"b"}"#).unwrap();
        let error = super::serve_with_fixtures(
            temp.path(),
            &env,
            "rerun",
            None,
            (None, None, Some(file.clone())),
            [None, None, None, None, None],
            &mut Vec::new(),
        )
        .unwrap_err();
        assert_ne!(error[0].code.as_str(), "preview.env_fixture", "{error:?}");
    }

    #[test]
    fn caller_scope_fixture_refuses_invalid_input_before_serve() {
        let temp = tempfile::tempdir().unwrap();
        let env = super::Env {
            cache: temp.path().join("cache"),
            unit_seconds: 30,
        };
        let file = temp.path().join("caller-scope.json");
        for body in [
            None,
            Some("[]"),
            Some(r#"{"shelf":{"caller":"bad/name"}}"#),
            Some(r#"{"shelf":{"caller":"recs"},"shelf":{"caller":"other"}}"#),
        ] {
            let _ = std::fs::remove_file(&file);
            if let Some(body) = body {
                std::fs::write(&file, body).unwrap();
            }
            let error = super::serve_with_caller_fixture(
                temp.path(),
                &env,
                "rerun",
                None,
                (None, None, None, Some(file.clone())),
                [None, None, None, None, None],
                &mut Vec::new(),
            )
            .unwrap_err();
            assert_eq!(error[0].code.as_str(), "preview.caller_scope_fixture");
            assert_eq!(error[0].code.class(), crate::outcome::Class::Usage);
            assert!(error[0].fix.as_deref().unwrap().contains("rerun"));
        }
    }
    #[test]
    fn stoppable_pid_has_a_literal_boundary() {
        for pid in [0, 1, i32::MAX as u32 + 1, u32::MAX, std::process::id()] {
            assert!(!super::stoppable_pid(pid), "{pid}");
        }
        for pid in [2, i32::MAX as u32] {
            assert!(super::stoppable_pid(pid), "{pid}");
        }
    }
    #[test]
    fn regress_s319_bad_fixture_error_has_a_fix() {
        let temp = tempfile::tempdir().unwrap();
        let env = super::Env {
            cache: temp.path().join("cache"),
            unit_seconds: 30,
        };
        for body in [
            None,
            Some("not json"),
            Some(r#"[{"key":"a","compromised":false},{"key":"a","compromised":true}]"#),
        ] {
            let file = temp.path().join("keys.json");
            let _ = std::fs::remove_file(&file);
            if let Some(body) = body {
                std::fs::write(&file, body).unwrap();
            }
            let error = super::serve_with_fixture(
                temp.path(),
                &env,
                "rerun",
                None,
                Some(file.clone()),
                [None, None, None, None, None],
                &mut Vec::new(),
            )
            .unwrap_err();
            assert_eq!(error[0].code.as_str(), "preview.followed_keys_fixture");
            assert_eq!(error[0].code.class(), crate::outcome::Class::Usage);
            assert!(
                error[0].fix.is_some(),
                "{body:?}: no fix in {:?}",
                error[0].message
            );
            assert!(
                error[0].message.contains(file.to_str().unwrap()),
                "{body:?}: message does not name the file"
            );
            let fix = error[0].fix.as_deref().unwrap();
            assert!(fix.starts_with(&format!("Correct {}:", file.display())));
            assert!(fix.ends_with("then run: rerun"));
            if body.is_some_and(|body| body.contains("\"a\"")) {
                assert!(error[0].message.contains("duplicate key \"a\""));
            }
        }
        let file = temp.path().join("keys.json");
        std::fs::write(
            &file,
            r#"[{"key":"a","compromised":false},{"key":"b","compromised":true}]"#,
        )
        .unwrap();
        let error = super::serve_with_fixture(
            temp.path(),
            &env,
            "rerun",
            None,
            Some(file),
            [None, None, None, None, None],
            &mut Vec::new(),
        )
        .unwrap_err();
        assert_ne!(error[0].code.as_str(), "preview.followed_keys_fixture");
    }
    #[test]
    fn followed_keys_fixture_refuses_invalid_input_before_serve() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("keys.json");
        let env = super::Env {
            cache: temp.path().join("cache"),
            unit_seconds: 30,
        };
        let error = super::serve_with_fixture(
            temp.path(),
            &env,
            "rerun",
            None,
            Some(file.clone()),
            [None, None, None, None, None],
            &mut Vec::new(),
        )
        .unwrap_err();
        assert_eq!(error[0].code.as_str(), "preview.followed_keys_fixture");
        std::fs::write(&file, r#"[{"key":"a","location":null,"compromised":false},{"key":"a","location":null,"compromised":false}]"#).unwrap();
        let error = super::serve_with_fixture(
            temp.path(),
            &env,
            "rerun",
            None,
            Some(file),
            [None, None, None, None, None],
            &mut Vec::new(),
        )
        .unwrap_err();
        assert_eq!(error[0].code.as_str(), "preview.followed_keys_fixture");
    }
    use super::*;
    #[test]
    fn s198_empty_preview_log_adds_no_tail_dev_f_29() {
        // DEV-F-29 (part): checks that the tail taken from the preview log is its last twenty
        // lines, and nothing from an empty log; not that a failed start adds it to its message.
        let folder = tempfile::tempdir().unwrap();
        let log = folder.path().join("watane.log");
        fs::write(&log, "").unwrap();
        assert_eq!(log_tail(&log), "");
        fs::write(&log, "host failed\n").unwrap();
        assert_eq!(log_tail(&log), "\nhost failed");
        let lines: Vec<String> = (1..=25).map(|n| format!("line {n}")).collect();
        fs::write(&log, lines.join("\n")).unwrap();
        assert_eq!(log_tail(&log), format!("\n{}", lines[5..].join("\n")));
    }
    #[test]
    fn regress_s172_reuse_needs_the_exact_recorded_answers() {
        let folder = tempfile::tempdir().unwrap();
        let none = [None, None, None, None, None];
        let allow = [Some("allow".to_owned()), None, None, None, None];
        let deny = [Some("deny".to_owned()), None, None, None, None];
        let other_kind = [None, Some("allow".to_owned()), None, None, None];
        assert!(!answers_match(folder.path(), &none));
        fs::write(folder.path().join("profile-answers.json"), "broken").unwrap();
        assert!(!answers_match(folder.path(), &none));
        fs::write(
            folder.path().join("profile-answers.json"),
            "[\"allow\",null,null,null,null]",
        )
        .unwrap();
        assert!(answers_match(folder.path(), &allow));
        for different in [&none, &deny, &other_kind] {
            assert!(!answers_match(folder.path(), different));
        }
    }

    #[test]
    fn s181_66_ready_parse_error_says_what_was_printed_and_what_was_expected() {
        let line = r#"{"watane":1,"home":"/h"}"#;
        serde_json::from_str::<Ready>(line).unwrap_err();
        let message = not_ready(&format!("{line}\n"));
        assert_eq!(
            message,
            r#"the preview host printed "{\"watane\":1,\"home\":\"/h\"}" where its one-line JSON ready message was expected (with watane, mode, home and port)"#
        );
        assert!(!message.contains("missing field"));
        assert!(not_ready("").contains(r#"printed "" where"#));
    }

    #[test]
    fn s141_missing_http_import_keeps_the_explicit_script_in_the_rerun() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let dir = root.join("client");
        crate::template::new_mod(&dir, "client").unwrap();
        let mut manifest = fs::OpenOptions::new()
            .append(true)
            .open(dir.join("mod.toml"))
            .unwrap();
        writeln!(manifest, "\n[http]\nhosts = [\"judge.test\"]").unwrap();
        let script = root.join("judge plays.json");
        fs::write(
            &script,
            br#"{"plays":[{"answers":[["unsafe",0.0],["off_task",0.0]]}]}"#,
        )
        .unwrap();
        let cache = root.join("cache");
        let mut stdout = Vec::new();
        let status = crate::cli::main_with(
            &[
                "watane-dev",
                "serve",
                "--json",
                "--dir",
                "client",
                "--script",
                "judge plays.json",
            ]
            .map(Into::into),
            &[("WATANE_DEV_CACHE", Some(cache.as_os_str()))],
            Some(&root),
            &mut stdout,
        );
        let envelope: Value = serde_json::from_slice(&stdout).unwrap();
        assert_eq!(status, 1, "{envelope}");
        let error = &envelope["errors"][0];
        assert_eq!(error["code"], "mod.invalid");
        assert!(
            error["message"]
                .as_str()
                .unwrap()
                .contains("import an HTTP interface and list http.hosts together")
        );
        let rerun = format!(" --script '{}'", script.display());
        assert!(error["fix"].as_str().unwrap().ends_with(&rerun));
        assert!(envelope["next"].as_str().unwrap().ends_with(&rerun));
    }

    #[test]
    fn s114_restart_waits_for_the_home_lock_without_a_run_marker() {
        let home = tempfile::tempdir().expect("temporary home");
        let lock = fs::File::create(home.path().join("lock")).expect("create lock");
        lock.try_lock().expect("take lock");
        assert!(!home_unlocked(home.path()).expect("check lock while held"));
        drop(lock);
        // A sibling test's fork shares the flock until its child execs, so the release
        // is awaited, not assumed to be immediate.
        let deadline = Instant::now() + Duration::from_secs(2);
        while !home_unlocked(home.path()).expect("check released lock") {
            assert!(Instant::now() < deadline, "lock never released");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn s114_restart_waits_for_stop_home_lock_after_marker_removal() {
        use std::io::Read;
        use std::net::TcpListener;

        let home = tempfile::tempdir().unwrap();
        let path = home.path().canonicalize().unwrap();
        let lock = fs::File::create(path.join("lock")).unwrap();
        lock.try_lock().unwrap();
        let mut child = Command::new("/bin/sleep").arg("10").spawn().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        fs::write(
            path.join("run.json"),
            json!({"watane":1,"mode":"preview","pid":child.id(),"port":port}).to_string(),
        )
        .unwrap();

        let (marker_removed, removed) = mpsc::channel();
        let (stopped, result) = mpsc::channel();
        std::thread::scope(|scope| {
            let path = &path;
            scope.spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut header = Vec::new();
                while !header.ends_with(b"\r\n\r\n") {
                    let mut byte = [0];
                    stream.read_exact(&mut byte).unwrap();
                    header.push(byte[0]);
                }
                assert!(header.starts_with(b"GET /api/status "));
                let body = json!({"watane":1,"mode":"preview","home":path,"port":port}).to_string();
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
                drop(stream);
                child.wait().unwrap();
                fs::remove_file(path.join("run.json")).unwrap();
                marker_removed.send(()).unwrap();
            });
            scope.spawn(move || stopped.send(stop_home(path)).unwrap());

            removed.recv_timeout(Duration::from_secs(12)).unwrap();
            let early = result.recv_timeout(Duration::from_millis(350));
            drop(lock);
            assert!(matches!(early, Err(mpsc::RecvTimeoutError::Timeout)));
            assert!(
                result
                    .recv_timeout(Duration::from_secs(3))
                    .unwrap()
                    .unwrap()
            );
        });
    }

    #[test]
    fn ac6_serve_posts_all_folders_once_in_provider_order_dev_f_25() {
        // DEV-F-25 (part): checks that the mod and its local providers are installed in one
        // request in provider order and that each page address is reported; not the test
        // before it, a started host, or the toolset's address and token.
        use std::io::Read;
        use std::net::TcpListener;
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        for slug in ["a", "b", "c"] {
            let dir = root.join(slug);
            crate::template::new_mod(&dir, slug).unwrap();
        }
        for (consumer, provider) in [("b", "a"), ("c", "b")] {
            let dir = root.join(consumer);
            deps::add_local(&dir, &root.join(provider)).unwrap();
            let world = fs::read_to_string(dir.join("wit/world.wit")).unwrap();
            fs::write(
                dir.join("wit/world.wit"),
                world.replace(
                    &format!("world {consumer} {{"),
                    &format!("world {consumer} {{\n    import mods:{provider}/api@0.1.0;"),
                ),
            )
            .unwrap();
        }
        let dir = root.join("c");
        let env = Env {
            cache: root.join("cache"),
            unit_seconds: 10,
        };
        let hash = blake3::hash(dir.as_os_str().as_encoded_bytes()).to_hex();
        let preview = env.cache.join(format!("previews/c-{}", &hash[..8]));
        let home = preview.join("home");
        fs::create_dir_all(&home).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        fs::write(
            home.join("run.json"),
            json!({"watane":1,"mode":"preview","pid":std::process::id(),"port":port}).to_string(),
        )
        .unwrap();
        fs::write(preview.join("ready.json"), json!({"watane":1,"mode":"preview","home":home,"port":port,"api":"untrusted","mcp":null,"token":null,"mods":[]}).to_string()).unwrap();
        fs::write(
            preview.join("profile-answers.json"),
            "[null,null,null,null,null]",
        )
        .unwrap();
        let expected = json!({"folders":[root.join("a"),root.join("b"),root.join("c")]});
        let server = std::thread::spawn(move || {
            for request in 0..3 {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut header = Vec::new();
                while !header.ends_with(b"\r\n\r\n") {
                    let mut byte = [0];
                    stream.read_exact(&mut byte).unwrap();
                    header.push(byte[0]);
                }
                let header = String::from_utf8(header).unwrap();
                let body = if request < 2 {
                    assert!(header.starts_with("GET /api/status "));
                    json!({"watane":1,"mode":"preview","home":home,"port":port})
                } else {
                    assert!(header.starts_with("POST /api/install "));
                    let length: usize = header
                        .lines()
                        .find_map(|line| {
                            line.to_lowercase()
                                .strip_prefix("content-length:")
                                .map(|n| n.trim().parse().unwrap())
                        })
                        .unwrap();
                    let mut bytes = vec![0; length];
                    stream.read_exact(&mut bytes).unwrap();
                    assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap(), expected);
                    let installed = ["a", "b", "c"].map(|slug| json!({
                        "local":slug, "identity":format!("local/{slug}"), "slug":slug,
                        "name":slug, "summary":"", "version":"0.1.0", "publisher":null,
                        "package":"0000000000000000000000000000000000000000000000000000000000000000",
                        "release":null, "origin":null, "enabled":true, "has_logic":false,
                        "page":format!("http://{slug}.localhost:{port}/"), "grants":[], "links":[], "error":null
                    }));
                    json!({"installed":installed})
                }
                .to_string();
                write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            }
        });
        let result = crate::preview::serve(&dir, &env, "watane-dev serve --json").unwrap();
        assert_eq!(result["reused"], true);
        assert_eq!(
            result["pages"],
            json!(["a", "b", "c"].map(|slug| json!({
                "slug":slug, "local":slug, "url":format!("http://{slug}.localhost:{port}/")
            })))
        );
        let cached: Ready =
            serde_json::from_slice(&fs::read(preview.join("ready.json")).unwrap()).unwrap();
        assert_eq!(previous_url(&cached), format!("http://c.localhost:{port}/"));
        server.join().unwrap();
    }

    #[test]
    fn ac4_mcp_from_literal_ready() {
        let mut ready = Ready {
            watane: 1,
            mode: "preview".into(),
            home: "/tmp/preview".into(),
            port: 52011,
            api: "untrusted".into(),
            mcp: Some("http://elsewhere/".into()),
            token: Some("wt_x".into()),
            mods: vec![],
            judge_origin: None,
        };
        assert_eq!(
            json!({"mcp": mcp(&ready)}),
            json!({"mcp": {
                "url": "http://localhost:52011/mcp/preview", "toolset": "preview", "token": "wt_x"
            }})
        );
        ready.token = None;
        assert_eq!(json!({"mcp": mcp(&ready)}), json!({"mcp": null}));
    }

    #[test]
    fn ac7_previous_url_uses_consumer_and_falls_back_only_without_page() {
        let mut ready: Ready = serde_json::from_value(json!({"watane":1,"mode":"preview","home":"/home","port":1234,"api":"untrusted","mcp":null,"token":null,"mods":[{"local":"provider","page":"untrusted"},{"local":"consumer","page":"untrusted"}]})).unwrap();
        assert_eq!(previous_url(&ready), "http://consumer.localhost:1234/");
        ready.mods.last_mut().unwrap().page = None;
        assert_eq!(previous_url(&ready), "http://localhost:1234/api/");
    }

    #[test]
    fn ac7_previous_warning_requires_answering_preview_and_names_page() {
        use std::io::Read;
        use std::net::TcpListener;
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().join("counter");
        fs::create_dir(&dir).unwrap();
        let env = Env {
            cache: temp.path().join("cache"),
            unit_seconds: 60,
        };
        assert!(previous_warning(&dir, &env, "").is_none());
        let preview = folder(&dir, &env, "counter");
        let home = preview.join("home");
        fs::create_dir_all(&home).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        fs::write(
            home.join("run.json"),
            json!({"watane":1,"mode":"preview","pid":std::process::id(),"port":port}).to_string(),
        )
        .unwrap();
        fs::write(preview.join("ready.json"), json!({"watane":1,"mode":"preview","home":home,"port":port,"api":"untrusted","mcp":null,"token":null,"mods":[{"local":"counter","page":"untrusted"}]}).to_string()).unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(30)))
                .unwrap();
            let mut request = Vec::new();
            while !request.ends_with(b"\r\n\r\n") {
                let mut byte = [0];
                stream.read_exact(&mut byte).unwrap();
                request.push(byte[0]);
            }
            let body = json!({"watane":1,"mode":"preview","home":home,"port":port}).to_string();
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        });
        let warning = previous_warning(&dir, &env, " --dir /m --home /h").unwrap();
        assert_eq!(
            serde_json::to_value(warning).unwrap(),
            json!({
                "code":"preview.previous",
                "message":format!("the preview at http://counter.localhost:{port}/ still serves the previous build"),
                "file":null,"line":null,"column":null,
                "fix":"Fix the errors, then run: watane-dev serve --json --dir /m --home /h"
            })
        );
        server.join().unwrap();
        assert!(previous_warning(&dir, &env, "").is_none());
    }

    #[test]
    fn ac7_link_writes_default_script_once_and_keeps_the_makers_dev_f_52() {
        // DEV-F-52 (part): checks that the preview's fake gets a default script once and keeps
        // a script the maker wrote; not that `serve` passes the fake to the host, nor the
        // warnings.
        let temp = tempfile::tempdir().unwrap();
        let program = temp.path().join("fake-claude-bin");
        fs::write(&program, "x").unwrap();
        let folder = temp.path().join("P");
        let link = link_fake_claude(&folder, &program).unwrap();
        assert_eq!(link, folder.join("claude/fake-claude"));
        assert_eq!(fs::read_link(&link).unwrap(), program);
        let script = folder.join("claude/fake-claude.json");
        assert_eq!(
            fs::read_to_string(&script).unwrap(),
            r#"{"steps":[{"do":"expect-user"},{"do":"delta","text":"This is the fake claude."},{"do":"message","text":"This is the fake claude."},{"do":"result"},{"do":"idle"}]}"#
        );
        fs::write(&script, r#"{"steps":[]}"#).unwrap();
        link_fake_claude(&folder, &program).unwrap();
        assert_eq!(fs::read_to_string(&script).unwrap(), r#"{"steps":[]}"#);
    }

    #[test]
    fn ac7_link_is_replaced_and_copied_where_linking_fails() {
        let temp = tempfile::tempdir().unwrap();
        let (a, b) = (temp.path().join("a"), temp.path().join("b"));
        fs::write(&a, "a").unwrap();
        fs::write(&b, "b").unwrap();
        let folder = temp.path().join("P");
        link_fake_claude(&folder, &a).unwrap();
        let link = link_fake_claude(&folder, &b).unwrap();
        assert_eq!(fs::read_link(&link).unwrap(), b);
        let copy = temp.path().join("copy");
        place(
            &a,
            &copy,
            |_, _| Err(std::io::ErrorKind::Unsupported.into()),
        )
        .unwrap();
        fs::read_link(&copy).unwrap_err();
        assert_eq!(fs::read_to_string(&copy).unwrap(), "a");
    }

    #[test]
    fn ac7_find_fake_claude_reads_the_variable() {
        let temp = tempfile::tempdir().unwrap();
        let program = temp.path().join("fake-claude");
        fs::write(&program, "x").unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let found = crate::env::with_vars(
            &[("WATANE_FAKE_CLAUDE", Some(program.as_os_str()))],
            find_fake_claude,
        );
        assert_eq!(found.unwrap(), program.canonicalize().unwrap());
        let missing = temp.path().join("nope");
        let warning = crate::env::with_vars(
            &[("WATANE_FAKE_CLAUDE", Some(missing.as_os_str()))],
            find_fake_claude,
        )
        .unwrap_err();
        let json = serde_json::to_value(&warning).unwrap();
        assert_eq!(json["code"], "preview.fake_claude_missing");
        assert_eq!(
            json["message"],
            format!(
                "the program fake-claude was not found ({}); a preview cannot start Claude Code",
                missing.display()
            )
        );
        assert_eq!(
            json["fix"],
            "Install watane-dev with its agent layer fakes, or set WATANE_FAKE_CLAUDE to the program"
        );
    }

    #[test]
    // DEV-F-63 (part): both skill answers reach the preview host as independent flags.
    fn ac7_spawn_arguments_with_and_without_the_fake() {
        let home = Path::new("/p/home");
        assert_eq!(
            spawn_args(home, None, &[None, None, None, None, None]),
            ["--preview", "/p/home"]
        );
        assert_eq!(
            spawn_args(
                home,
                Some(Path::new("/p/claude/fake-claude")),
                &[None, None, None, None, None]
            ),
            [
                "--preview",
                "/p/home",
                "--fake-claude",
                "/p/claude/fake-claude"
            ]
        );
        assert_eq!(
            spawn_args(
                home,
                None,
                &[
                    Some("allow".into()),
                    Some("deny".into()),
                    Some("allow".into()),
                    Some("deny".into()),
                    Some("allow".into())
                ]
            ),
            [
                "--preview",
                "/p/home",
                "--fake-profile-manager-answer",
                "allow",
                "--fake-profile-access-answer",
                "deny",
                "--fake-profile-change-answer",
                "allow",
                "--fake-skill-store-answer",
                "deny",
                "--fake-skill-remove-answer",
                "allow"
            ]
        );
    }
}

#[cfg(test)]
mod s190_zombie {
    use super::*;

    #[test]
    fn s190_ac6_a_stopped_host_whose_pid_is_a_zombie_counts_as_stopped() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().to_path_buf();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let mut child = Command::new("sleep").arg("30").spawn().unwrap();
        let run = json!({"watane":1,"pid":child.id(),"port":port,"mode":"preview"});
        fs::write(home.join("run.json"), run.to_string()).unwrap();
        let status = json!({"watane":1,"mode":"preview","home":home,"port":port}).to_string();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap() > 2 {
                line.clear();
            }
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{status}", status.len()).unwrap();
        });
        let started = Instant::now();
        let stopped = stop_home(&home);
        server.join().unwrap();
        assert!(matches!(stopped, Ok(true)), "{stopped:?}");
        assert!(started.elapsed() < Duration::from_secs(5));
        child.wait().unwrap();
    }
}
