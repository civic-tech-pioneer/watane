//! Release workflow line rules and their mutations (TECHNICAL 7, INST-S-29).

use std::fs;
use std::path::Path;

fn read(relative: &str) -> String {
    fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join(relative),
    )
    .expect(relative)
}

// These are deliberately line rules, not a YAML parser. Keep security checks
// scoped to their job, and join shell continuations before checking commands.
fn lines(text: &str) -> String {
    text.replace("\\\n", " ")
        .lines()
        .map(str::trim)
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

// Package-job commands may have a YAML step prefix, shell assignments, or
// `env`/`time`. Split command separators first: an exempt cargo command must
// not conceal a second build on the same line.
fn cargo_build_command(line: &str) -> bool {
    let line = line.strip_prefix("- ").unwrap_or(line);
    let line = line.strip_prefix("run: ").unwrap_or(line);
    line.split(['&', '|', ';', '(', ')']).any(|command| {
        let words: Vec<_> = command.split_whitespace().collect();
        let mut i = 0;
        let mut wrapper = false;
        while let Some(word) = words.get(i) {
            if matches!(*word, "env" | "time") {
                wrapper = true;
                i += 1;
            } else if wrapper && matches!(*word, "-u" | "--unset") {
                i += 2;
            } else if (wrapper && word.starts_with('-'))
                || word.split_once('=').is_some_and(|(key, _)| {
                    !key.is_empty() && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                })
            {
                i += 1;
            } else {
                break;
            }
        }
        if words.get(i) != Some(&"cargo") {
            return false;
        }
        let rest = &words[i + 1..];
        !matches!(
            rest,
            ["--version"] | ["install", "tauri-cli", ..] | ["tauri", "build", ..]
        )
    })
}

const TOP: &[&str] = &[
    "on:",
    "push:",
    "tags: ['v[0-9]+.[0-9]+.[0-9]+*']",
    "workflow_dispatch: {}",
    "pull_request:",
    "branches: [main]",
    "permissions: {}",
    "group: release-${{ github.ref }}",
    "cancel-in-progress: ${{ github.event_name == 'pull_request' }}",
];
const PACKAGE: &[&str] = &[
    "if: ${{ github.event_name != 'pull_request' }}",
    "runs-on: macos-15",
    "contents: read",
    "RUSTUP_TOOLCHAIN: stable",
    "persist-credentials: false",
    "fetch-depth: 0",
    "id: version",
    "shell: bash",
    "set -euo pipefail",
    "import json, os, re, tomllib",
    "paths = ['host/Cargo.toml', 'dev/Cargo.toml', 'node/Cargo.toml', 'dist/Cargo.toml', 'app/Cargo.toml']",
    "versions = [tomllib.loads(open(path).read())['package']['version'] for path in paths]",
    "versions.append(json.load(open('app/tauri.conf.json'))['version'])",
    "tag_run = os.environ['GITHUB_REF'].startswith('refs/tags/')",
    "version = os.environ['GITHUB_REF_NAME'][1:] if tag_run else versions[0]",
    r"assert re.fullmatch(r'[0-9]+\.[0-9]+\.[0-9]+(?:[-+][0-9A-Za-z.-]+)?', version), 'invalid release version'",
    "assert all(v == version for v in versions), f'version mismatch: {versions} != {version}'",
    "with open(os.environ['GITHUB_OUTPUT'], 'a') as output:",
    "print(f'version={version}', file=output)",
    "if [[ $GITHUB_REF == refs/tags/* ]]; then",
    "git merge-base --is-ancestor \"$GITHUB_SHA\" refs/remotes/origin/main",
    "rustc --version",
    "cargo --version",
    "MACOSX_DEPLOYMENT_TARGET=14.0 cargo build --release --locked -p watane-host -p watane-node -p watane-dist",
    "MACOSX_DEPLOYMENT_TARGET=14.0 cargo build --release --locked -p watane-dev --no-default-features --features fake-claude",
    "python3 .github/scripts/release-dev-features.py",
    "cargo install tauri-cli --version '=2.12.4' --locked",
    "working-directory: app",
    "MACOSX_DEPLOYMENT_TARGET: '14.0'",
    "--config '{\"bundle\":{\"active\":true,\"targets\":[\"app\"],\"macOS\":{\"minimumSystemVersion\":\"14.0\"}}}'",
    "-- --locked",
    "VERSION: ${{ steps.version.outputs.version }}",
    "run: install/package.sh aarch64-apple-darwin \"$VERSION\" dist-out/",
    "run: sh install/tests/clean_mac.sh --from \"$PWD/dist-out\" --fresh-home",
    "name: macos-release",
    "path: dist-out/",
    "if-no-files-found: error",
];
const LINUX: &[&str] = &[
    "runs-on: ubuntu-latest",
    "contents: read",
    "RUSTUP_TOOLCHAIN: stable",
    "persist-credentials: false",
    "cargo build --release --locked -p watane-host -p watane-node -p watane-dist",
    "cargo build --release --locked -p watane-dev --no-default-features --features fake-claude",
    "python3 .github/scripts/release-dev-features.py",
    "install/package.sh x86_64-unknown-linux-gnu",
    "name: linux-release",
    "path: dist-linux/",
    "if-no-files-found: error",
];
const GATE: &[&str] = &[
    "if: ${{ github.event_name != 'push' }}",
    "runs-on: ubuntu-latest",
    "needs: package-linux",
    "contents: read",
    "name: linux-release",
    "path: dist-linux/",
    "sha256sum --check SHA256SUMS",
    "# commit deliberately when the archive's supported host version moves.",
    "attitudes_commit=acf98f0d0627de4a8dcae9f8727250c8cf8a12f0",
    "git init attitudes",
    "git -C attitudes remote add origin https://github.com/civic-tech-pioneer/attitudes.git",
    "git -C attitudes fetch --depth 1 origin \"$attitudes_commit\"",
    "git -C attitudes checkout --detach FETCH_HEAD",
    "rustup target add wasm32-wasip2 --toolchain stable",
    "rustup target add wasm32-wasip3 --toolchain stable",
    "bin/watane-dev\" doctor",
    "bin/watane-dev\" test",
];
const RELEASE: &[&str] = &[
    "runs-on: ubuntu-latest",
    "needs: [package-macos, package-linux]",
    "if: ${{ github.event_name == 'push' && startsWith(github.ref, 'refs/tags/') }}",
    "environment: ${{ contains(github.ref_name, '-') && 'prerelease' || 'release' }}",
    "contents: write",
    "name: macos-release",
    "path: dist-out/",
    "name: linux-release",
    "path: dist-linux/",
    "GH_TOKEN: ${{ secrets.GITHUB_TOKEN }}",
    "shell: bash",
    "set -euo pipefail",
    "version=${GITHUB_REF_NAME#v}",
    "curl -fsSL https://github.com/civic-tech-pioneer/watane/releases/latest/download/install.sh | sh",
    "curl -fsSL https://github.com/civic-tech-pioneer/watane/releases/download/v${version}/install.sh | sh",
    "https://github.com/civic-tech-pioneer/watane/blob/v${version}/install/TECHNICAL.md#62-the-text",
    "cat dist-linux/SHA256SUMS >> dist-out/SHA256SUMS",
    "prerelease=false",
    "[[ $version != *-* ]] || prerelease=true",
    "gh release create \"$GITHUB_REF_NAME\"",
    "--repo \"$GITHUB_REPOSITORY\" --draft --title \"watane $version\"",
    "--notes-file release-notes.md --prerelease=\"$prerelease\"",
    "\"dist-out/watane-$version-aarch64-apple-darwin.tar.gz\"",
    "\"dist-linux/watane-$version-x86_64-unknown-linux-gnu.tar.gz\"",
    "dist-out/SHA256SUMS dist-out/install.sh",
    "gh api \"repos/$GITHUB_REPOSITORY/releases?per_page=100\"",
    "jq -er --arg tag \"$GITHUB_REF_NAME\"",
    "gh api -X PATCH \"repos/$GITHUB_REPOSITORY/releases/$release_id\" -F draft=false",
];

fn sections(text: &str) -> (&str, Vec<(&str, &str)>) {
    let (top, jobs) = text.split_once("\njobs:\n").unwrap_or((text, ""));
    let headers: Vec<_> =
        jobs.match_indices("  ")
            .filter_map(|(offset, _)| {
                if offset != 0 && jobs.as_bytes()[offset - 1] != b'\n' {
                    return None;
                }
                let line = jobs[offset..].lines().next()?;
                (line.starts_with("  ") && !line.starts_with("   ") && line.ends_with(':'))
                    .then_some((offset, &line[2..line.len() - 1], line.len()))
            })
            .collect();
    let found = headers
        .iter()
        .enumerate()
        .map(|(index, (offset, name, len))| {
            let start = offset + len + 1;
            let end = headers
                .get(index + 1)
                .map(|(next, _, _)| next - 1)
                .unwrap_or(jobs.len());
            (*name, &jobs[start..end])
        })
        .collect();
    (top, found)
}

fn violations(text: &str) -> Vec<String> {
    let mut errors = Vec::new();
    let bytes = text.as_bytes();
    if bytes
        .iter()
        .enumerate()
        .any(|(i, b)| *b == b'\r' && bytes.get(i + 1) != Some(&b'\n'))
        || text
            .chars()
            .any(|c| matches!(c, '\u{85}' | '\u{2028}' | '\u{2029}'))
    {
        errors.push("non-LF line separator in release workflow".into());
    }
    let (top, jobs) = sections(text);
    let expected = [
        "package-macos",
        "package-linux",
        "test-linux-archive",
        "release",
    ];
    if jobs.iter().map(|(name, _)| *name).collect::<Vec<_>>() != expected {
        errors.push("exactly four release jobs in order".into());
    }
    let jobs_text = text.split_once("\njobs:\n").map_or("", |(_, j)| j);
    for line in jobs_text.lines() {
        if line.starts_with("  ")
            && !line.starts_with("   ")
            && !expected.iter().any(|name| line == format!("  {name}:"))
        {
            errors.push(format!("unexpected job line: {line}"));
        }
    }
    for (scope, body, required) in [
        ("top", top, TOP),
        (
            "package-macos",
            jobs.iter()
                .find(|(n, _)| *n == "package-macos")
                .map(|(_, b)| *b)
                .unwrap_or(""),
            PACKAGE,
        ),
        (
            "package-linux",
            jobs.iter()
                .find(|(n, _)| *n == "package-linux")
                .map(|(_, b)| *b)
                .unwrap_or(""),
            LINUX,
        ),
        (
            "test-linux-archive",
            jobs.iter()
                .find(|(n, _)| *n == "test-linux-archive")
                .map(|(_, b)| *b)
                .unwrap_or(""),
            GATE,
        ),
        (
            "release",
            jobs.iter()
                .find(|(n, _)| *n == "release")
                .map(|(_, b)| *b)
                .unwrap_or(""),
            RELEASE,
        ),
    ] {
        let normalized = lines(body);
        for needle in required {
            let present = if needle.starts_with('#') {
                body.contains(needle)
            } else {
                normalized.contains(needle)
            };
            if !present {
                errors.push(format!("{scope}: missing {needle}"));
            }
        }
    }
    let gate = lines(
        jobs.iter()
            .find(|(name, _)| *name == "test-linux-archive")
            .map(|(_, body)| *body)
            .unwrap_or(""),
    );
    if gate
        .lines()
        .filter(|line| line.contains("git ") && line.contains(" fetch "))
        .count()
        != 1
        || gate.contains("--branch main")
    {
        errors.push("test-linux-archive must fetch attitudes only at the pinned commit".into());
    }
    let trigger_lines = top
        .split_once("\non:\n")
        .map(|(_, on)| on.split("\n\n").next().unwrap_or(""))
        .unwrap_or("");
    let trigger_headers: Vec<_> = trigger_lines
        .lines()
        .filter(|line| line.starts_with("  ") && !line.starts_with("   "))
        .map(str::trim)
        .collect();
    if trigger_headers != ["push:", "workflow_dispatch: {}", "pull_request:"]
        || lines(trigger_lines).lines().collect::<Vec<_>>()
            != [
                "push:",
                "tags: ['v[0-9]+.[0-9]+.[0-9]+*']",
                "workflow_dispatch: {}",
                "pull_request:",
                "branches: [main]",
            ]
    {
        errors.push("only tag push, inputless dispatch and PR to main triggers".into());
    }
    if text.contains("true || git merge-base --is-ancestor") {
        errors.push("ancestor check bypassed".into());
    }
    for line in text.lines().map(str::trim) {
        if line.starts_with('#') {
            continue;
        }
        if line.contains("cache:")
            || line.contains("cache/")
            || line.contains("rust-cache")
            || line.contains("actions/cache")
            || line.contains("setup-")
            || line.starts_with("inputs:")
            || line.starts_with("pull_request_target")
            || line.starts_with("schedule:")
            || line.contains("secrets.") && !line.contains("secrets.GITHUB_TOKEN")
        {
            errors.push(format!("forbidden workflow input: {line}"));
        }
    }
    let action_pattern = [
        "actions/checkout",
        "actions/upload-artifact",
        "actions/checkout",
        "actions/upload-artifact",
        "actions/download-artifact",
        "actions/download-artifact",
        "actions/download-artifact",
    ];
    let actions: Vec<_> = text
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            line.strip_prefix("- uses: ")
                .or_else(|| line.strip_prefix("uses: "))
        })
        .collect();
    if actions.len() != action_pattern.len() {
        errors.push("unexpected actions".into());
    }
    for (line, expected_name) in actions.iter().zip(action_pattern) {
        let (reference, comment) = line.split_once(" # ").unwrap_or((line, ""));
        let (name, sha) = reference.split_once('@').unwrap_or((reference, ""));
        let version = match expected_name {
            "actions/checkout" => "v7.0.1",
            "actions/upload-artifact" => "v7.0.2",
            _ => "v8.0.2",
        };
        if name != expected_name
            || sha.len() != 40
            || !sha.bytes().all(|b| b.is_ascii_hexdigit())
            || comment != version
        {
            errors.push(format!(
                "action must be SHA pinned with tag comment: {line}"
            ));
        }
    }
    for (name, body) in &jobs {
        if *name != "release"
            && (body.contains("write")
                || body.contains("secrets.")
                || body.contains("persist-credentials: true"))
        {
            errors.push(format!(
                "{name} must be read only without secrets or credentials"
            ));
        }
        if *name == "release" {
            if body.contains("actions/checkout") {
                errors.push("publisher must not checkout".into());
            }
            for line in body.lines().map(str::trim) {
                let command = line.strip_prefix("run: ").unwrap_or(line);
                if command.starts_with("cargo ")
                    || command.starts_with("sh ")
                    || command.starts_with("bash ")
                    || command.starts_with("./")
                {
                    errors.push("publisher must not run repository code".into());
                }
            }
        }
    }
    for (name, body) in &jobs {
        if !matches!(*name, "package-macos" | "package-linux") {
            continue;
        }
        let normalized = lines(body);
        if normalized.contains("continue-on-error:") {
            errors.push(format!(
                "{name}: continue-on-error is forbidden in a package job"
            ));
        }
        if normalized.contains("set +e") {
            errors.push(format!("{name}: set +e is forbidden in a package job"));
        }
        for shell in lines(top)
            .lines()
            .chain(normalized.lines())
            .filter_map(|line| line.strip_prefix("shell: "))
        {
            if shell != "bash" {
                errors.push(format!(
                    "{name}: custom shell is forbidden in a package job: {shell}"
                ));
            }
        }
        for variable in [
            "CARGO_TARGET_DIR",
            "CARGO_BUILD_TARGET_DIR",
            "RUSTFLAGS",
            "CARGO_ENCODED_RUSTFLAGS",
        ] {
            if normalized.contains(variable) || lines(top).contains(variable) {
                errors.push(format!(
                    "{name}: {variable} is forbidden in a package job or workflow env"
                ));
            }
        }
        let commands: Vec<_> = normalized.lines().collect();
        let builds: Vec<_> = commands
            .iter()
            .enumerate()
            .filter(|(_, line)| cargo_build_command(line))
            .collect();
        let prefix = if *name == "package-macos" {
            "MACOSX_DEPLOYMENT_TARGET=14.0 "
        } else {
            ""
        };
        let expected_dev = format!(
            "{prefix}cargo build --release --locked -p watane-dev --no-default-features --features fake-claude"
        );
        let dev_builds: Vec<_> = builds
            .iter()
            .filter(|(_, line)| line.split_whitespace().any(|word| word == "watane-dev"))
            .collect();
        if dev_builds.len() != 1 || *dev_builds[0].1 != expected_dev {
            errors.push(format!(
                "{name}: exactly one canonical watane-dev build required"
            ));
        }
        if let Some((last_build, _)) = builds.last() {
            if commands.get(*last_build) != Some(&expected_dev.as_str())
                || commands.get(last_build + 1)
                    != Some(&"python3 .github/scripts/release-dev-features.py")
            {
                errors.push(format!(
                    "{name}: watane-dev build must be last and followed by guard"
                ));
            }
        } else {
            errors.push(format!("{name}: no cargo build"));
        }
    }
    let mac = jobs
        .iter()
        .find(|(n, _)| *n == "package-macos")
        .map(|(_, b)| *b)
        .unwrap_or("");
    let mac_lines = lines(mac);
    let tauri_locked = mac_lines.lines().any(|line| {
        let words: Vec<_> = line.split_whitespace().collect();
        words.starts_with(&["cargo", "tauri", "build", "--bundles", "app"])
            && words.ends_with(&["--", "--locked"])
    });
    if !tauri_locked {
        errors.push("Tauri's build command must pass -- --locked".into());
    }
    let linux_lines = lines(
        jobs.iter()
            .find(|(n, _)| *n == "package-linux")
            .map(|(_, b)| *b)
            .unwrap_or(""),
    );
    for (name, body, steps) in [
        (
            "package-macos",
            mac_lines.as_str(),
            &[
                "actions/checkout@",
                "id: version",
                "rustc --version",
                "cargo build --release --locked",
                "cargo install tauri-cli",
                "cargo tauri build --bundles app",
                "install/package.sh",
                "sh install/tests/clean_mac.sh",
                "actions/upload-artifact@",
            ] as &[_],
        ),
        (
            "package-linux",
            linux_lines.as_str(),
            &[
                "actions/checkout@",
                "cargo build --release --locked",
                "install/package.sh",
                "actions/upload-artifact@",
            ] as &[_],
        ),
    ] {
        let mut previous = 0;
        for step in steps {
            match body.find(step) {
                Some(position) if position >= previous => previous = position,
                _ => errors.push(format!("{name}: missing or out-of-order step: {step}")),
            }
        }
    }
    let release = lines(
        jobs.iter()
            .find(|(n, _)| *n == "release")
            .map(|(_, b)| *b)
            .unwrap_or(""),
    );
    if release.lines().last() != RELEASE.last().copied() {
        errors.push("publishing the draft must be last".into());
    }
    errors
}

