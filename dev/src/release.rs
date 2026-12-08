//! Maker-side request transport. The protected controller independently admits
//! every field: a source checkout cannot grant itself publication authority.
use crate::outcome::{Code, Outcome, Problem};
use serde::Deserialize;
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
fn target_error(message: impl Into<String>) -> Problem {
    Problem::new(Code::ReleaseTarget, message)
        .fix("Set the enrolled controller in watane.release.toml and check the source checkout")
}
fn gh(args: &[&str]) -> Result<String, Problem> {
    let output = output(
        "gh",
        &args.iter().map(|s| (*s).into()).collect::<Vec<_>>(),
        None,
    )
    .map_err(|e| {
        Problem::new(Code::EnvGhMissing, e.to_string()).fix("Install and authenticate gh")
    })?;
    if !output.status.success() {
        return Err(Problem::new(
            Code::ReleaseDenied,
            String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        )
        .fix("Check the controller authorization and protected source configuration"));
    }
    String::from_utf8(output.stdout).map_err(Problem::internal)
}
fn git(root: &Path, args: &[&str]) -> Result<String, Problem> {
    let mut command_args = vec!["-C".into(), root.to_string_lossy().into_owned()];
    command_args.extend(args.iter().map(|s| (*s).into()));
    let output = output("git", &command_args, None).map_err(|e| target_error(e.to_string()))?;
    if !output.status.success() {
        return Err(target_error(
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

fn find_run(controller: &str, workflow: &str, id: &str) -> Result<Option<Value>, Problem> {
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
        "databaseId,displayTitle,url,status,conclusion",
        "--limit",
        "100",
    ])?;
    let runs: Vec<Value> = serde_json::from_str(&list).map_err(Problem::internal)?;
    Ok(runs
        .into_iter()
        .find(|r| r["displayTitle"].as_str() == Some(&format!("release {id}"))))
}

fn public_result(controller: &str, id: &str, run: &Value) -> Result<Value, Problem> {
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

/// Dispatches one exact source revision; `--resume` keeps the request id and
/// lets the controller compare it with its durable reservation.
pub fn release(dir: &Path, resume: Option<&str>) -> Outcome {
    release_poll(dir, resume, 15)
}
fn release_poll(dir: &Path, resume: Option<&str>, poll_attempts: usize) -> Outcome {
    let mut out = Outcome::new("release", Some(dir.to_path_buf()));
    let result = (|| -> Result<Value, Problem> {
        let root = git(dir, &["rev-parse", "--show-toplevel"])?;
        let root = Path::new(&root);
        let target: Target = toml::from_str(
            &std::fs::read_to_string(root.join("watane.release.toml"))
                .map_err(|e| target_error(format!("missing watane.release.toml: {e}")))?,
        )
        .map_err(|e| target_error(format!("invalid watane.release.toml: {e}")))?;
        if !valid_target(&target) {
            return Err(target_error(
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
            Some(_) => return Err(target_error("invalid release request id")),
            None => None,
        };
        let intent = if resume_id.is_some() {
            None
        } else {
            let source = origin_repo(&git(root, &["remote", "get-url", "origin"])?)
                .ok_or_else(|| target_error("origin is not an exact GitHub repository"))?;
            let commit = git(root, &["rev-parse", "HEAD"])?;
            if commit.len() != 40 || !commit.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(target_error("HEAD is not an exact Git commit"));
            }
            let relative = dir
                .strip_prefix(root)
                .map_err(|_| target_error("mod is outside source checkout"))?;
            let mod_path = if relative.as_os_str().is_empty() {
                ".".to_owned()
            } else {
                relative
                    .to_str()
                    .ok_or_else(|| target_error("non-UTF8 mod path"))?
                    .to_owned()
            };
            if mod_path != "." && !mod_path.split('/').all(component) {
                return Err(target_error("invalid mod path"));
            }
            let version = world_version(
                &std::fs::read_to_string(dir.join("wit/world.wit"))
                    .map_err(|e| target_error(format!("missing world: {e}")))?,
            )
            .ok_or_else(|| target_error("world has no valid package version"))?;
            Some((source, commit, mod_path, version))
        };
        let id = resume_id.unwrap_or_else(|| {
            let (source, commit, mod_path, version) =
                intent.as_ref().expect("new request has intent");
            request_id(source, commit, mod_path, version)
        });
        if resume.is_some()
            && let Some(previous) = find_run(&target.controller_repo, &target.workflow, &id)?
            && previous["status"] == "completed"
            && previous["conclusion"] == "success"
        {
            let record = public_result(&target.controller_repo, &id, &previous)?;
            return Ok(
                json!({"request_id":id,"run_url":previous["url"],"status":"completed","record":record}),
            );
        }
        let endpoint = format!(
            "repos/{}/actions/workflows/{}/dispatches",
            target.controller_repo, target.workflow
        );
        let fields = {
            let mut fields = vec![
                format!("ref={}", target.ref_name),
                format!("inputs[request_id]={id}"),
                format!("inputs[resume]={}", resume.is_some()),
            ];
            if let Some((source, commit, mod_path, version)) = &intent {
                fields.extend([
                    format!("inputs[source_repo]={source}"),
                    format!("inputs[source_commit]={commit}"),
                    format!("inputs[mod_path]={mod_path}"),
                    format!("inputs[version]={version}"),
                ]);
            }
            fields
        };
        let mut args = vec!["api", "-X", "POST", endpoint.as_str()];
        for field in &fields {
            args.extend(["-f", field.as_str()]);
        }
        gh(&args)?;
        let mut run = None;
        for attempt in 0..poll_attempts {
            run = find_run(&target.controller_repo, &target.workflow, &id)?;
            if run.is_some() {
                break;
            }
            if attempt + 1 < poll_attempts {
                std::thread::sleep(std::time::Duration::from_secs(2));
            }
        }
        let run_url = run
            .as_ref()
            .and_then(|r| r["url"].as_str())
            .map(str::to_owned);
        if let Some(run) = &run {
            eprintln!(
                "release request {id}: {}",
                run_url.as_deref().unwrap_or("run URL pending")
            );
            if run["status"] != "completed" {
                let run_id = run["databaseId"]
                    .as_u64()
                    .ok_or_else(|| Problem::internal("run id missing"))?
                    .to_string();
                gh(&[
                    "run",
                    "watch",
                    &run_id,
                    "-R",
                    &target.controller_repo,
                    "--exit-status",
                ])?;
            }
            let finished = find_run(&target.controller_repo, &target.workflow, &id)?
                .ok_or_else(|| Problem::internal("completed run not listed"))?;
            let record = public_result(&target.controller_repo, &id, &finished)?;
            return Ok(
                json!({"request_id":id,"run_url":run_url,"status":"completed","record":record}),
            );
        }
        Ok(
            json!({"request_id":id,"run_url":run_url,"status":"queued","controller_repo":target.controller_repo,
            "intent":intent.as_ref().map(|(source,commit,mod_path,version)| json!({"source_repo":source,"source_commit":commit,"mod_path":mod_path,"version":version}))}),
        )
    })();
    match result {
        Ok(value) => {
            if value["status"] != "completed" {
                out.next = Some(format!(
                    "Run watane-dev release --resume {} --dir {}",
                    value["request_id"].as_str().unwrap_or(""),
                    dir.display()
                ));
            }
            out.result = Some(value);
            out
        }
        Err(problem) => out.fail(vec![problem]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
            "package mods:provider@1.2.3;",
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
            } else if program == "git" {
                format!("{}\n", "a".repeat(40))
            } else if args.first().is_some_and(|s| s == "run") {
                "[]".into()
            } else {
                String::new()
            };
            Ok(answer(&body))
        });
        with_runner(runner, || {
            let new = release_poll(&mod_dir, None, 1);
            assert!(new.ok, "{:?}", new.errors);
            assert_eq!(
                new.result.as_ref().unwrap()["intent"]["source_commit"],
                "a".repeat(40)
            );
            let resumed = release_poll(&mod_dir, Some("r-0123456789abcdef01234567"), 1);
            assert!(resumed.ok, "{:?}", resumed.errors);
            assert!(resumed.result.as_ref().unwrap()["intent"].is_null());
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
        assert!(
            !posts[1]
                .iter()
                .any(|arg| arg.starts_with("inputs[source_commit]="))
        );
    }
}
