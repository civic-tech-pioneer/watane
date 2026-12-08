//! S429 user simulation: an interrupted release reports its request id before watching GitHub.

#[cfg(unix)]
#[test]
fn regress_s429_interrupted_release_has_reported_request_id() {
    use std::os::unix::fs::PermissionsExt;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("src");
    let bin = temp.path().join("bin");
    std::fs::create_dir_all(root.join("provider/wit")).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::write(root.join("watane.release.toml"),
        "controller_repo = \"o/controller\"\nworkflow = \"watane-release.yml\"\nref_name = \"main\"\n").unwrap();
    std::fs::write(
        root.join("provider/wit/world.wit"),
        "package mods:provider@0.1.0;\n",
    )
    .unwrap();
    let git = |args: &[&str]| {
        assert!(
            Command::new("git")
                .current_dir(&root)
                .args(args)
                .status()
                .unwrap()
                .success()
        );
    };
    git(&["init", "-q", "-b", "main"]);
    git(&["remote", "add", "origin", "https://github.com/o/source.git"]);
    git(&["add", "-A"]);
    git(&[
        "-c",
        "user.email=a@b",
        "-c",
        "user.name=a",
        "commit",
        "-qm",
        "init",
    ]);
    let state = temp.path().join("dispatched");
    let gh = format!(
        r#"#!/bin/sh
case "$1 $2" in
  "api repos/o/controller/actions/workflows/watane-release.yml") echo '{{"id":7}}';;
  "api -X") for a in "$@"; do case "$a" in inputs\[request_id\]=*) echo "${{a#*=}}" > {s};; esac; done;;
  "run list") if [ -f {s} ]; then echo "[{{\"databaseId\":1,\"displayTitle\":\"release $(cat {s})\",\"url\":\"https://github.com/o/controller/actions/runs/1\",\"status\":\"in_progress\",\"conclusion\":\"\",\"headBranch\":\"main\",\"event\":\"workflow_dispatch\",\"workflowDatabaseId\":7}}]"; else echo '[]'; fi;;
  "run watch") echo $$ > {s}.watching; exec sleep 30;;
  *) exit 1;;
esac
"#,
        s = state.display()
    );
    std::fs::write(bin.join("gh"), gh).unwrap();
    std::fs::set_permissions(bin.join("gh"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let mut child = Command::new(env!("CARGO_BIN_EXE_watane-dev"))
        .args(["release", "--json", "--dir"])
        .arg(root.join("provider"))
        .env("PATH", path)
        .env("WATANE_HOME", temp.path().join("home"))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let watching = temp.path().join("dispatched.watching");
    let start = Instant::now();
    while !watching.exists() && start.elapsed() < Duration::from_secs(30) {
        std::thread::sleep(Duration::from_millis(100));
    }
    if !watching.exists() {
        let _ = child.kill();
        panic!("controller run never watched");
    }
    assert!(
        Command::new("kill")
            .args(["-INT", &child.id().to_string()])
            .status()
            .unwrap()
            .success()
    );
    let watch_pid = std::fs::read_to_string(&watching).unwrap();
    let _ = Command::new("kill")
        .args(["-TERM", watch_pid.trim()])
        .status();
    let out = child.wait_with_output().unwrap();
    let id = std::fs::read_to_string(&state).unwrap().trim().to_owned();
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        said.contains(&format!("release request {id}:")),
        "interrupted release never reported request {id}; output: {said:?}"
    );
    assert!(
        said.contains("https://github.com/o/controller/actions/runs/1"),
        "run URL missing: {said:?}"
    );
}