fn inst_s29_checks(yaml: &str) {
    let errors = violations(yaml);
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

#[test]
fn ac3_short_origin_main_ref_is_rejected() {
    let original = read(".github/workflows/release.yml");
    let broken = original.replace("refs/remotes/origin/main", "origin/main");
    assert!(
        violations(&broken)
            .iter()
            .any(|error| error.contains("refs/remotes/origin/main")),
        "accepted the ambiguous origin/main ref"
    );
}

#[test]
fn ac1_inst_s29_release_workflow_obeys_contract() {
    let errors = violations(&read(".github/workflows/release.yml"));
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

#[test]
fn adv_s462_release_dev_build_cannot_bring_fake_host_back() {
    let original = read(".github/workflows/release.yml");
    let line =
        "cargo build --release --locked -p watane-dev --no-default-features --features fake-claude";
    let guard = "python3 .github/scripts/release-dev-features.py\n";
    let cases = [
        (
            "fake-host added",
            original.replace(line, &format!("{line},fake-host")),
        ),
        (
            "default rebuild after guard",
            original.replace(
                guard,
                &format!("{guard}          cargo build --release --locked -p watane-dev\n"),
            ),
        ),
        (
            "dev back on the first line",
            original.replace(
                "-p watane-host -p watane-node -p watane-dist\n",
                "-p watane-host -p watane-node -p watane-dist -p watane-dev\n",
            ),
        ),
    ];
    let mut accepted = Vec::new();
    for (name, broken) in cases {
        assert_ne!(broken, original, "{name}: no change made");
        if violations(&broken).is_empty() {
            accepted.push(name);
        }
    }
    assert!(accepted.is_empty(), "accepted {}", accepted.join(", "));
}

#[test]
fn s468_package_jobs_reject_other_cargo_commands_and_build_redirects() {
    let original = read(".github/workflows/release.yml");
    let guard = "python3 .github/scripts/release-dev-features.py\n";
    for command in [
        "cargo +stable build --release -p watane-dev",
        "cargo b --release -p watane-dev",
        "cargo rustc --bin watane-dev",
        "cargo --locked build -p watane-dev",
        "cargo  build -p watane-dev",
    ] {
        let broken = original.replacen(guard, &format!("{guard}          {command}\n"), 1);
        assert_ne!(broken, original, "{command}: no mutation made");
        let errors = violations(&broken);
        assert!(
            errors
                .iter()
                .any(|error| error.contains("watane-dev build")),
            "accepted {command}: {errors:?}"
        );
    }
    for variable in [
        "CARGO_TARGET_DIR",
        "CARGO_BUILD_TARGET_DIR",
        "RUSTFLAGS",
        "CARGO_ENCODED_RUSTFLAGS",
    ] {
        let broken = original.replacen(
            guard,
            &format!("          {variable}: /tmp/other\n{guard}"),
            1,
        );
        assert_ne!(broken, original, "{variable}: no mutation made");
        let errors = violations(&broken);
        assert!(
            errors.iter().any(|error| error.contains(variable)),
            "accepted {variable}: {errors:?}"
        );
    }
}

#[test]
fn regress_s468_every_cargo_command_on_a_line_is_classified() {
    let original = read(".github/workflows/release.yml");
    let guard = "python3 .github/scripts/release-dev-features.py\n";
    for command in [
        "cd dev && cargo build --release",
        "time cargo build --release -p watane-dev",
        "(cargo build --release -p watane-dev)",
        "env FOO=bar cargo build --release -p watane-dev",
        "env -i FOO=bar cargo build --release -p watane-dev",
        "env -u RUSTFLAGS cargo build --release -p watane-dev",
        "time -p cargo build --release -p watane-dev",
        "FOO=bar cargo build --release -p watane-dev",
        "cargo install tauri-cli --version '=2.12.4' --locked && cargo build -p watane-dev",
        "cargo --version || cargo build -p watane-dev",
        "cargo --version; cargo build -p watane-dev",
        "cargo --version | cargo build -p watane-dev",
    ] {
        let broken = original.replacen(guard, &format!("{guard}          {command}\n"), 1);
        assert_ne!(broken, original, "{command}: no mutation made");
        let errors = violations(&broken);
        assert!(!errors.is_empty(), "accepted {command}");
    }
    let step = "      - name: Install pinned Tauri CLI\n";
    let broken = original.replacen(
        step,
        &format!("      - run: cargo build --release -p watane-dev\n{step}"),
        1,
    );
    assert_ne!(broken, original, "new step: no mutation made");
    assert!(!violations(&broken).is_empty(), "accepted a new step");
}

#[test]
fn regress_s468_workflow_env_redirect_reaches_package_jobs() {
    let original = read(".github/workflows/release.yml");
    for variable in [
        "CARGO_TARGET_DIR",
        "CARGO_BUILD_TARGET_DIR",
        "RUSTFLAGS",
        "CARGO_ENCODED_RUSTFLAGS",
    ] {
        let broken = original.replacen(
            "permissions: {}\n",
            &format!("permissions: {{}}\nenv:\n  {variable}: /tmp/other\n"),
            1,
        );
        assert_ne!(broken, original, "{variable}: no mutation made");
        assert!(
            violations(&broken)
                .iter()
                .any(|error| error.contains(variable)),
            "accepted workflow env {variable}"
        );
    }
}

#[test]
fn regress_s468_package_jobs_refuse_continue_on_error() {
    let original = read(".github/workflows/release.yml");
    for step in ["Build programs", "Package", "Package Linux archive"] {
        let needle = format!("      - name: {step}\n");
        let broken = original.replacen(
            &needle,
            &format!("{needle}        continue-on-error: true\n"),
            1,
        );
        assert_ne!(broken, original, "{step}: no mutation made");
        assert!(
            violations(&broken)
                .iter()
                .any(|error| error.contains("continue-on-error")),
            "accepted continue-on-error in {step}"
        );
    }
    for job in ["package-macos", "package-linux"] {
        let needle = format!("  {job}:\n");
        let broken = original.replacen(
            &needle,
            &format!("{needle}    continue-on-error: true\n"),
            1,
        );
        assert_ne!(broken, original, "{job}: no mutation made");
        assert!(
            violations(&broken)
                .iter()
                .any(|error| error.contains("continue-on-error")),
            "accepted job-level continue-on-error in {job}"
        );
    }
}

#[test]
fn adv_s468_named_uses_step_after_guard() {
    let original = read(".github/workflows/release.yml");
    let step = "      - name: Install pinned Tauri CLI\n";
    for action in ["./.github/actions/build-dev", "someone/action@main"] {
        let broken = original.replacen(
            step,
            &format!("      - name: Rebuild dev\n        uses: {action}\n{step}"),
            1,
        );
        assert_ne!(broken, original, "{action}: no mutation made");
        assert!(
            violations(&broken).iter().any(|error| {
                error.contains("unexpected actions") || error.contains("action must be SHA pinned")
            }),
            "accepted named uses step {action}"
        );
    }
}

#[test]
fn adv_s468_set_plus_e_swallows_guard() {
    let original = read(".github/workflows/release.yml");
    let insert_in_job = |job: &str, needle: &str, addition: &str| {
        let header = format!("  {job}:\n");
        let job_start = original.find(&header).expect("package job");
        let after =
            job_start + original[job_start..].find(needle).expect("job step") + needle.len();
        format!("{}{addition}{}", &original[..after], &original[after..])
    };
    for job in ["package-macos", "package-linux"] {
        let broken = insert_in_job(
            job,
            "      - name: Build programs\n        run: |\n",
            "          set +e\n",
        );
        assert!(
            violations(&broken)
                .iter()
                .any(|error| error.contains("set +e")),
            "accepted set +e in {job}"
        );
    }
}

#[test]
fn adv_s468_non_errexit_shell_swallows_guard() {
    let original = read(".github/workflows/release.yml");
    for job in ["package-macos", "package-linux"] {
        let header = format!("  {job}:\n");
        let job_start = original.find(&header).expect("package job");
        let step = "      - name: Build programs\n";
        let after = job_start + original[job_start..].find(step).expect("job step") + step.len();
        let broken = format!(
            "{}        shell: bash {{0}}\n{}",
            &original[..after],
            &original[after..]
        );
        assert!(
            violations(&broken)
                .iter()
                .any(|error| error.contains("shell")),
            "accepted non-errexit step shell in {job}"
        );
        let broken = original.replacen(
            &header,
            &format!("{header}    defaults:\n      run:\n        shell: bash {{0}}\n"),
            1,
        );
        assert!(
            violations(&broken)
                .iter()
                .any(|error| error.contains("shell")),
            "accepted non-errexit job default shell in {job}"
        );
    }
    let broken = original.replacen(
        "permissions: {}\n",
        "permissions: {}\ndefaults:\n  run:\n    shell: bash {0}\n",
        1,
    );
    assert!(
        violations(&broken)
            .iter()
            .any(|error| error.contains("shell")),
        "accepted non-errexit workflow default shell"
    );
}

#[cfg(unix)] // Runs the POSIX publisher script with an executable sh fixture.
#[test]
fn ac1_publisher_uploads_a_draft_then_publishes_stable_and_prerelease() {
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;

    let workflow = read(".github/workflows/release.yml");
    let script = workflow
        .rsplit_once("        run: |\n")
        .expect("publisher")
        .1;
    let script = script
        .lines()
        .map(|line| line.strip_prefix("          ").unwrap_or(line))
        .collect::<Vec<_>>()
        .join("\n");
    let fixture = tempfile::tempdir().expect("fixture");
    let gh = fixture.path().join("gh");
    fs::write(
        &gh,
        "#!/bin/sh\nprintf 'CALL\\n' >> calls\nprintf '<%s>\\n' \"$@\" >> calls\nif [ \"$1\" = api ] && [ \"$2\" = \"repos/$GITHUB_REPOSITORY/releases?per_page=100\" ]; then\n  printf '%s\\n' \"$RELEASE_LIST\"\nfi\n",
    )
    .expect("fake gh");
    fs::set_permissions(&gh, fs::Permissions::from_mode(0o755)).expect("chmod");
    for version in ["0.1.0", "0.2.0-rc1"] {
        let calls = fixture.path().join("calls");
        if calls.exists() {
            fs::remove_file(&calls).expect("clear calls");
        }
        fs::create_dir_all(fixture.path().join("dist-out")).expect("mac artifact");
        fs::create_dir_all(fixture.path().join("dist-linux")).expect("linux artifact");
        fs::write(
            fixture.path().join("dist-out/SHA256SUMS"),
            format!("macsum  watane-{version}-aarch64-apple-darwin.tar.gz\n"),
        )
        .expect("mac sums");
        fs::write(
            fixture.path().join("dist-linux/SHA256SUMS"),
            format!("linuxsum  watane-{version}-x86_64-unknown-linux-gnu.tar.gz\n"),
        )
        .expect("linux sums");
        let output = Command::new("/bin/bash")
            .args(["-c", &script])
            .current_dir(fixture.path())
            .env_clear()
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", fixture.path().display()),
            )
            .env("GITHUB_REF_NAME", format!("v{version}"))
            .env("GITHUB_REPOSITORY", "civic-tech-pioneer/watane")
            .env(
                "RELEASE_LIST",
                format!(
                    "[{{\"id\":42,\"tag_name\":\"v0.0.1\",\"draft\":true}},{{\"id\":73,\"tag_name\":\"v{version}\",\"draft\":true}}]"
                ),
            )
            .output()
            .expect("publisher fixture");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let recorded_calls = fs::read_to_string(&calls).expect("calls");
        let expected = format!(
            "CALL\n<release>\n<create>\n<v{version}>\n<--repo>\n<civic-tech-pioneer/watane>\n<--draft>\n<--title>\n<watane {version}>\n<--notes-file>\n<release-notes.md>\n<--prerelease={}>\n<dist-out/watane-{version}-aarch64-apple-darwin.tar.gz>\n<dist-linux/watane-{version}-x86_64-unknown-linux-gnu.tar.gz>\n<dist-out/SHA256SUMS>\n<dist-out/install.sh>\nCALL\n<api>\n<repos/civic-tech-pioneer/watane/releases?per_page=100>\nCALL\n<api>\n<-X>\n<PATCH>\n<repos/civic-tech-pioneer/watane/releases/73>\n<-F>\n<draft=false>\n",
            version.contains('-')
        );
        assert_eq!(recorded_calls, expected);
        assert_eq!(
            fs::read_to_string(fixture.path().join("dist-out/SHA256SUMS")).expect("published sums"),
            format!(
                "macsum  watane-{version}-aarch64-apple-darwin.tar.gz\nlinuxsum  watane-{version}-x86_64-unknown-linux-gnu.tar.gz\n"
            )
        );
        let notes = fs::read_to_string(fixture.path().join("release-notes.md")).expect("notes");
        assert!(notes.contains(&format!("/download/v{version}/install.sh | sh")));
        assert!(notes.contains("This version (macOS, Apple silicon):"));
        assert!(
            notes.contains("The Linux archive is CLI only, for mod CI; it has no Linux installer.")
        );
        assert!(notes.contains("```sh\n"));
        assert!(notes.contains("#62-the-text"));

        // A published release for the tag does not count as a draft candidate.
        fs::remove_file(&calls).expect("clear calls");
        let output = Command::new("/bin/bash")
            .args(["-c", &script])
            .current_dir(fixture.path())
            .env_clear()
            .env("PATH", format!("{}:/usr/bin:/bin", fixture.path().display()))
            .env("GITHUB_REF_NAME", format!("v{version}"))
            .env("GITHUB_REPOSITORY", "civic-tech-pioneer/watane")
            .env(
                "RELEASE_LIST",
                format!(
                    "[{{\"id\":42,\"tag_name\":\"v{version}\",\"draft\":false}},{{\"id\":73,\"tag_name\":\"v{version}\",\"draft\":true}}]"
                ),
            )
            .output()
            .expect("publisher fixture with published release");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(fs::read_to_string(&calls).expect("calls"), expected);

        // Two matching drafts are ambiguous: fail closed before any PATCH.
        fs::remove_file(&calls).expect("clear calls");
        let output = Command::new("/bin/bash")
            .args(["-c", &script])
            .current_dir(fixture.path())
            .env_clear()
            .env("PATH", format!("{}:/usr/bin:/bin", fixture.path().display()))
            .env("GITHUB_REF_NAME", format!("v{version}"))
            .env("GITHUB_REPOSITORY", "civic-tech-pioneer/watane")
            .env(
                "RELEASE_LIST",
                format!(
                    "[{{\"id\":42,\"tag_name\":\"v{version}\",\"draft\":true}},{{\"id\":73,\"tag_name\":\"v{version}\",\"draft\":true}}]"
                ),
            )
            .output()
            .expect("publisher fixture with duplicate drafts");
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("expected exactly one draft"));
        assert!(
            !fs::read_to_string(&calls)
                .expect("calls")
                .contains("<PATCH>")
        );
    }
}

