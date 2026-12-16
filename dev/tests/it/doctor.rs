#![allow(clippy::unwrap_used, reason = "tests may panic")]

use serde_json::{Value, json};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Machine {
    temp: tempfile::TempDir,
    vendor: PathBuf,
}
impl Machine {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        fs::create_dir(temp.path().join("home")).unwrap();
        script(&temp.path().join("watane"), "#!/bin/sh\nexit 0\n");
        let vendor = std::env::var_os("WATANE_DEV_VENDOR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("allowlist/vendor"));
        assert!(
            vendor.is_dir(),
            "vendor allowlist first: {}",
            vendor.display()
        );
        Self {
            temp,
            vendor: vendor.canonicalize().unwrap(),
        }
    }
    fn command(&self) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_watane-dev"));
        c.current_dir(self.temp.path())
            .env_remove("WATANE_DEV_TOOLCHAIN")
            .env("WATANE_DEV_VENDOR", &self.vendor)
            .env("WATANE_BIN", self.temp.path().join("watane"))
            .env("WATANE_HOME", self.temp.path().join("home"))
            .env("WATANE_DEV_CACHE", self.temp.path().join("cache"));
        c
    }
    fn gaps(&self) -> Command {
        let mut c = self.command();
        c.env("WATANE_DEV_TOOLCHAIN", self.temp.path())
            .env("WATANE_DEV_VENDOR", self.temp.path().join("missing-vendor"))
            .env("WATANE_BIN", self.temp.path().join("missing-watane"));
        c
    }
}
fn script(path: &Path, text: &str) {
    fs::write(path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}
fn report(c: &mut Command, code: i32) -> Value {
    let output = c.args(["doctor", "--json"]).output().unwrap();
    assert_eq!(
        output.status.code(),
        Some(code),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}
fn codes(v: &Value) -> Vec<&str> {
    v["errors"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["code"].as_str().unwrap())
        .collect()
}
#[test]
fn ac1_complete_machine_reports_environment_dev_f_30() {
    // DEV-F-30 (part): checks that a complete machine reports the toolchain, the target, the
    // allowlist, `watane` and the home host; not a gap.
    let m = Machine::new();
    let v = report(&mut m.command(), 0);
    assert_eq!(v["command"], "doctor");
    assert!(v["dir"].is_null());
    assert_eq!(v["errors"], json!([]));
    assert_eq!(v["ok"], true);
    let r = &v["result"];
    for key in ["cargo", "rustc", "sysroot", "version"] {
        assert!(r["toolchain"][key].is_string(), "{v}");
    }
    assert!(
        r["toolchain"]["version"]
            .as_str()
            .unwrap()
            .starts_with("rustc ")
    );
    assert_eq!(r["toolchain"]["wasm32_wasip2"], true);
    assert_eq!(r["allowlist"]["vendor"], json!(m.vendor));
    assert_eq!(
        r["allowlist"]["direct"],
        json!([
            "ed25519-compact 2.6.1",
            "futures 0.3.31",
            "serde 1.0.229",
            "serde_json 1.0.157",
            "watane-durable 0.1.0",
            "wit-bindgen 0.63.0"
        ])
    );
    let lock: toml::Table = toml::from_str(
        &fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("allowlist/Cargo.lock"))
            .unwrap(),
    )
    .unwrap();
    let count = lock["package"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p.get("checksum").is_some())
        .count();
    assert_eq!(count, 45);
    assert_eq!(r["allowlist"]["crates"], count);
    assert_eq!(
        r["watane"],
        json!(m.temp.path().join("watane").canonicalize().unwrap())
    );
    assert_eq!(
        r["home"],
        json!({"path":m.temp.path().join("home"),"running":false,"app":false})
    );
    assert_eq!(v["next"], "watane-dev new <slug> --json");
}
#[test]
fn s161_doctor_next_keeps_the_explicit_mod_folder() {
    let m = Machine::new();
    let dir = m.temp.path().join("spare mod");
    watane_dev::template::new_mod(&dir, "notes").unwrap();
    let dir = crate::support::shell_path(dir.canonicalize().unwrap());
    let output = m
        .command()
        .args(["doctor", "--dir", "spare mod"])
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(output.status.code(), Some(0), "{text}");
    assert!(
        text.contains(&format!("next: watane-dev serve --dir {dir}\n")),
        "{text}"
    );

    let output = m
        .gaps()
        .args(["doctor", "--dir", "spare mod"])
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(output.status.code(), Some(3), "{text}");
    assert!(
        text.contains(&format!(
            "next: Run each error's fix, then run: watane-dev doctor --dir {dir}\n"
        )),
        "{text}"
    );
}

#[test]
fn ac2_missing_watane_retains_other_parts() {
    let m = Machine::new();
    let missing = m.temp.path().join("missing-watane");
    let v = report(m.command().env("WATANE_BIN", &missing), 3);
    assert_eq!(codes(&v), ["env.watane_missing"]);
    assert!(
        v["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains(missing.to_str().unwrap())
    );
    assert_eq!(
        v["errors"][0]["fix"],
        "Install watane, or set WATANE_BIN to the program"
    );
    assert!(v["result"]["watane"].is_null());
    for key in ["toolchain", "allowlist", "home"] {
        assert!(v["result"][key].is_object());
    }
    assert_eq!(
        v["next"],
        "Run each error's fix, then run: watane-dev doctor --json"
    );
}
#[test]
fn ac3_missing_vendor_names_bootstrap_script() {
    let m = Machine::new();
    let v = report(
        m.command()
            .env("WATANE_DEV_VENDOR", m.temp.path().join("missing")),
        3,
    );
    assert_eq!(codes(&v), ["env.allowlist"]);
    assert!(v["result"]["allowlist"].is_null());
    assert!(
        v["errors"][0]["fix"]
            .as_str()
            .unwrap()
            .contains("scripts/vendor.sh")
    );
}
// S16 (Codex as Bob): a missing vendor folder read as a mismatch, so the agent went to the
// source to learn what was wrong. TECHNICAL 2.2 `env.allowlist`: "the crate allowlist at <path> is missing".
#[test]
fn regress_s16_missing_vendor_says_missing() {
    let m = Machine::new();
    let missing = m.temp.path().join("missing");
    let v = report(m.command().env("WATANE_DEV_VENDOR", &missing), 3);
    assert_eq!(
        v["errors"][0]["message"],
        json!(format!(
            "the crate allowlist at {} is missing",
            missing.display()
        ))
    );
}
#[test]
fn ac4_all_gaps_reported_in_order_dev_f_30() {
    // DEV-F-30 (part): checks that a missing toolchain, allowlist and `watane` are each
    // reported, in order, with a fix; not the target gap or what the fix says.
    let m = Machine::new();
    let v = report(&mut m.gaps(), 3);
    assert_eq!(
        codes(&v),
        ["env.toolchain", "env.allowlist", "env.watane_missing"]
    );
    for error in v["errors"].as_array().unwrap() {
        assert!(error["fix"].is_string());
    }
    for key in ["toolchain", "allowlist", "watane"] {
        assert!(v["result"][key].is_null());
    }
}
#[test]
fn ac5_missing_target_retains_toolchain_without_running_cargo_dev_f_30() {
    // DEV-F-13: every missing target is named with its own install command.
    let m = Machine::new();
    let root = m.temp.path();
    fs::create_dir(root.join("bin")).unwrap();
    fs::create_dir(root.join("sysroot")).unwrap();
    script(
        &root.join("bin/cargo"),
        &format!("#!/bin/sh\ntouch '{}'\n", root.join("cargo-ran").display()),
    );
    script(
        &root.join("bin/rustc"),
        &format!(
            "#!/bin/sh\ncase \"$1\" in\n--print) echo '{}' ;;\n--version) echo 'rustc 9.9.9 (fake)' ;;\nesac\n",
            root.join("sysroot").display()
        ),
    );
    let v = report(m.command().env("WATANE_DEV_TOOLCHAIN", root), 3);
    assert_eq!(codes(&v), ["env.no_wasm_target", "env.no_wasm_target"]);
    assert_eq!(v["errors"][0]["fix"], "rustup target add wasm32-wasip2");
    assert_eq!(v["errors"][1]["fix"], "rustup target add wasm32-wasip3");
    assert_eq!(v["result"]["toolchain"]["version"], "rustc 9.9.9 (fake)");
    assert_eq!(v["result"]["toolchain"]["wasm32_wasip2"], false);
    assert_eq!(v["result"]["toolchain"]["wasm32_wasip3"], false);
    assert!(!root.join("cargo-ran").exists());
}
#[test]
fn ac2_doctor_names_wasip3_for_async_mod_dev_f_13() {
    let m = Machine::new();
    let root = m.temp.path();
    let toolchain = root.join("toolchain");
    fs::create_dir_all(toolchain.join("bin")).unwrap();
    fs::create_dir_all(toolchain.join("sysroot/lib/rustlib/wasm32-wasip2/lib")).unwrap();
    script(&toolchain.join("bin/cargo"), "#!/bin/sh\nexit 0\n");
    script(
        &toolchain.join("bin/rustc"),
        &format!(
            "#!/bin/sh\ncase \"$1\" in\n--print) echo '{}' ;;\n--version) echo 'rustc 9.9.9 (fake)' ;;\nesac\n",
            toolchain.join("sysroot").display()
        ),
    );
    let dir = root.join("async-mod");
    watane_dev::template::new_mod(&dir, "async-mod").unwrap();
    let v = report(
        m.command()
            .env("WATANE_DEV_TOOLCHAIN", &toolchain)
            .args(["--dir", dir.to_str().unwrap()]),
        3,
    );
    assert_eq!(codes(&v), ["env.no_wasm_target"]);
    assert_eq!(v["errors"][0]["fix"], "rustup target add wasm32-wasip3");
    assert_eq!(v["result"]["toolchain"]["test_target"], "wasm32-wasip3");
    let legacy = root.join("legacy");
    fs::create_dir_all(legacy.join("wit")).unwrap();
    fs::write(legacy.join("mod.toml"), "name = \"Legacy\"\n").unwrap();
    fs::write(
        legacy.join("wit/world.wit"),
        "package mods:legacy@0.1.0; world legacy { import watane:host/state@0.1.0; }",
    )
    .unwrap();
    let v = report(
        m.command()
            .env("WATANE_DEV_TOOLCHAIN", &toolchain)
            .args(["--dir", legacy.to_str().unwrap()]),
        0,
    );
    assert_eq!(v["result"]["toolchain"]["wasm32_wasip3"], false);
    assert_eq!(v["result"]["toolchain"]["test_target"], "wasm32-wasip2");
}
#[test]
fn ac6_stale_home_is_no_error() {
    let m = Machine::new();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    fs::write(
        m.temp.path().join("home/run.json"),
        json!({"watane":1,"pid":1,"port":port,"mode":"home"}).to_string(),
    )
    .unwrap();
    let v = report(&mut m.command(), 0);
    assert_eq!(v["result"]["home"]["running"], false);
    assert_eq!(v["errors"], json!([]));
}
#[test]
#[ignore = "slow: needs WATANE_BIN; preview life cycle: ac6 real preview home is running without app"]
fn ac6_real_preview_home_is_running_without_app() {
    let m = Machine::new();
    let binary = std::env::var_os("WATANE_BIN").expect("WATANE_BIN");
    let run = |args: &[&str]| -> Output {
        m.command()
            .env("WATANE_BIN", &binary)
            .args(args)
            .output()
            .unwrap()
    };
    assert!(run(&["new", "hello", "--json"]).status.success());
    let served = run(&["--dir", "hello", "serve", "--json"]);
    assert!(
        served.status.success(),
        "{}",
        String::from_utf8_lossy(&served.stdout)
    );
    let served: Value = serde_json::from_slice(&served.stdout).unwrap();
    let home = served["result"]["home"].as_str().unwrap();
    let output = m
        .command()
        .env("WATANE_BIN", &binary)
        .env("WATANE_HOME", home)
        .args(["doctor", "--json"])
        .output()
        .unwrap();
    let stopped = run(&["--dir", "hello", "serve", "--stop", "--json"]);
    assert!(stopped.status.success());
    assert!(output.status.success());
    let v: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        v["result"]["home"],
        json!({"path":home,"running":true,"app":false})
    );
}
#[test]
fn ac7_text_reports_each_gap_and_summary() {
    let m = Machine::new();
    let output = m.gaps().arg("doctor").output().unwrap();
    assert_eq!(output.status.code(), Some(3));
    let text = String::from_utf8(output.stdout).unwrap();
    for code in ["env.toolchain", "env.allowlist", "env.watane_missing"] {
        assert_eq!(
            text.lines()
                .filter(|line| line.starts_with(&format!("error[{code}]")))
                .count(),
            1,
            "{text}"
        );
    }
    assert_eq!(
        text.lines()
            .filter(|line| line.starts_with("  fix:"))
            .count(),
        3
    );
    assert!(text.contains("doctor: failed"));
    let output = m.command().arg("doctor").output().unwrap();
    assert!(output.status.success());
    assert!(
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("doctor: ok")
    );
}
#[test]
fn ac8_new_guide_starts_with_doctor_and_fixes() {
    let m = Machine::new();
    assert!(
        m.command()
            .args(["new", "hello", "--json"])
            .output()
            .unwrap()
            .status
            .success()
    );
    let guide = fs::read_to_string(m.temp.path().join("hello/AGENTS.md")).unwrap();
    let order = guide
        .split("## Order of work\n")
        .nth(1)
        .unwrap()
        .split("\n## ")
        .next()
        .unwrap()
        .trim();
    assert!(order.starts_with("`watane-dev doctor --json`"), "{order}");
    assert!(
        order.contains("each error's `fix` before going on"),
        "{order}"
    );
}

#[test]
fn ac2_missing_vendor_fix_targets_override_and_existing_vendor_differs() {
    let m = Machine::new();
    let missing = m.temp.path().join("own vendor");
    let v = report(m.command().env("WATANE_DEV_VENDOR", &missing), 3);
    assert_eq!(
        v["errors"][0]["fix"],
        format!(
            "'{}' '{}'",
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("scripts/vendor.sh")
                .display(),
            missing.display()
        )
    );
    fs::create_dir(&missing).unwrap();
    let v = report(m.command().env("WATANE_DEV_VENDOR", &missing), 3);
    assert!(v["errors"][0]["message"].as_str().unwrap().starts_with(&format!("the crate allowlist at {} differs from the allowlist of this watane-dev: missing folder ", missing.canonicalize().unwrap().display())));
}
