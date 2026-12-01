//! Release workflow checks for platform archives and publishing boundaries (TECHNICAL 7, INST-S-29).

use std::fs;
use std::path::Path;

fn workflow() -> String {
    fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../.github/workflows/release.yml"),
    )
    .expect("release workflow")
}

fn job<'a>(workflow: &'a str, name: &str) -> &'a str {
    let marker = format!("\n  {name}:\n");
    let rest = workflow.split_once(&marker).expect("job exists").1;
    let end = rest
        .match_indices("\n  ")
        .find(|(index, _)| {
            let line = rest[*index + 1..].lines().next().unwrap_or("");
            line.starts_with("  ") && !line.starts_with("   ") && line.ends_with(':')
        })
        .map(|(index, _)| index)
        .unwrap_or(rest.len());
    &rest[..end]
}

#[test]
fn ac1_release_builds_both_archives_and_publishes_only_after_gates() {
    let yaml = workflow();
    let mac = job(&yaml, "package-macos");
    let linux = job(&yaml, "package-linux");
    let gate = job(&yaml, "test-linux-archive");
    let release = job(&yaml, "release");
    assert!(yaml.contains("tags: ['v[0-9]+.[0-9]+.[0-9]+*']"));
    assert!(yaml.contains("workflow_dispatch: {}"));
    assert!(yaml.contains("pull_request:\n    branches: [main]"));
    assert!(yaml.contains("permissions: {}"));
    assert!(mac.contains("runs-on: macos-15"));
    assert!(mac.contains("MACOSX_DEPLOYMENT_TARGET=14.0 cargo build --release --locked"));
    assert!(mac.contains("cargo tauri build --bundles app"));
    assert!(mac.contains("install/package.sh aarch64-apple-darwin"));
    assert!(mac.contains("clean_mac.sh --from"));
    assert!(linux.contains("runs-on: ubuntu-latest"));
    assert!(
        linux
            .contains("cargo build --release --locked -p watane-host -p watane-dev -p watane-node")
    );
    assert!(linux.contains("install/package.sh x86_64-unknown-linux-gnu"));
    assert!(gate.contains("needs: package-linux"));
    assert!(gate.contains("sha256sum --check SHA256SUMS"));
    assert!(gate.contains("rustup target add wasm32-wasip2 --toolchain stable"));
    assert!(gate.contains("civic-tech-pioneer/attitudes.git attitudes"));
    assert!(gate.contains("/bin/watane-dev\" doctor"));
    assert!(gate.contains("/bin/watane-dev\" test"));
    assert!(release.contains("needs: [package-macos, package-linux, test-linux-archive]"));
    assert!(release.contains("environment: release"));
    assert!(release.contains("cat dist-linux/SHA256SUMS >> dist-out/SHA256SUMS"));
    assert!(release.contains("watane-$version-x86_64-unknown-linux-gnu.tar.gz"));
    assert!(release.contains("watane-$version-aarch64-apple-darwin.tar.gz"));
    assert!(release.contains(
        "gh release edit \"$GITHUB_REF_NAME\" --repo \"$GITHUB_REPOSITORY\" --draft=false"
    ));
    assert!(release.trim_end().ends_with("--draft=false"));
}

#[test]
fn ac2_build_jobs_cannot_publish_or_cache() {
    let yaml = workflow();
    for name in ["package-macos", "package-linux", "test-linux-archive"] {
        let body = job(&yaml, name);
        assert!(body.contains("contents: read"), "{name}");
        assert!(!body.contains("contents: write"), "{name}");
        assert!(!body.contains("cache:"), "{name}");
        assert!(!body.contains("actions/cache"), "{name}");
        assert!(!body.contains("rust-cache"), "{name}");
        assert!(!body.contains("secrets."), "{name}");
    }
    let publisher = job(&yaml, "release");
    assert!(!publisher.contains("actions/checkout"));
    assert!(!publisher.contains("cargo "));
    assert!(publisher.contains("contents: write"));
    assert!(publisher.contains("github.event_name == 'push'"));
    assert!(publisher.contains("startsWith(github.ref, 'refs/tags/')"));
    for line in yaml
        .lines()
        .filter(|line| line.trim_start().starts_with("- uses: "))
    {
        let reference = line
            .split("- uses: ")
            .nth(1)
            .unwrap()
            .split_whitespace()
            .next()
            .unwrap();
        let hash = reference.split('@').nth(1).expect("pinned action");
        assert_eq!(hash.len(), 40);
        assert!(hash.bytes().all(|byte| byte.is_ascii_hexdigit()));
    }
}