#[test]
fn ac2_each_required_rule_rejects_a_broken_copy() {
    let original = read(".github/workflows/release.yml");
    inst_s29_checks(&original);
    let (top, jobs) = sections(&original);
    for (scope, body, required) in [
        ("top", top, TOP),
        ("package-macos", jobs[0].1, PACKAGE),
        ("package-linux", jobs[1].1, LINUX),
        ("test-linux-archive", jobs[2].1, GATE),
        ("release", jobs[3].1, RELEASE),
    ] {
        for needle in required {
            let broken_scope = body.replacen(needle, "BROKEN", 1);
            assert_ne!(
                body, broken_scope,
                "mutation did not apply in {scope}: {needle}"
            );
            let broken = original.replacen(body, &broken_scope, 1);
            assert!(
                !violations(&broken).is_empty(),
                "accepted missing {scope} rule: {needle}"
            );
        }
    }
}

#[test]
fn adv_s501_second_fetch_unpins_attitudes() {
    let original = read(".github/workflows/release.yml");
    let anchor = "git -C attitudes checkout --detach FETCH_HEAD\n";
    for extra in [
        "git -C attitudes fetch --depth 1 origin main && git -C attitudes checkout --detach FETCH_HEAD",
        "git clone --depth 1 --branch main https://github.com/civic-tech-pioneer/attitudes.git moving-attitudes",
    ] {
        let changed = original.replacen(anchor, &format!("{anchor}          {extra}\n"), 1);
        assert_ne!(changed, original, "archive gate checkout anchor missing");
        assert!(
            !violations(&changed).is_empty(),
            "archive gate accepted moving attitudes: {extra}"
        );
    }
}

