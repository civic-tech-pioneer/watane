//! Maker-side request transport. The protected controller independently admits
//! every field: a source checkout cannot grant itself publication authority.
use crate::outcome::{Code, Outcome, Problem};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::Path;
use std::process::{Command, Output};

#[cfg(feature = "fake-host")]
type FakeRunner = Box<dyn FnMut(&str, &[String]) -> std::io::Result<Output>>;
#[cfg(feature = "fake-host")]
thread_local! {
    static RUNNER: std::cell::RefCell<Option<FakeRunner>> = const { std::cell::RefCell::new(None) };
}
#[cfg(feature = "fake-host")]
pub fn with_runner<T>(runner: FakeRunner, f: impl FnOnce() -> T) -> T {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            RUNNER.set(None);
        }
    }
    RUNNER.set(Some(runner));
    let _reset = Reset;
    f()
}
fn output(program: &str, args: &[String], cwd: Option<&Path>) -> std::io::Result<Output> {
    #[cfg(feature = "fake-host")]
    if let Some(answer) =
        RUNNER.with_borrow_mut(|runner| runner.as_mut().map(|runner| runner(program, args)))
    {
        return answer;
    }
    let mut command = Command::new(program);
    command
        .args(args)
        .env("GH_PROMPT_DISABLED", "1")
        .env("GIT_TERMINAL_PROMPT", "0");
    if let Some(cwd) = cwd {
        command.current_dir(cwd);
    }
    command.output()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Target {
    controller_repo: String,
    workflow: String,
    ref_name: String,
}

/// What dev dispatched: the controller's public record must name exactly these
/// (dist TECHNICAL 5.2.1, accepted risk A2.1).
#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
struct Intent {
    source_repo: String,
    source_commit: String,
    mod_path: String,
    version: String,
}
/// The fix of an intent mismatch: the record is final, resuming downloads the same one.
const NOT_THIS_RELEASE: &str =
    "Do not use this release; check the controller run against the request";
impl Intent {
    fn check(&self, record: &Value) -> Result<(), Problem> {
        for (field, want) in [
            ("source_repo", &self.source_repo),
            ("source_commit", &self.source_commit),
            ("mod_path", &self.mod_path),
            ("version", &self.version),
        ] {
            if record[field].as_str() != Some(want) {
                return Err(Problem::new(
                    Code::ReleaseDenied,
                    format!(
                        "the release record names {field} {} but this machine asked for {want}",
                        record[field]
                    ),
                )
                .fix(NOT_THIS_RELEASE));
            }
        }
        Ok(())
    }
    /// `<cache>/release-intents/<request id>.json`: kept so `--resume` compares too.
    fn file(id: &str) -> Result<std::path::PathBuf, Problem> {
        let folder = crate::env::Env::from_process()?
            .cache
            .join("release-intents");
        std::fs::create_dir_all(&folder).map_err(Problem::internal)?;
        Ok(folder.join(format!("{id}.json")))
    }
    fn store(&self, id: &str) -> Result<(), Problem> {
        let bytes = serde_json::to_vec(self).map_err(Problem::internal)?;
        crate::pins::write_atomic(&Self::file(id)?, &bytes)
    }
    fn load(id: &str) -> Result<Option<Self>, Problem> {
        match std::fs::read(Self::file(id)?) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map(Some)
                .map_err(Problem::internal),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(Problem::internal(e)),
        }
    }
}