#[test]
fn ac2_unsafe_additions_and_substitutions_are_rejected() {
    let original = read(".github/workflows/release.yml");
    for (from, to) in [
        ("persist-credentials: false", "persist-credentials: true"),
        ("contents: read", "contents: write"),
        (
            "workflow_dispatch: {}",
            "workflow_dispatch:\n    inputs:\n      publish:\n        type: boolean",
        ),
        ("permissions: {}", "permissions: {contents: write}"),
        ("-- --locked", "--"),
        ("-- --locked", "--\n      - run: echo -- --locked"),
        ("|| 'release' }}", "|| 'staging' }}"),
        (
            "&& 'prerelease' || 'release' }}",
            "&& 'prerelease' || 'prerelease' }}",
        ),
        ("contains(github.ref_name, '-')", "true"),
        ("steps:\n", "steps:\n      - uses: actions/cache@v4\n"),
        ("steps:\n", "steps:\n      - uses: Swatinem/rust-cache@v2\n"),
        ("fetch-depth: 0", "fetch-depth: 0\n          cache: cargo"),
        (
            "workflow_dispatch: {}",
            "workflow_dispatch: {}\n  pull_request_target: {}",
        ),
        (
            "GH_TOKEN:",
            "OTHER: ${{ secrets.RELEASE_TOKEN }}\n          GH_TOKEN:",
        ),
        (
            "version=${GITHUB_REF_NAME#v}",
            "cargo build\n          version=${GITHUB_REF_NAME#v}",
        ),
        (
            "version=${GITHUB_REF_NAME#v}",
            "sh install/package.sh\n          version=${GITHUB_REF_NAME#v}",
        ),
        (
            "version=${GITHUB_REF_NAME#v}",
            "./install/package.sh\n          version=${GITHUB_REF_NAME#v}",
        ),
        ("jobs:\n", "jobs:\n  extra:\n    runs-on: ubuntu-latest\n"),
    ] {
        assert!(original.contains(from), "mutation anchor: {from}");
        assert!(
            !violations(&original.replacen(from, to, 1)).is_empty(),
            "accepted {to}"
        );
    }
    for line in original.lines().filter(|line| line.contains("- uses:")) {
        let (action, _) = line.split_once('@').expect("pin");
        let broken = original.replacen(line, &format!("{action}@v7 # v7"), 1);
        assert!(!violations(&broken).is_empty(), "accepted tag: {action}");
        let (pin, _) = line.split_once(" # ").expect("tag comment");
        let stale = original.replacen(line, &format!("{pin} # v4"), 1);
        assert!(
            !violations(&stale).is_empty(),
            "accepted stale comment: {line}"
        );
    }
    assert!(!violations(&format!("{original}\n          echo too-late\n")).is_empty());
}

#[test]
#[allow(non_snake_case, reason = "adversary test name includes the slice ID")]
fn adv_S267_inst_s29_rejects_unsafe_mutations() {
    let yaml = read(".github/workflows/release.yml");
    for (from, to) in [
        ("persist-credentials: false", "persist-credentials: true"),
        (
            "git merge-base --is-ancestor",
            "true || git merge-base --is-ancestor",
        ),
        ("--version '=2.12.4' ", ""),
        ("-- --locked", "--"),
        (
            "cat dist-linux/SHA256SUMS >> dist-out/SHA256SUMS\n",
            "cat dist-linux/SHA256SUMS >> dist-out/SHA256SUMS\n          sh dist-linux/hook.sh\n",
        ),
        (
            "  workflow_dispatch: {}\n",
            "  workflow_dispatch: {}\n  pull_request_target:\n    branches: [main]\n",
        ),
        (
            "GH_TOKEN: ${{ secrets.GITHUB_TOKEN }}\n",
            "GH_TOKEN: ${{ secrets.GITHUB_TOKEN }}\n          PAT: ${{ secrets.RELEASE_PAT }}\n",
        ),
        (
            "jobs:\n",
            "jobs:\n  extra:\n    runs-on: ubuntu-latest\n    permissions:\n      contents: write\n    steps:\n      - run: cargo build\n",
        ),
    ] {
        assert!(yaml.contains(from), "anchor {from}");
        let broken = yaml.replacen(from, to, 1);
        assert!(!violations(&broken).is_empty(), "INST-S-29 accepted: {to}");
    }
}