fn component(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}
fn valid_target(t: &Target) -> bool {
    t.controller_repo
        .split_once('/')
        .is_some_and(|(owner, repo)| component(owner) && component(repo))
        && t.workflow.ends_with(".yml")
        && component(t.workflow.trim_end_matches(".yml"))
        && t.ref_name.split('/').all(component)
}
fn target_error(field: &str, message: impl Into<String>) -> Problem {
    Problem::new(
        Code::ReleaseTarget,
        format!("cannot release mod: invalid {field}: {}", message.into()),
    )
    .fix("Select the configured controller or a valid source revision")
}
fn gh(args: &[&str]) -> Result<String, Problem> {
    let output = output(
        "gh",
        &args.iter().map(|s| (*s).into()).collect::<Vec<_>>(),
        None,
    )
    .map_err(|_| {
        Problem::new(
            Code::EnvGhMissing,
            "the GitHub CLI gh was not found on PATH",
        )
        .fix("Install the GitHub CLI (gh), ask the person to run: gh auth login, then retry")
    })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        if stderr.contains("authentication")
            || stderr.contains("not logged")
            || stderr.contains("HTTP 401")
            || stderr.contains("gh auth login")
            || stderr.contains("Bad credentials")
        {
            return Err(
                Problem::new(Code::EnvGhAuth, format!("gh is not logged in: {stderr}")).fix(
                    "Ask the person to run: gh auth login (dev never logs in for them), then retry",
                ),
            );
        }
        return Err(Problem::new(
            Code::ReleaseDenied,
            format!("release request was refused: {stderr}"),
        )
        .fix("Check the controller authorization and protected source configuration"));
    }
    String::from_utf8(output.stdout).map_err(Problem::internal)
}
fn git(root: &Path, args: &[&str]) -> Result<String, Problem> {
    let mut command_args = vec!["-C".into(), root.to_string_lossy().into_owned()];
    command_args.extend(args.iter().map(|s| (*s).into()));
    let output =
        output("git", &command_args, None).map_err(|e| target_error("source", e.to_string()))?;
    if !output.status.success() {
        return Err(target_error(
            "source",
            String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}
fn origin_repo(remote: &str) -> Option<String> {
    let tail = remote
        .strip_prefix("https://github.com/")
        .or_else(|| remote.strip_prefix("git@github.com:"))?;
    let repo = tail.strip_suffix(".git").unwrap_or(tail);
    repo.split_once('/')
        .filter(|(o, r)| component(o) && component(r))
        .map(|_| repo.to_owned())
}
fn world_version(world: &str) -> Option<String> {
    let line = world
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("package mods:"))?;
    let (name, version) = line
        .strip_prefix("package mods:")?
        .strip_suffix(';')?
        .split_once('@')?;
    if !component(name) || semver::Version::parse(version).is_err() {
        return None;
    }
    Some(version.to_owned())
}
fn request_id(source: &str, commit: &str, mod_path: &str, version: &str) -> String {
    let salt = format!(
        "{source}\0{commit}\0{mod_path}\0{version}\0{}\0{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    );
    format!("r-{}", &blake3::hash(salt.as_bytes()).to_hex()[..24])
}

fn find_runs(
    controller: &str,
    workflow: &str,
    branch: &str,
    id: &str,
) -> Result<Vec<Value>, Problem> {
    let workflow_info = gh(&[
        "api",
        &format!("repos/{controller}/actions/workflows/{workflow}"),
    ])?;
    let workflow_id =
        serde_json::from_str::<Value>(&workflow_info).map_err(Problem::internal)?["id"]
            .as_u64()
            .ok_or_else(|| Problem::internal("workflow id missing"))?;
    let list = gh(&[
        "run",
        "list",
        "-R",
        controller,
        "--workflow",
        workflow,
        "--event",
        "workflow_dispatch",
        "--json",
        "databaseId,displayTitle,url,status,conclusion,headBranch,event,workflowDatabaseId",
        "--limit",
        "100",
    ])?;
    let runs: Vec<Value> = serde_json::from_str(&list).map_err(Problem::internal)?;
    Ok(runs
        .into_iter()
        .filter(|r| {
            r["displayTitle"].as_str() == Some(&format!("release {id}"))
                && r["headBranch"].as_str() == Some(branch)
                && r["event"] == "workflow_dispatch"
                && r["workflowDatabaseId"].as_u64() == Some(workflow_id)
        })
        .collect())
}

fn public_result(
    controller: &str,
    id: &str,
    run: &Value,
    intent: Option<&Intent>,
    warnings: &mut Vec<Problem>,
) -> Result<Value, Problem> {
    if run["status"] != "completed" {
        return Err(Problem::new(
            Code::ReleaseDenied,
            "release run is not complete",
        ));
    }
    if run["conclusion"] != "success" {
        return Err(Problem::new(
            Code::ReleaseDenied,
            format!(
                "release request {id} failed: {}",
                run["url"].as_str().unwrap_or("open the controller run")
            ),
        ));
    }
    let run_id = run["databaseId"]
        .as_u64()
        .ok_or_else(|| Problem::internal("run id missing"))?
        .to_string();
    let artifact = format!("release-result-{id}");
    let root = std::env::temp_dir().join(format!("watane-release-{}-{id}", std::process::id()));
    std::fs::create_dir(&root).map_err(Problem::internal)?;
    struct Remove(std::path::PathBuf);
    impl Drop for Remove {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let _remove = Remove(root.clone());
    let folder = root.to_string_lossy();
    gh(&[
        "run", "download", &run_id, "-R", controller, "-n", &artifact, "-D", &folder,
    ])?;
    let record: Value = serde_json::from_slice(
        &std::fs::read(root.join("release-result.json")).map_err(Problem::internal)?,
    )
    .map_err(Problem::internal)?;
    if record["request_id"].as_str() != Some(id) {
        return Err(Problem::new(
            Code::ReleaseDenied,
            "result request id differs",
        ));
    }
    match intent {
        Some(intent) => intent.check(&record)?,
        None => {
            let note = format!(
                "release request {id}: no stored intent on this machine; the record was not compared with a request"
            );
            eprintln!("{note}");
            warnings.push(Problem::new(Code::ReleaseIncomplete, note));
        }
    }
    let fetch = std::env::current_exe()
        .map_err(Problem::internal)?
        .with_file_name(if cfg!(windows) {
            "watane-fetch.exe"
        } else {
            "watane-fetch"
        });
    let cache = root.join("cache");
    let output = Command::new(fetch)
        .args([
            "--cache",
            &cache.to_string_lossy(),
            "--reference",
            record["reference"].as_str().unwrap_or(""),
            "--link",
            record["link"].as_str().unwrap_or(""),
            "--entry",
            record["entry"].as_str().unwrap_or(""),
            "--package",
            record["package_digest"].as_str().unwrap_or(""),
            "--require-live",
        ])
        .output()
        .map_err(|e| Problem::new(Code::EnvDepsPlatform, e.to_string()))?;
    if !output.status.success() {
        return Err(Problem::new(
            Code::ReleaseDenied,
            format!(
                "public release verification failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ),
        ));
    }
    Ok(record)
}
fn release_result(id: &str, url: Value, record: &Value) -> Value {
    json!({"request_id":id,"run_url":url,"release":record["reference"],
        "package":record["package_digest"],"link":record["link"],"stage":"complete"})
}

/// Dispatches one exact source revision; `--resume` keeps the request id and
/// lets the controller compare it with its durable reservation.
pub fn release(dir: &Path, resume: Option<&str>) -> Outcome {
    release_poll(dir, resume, 15)
}
fn release_poll(dir: &Path, resume: Option<&str>, poll_attempts: usize) -> Outcome {
    let mut out = Outcome::new("release", Some(dir.to_path_buf()));
    let mut request = None::<String>;
    let mut run_url = None::<String>;
    let mut stage = None::<&str>;
    let mut notes = Vec::new();
    let result = (|| -> Result<Value, Problem> {
        let root = git(dir, &["rev-parse", "--show-toplevel"])?;
        let root = Path::new(&root);
        let target: Target = toml::from_str(
            &std::fs::read_to_string(root.join("watane.release.toml")).map_err(|e| {
                target_error("controller", format!("missing watane.release.toml: {e}"))
            })?,
        )
        .map_err(|e| target_error("controller", format!("invalid watane.release.toml: {e}")))?;
        if !valid_target(&target) {
            return Err(target_error(
                "controller",
                "invalid controller repository, workflow or ref",
            ));
        }
        let resume_id = match resume {
            Some(id)
                if id.starts_with("r-")
                    && id.len() == 26
                    && id[2..].bytes().all(|b| b.is_ascii_hexdigit()) =>
            {
                Some(id.to_owned())
            }
            Some(_) => return Err(target_error("request id", "invalid release request id")),
            None => None,
        };
        let intent = if resume_id.is_some() {
            None
        } else {
            let dirty = git(root, &["status", "--porcelain", "--untracked-files=normal"])?;
            if !dirty.is_empty() {
                return Err(target_error(
                    "source",
                    "source checkout has uncommitted changes",
                ));
            }
            let source =
                origin_repo(&git(root, &["remote", "get-url", "origin"])?).ok_or_else(|| {
                    target_error("source", "origin is not an exact GitHub repository")
                })?;
            let commit = git(root, &["rev-parse", "HEAD"])?;
            if commit.len() != 40 || !commit.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(target_error("source", "HEAD is not an exact Git commit"));
            }
            let relative = dir
                .strip_prefix(root)
                .map_err(|_| target_error("source", "mod is outside source checkout"))?;
            let mod_path = if relative.as_os_str().is_empty() {
                ".".to_owned()
            } else {
                relative
                    .to_str()
                    .ok_or_else(|| target_error("source", "non-UTF8 mod path"))?
                    .to_owned()
            };
            if mod_path != "." && !mod_path.split('/').all(component) {
                return Err(target_error("source", "invalid mod path"));
            }
            let world_path = if mod_path == "." {
                "wit/world.wit".to_owned()
            } else {
                format!("{mod_path}/wit/world.wit")
            };
            let version = world_version(&git(root, &["show", &format!("HEAD:{world_path}")])?)
                .ok_or_else(|| {
                    target_error("source", "committed world has no valid package version")
                })?;
            Some(Intent {
                source_repo: source,
                source_commit: commit,
                mod_path,
                version,
            })
        };
        let id = resume_id.unwrap_or_else(|| {
            let i = intent.as_ref().expect("new request has intent");
            request_id(&i.source_repo, &i.source_commit, &i.mod_path, &i.version)
        });
        request = Some(id.clone());
        let intent = match intent {
            Some(new) => {
                new.store(&id)?;
                Some(new)
            }
            None => Intent::load(&id)?,
        };
        let before = find_runs(
            &target.controller_repo,
            &target.workflow,
            &target.ref_name,
            &id,
        )?;
        let existing_running = before.iter().find(|r| r["status"] != "completed").cloned();
        if resume.is_some()
            && let Some(previous) = before
                .iter()
                .find(|r| r["status"] == "completed" && r["conclusion"] == "success")
        {
            stage = Some("dispatched");
            run_url = previous["url"].as_str().map(str::to_owned);
            let record = public_result(
                &target.controller_repo,
                &id,
                previous,
                intent.as_ref(),
                &mut notes,
            )?;
            return Ok(release_result(&id, previous["url"].clone(), &record));
        }
        let previous_ids: std::collections::HashSet<u64> = before
            .iter()
            .filter_map(|r| r["databaseId"].as_u64())
            .collect();
        if existing_running.is_none() {
            let endpoint = format!(
                "repos/{}/actions/workflows/{}/dispatches",
                target.controller_repo, target.workflow
            );
            let mut fields = vec![
                format!("ref={}", target.ref_name),
                format!("inputs[request_id]={id}"),
                format!("inputs[resume]={}", resume.is_some()),
            ];
            if let (Some(i), None) = (&intent, resume) {
                fields.extend([
                    format!("inputs[source_repo]={}", i.source_repo),
                    format!("inputs[source_commit]={}", i.source_commit),
                    format!("inputs[mod_path]={}", i.mod_path),
                    format!("inputs[version]={}", i.version),
                ]);
            }
            let mut args = vec!["api", "-X", "POST", endpoint.as_str()];
            for field in &fields {
                args.extend(["-f", field.as_str()]);
            }
            gh(&args).map_err(|mut error| {
                if error.code == Code::ReleaseDenied {
                    error.message = format!("release request {id}: {}", error.message);
                }
                error
            })?;
            eprintln!("release request {id}: run URL pending");
        }
        stage = Some("dispatched");
        let mut run = existing_running;
        for attempt in 0..poll_attempts {
            if run.is_none() {
                run = find_runs(
                    &target.controller_repo,
                    &target.workflow,
                    &target.ref_name,
                    &id,
                )?
                .into_iter()
                .find(|r| !previous_ids.contains(&r["databaseId"].as_u64().unwrap_or(0)));
            }
            if run.is_some() {
                break;
            }
            if attempt + 1 < poll_attempts {
                std::thread::sleep(std::time::Duration::from_secs(2));
            }
        }
        let run = run.ok_or_else(|| {
            Problem::new(
                Code::ReleaseIncomplete,
                format!(
                    "release request {id} stopped at dispatched: controller run is not listed yet"
                ),
            )
        })?;
        run_url = run["url"].as_str().map(str::to_owned);
        eprintln!(
            "release request {id}: {}",
            run_url.as_deref().unwrap_or("run URL pending")
        );
        let run_id = run["databaseId"]
            .as_u64()
            .ok_or_else(|| Problem::internal("run id missing"))?;
        if run["status"] != "completed" {
            gh(&[
                "run",
                "watch",
                &run_id.to_string(),
                "-R",
                &target.controller_repo,
                "--exit-status",
            ])?;
        }
        let finished = find_runs(
            &target.controller_repo,
            &target.workflow,
            &target.ref_name,
            &id,
        )?
        .into_iter()
        .find(|r| r["databaseId"].as_u64() == Some(run_id))
        .ok_or_else(|| Problem::new(Code::ReleaseIncomplete, "completed run is not listed"))?;
        let record = public_result(
            &target.controller_repo,
            &id,
            &finished,
            intent.as_ref(),
            &mut notes,
        )?;
        Ok(release_result(&id, json!(run_url), &record))
    })();
    out.warnings = notes;
    match result {
        Ok(value) => {
            out.result = Some(value);
            out
        }
        Err(problem) => {
            let stopped = request.zip(stage);
            if let Some((id, last_stage)) = stopped
                .as_ref()
                .filter(|_| problem.fix.as_deref() != Some(NOT_THIS_RELEASE))
            {
                let environment = matches!(problem.code, Code::EnvGhAuth | Code::EnvGhMissing);
                let cause = problem.message;
                out.result = Some(json!({"request_id":id,"run_url":run_url,"release":null,
                    "package":null,"link":null,"stage":last_stage}));
                let quoted_dir = format!("'{}'", dir.to_string_lossy().replace('\'', "'\\''"));
                out.next = Some(format!(
                    "Run: watane-dev release --resume {id} --dir {quoted_dir} --json"
                ));
                out.fail(vec![
                    Problem::new(
                        if environment {
                            problem.code
                        } else {
                            Code::ReleaseIncomplete
                        },
                        if environment {
                            cause
                        } else {
                            format!("release request {id} stopped at {last_stage}: {cause}")
                        },
                    )
                    .fix("Resume the same protected request"),
                ])
            } else {
                if let Some((id, last_stage)) = stopped {
                    out.result = Some(json!({"request_id":id,"run_url":run_url,"release":null,
                        "package":null,"link":null,"stage":last_stage}));
                }
                out.fail(vec![problem])
            }
        }
    }
}

#[cfg(all(test, feature = "fake-host"))]
mod tests {
    use super::*;
    #[test]
    fn result_shape_and_target_exit_follow_technical() {
        let value = release_result(
            "r-id",
            json!("https://example.test/run"),
            &json!({"reference":"key/mod@1.0.0","package_digest":"digest","link":"link"}),
        );
        for field in [
            "request_id",
            "run_url",
            "release",
            "package",
            "link",
            "stage",
        ] {
            assert!(value.get(field).is_some(), "{field}");
        }
        assert_eq!(value["stage"], "complete");
        assert_eq!(Code::ReleaseTarget.class() as u8, 1);
    }
    #[cfg(unix)]
    #[test]
    fn missing_gh_and_expired_login_have_environment_codes() {
        use std::os::unix::process::ExitStatusExt;
        with_runner(
            Box::new(|_, _| Err(std::io::Error::from(std::io::ErrorKind::NotFound))),
            || {
                assert_eq!(gh(&["api"]).unwrap_err().code, Code::EnvGhMissing);
            },
        );
        with_runner(
            Box::new(|_, _| {
                Ok(Output {
                    status: std::process::ExitStatus::from_raw(256),
                    stdout: vec![],
                    stderr: b"gh auth login: not logged in".to_vec(),
                })
            }),
            || {
                assert_eq!(gh(&["api"]).unwrap_err().code, Code::EnvGhAuth);
            },
        );
    }
    #[cfg(unix)]
    #[test]
    fn dirty_source_is_target_error_before_dispatch() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::write(temp.path().join("watane.release.toml"),
            "controller_repo = 'o/controller'\nworkflow = 'watane-release.yml'\nref_name = 'main'\n").unwrap();
        let root = temp.path().to_string_lossy().to_string();
        with_runner(
            Box::new(move |program, args| {
                assert_eq!(program, "git", "no GitHub call before source validation");
                if args.contains(&"--show-toplevel".to_owned()) {
                    Ok(answer(&root))
                } else {
                    Ok(answer(" M provider/wit/world.wit"))
                }
            }),
            || {
                let out = release_poll(temp.path(), None, 1);
                assert_eq!(out.errors[0].code, Code::ReleaseTarget);
                assert_eq!(out.exit_code(), 1);
                assert!(out.errors[0].message.contains("uncommitted"));
            },
        );
    }
    #[cfg(unix)]
    #[test]
    fn stale_failed_run_is_not_accepted_as_resumed_run() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::write(temp.path().join("watane.release.toml"),
            "controller_repo = 'o/controller'\nworkflow = 'watane-release.yml'\nref_name = 'main'\n").unwrap();
        let root = temp.path().to_string_lossy().to_string();
        let posts = std::rc::Rc::new(std::cell::Cell::new(0));
        let captured = std::rc::Rc::clone(&posts);
        with_runner(
            Box::new(move |program, args| {
                let body = if program == "git" {
                    root.clone()
                } else if args.iter().any(|a| a.contains("/actions/workflows/"))
                    && !args.contains(&"POST".to_owned())
                {
                    "{\"id\":7}".into()
                } else if args.first().is_some_and(|a| a == "run") {
                    "[{\"databaseId\":1,\"displayTitle\":\"release r-0123456789abcdef01234567\",\"url\":\"old\",\"status\":\"completed\",\"conclusion\":\"failure\",\"headBranch\":\"main\",\"event\":\"workflow_dispatch\",\"workflowDatabaseId\":7}]".into()
                } else {
                    if args.contains(&"POST".to_owned()) {
                        captured.set(captured.get() + 1);
                    }
                    String::new()
                };
                Ok(answer(&body))
            }),
            || {
                let out = release_poll(temp.path(), Some("r-0123456789abcdef01234567"), 1);
                assert!(!out.ok);
                assert_eq!(out.errors[0].code, Code::ReleaseIncomplete);
                assert_eq!(posts.get(), 1);
                assert!(
                    out.next
                        .as_deref()
                        .unwrap()
                        .contains("--resume r-0123456789abcdef01234567")
                );
            },
        );
    }
    /// A request id of its own per call: the scratch folder of a run is named by process and id.
    fn fresh_id() -> String {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        format!("r-{n:024x}")
    }
    fn intent() -> Intent {
        Intent {
            source_repo: "o/source".into(),
            source_commit: "a".repeat(40),
            mod_path: "provider".into(),
            version: "1.2.3".into(),
        }
    }
    fn record(id: &str, field: &str, other: &str) -> Value {
        let mut record = json!({"request_id":id,"source_repo":"o/source",
            "source_commit":"a".repeat(40),"mod_path":"provider","version":"1.2.3",
            "reference":"key/mod@1.2.3","package_digest":"d","link":"l","entry":"e"});
        if !field.is_empty() {
            record[field] = json!(other);
        }
        record
    }
    /// Resumes a fresh request id against a controller whose finished run publishes `record`;
    /// `stored` is the intent kept on this machine, if any.
    #[cfg(unix)]
    #[allow(clippy::unwrap_used, reason = "a test helper may panic")]
    fn resume_with(field: &str, other: &str, stored: Option<Intent>) -> Outcome {
        let id = fresh_id();
        let record = record(&id, field, other);
        let temp = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let root = temp.path().to_string_lossy().to_string();
        std::fs::write(temp.path().join("watane.release.toml"),
            "controller_repo = 'o/controller'\nworkflow = 'watane-release.yml'\nref_name = 'main'\n").unwrap();
        let listed = id.clone();
        let runner = Box::new(move |program: &str, args: &[String]| {
            let body = if program == "git" {
                root.clone()
            } else if args.iter().any(|a| a.contains("/actions/workflows/")) {
                "{\"id\":7}".into()
            } else if args.get(1).is_some_and(|a| a == "list") {
                format!(
                    "[{{\"databaseId\":1,\"displayTitle\":\"release {listed}\",\"url\":\"u\",\"status\":\"completed\",\"conclusion\":\"success\",\"headBranch\":\"main\",\"event\":\"workflow_dispatch\",\"workflowDatabaseId\":7}}]"
                )
            } else {
                if args.get(1).is_some_and(|a| a == "download") {
                    let at = args.iter().position(|a| a == "-D").unwrap();
                    std::fs::write(
                        Path::new(&args[at + 1]).join("release-result.json"),
                        record.to_string(),
                    )
                    .unwrap();
                }
                String::new()
            };
            Ok(answer(&body))
        });
        crate::env::with_vars(
            &[("WATANE_DEV_CACHE", Some(cache.path().as_os_str()))],
            || {
                if let Some(stored) = stored {
                    stored.store(&id).unwrap();
                }
                with_runner(runner, || release_poll(temp.path(), Some(&id), 1))
            },
        )
    }
    #[cfg(unix)]
    #[test]
    fn ac1_a_record_naming_another_field_than_the_intent_reports_no_release() {
        for (field, other) in [
            ("source_repo", "o/other"),
            ("source_commit", &"b".repeat(40)),
            ("mod_path", "elsewhere"),
            ("version", "9.9.9"),
        ] {
            let out = resume_with(field, other, Some(intent()));
            assert!(!out.ok, "{field}");
            let message = &out.errors[0].message;
            assert!(
                message.contains(field) && message.contains(other),
                "{message}"
            );
            let result = out.result.unwrap();
            assert!(
                result["release"].is_null() && result["package"].is_null(),
                "{field}"
            );
        }
    }
    /// S442 acceptance: a record that names another source than the intent is final (resuming
    /// downloads the same record again), so the agent must be told not to use it, not to resume.
    #[cfg(unix)]
    #[test]
    fn regress_s442_a_mismatched_record_is_denied_not_sent_back_to_resume() {
        let out = resume_with("source_repo", "o/other", Some(intent()));
        assert!(!out.ok);
        let error = &out.errors[0];
        assert_eq!(error.code, Code::ReleaseDenied, "{error:?}");
        assert!(
            !error.fix.as_deref().unwrap_or("").contains("Resume"),
            "{error:?}"
        );
        assert!(
            error
                .fix
                .as_deref()
                .is_some_and(|f| f.starts_with("Do not use this release")),
            "{error:?}"
        );
        assert!(
            error.message.contains("source_repo") && error.message.contains("o/other"),
            "{error:?}"
        );
        assert!(
            !out.next.as_deref().unwrap_or("").contains("--resume"),
            "{:?}",
            out.next
        );
    }
    #[cfg(unix)]
    #[test]
    fn ac2_resume_without_a_stored_intent_still_reaches_verification() {
        // Even a record naming other fields is not refused here: the intent is unknown, so the
        // run goes on to the public verification (which the unit test has no `watane-fetch` for).
        let out = resume_with("version", "9.9.9", None);
        let message = &out.errors[0].message;
        assert!(!message.contains("this machine asked for"), "{message}");
    }
    #[cfg(unix)]
    #[test]
    fn ac2_resume_without_a_stored_intent_warns_in_the_json() {
        let out = resume_with("version", "9.9.9", None);
        assert!(
            out.warnings.iter().any(|w| w
                .message
                .contains("the record was not compared with a request")),
            "{:?}",
            out.warnings
        );
        let with = resume_with("", "", Some(intent()));
        assert!(with.warnings.is_empty(), "{:?}", with.warnings);
    }
    #[cfg(unix)]
    #[test]
    fn ac2_a_matching_stored_intent_passes_the_comparison() {
        let out = resume_with("", "", Some(intent()));
        let message = &out.errors[0].message;
        assert!(!message.contains("this machine asked for"), "{message}");
    }
    #[test]
    fn ac1_a_record_missing_a_field_or_naming_it_as_no_string_is_refused() {
        let id = fresh_id();
        for field in ["source_repo", "source_commit", "mod_path", "version"] {
            let mut missing = record(&id, "", "");
            missing.as_object_mut().unwrap().remove(field);
            assert!(intent().check(&missing).is_err(), "{field} missing");
            let mut number = record(&id, "", "");
            number[field] = json!(1);
            assert!(intent().check(&number).is_err(), "{field} a number");
        }
        intent().check(&record(&id, "", "")).unwrap();
    }
    #[test]
    fn ac2_an_unreadable_stored_intent_is_an_error_not_an_unknown_intent() {
        let cache = tempfile::tempdir().unwrap();
        let id = fresh_id();
        let at = cache
            .path()
            .join("release-intents")
            .join(format!("{id}.json"));
        std::fs::create_dir_all(&at).unwrap();
        crate::env::with_vars(
            &[("WATANE_DEV_CACHE", Some(cache.path().as_os_str()))],
            || Intent::load(&id).unwrap_err(),
        );
    }
    #[cfg(unix)]
    #[test]
    fn ac2_a_dispatch_stores_its_intent_under_the_cache_by_request_id() {
        let temp = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let root = temp.path();
        std::fs::create_dir_all(root.join("wit")).unwrap();
        std::fs::write(root.join("watane.release.toml"),
            "controller_repo = 'o/controller'\nworkflow = 'watane-release.yml'\nref_name = 'main'\n").unwrap();
        let root_text = root.to_string_lossy().into_owned();
        let runner = Box::new(move |program: &str, args: &[String]| {
            let body = if program == "git" && args.contains(&"--show-toplevel".to_owned()) {
                root_text.clone()
            } else if program == "git" && args.contains(&"get-url".to_owned()) {
                "https://github.com/o/source.git".into()
            } else if program == "git" && args.contains(&"status".to_owned()) {
                String::new()
            } else if program == "git" && args.contains(&"show".to_owned()) {
                "package mods:provider@1.2.3;".into()
            } else if program == "git" {
                "a".repeat(40)
            } else if args.iter().any(|s| s.contains("/actions/workflows/"))
                && !args.contains(&"POST".to_owned())
            {
                "{\"id\":7}".into()
            } else if args.first().is_some_and(|s| s == "run") {
                "[]".into()
            } else {
                String::new()
            };
            Ok(answer(&body))
        });
        let out = crate::env::with_vars(
            &[("WATANE_DEV_CACHE", Some(cache.path().as_os_str()))],
            || with_runner(runner, || release_poll(temp.path(), None, 1)),
        );
        let id = out.result.unwrap()["request_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let stored: Value = serde_json::from_slice(
            &std::fs::read(
                cache
                    .path()
                    .canonicalize()
                    .unwrap()
                    .join("release-intents")
                    .join(format!("{id}.json")),
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(
            stored,
            json!({"source_repo":"o/source","source_commit":"a".repeat(40),
                "mod_path":".","version":"1.2.3"})
        );
    }
    #[cfg(unix)]
    fn answer(body: &str) -> Output {
        use std::os::unix::process::ExitStatusExt;
        Output {
            status: std::process::ExitStatus::from_raw(0),
            stdout: body.as_bytes().to_vec(),
            stderr: vec![],
        }
    }
    #[test]
    fn source_and_world_selection_rejects_ambiguous_inputs() {
        assert_eq!(
            origin_repo("git@github.com:o/r.git").as_deref(),
            Some("o/r")
        );
        assert_eq!(
            origin_repo("https://github.com/o/r").as_deref(),
            Some("o/r")
        );
        assert!(origin_repo("https://evil.test/o/r").is_none());
        assert_eq!(
            world_version("package mods:provider@1.2.3;"),
            Some("1.2.3".into())
        );
        assert!(world_version("package mods:provider@main;").is_none());
    }
    #[test]
    fn controller_target_requires_exact_repository_workflow_and_ref() {
        let target = |repo: &str, workflow: &str, branch: &str| Target {
            controller_repo: repo.into(),
            workflow: workflow.into(),
            ref_name: branch.into(),
        };
        assert!(valid_target(&target(
            "o/controller",
            "watane-release.yml",
            "main"
        )));
        for candidate in [
            target("o/controller/other", "watane-release.yml", "main"),
            target("o/../controller", "watane-release.yml", "main"),
            target("o/controller", "watane-release.yaml", "main"),
            target("o/controller", "../watane-release.yml", "main"),
            target("o/controller", "watane-release.yml", "../main"),
        ] {
            assert!(!valid_target(&candidate), "{:?}", candidate.controller_repo);
        }
    }
    #[cfg(unix)]
    #[test]
    fn invalid_nested_mod_path_stops_before_github() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let dir = root.join("bad!name");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(
            root.join("watane.release.toml"),
            "controller_repo = 'o/controller'\nworkflow = 'watane-release.yml'\nref_name = 'main'\n",
        )
        .unwrap();
        let root_text = root.to_string_lossy().into_owned();
        with_runner(
            Box::new(move |program, args| {
                assert_eq!(program, "git", "invalid source path must not reach GitHub");
                let body = if args.contains(&"--show-toplevel".to_owned()) {
                    root_text.clone()
                } else if args.contains(&"status".to_owned()) {
                    String::new()
                } else if args.contains(&"get-url".to_owned()) {
                    "https://github.com/o/source.git".into()
                } else if args.contains(&"show".to_owned()) {
                    "package mods:bad@1.2.3;".into()
                } else {
                    "a".repeat(40)
                };
                Ok(answer(&body))
            }),
            || {
                let out = release_poll(&dir, None, 1);
                assert_eq!(out.errors[0].code, Code::ReleaseTarget);
                assert!(out.errors[0].message.contains("invalid mod path"));
            },
        );
    }
    #[cfg(unix)]
    #[test]
    fn listed_result_run_is_bound_to_request_branch_event_and_workflow() {
        let id = "r-0123456789abcdef01234567";
        let base = json!({"databaseId": 1, "displayTitle": format!("release {id}"),
            "headBranch":"main", "event":"workflow_dispatch", "workflowDatabaseId":7});
        let mut rows = vec![base.clone()];
        for (field, wrong) in [
            ("displayTitle", json!("release r-other")),
            ("headBranch", json!("other")),
            ("event", json!("push")),
            ("workflowDatabaseId", json!(8)),
        ] {
            let mut row = base.clone();
            row["databaseId"] = json!(rows.len() + 1);
            row[field] = wrong;
            rows.push(row);
        }
        let list = serde_json::to_string(&rows).unwrap();
        with_runner(
            Box::new(move |_, args| {
                Ok(answer(if args.first().is_some_and(|arg| arg == "api") {
                    "{\"id\":7}"
                } else {
                    &list
                }))
            }),
            || {
                let runs = find_runs("o/controller", "watane-release.yml", "main", id).unwrap();
                assert_eq!(runs.len(), 1);
                assert_eq!(runs[0]["databaseId"], 1);
            },
        );
    }
    #[cfg(unix)]
    #[test]
    fn resume_refuses_a_malformed_request_id_before_github() {
        let temp = tempfile::tempdir().unwrap();
        std::fs::write(temp.path().join("watane.release.toml"),
            "controller_repo = 'o/controller'\nworkflow = 'watane-release.yml'\nref_name = 'main'\n").unwrap();
        let root = temp.path().to_string_lossy().into_owned();
        with_runner(
            Box::new(move |program, _| {
                assert_eq!(program, "git", "no GitHub call for invalid request id");
                Ok(answer(&root))
            }),
            || {
                for id in ["r-short", "r-0123456789abcdef0123456g", "../request"] {
                    let out = release_poll(temp.path(), Some(id), 1);
                    assert_eq!(out.errors[0].code, Code::ReleaseTarget, "{id}");
                    assert!(out.errors[0].message.contains("request id"), "{id}");
                }
            },
        );
    }
    #[cfg(unix)]
    #[test]
    fn refused_dispatch_names_its_request_id() {
        use std::os::unix::process::ExitStatusExt;
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        std::fs::write(root.join("watane.release.toml"),
            "controller_repo = 'o/controller'\nworkflow = 'watane-release.yml'\nref_name = 'main'\n").unwrap();
        let root_text = root.to_string_lossy().into_owned();
        let posted = std::rc::Rc::new(std::cell::RefCell::new(None::<String>));
        let seen = std::rc::Rc::clone(&posted);
        let run = Box::new(move |program: &str, args: &[String]| {
            if program == "gh" && args.contains(&"POST".to_owned()) {
                *seen.borrow_mut() = args
                    .iter()
                    .find_map(|arg| arg.strip_prefix("inputs[request_id]=").map(str::to_owned));
                return Ok(Output {
                    status: std::process::ExitStatus::from_raw(256),
                    stdout: vec![],
                    stderr: b"HTTP 403: denied".to_vec(),
                });
            }
            let body = if program == "git" && args.contains(&"--show-toplevel".to_owned()) {
                root_text.clone()
            } else if program == "git" && args.contains(&"get-url".to_owned()) {
                "https://github.com/o/source.git".into()
            } else if program == "git" && args.contains(&"status".to_owned()) {
                String::new()
            } else if program == "git" && args.contains(&"show".to_owned()) {
                "package mods:provider@1.2.3;".into()
            } else if program == "git" {
                "a".repeat(40)
            } else if args.iter().any(|arg| arg.contains("/actions/workflows/")) {
                "{\"id\":7}".into()
            } else if args.first().is_some_and(|arg| arg == "run") {
                "[]".into()
            } else {
                String::new()
            };
            Ok(answer(&body))
        });
        with_runner(run, || {
            let out = release_poll(root, None, 1);
            assert!(!out.ok);
            assert_eq!(out.errors[0].code, Code::ReleaseDenied);
            let id = posted.borrow();
            let id = id.as_deref().unwrap();
            assert!(out.errors[0].message.contains(id), "{:?}", out.errors);
            assert!(out.errors[0].message.contains("HTTP 403"));
        });
    }
    #[cfg(unix)]
    #[test]
    fn release_dispatch_uses_exact_commit_and_resume_only_names_request() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let mod_dir = root.join("provider");
        std::fs::create_dir_all(mod_dir.join("wit")).unwrap();
        std::fs::write(root.join("watane.release.toml"), "controller_repo = 'o/controller'\nworkflow = 'watane-release.yml'\nref_name = 'main'\n").unwrap();
        std::fs::write(
            mod_dir.join("wit/world.wit"),
            "package mods:provider@9.9.9;",
        )
        .unwrap();
        let calls = std::rc::Rc::new(std::cell::RefCell::new(Vec::<Vec<String>>::new()));
        let captured = std::rc::Rc::clone(&calls);
        let root_text = root.to_string_lossy().into_owned();
        let runner = Box::new(move |program: &str, args: &[String]| {
            captured.borrow_mut().push(
                std::iter::once(program.to_owned())
                    .chain(args.iter().cloned())
                    .collect(),
            );
            let body = if program == "git" && args.contains(&"--show-toplevel".to_owned()) {
                format!("{root_text}\n")
            } else if program == "git" && args.contains(&"get-url".to_owned()) {
                "https://github.com/o/source.git\n".into()
            } else if program == "git" && args.contains(&"status".to_owned()) {
                String::new()
            } else if program == "git" && args.contains(&"show".to_owned()) {
                "package mods:provider@1.2.3;".into()
            } else if program == "git" {
                format!("{}\n", "a".repeat(40))
            } else if args.iter().any(|s| s.contains("/actions/workflows/"))
                && !args.contains(&"POST".to_owned())
            {
                "{\"id\":7}".into()
            } else if args.first().is_some_and(|s| s == "run") {
                "[]".into()
            } else {
                String::new()
            };
            Ok(answer(&body))
        });
        with_runner(runner, || {
            let new = release_poll(&mod_dir, None, 1);
            assert!(!new.ok);
            assert_eq!(new.errors[0].code, Code::ReleaseIncomplete);
            assert_eq!(new.result.as_ref().unwrap()["stage"], "dispatched");
            let resumed = release_poll(&mod_dir, Some("r-0123456789abcdef01234567"), 1);
            assert!(!resumed.ok);
            assert_eq!(resumed.errors[0].code, Code::ReleaseIncomplete);
        });
        let posts: Vec<_> = calls
            .borrow()
            .iter()
            .filter(|args| {
                args.first().is_some_and(|s| s == "gh") && args.contains(&"POST".to_owned())
            })
            .cloned()
            .collect();
        assert_eq!(posts.len(), 2);
        assert!(
            posts[0]
                .iter()
                .any(|arg| arg == &format!("inputs[source_commit]={}", "a".repeat(40)))
        );
        assert!(posts[1].iter().any(|arg| arg == "inputs[resume]=true"));
        assert!(posts[0].iter().any(|arg| arg == "inputs[version]=1.2.3"));
        assert!(
            !posts[1]
                .iter()
                .any(|arg| arg.starts_with("inputs[source_commit]="))
        );
    }
}