#[test]
fn regress_s267_technical_7_1_names_every_release_trigger() {
    let yaml = read(".github/workflows/release.yml");
    let spec = read("install/TECHNICAL.md");
    let block = spec
        .split("### 7.1 Trigger and runner")
        .nth(1)
        .and_then(|s| s.split("```yaml\n").nth(1))
        .and_then(|s| s.split("```").next())
        .expect("7.1 yaml");
    let on = yaml
        .split("\non:\n")
        .nth(1)
        .and_then(|s| s.split("\n\n").next())
        .expect("on:");
    for line in on
        .lines()
        .filter(|l| l.starts_with("  ") && !l.starts_with("   "))
    {
        let trigger = line.trim().split(':').next().unwrap();
        assert!(
            block.contains(&format!("{trigger}:")),
            "7.1 does not name trigger {trigger}"
        );
    }
    assert!(
        !spec.contains("it triggers only on tags and by hand") || !yaml.contains("pull_request:")
    );
}

#[test]
fn build_jobs_grant_no_other_write_scope() {
    let original = read(".github/workflows/release.yml");
    for (job, from) in [
        ("package-macos", "  package-macos:\n"),
        ("package-linux", "  package-linux:\n"),
        ("test-linux-archive", "  test-linux-archive:\n"),
    ] {
        let at = original.find(from).expect(job) + from.len();
        let anchor = at
            + original[at..].find("      contents: read\n").expect("perm")
            + "      contents: read\n".len();
        for extra in [
            "      id-token: write\n",
            "      actions: write\n",
            "      packages: write\n",
        ] {
            let mut broken = original.clone();
            broken.insert_str(anchor, extra);
            assert!(
                !violations(&broken).is_empty(),
                "accepted {job} with {extra}"
            );
        }
    }
    let all = original.replacen(
        "  package-linux:\n    runs-on: ubuntu-latest\n    permissions:\n      contents: read\n",
        "  package-linux:\n    runs-on: ubuntu-latest\n    permissions: write-all # contents: read\n", 1);
    assert!(!violations(&all).is_empty(), "accepted write-all");
}

const ADV_CR_JOB: &str = "# note\r  evil:\r    runs-on: ubuntu-latest\r    permissions: write-all\r    steps:\r      - run: cargo build\n";

#[test]
fn adv_s267_cr_job_before_first_header() {
    let original = read(".github/workflows/release.yml");
    let broken = original.replacen("\njobs:\n", &format!("\njobs:\n{ADV_CR_JOB}"), 1);
    assert_ne!(broken, original);
    assert!(
        !violations(&broken).is_empty(),
        "accepted CR-hidden write-all job before package-macos"
    );
}

#[test]
fn adv_s267_cr_job_after_release() {
    let original = read(".github/workflows/release.yml");
    let broken = format!("{original}{ADV_CR_JOB}");
    assert_ne!(broken, original);
    assert!(
        !violations(&broken).is_empty(),
        "accepted CR-hidden write-all job after release"
    );
}

#[test]
fn extra_job_header_in_any_form_is_rejected() {
    let original = read(".github/workflows/release.yml");
    for header in [
        "  evil: {runs-on: ubuntu-latest, steps: [{run: cargo build}]}\n\n",
        "  evil: # extra\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo hi\n\n",
    ] {
        let broken = original.replacen(
            "  package-linux:\n",
            &format!("{header}  package-linux:\n"),
            1,
        );
        assert!(
            !violations(&broken).is_empty(),
            "accepted extra job: {header}"
        );
    }
}

#[test]
fn ac4_readme_shows_install_and_no_toolchain_commands() {
    let readme = read("README.md");
    assert!(readme.contains("Install (macOS, Apple silicon)"));
    let command = "curl -fsSL https://github.com/civic-tech-pioneer/watane/releases/latest/download/install.sh | sh";
    assert!(readme.contains(command));
    assert!(readme.contains(&format!("{command} -s -- --no-toolchain")));
    assert!(readme.contains("](install/FUNCTIONAL.md)"));
}

#[test]
fn s429_disposable_controller_keeps_credentials_out_of_prep() {
    let release = read("dist/release-proof/controller/.github/workflows/watane-release.yml");
    let manage = read("dist/release-proof/controller/.github/workflows/watane-control-manage.yml");
    assert!(release.contains("permissions: {}"));
    for workflow in [&release, &manage] {
        assert!(workflow.contains("group: watane-release-${{ github.repository }}"));
        assert!(workflow.contains("cancel-in-progress: false"));
        assert!(!workflow.contains("actions/cache"));
    }
    let admit = release
        .split("  admit:\n")
        .nth(1)
        .unwrap()
        .split("  prep:\n")
        .next()
        .unwrap();
    assert!(admit.contains("permissions: {contents: read, actions: read, checks: read}"));
    assert!(!admit.contains("write-all"));
    let prep = release
        .split("  prep:\n")
        .nth(1)
        .unwrap()
        .split("  sign:\n")
        .next()
        .unwrap();
    assert!(prep.contains("permissions: {contents: read}"));
    assert!(!prep.contains("environment:"));
    assert!(!prep.contains("secrets."));
    assert!(prep.contains("controller/tools/vendor"));
    assert!(!prep.contains("source/tools/vendor"));
    let publish = release
        .split("  sign:\n")
        .nth(1)
        .unwrap()
        .split("  deploy:\n")
        .next()
        .unwrap();
    assert!(publish.contains("!cancelled() && needs.admit.result == 'success' && (needs.prep.result == 'success' || inputs.resume)"));
    assert!(publish.contains("environment: watane-release"));
    assert_eq!(
        publish
            .matches("secrets.WATANE_RELEASE_IDENTITY_B64")
            .count(),
        1
    );
    assert!(publish.contains("Sign only the durable reservation"));
    let reserve = publish
        .split("      - name: Reserve exact release\n")
        .nth(1)
        .unwrap()
        .split("      - name: Sign only the durable reservation\n")
        .next()
        .unwrap();
    let sign = publish
        .split("      - name: Sign only the durable reservation\n")
        .nth(1)
        .unwrap()
        .split("      - name: Commit signed entry and package\n")
        .next()
        .unwrap();
    let commit = publish
        .split("      - name: Commit signed entry and package\n")
        .nth(1)
        .unwrap();
    assert!(!reserve.contains("WATANE_RELEASE_IDENTITY_B64"));
    assert!(
        sign.contains("WATANE_RELEASE_IDENTITY_B64: ${{ secrets.WATANE_RELEASE_IDENTITY_B64 }}")
    );
    assert!(!commit.contains("WATANE_RELEASE_IDENTITY_B64"));
    let deploy = release.split("  deploy:\n").nth(1).unwrap();
    assert!(!deploy.contains("environment:"));
    assert!(deploy.contains("permissions: {contents: write, actions: read, pages: write}"));
    assert!(!deploy.contains("WATANE_RELEASE_IDENTITY_B64"));
    let dispatch = read("dist/release-proof/controller/.github/workflows/dispatch-proof.yml");
    assert!(!dispatch.contains("environment:"));
    assert!(!dispatch.contains("secrets."));
    assert!(dispatch.contains("permissions: {contents: read, actions: write}"));
}
