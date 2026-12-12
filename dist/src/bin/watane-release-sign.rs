//! Protected controller signer. The identity seed is read only from the
//! participant-provisioned environment secret and is never written to disk.
use base64::Engine;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::Path;
use watane_dist::{
    ArtifactProvenance, Dist, Entry, EntryId, Link, Options, PackageId, PendingRelease,
    PublisherKey, Release, ReleasePreflight, ReleaseRef, SignError, Slug, WriterState,
    read_controller_state, sign_reserved_release,
};
use zeroize::Zeroizing;

#[derive(Clone, Deserialize)]
struct ProviderPin {
    reference: String,
    link: String,
    entry: String,
    package: String,
}

struct LivePreflight {
    pins: Vec<ProviderPin>,
    own: PublisherKey,
}
type ProviderIdentity = (PublisherKey, Slug);
type VerifiedPin = (ReleaseRef, Link, EntryId, PackageId);
fn select_provider_pins(
    wanted: &std::collections::BTreeSet<ProviderIdentity>,
    pins: &[ProviderPin],
    own_listings: &[Link],
    own: &PublisherKey,
) -> Result<Vec<VerifiedPin>, SignError> {
    if wanted.len() != pins.len() {
        return Err(SignError::Preflight("provider pin count differs".into()));
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut selected = Vec::new();
    for pin in pins {
        let reference: ReleaseRef = pin
            .reference
            .parse()
            .map_err(|_| SignError::Preflight("bad provider reference".into()))?;
        let link: Link = pin
            .link
            .parse()
            .map_err(|e| SignError::Preflight(format!("bad provider link: {e}")))?;
        let entry: EntryId = pin
            .entry
            .parse()
            .map_err(|_| SignError::Preflight("bad provider entry".into()))?;
        let package: PackageId = pin
            .package
            .parse()
            .map_err(|_| SignError::Preflight("bad provider digest".into()))?;
        let identity = (reference.publisher.clone(), reference.slug.clone());
        if !wanted.contains(&identity)
            || !seen.insert(identity)
            || (reference.publisher != *own && !own_listings.iter().any(|listed| listed == &link))
        {
            return Err(SignError::Preflight(
                "provider has no matching live own listing".into(),
            ));
        }
        selected.push((reference, link, entry, package));
    }
    Ok(selected)
}
impl ReleasePreflight for LivePreflight {
    fn verify(&self, release: &Release, own_history: &[Entry]) -> Result<(), SignError> {
        use watane_dist::Grant;
        let wanted: std::collections::BTreeSet<_> = release
            .grants
            .iter()
            .filter_map(|grant| match grant {
                Grant::Call { provider, .. } | Grant::Subscribe { provider, .. } => provider
                    .publisher
                    .as_ref()
                    .map(|key| (key.clone(), provider.slug.clone())),
                _ => None,
            })
            .collect();
        if self.pins.is_empty() {
            return select_provider_pins(&wanted, &[], &[], &self.own).map(|_| ());
        }
        let home = tempfile::tempdir().map_err(|e| SignError::Preflight(e.to_string()))?;
        let dist = Dist::open_keyless(home.path(), Options::default())
            .map_err(|e| SignError::Preflight(e.to_string()))?;
        let own_listings = if self.pins.iter().any(|pin| {
            pin.reference
                .parse::<ReleaseRef>()
                .is_ok_and(|r| r.publisher != self.own)
        }) {
            watane_dist::live_listings_for_signing(own_history)
                .map_err(|e| SignError::Preflight(e.to_string()))?
        } else {
            vec![]
        };
        for (reference, link, entry, package) in
            select_provider_pins(&wanted, &self.pins, &own_listings, &self.own)?
        {
            dist.fetch_exact_live(&reference, &link, entry, &package)
                .map_err(|e| SignError::Preflight(e.to_string()))?;
        }
        Ok(())
    }
}

struct GithubProvenance<F> {
    fetch: F,
    token: String,
    repo: String,
    run_id: u64,
    run_attempt: u64,
    workflow_sha: String,
    default_branch: String,
    workflow_id: u64,
    dispatch_actor_ids: Vec<u64>,
}
fn reserved_artifact_run_matches(reservation: &PendingRelease, artifact_run_id: u64) -> bool {
    artifact_run_id == reservation.run_id
}
fn artifact_name(reservation: &PendingRelease) -> String {
    let binding = format!(
        "{}\0{}\0{}\0{}",
        reservation.source_repo,
        reservation.source_commit,
        reservation.mod_path,
        reservation.package_digest
    );
    format!(
        "watane-release-{}-{}-{}",
        reservation.run_id,
        reservation.run_attempt,
        blake3::hash(binding.as_bytes()).to_hex()
    )
}
fn artifact_metadata_matches(
    reservation: &PendingRelease,
    artifact: &serde_json::Value,
) -> Result<(), SignError> {
    if !reserved_artifact_run_matches(
        reservation,
        artifact["workflow_run"]["id"].as_u64().unwrap_or_default(),
    ) || artifact["id"].as_u64().map(|n| n.to_string()) != Some(reservation.artifact_id.clone())
        || artifact["expired"] != false
        || artifact["digest"].as_str() != Some(&reservation.artifact_digest)
        || artifact["name"].as_str() != Some(&artifact_name(reservation))
        || matches!(
            (
                artifact["workflow_run"]["repository_id"].as_u64(),
                artifact["workflow_run"]["head_repository_id"].as_u64()
            ),
            (Some(repository), Some(head)) if repository != head
        )
    {
        return Err(SignError::Provenance(
            "artifact metadata differs from reservation".into(),
        ));
    }
    Ok(())
}
fn artifact_run_matches(
    reservation: &PendingRelease,
    controller: &str,
    protected_branch: &str,
    workflow_id: u64,
    run: &serde_json::Value,
) -> Result<(), SignError> {
    if run["id"].as_u64() != Some(reservation.run_id)
        || run["run_attempt"].as_u64() != Some(reservation.run_attempt)
        || run["head_repository"]["full_name"].as_str() != Some(controller)
        || run["head_branch"].as_str() != Some(protected_branch)
        || run["event"].as_str() != Some("workflow_dispatch")
        || run["workflow_id"].as_u64() != Some(workflow_id)
    {
        return Err(SignError::Provenance(
            "artifact producing run is not a protected controller workflow".into(),
        ));
    }
    Ok(())
}
fn signer_run_matches<F>(
    context: &GithubProvenance<F>,
    run: &serde_json::Value,
) -> Result<(), SignError> {
    if run["id"].as_u64() != Some(context.run_id)
        || run["run_attempt"].as_u64() != Some(context.run_attempt)
        || run["head_sha"].as_str() != Some(&context.workflow_sha)
        || run["head_repository"]["full_name"].as_str() != Some(&context.repo)
        || run["head_branch"].as_str() != Some(&context.default_branch)
        || run["event"].as_str() != Some("workflow_dispatch")
        || run["workflow_id"].as_u64() != Some(context.workflow_id)
        || !run["actor"]["id"]
            .as_u64()
            .is_some_and(|id| context.dispatch_actor_ids.contains(&id))
        || !run["triggering_actor"]["id"]
            .as_u64()
            .is_some_and(|id| context.dispatch_actor_ids.contains(&id))
    {
        return Err(SignError::Provenance(
            "run attempt or protected workflow commit differs".into(),
        ));
    }
    Ok(())
}
impl<F> ArtifactProvenance for GithubProvenance<F>
where
    F: Fn(&str, &str) -> Result<serde_json::Value, String>,
{
    fn verify(&self, reservation: &PendingRelease) -> Result<(), SignError> {
        let url = format!(
            "https://api.github.com/repos/{}/actions/artifacts/{}",
            self.repo, reservation.artifact_id
        );
        let artifact = (self.fetch)(&url, &self.token)
            .map_err(|e| SignError::Provenance(format!("artifact API: {e}")))?;
        artifact_metadata_matches(reservation, &artifact)?;
        let artifact_run_url = format!(
            "https://api.github.com/repos/{}/actions/runs/{}/attempts/{}",
            self.repo, reservation.run_id, reservation.run_attempt
        );
        let artifact_run = (self.fetch)(&artifact_run_url, &self.token)
            .map_err(|e| SignError::Provenance(format!("artifact run API: {e}")))?;
        artifact_run_matches(
            reservation,
            &self.repo,
            &self.default_branch,
            self.workflow_id,
            &artifact_run,
        )?;
        producing_head_on_protected_main(
            &self.repo,
            &self.default_branch,
            artifact_run["head_sha"].as_str().unwrap_or(""),
            &self.token,
            &self.fetch,
        )
        .map_err(SignError::Provenance)?;
        let run_url = format!(
            "https://api.github.com/repos/{}/actions/runs/{}/attempts/{}",
            self.repo, self.run_id, self.run_attempt
        );
        let run = (self.fetch)(&run_url, &self.token)
            .map_err(|e| SignError::Provenance(format!("run API: {e}")))?;
        signer_run_matches(self, &run)?;
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RequiredCheck {
    name: String,
    app_id: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AllowedSource {
    source_repo: String,
    mod_path: String,
    protected_branch: String,
    required_checks: Vec<RequiredCheck>,
    dispatch_actor_ids: Vec<u64>,
}
fn allowed_source<'a>(
    allowed: &'a [AllowedSource],
    pending: &PendingRelease,
) -> Result<&'a AllowedSource, String> {
    allowed
        .iter()
        .find(|a| a.source_repo == pending.source_repo && a.mod_path == pending.mod_path)
        .ok_or("source and mod are not protected allowlist entries".into())
}

fn required_checks_pass(
    checks: &[RequiredCheck],
    runs: &[serde_json::Value],
    sha: &str,
) -> Result<(), String> {
    if checks.is_empty() || checks.iter().any(|c| c.name.is_empty() || c.app_id == 0) {
        return Err("protected source has no valid required check-run policy".into());
    }
    for check in checks {
        if !runs.iter().any(|run| {
            run["name"].as_str() == Some(&check.name)
                && run["app"]["id"].as_u64() == Some(check.app_id)
                && run["head_sha"].as_str() == Some(sha)
                && run["status"].as_str() == Some("completed")
                && run["conclusion"].as_str() == Some("success")
        }) {
            return Err(format!(
                "required check run {} from app {} is missing on exact commit",
                check.name, check.app_id
            ));
        }
    }
    Ok(())
}

fn github_get_json(url: &str, token: &str) -> Result<serde_json::Value, String> {
    let agent = github_agent();
    let response = agent
        .get(url)
        .header("Authorization", &format!("Bearer {token}"))
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())?;
    bounded_json(response)
}
fn github_agent() -> ureq::Agent {
    ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .max_redirects(0)
            .timeout_connect(Some(std::time::Duration::from_secs(10)))
            .timeout_global(Some(std::time::Duration::from_secs(30)))
            .build(),
    )
}

fn bounded_json(response: ureq::http::Response<ureq::Body>) -> Result<serde_json::Value, String> {
    if response.status() != 200 {
        return Err("GitHub API response was not successful".into());
    }
    let mut bytes = Vec::new();
    response
        .into_body()
        .into_reader()
        .take(1_048_577)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > 1_048_576 {
        return Err("GitHub API response too large".into());
    }
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

fn controller_default_branch(repo: &str, token: &str) -> Result<String, String> {
    let response = github_get_json(&format!("https://api.github.com/repos/{repo}"), token)?;
    let branch = controller_branch_name(&response)?;
    let branch_path: String = url::form_urlencoded::byte_serialize(branch.as_bytes()).collect();
    let protected = github_get_json(
        &format!("https://api.github.com/repos/{repo}/branches/{branch_path}"),
        token,
    )?;
    require_protected_branch(&protected)?;
    Ok(branch)
}
fn controller_branch_name(response: &serde_json::Value) -> Result<String, String> {
    let branch = response["default_branch"]
        .as_str()
        .ok_or("controller default branch missing")?;
    if !branch.split('/').all(|part| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    }) {
        return Err("invalid controller default branch".into());
    }
    Ok(branch.into())
}
fn require_protected_branch(value: &serde_json::Value) -> Result<(), String> {
    if value["protected"] == true {
        Ok(())
    } else {
        Err("release branch is not protected".into())
    }
}
fn workflow_sha_is_protected_tip(branch: &serde_json::Value, sha: &str) -> bool {
    branch["protected"] == true && branch["commit"]["sha"].as_str() == Some(sha)
}
fn source_compare_url(
    repo: &str,
    commit: &str,
    source_branch: &serde_json::Value,
) -> Result<String, String> {
    require_protected_branch(source_branch)?;
    let protected_tip = source_branch["commit"]["sha"]
        .as_str()
        .ok_or("protected source tip is missing")?;
    Ok(format!(
        "https://api.github.com/repos/{repo}/compare/{commit}...{protected_tip}"
    ))
}

fn protected_workflow_ref(
    repo: &str,
    default_branch: &str,
    event_ref: &str,
    workflow_ref: &str,
) -> bool {
    let protected_ref = format!("refs/heads/{default_branch}");
    event_ref == protected_ref
        && workflow_ref.starts_with(&format!("{repo}/.github/workflows/"))
        && workflow_ref.ends_with(&format!("@{protected_ref}"))
}

fn protected_workflow_id(
    repo: &str,
    workflow_sha: &str,
    token: &str,
    fetch: impl Fn(&str, &str) -> Result<serde_json::Value, String>,
) -> Result<u64, String> {
    let content = fetch(
        &format!("https://api.github.com/repos/{repo}/contents/config.json?ref={workflow_sha}"),
        token,
    )?;
    if content["encoding"] != "base64" {
        return Err("protected controller config is not base64 content".into());
    }
    let encoded = content["content"]
        .as_str()
        .ok_or("protected controller config missing")?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(
            encoded
                .chars()
                .filter(|c| !c.is_ascii_whitespace())
                .collect::<String>(),
        )
        .map_err(|_| "invalid protected controller config encoding")?;
    let config: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|_| "invalid protected controller config")?;
    config["workflow_id"]
        .as_u64()
        .filter(|id| *id != 0)
        .ok_or("invalid protected release workflow id".into())
}

fn producing_head_on_protected_main(
    repo: &str,
    branch: &str,
    head_sha: &str,
    token: &str,
    fetch: impl Fn(&str, &str) -> Result<serde_json::Value, String>,
) -> Result<(), String> {
    if head_sha.len() != 40 || !head_sha.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("artifact producing run has invalid commit".into());
    }
    let branch_path: String = url::form_urlencoded::byte_serialize(branch.as_bytes()).collect();
    let protected = fetch(
        &format!("https://api.github.com/repos/{repo}/branches/{branch_path}"),
        token,
    )?;
    require_protected_branch(&protected)?;
    let tip = protected["commit"]["sha"]
        .as_str()
        .ok_or("protected branch tip missing")?;
    let comparison = fetch(
        &format!("https://api.github.com/repos/{repo}/compare/{head_sha}...{tip}"),
        token,
    )?;
    require_commit_ancestor(&comparison)
}

fn protected_source_check(
    repo: &str,
    workflow_sha: &str,
    token: &str,
    pending: &PendingRelease,
) -> Result<Vec<u64>, String> {
    protected_source_check_with_fetch(repo, workflow_sha, token, pending, github_get_json)
}

fn protected_source_check_with_fetch(
    repo: &str,
    workflow_sha: &str,
    token: &str,
    pending: &PendingRelease,
    fetch: impl Fn(&str, &str) -> Result<serde_json::Value, String>,
) -> Result<Vec<u64>, String> {
    let component = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    };
    let valid_repo = |s: &str| {
        s.split_once('/')
            .is_some_and(|(o, r)| component(o) && component(r))
    };
    if !valid_repo(repo)
        || !valid_repo(&pending.source_repo)
        || (pending.mod_path != "."
            && !pending
                .mod_path
                .split('/')
                .all(|part| component(part) && part != "." && part != ".."))
        || workflow_sha.len() != 40
        || !workflow_sha.bytes().all(|b| b.is_ascii_hexdigit())
        || pending.source_commit.len() != 40
        || !pending.source_commit.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err("invalid protected source identity".into());
    }
    let config_url = format!(
        "https://api.github.com/repos/{repo}/contents/.github/watane-release-allowlist.json?ref={workflow_sha}"
    );
    let content = fetch(&config_url, token)?;
    let allowed = parse_allowlist_content(&content)?;
    let source = allowed_source(&allowed, pending)?;
    if source.dispatch_actor_ids.is_empty() || source.dispatch_actor_ids.contains(&0) {
        return Err("protected source has no valid dispatch actors".into());
    }
    let protected_branch = &source.protected_branch;
    if !protected_branch
        .split('/')
        .all(|part| component(part) && part != "." && part != "..")
    {
        return Err("invalid protected branch name".into());
    }
    let branch_path: String =
        url::form_urlencoded::byte_serialize(protected_branch.as_bytes()).collect();
    let source_branch = fetch(
        &format!(
            "https://api.github.com/repos/{}/branches/{}",
            pending.source_repo, branch_path
        ),
        token,
    )?;
    let compare_url =
        source_compare_url(&pending.source_repo, &pending.source_commit, &source_branch)?;
    let comparison = fetch(&compare_url, token)?;
    require_commit_ancestor(&comparison)?;
    let checks = fetch(
        &format!(
            "https://api.github.com/repos/{}/commits/{}/check-runs?per_page=100&filter=latest",
            pending.source_repo, pending.source_commit
        ),
        token,
    )?;
    if checks["total_count"].as_u64().unwrap_or(u64::MAX) > 100 {
        return Err("required check-run result exceeds one bounded page".into());
    }
    let runs = checks["check_runs"]
        .as_array()
        .ok_or("GitHub check runs missing")?;
    required_checks_pass(&source.required_checks, runs, &pending.source_commit)?;
    Ok(source.dispatch_actor_ids.clone())
}
fn parse_allowlist_content(content: &serde_json::Value) -> Result<Vec<AllowedSource>, String> {
    if content["encoding"] != "base64" {
        return Err("protected allowlist is not base64 content".into());
    }
    let encoded = content["content"]
        .as_str()
        .ok_or("protected allowlist missing")?;
    let compact: String = encoded
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .collect();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(compact)
        .map_err(|_| "invalid protected allowlist encoding")?;
    serde_json::from_slice(&bytes).map_err(|_| "invalid protected allowlist".into())
}
fn require_commit_ancestor(comparison: &serde_json::Value) -> Result<(), String> {
    if matches!(comparison["status"].as_str(), Some("ahead" | "identical")) {
        Ok(())
    } else {
        Err("source commit is not on authorized release branch".into())
    }
}

fn decode_base64(input: &str) -> Option<[u8; 32]> {
    let value = input.strip_suffix('\n').unwrap_or(input);
    if value.len() != 44 {
        return None;
    }
    let mut bytes = Zeroizing::new([0u8; 32]);
    let length = base64::engine::general_purpose::STANDARD
        .decode_slice(value, &mut *bytes)
        .ok()?;
    (length == 32).then_some(*bytes)
}

fn verified_artifact_package(path: &Path, expected_digest: &str) -> Result<Vec<u8>, String> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.file_type().is_symlink() || meta.len() > 80 * 1024 * 1024 {
        return Err("artifact is not a bounded regular ZIP file".into());
    }
    let archive_bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let digest = format!("sha256:{:x}", Sha256::digest(&archive_bytes));
    if digest != expected_digest {
        return Err("artifact ZIP digest differs from protected reservation".into());
    }
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(archive_bytes))
        .map_err(|_| "artifact is not a ZIP archive")?;
    if archive.len() != 1 {
        return Err("artifact must contain exactly one package".into());
    }
    let member = archive
        .by_index(0)
        .map_err(|_| "artifact member unavailable")?;
    if member
        .name()
        .map_err(|_| "artifact member name unavailable")?
        != "package.watane"
        || member.is_dir()
        || member.size() > watane_pkg::MAX_PACKAGE_BYTES
    {
        return Err("artifact member is not package.watane".into());
    }
    let mut bytes = Vec::new();
    member
        .take(watane_pkg::MAX_PACKAGE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > watane_pkg::MAX_PACKAGE_BYTES {
        return Err("artifact package too large".into());
    }
    Ok(bytes)
}

fn check_authenticated_state(
    repo: &str,
    state_ref: &str,
    expected_tip: &str,
    actual_tip: &str,
    state: &WriterState,
) -> Result<(), String> {
    if actual_tip != expected_tip || state.controller_repo != repo || state.state_ref != state_ref {
        return Err("protected state tip or controller differs".into());
    }
    Ok(())
}

fn check_state_unchanged(
    expected_tip: &str,
    expected: &WriterState,
    actual_tip: &str,
    actual: &WriterState,
) -> Result<(), SignError> {
    if expected_tip != actual_tip || expected != actual {
        return Err(SignError::Reservation(
            "protected state changed during signing checks",
        ));
    }
    Ok(())
}

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().collect();
    if args.len() != 8 {
        return Err("usage: watane-release-sign CONTROLLER_REPO STATE_REF EXPECTED_TIP HISTORY.json ARTIFACT.zip PROVIDERS.json OUT.entry".into());
    }
    let repo = args[1].to_str().ok_or("invalid controller repository")?;
    if std::env::var("GITHUB_REPOSITORY").as_deref() != Ok(repo) {
        return Err("trusted workflow repository differs from controller".into());
    }
    let state_ref = args[2].to_str().ok_or("invalid state ref")?;
    let expected_tip = args[3].to_str().ok_or("invalid expected tip")?;
    let token = std::env::var("GITHUB_TOKEN").map_err(|_| "GITHUB_TOKEN is required")?;
    let (actual_tip, state): (_, WriterState) =
        read_controller_state(repo, state_ref, &token).map_err(|e| e.to_string())?;
    check_authenticated_state(repo, state_ref, expected_tip, &actual_tip, &state)?;
    let raw: Vec<String> =
        serde_json::from_slice(&std::fs::read(&args[4]).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let history: Vec<Entry> = raw
        .iter()
        .map(|s| {
            let bytes = decode_hex(s).ok_or("history entry is not lowercase hex")?;
            Entry::decode(&bytes).map_err(|_| "history entry does not verify")
        })
        .collect::<Result<_, _>>()
        .map_err(str::to_owned)?;
    let pins: Vec<ProviderPin> =
        serde_json::from_slice(&std::fs::read(&args[6]).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let run_id: u64 = std::env::var("GITHUB_RUN_ID")
        .map_err(|_| "GITHUB_RUN_ID is required")?
        .parse()
        .map_err(|_| "bad GITHUB_RUN_ID")?;
    let run_attempt: u64 = std::env::var("GITHUB_RUN_ATTEMPT")
        .map_err(|_| "GITHUB_RUN_ATTEMPT is required")?
        .parse()
        .map_err(|_| "bad GITHUB_RUN_ATTEMPT")?;
    let workflow_sha = std::env::var("GITHUB_SHA").map_err(|_| "GITHUB_SHA is required")?;
    let default_branch = controller_default_branch(repo, &token)?;
    let workflow_id = protected_workflow_id(repo, &workflow_sha, &token, github_get_json)?;
    let branch_path: String =
        url::form_urlencoded::byte_serialize(default_branch.as_bytes()).collect();
    let protected_tip = github_get_json(
        &format!("https://api.github.com/repos/{repo}/branches/{branch_path}"),
        &token,
    )?;
    if !workflow_sha_is_protected_tip(&protected_tip, &workflow_sha) {
        return Err("release workflow SHA differs from protected branch tip".into());
    }
    if !protected_workflow_ref(
        repo,
        &default_branch,
        &std::env::var("GITHUB_REF").unwrap_or_default(),
        &std::env::var("GITHUB_WORKFLOW_REF").unwrap_or_default(),
    ) {
        return Err("release signer is not running on protected default branch".into());
    }
    let pending = state
        .pending
        .as_ref()
        .ok_or("no protected release reservation")?;
    let dispatch_actor_ids = protected_source_check(repo, &workflow_sha, &token, pending)?;
    watane_dist::check_site_prefix(&state, &history).map_err(|e| e.to_string())?;
    let artifact_package =
        verified_artifact_package(Path::new(&args[5]), &pending.artifact_digest)?;
    let staged = tempfile::tempdir().map_err(|e| e.to_string())?;
    let package_path = staged.path().join("package.watane");
    std::fs::write(&package_path, artifact_package).map_err(|e| e.to_string())?;
    let signed = sign_reserved_release(
        &state,
        &history,
        &package_path,
        || {
            let (current_tip, current_state) = read_controller_state(repo, state_ref, &token)
                .map_err(|e| SignError::Provenance(e.to_string()))?;
            check_state_unchanged(&actual_tip, &state, &current_tip, &current_state)?;
            let seed_text =
                Zeroizing::new(std::env::var("WATANE_RELEASE_IDENTITY_B64").map_err(|_| {
                    SignError::Provenance("release identity secret is missing".into())
                })?);
            decode_base64(&seed_text).ok_or(SignError::Provenance(
                "invalid release identity encoding".into(),
            ))
        },
        &LivePreflight {
            pins,
            own: state
                .channel
                .parse()
                .map_err(|_| "invalid own publisher key")?,
        },
        &GithubProvenance {
            fetch: github_get_json,
            token: token.clone(),
            repo: repo.into(),
            run_id,
            run_attempt,
            workflow_sha,
            default_branch,
            workflow_id,
            dispatch_actor_ids,
        },
    )
    .map_err(|e| e.to_string())?;
    let mut output = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&args[7])
        .map_err(|e| e.to_string())?;
    output.write_all(&signed).map_err(|e| e.to_string())?;
    output.sync_all().map_err(|e| e.to_string())?;
    Ok(())
}

fn decode_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    s.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| {
            let nibble = |b| match b {
                b'0'..=b'9' => Some(b - b'0'),
                b'a'..=b'f' => Some(b - b'a' + 10),
                _ => None,
            };
            Some(nibble(p[0])? * 16 + nibble(p[1])?)
        })
        .collect()
}

fn main() {
    if let Err(error) = run() {
        eprintln!("watane-release-sign: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn reservation() -> PendingRelease {
        PendingRelease {
            request_id: "r".into(),
            source_repo: "o/source".into(),
            source_commit: "a".repeat(40),
            mod_path: ".".into(),
            artifact_id: "7".into(),
            run_id: 100,
            run_attempt: 1,
            artifact_digest: format!("sha256:{}", "0".repeat(64)),
            package_digest: "0".repeat(64),
            body_hex: "00".into(),
            seq: 0,
            prev: None,
            time: 1,
            site: "https://example.test/".into(),
            signed_entry_hex: None,
        }
    }
    #[test]
    fn genesis_release_without_providers_passes_live_preflight() {
        let package = watane_pkg::pack(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/reading-list"),
            false,
        )
        .unwrap();
        let tmp = tempfile::tempdir().unwrap();
        let m = package.unpack(&tmp.path().join("mod")).unwrap();
        let release = Release::new(&m, &package).unwrap();
        LivePreflight {
            pins: vec![],
            own: PublisherKey::from_bytes([0; 32]),
        }
        .verify(&release, &[])
        .unwrap();
    }
    #[test]
    fn reserved_artifact_can_be_signed_by_a_later_protected_run() {
        let reservation = reservation();
        assert!(reserved_artifact_run_matches(&reservation, 100));
        assert!(!reserved_artifact_run_matches(&reservation, 101));
    }
    #[test]
    fn artifact_metadata_refuses_each_changed_binding() {
        let r = reservation();
        let original = serde_json::json!({"id":7,"expired":false,"digest":r.artifact_digest,
            "workflow_run":{"id":100},"name":artifact_name(&r)});
        artifact_metadata_matches(&r, &original).unwrap();
        for (path, value) in [
            ("id", serde_json::json!(8)),
            ("expired", serde_json::json!(true)),
            ("digest", serde_json::json!("sha256:wrong")),
            ("name", serde_json::json!("other")),
        ] {
            let mut changed = original.clone();
            changed[path] = value;
            artifact_metadata_matches(&r, &changed).unwrap_err();
        }
        let mut changed = original;
        changed["workflow_run"]["id"] = serde_json::json!(101);
        artifact_metadata_matches(&r, &changed).unwrap_err();
        let mut changed = r.clone();
        changed.run_attempt = 2;
        artifact_metadata_matches(
            &changed,
            &serde_json::json!({"id":7,"expired":false,"digest":r.artifact_digest,
            "workflow_run":{"id":100},"name":artifact_name(&r)}),
        )
        .unwrap_err();
    }
    #[test]
    fn signer_run_refuses_each_changed_protected_context() {
        let context = GithubProvenance {
            fetch: github_get_json,
            token: String::new(),
            repo: "o/controller".into(),
            run_id: 101,
            run_attempt: 2,
            workflow_sha: "a".repeat(40),
            default_branch: "main".into(),
            workflow_id: 7,
            dispatch_actor_ids: vec![42],
        };
        let original = serde_json::json!({"id":101,"run_attempt":2,"head_sha":context.workflow_sha,
            "head_repository":{"full_name":context.repo},"head_branch":"main","event":"workflow_dispatch","workflow_id":7,
            "actor":{"id":42},"triggering_actor":{"id":42}});
        signer_run_matches(&context, &original).unwrap();
        for (path, value) in [
            ("id", serde_json::json!(100)),
            ("run_attempt", serde_json::json!(1)),
            ("head_sha", serde_json::json!("b")),
            ("head_branch", serde_json::json!("pr")),
            ("event", serde_json::json!("repository_dispatch")),
            ("workflow_id", serde_json::json!(8)),
            ("actor", serde_json::json!({"id":43})),
            ("triggering_actor", serde_json::json!({"id":43})),
        ] {
            let mut changed = original.clone();
            changed[path] = value;
            signer_run_matches(&context, &changed).unwrap_err();
        }
        let mut changed = original;
        changed["head_repository"]["full_name"] = serde_json::json!("other/repo");
        signer_run_matches(&context, &changed).unwrap_err();
    }
    #[test]
    fn artifact_run_refuses_each_unprotected_context() {
        let r = reservation();
        let original = serde_json::json!({"id":r.run_id,"run_attempt":r.run_attempt,
            "head_sha":"b".repeat(40),"head_repository":{"full_name":"o/controller"},
            "head_branch":"main","event":"workflow_dispatch","workflow_id":7});
        artifact_run_matches(&r, "o/controller", "main", 7, &original).unwrap();
        for (path, value) in [
            ("id", serde_json::json!(101)),
            ("run_attempt", serde_json::json!(2)),
            ("head_branch", serde_json::json!("attacker-branch")),
            ("event", serde_json::json!("pull_request")),
            ("workflow_id", serde_json::json!(8)),
        ] {
            let mut changed = original.clone();
            changed[path] = value;
            artifact_run_matches(&r, "o/controller", "main", 7, &changed).unwrap_err();
        }
        let mut changed = original;
        changed["head_repository"]["full_name"] = serde_json::json!("attacker/fork");
        artifact_run_matches(&r, "o/controller", "main", 7, &changed).unwrap_err();
    }
    #[test]
    fn protected_source_check_fetches_protected_branch_and_exact_checks() {
        let pending = reservation();
        let source = serde_json::json!([{"source_repo":"o/source","mod_path":".",
            "protected_branch":"main","required_checks":[{"name":"test","app_id":42}],
            "dispatch_actor_ids":[7]}]);
        let content = serde_json::json!({"encoding":"base64","content":
            base64::engine::general_purpose::STANDARD.encode(source.to_string())});
        let branch = serde_json::json!({"protected":true,"commit":{"sha":"b".repeat(40)}});
        let comparison = serde_json::json!({"status":"ahead"});
        let checks = serde_json::json!({"total_count":1,"check_runs":[{"name":"test",
            "app":{"id":42},"head_sha":pending.source_commit,
            "status":"completed","conclusion":"success"}]});
        let fetch = |branch: &serde_json::Value,
                     comparison: &serde_json::Value,
                     checks: &serde_json::Value| {
            let branch = branch.clone();
            let comparison = comparison.clone();
            let checks = checks.clone();
            let content = content.clone();
            move |url: &str, _: &str| {
                if url.contains("/contents/.github/watane-release-allowlist.json?") {
                    Ok(content.clone())
                } else if url.contains("/branches/main") {
                    Ok(branch.clone())
                } else if url.contains("/compare/") {
                    Ok(comparison.clone())
                } else if url.contains("/check-runs?") {
                    Ok(checks.clone())
                } else {
                    Err(format!("unexpected URL: {url}"))
                }
            }
        };
        assert_eq!(
            protected_source_check_with_fetch(
                "o/controller",
                &"c".repeat(40),
                "token",
                &pending,
                fetch(&branch, &comparison, &checks)
            )
            .unwrap(),
            vec![7]
        );
        let mut bad = branch.clone();
        bad["protected"] = serde_json::json!(false);
        protected_source_check_with_fetch(
            "o/controller",
            &"c".repeat(40),
            "token",
            &pending,
            fetch(&bad, &comparison, &checks),
        )
        .unwrap_err();
        let mut bad = checks.clone();
        bad["check_runs"][0]["head_sha"] = serde_json::json!("other");
        protected_source_check_with_fetch(
            "o/controller",
            &"c".repeat(40),
            "token",
            &pending,
            fetch(&branch, &comparison, &bad),
        )
        .unwrap_err();
    }

    #[test]
    fn protected_controller_config_and_producing_head_are_checked() {
        let content = serde_json::json!({"encoding":"base64","content":
            base64::engine::general_purpose::STANDARD.encode(r#"{"workflow_id":7}"#)});
        assert_eq!(
            protected_workflow_id("o/controller", &"a".repeat(40), "token", |url, _| {
                assert!(url.ends_with(&format!("config.json?ref={}", "a".repeat(40))));
                Ok(content.clone())
            })
            .unwrap(),
            7
        );
        let wrong = serde_json::json!({"encoding":"base64","content":
            base64::engine::general_purpose::STANDARD.encode(r#"{"workflow_id":0}"#)});
        protected_workflow_id("o/controller", &"a".repeat(40), "token", |_, _| {
            Ok(wrong.clone())
        })
        .unwrap_err();
        let check = |protected: bool, status: &str| {
            producing_head_on_protected_main(
                "o/controller",
                "main",
                &"a".repeat(40),
                "token",
                |url, _| {
                    if url.contains("/branches/main") {
                        Ok(
                            serde_json::json!({"protected":protected,"commit":{"sha":"b".repeat(40)}}),
                        )
                    } else if url.contains("/compare/") {
                        assert!(url.ends_with(&format!("{}...{}", "a".repeat(40), "b".repeat(40))));
                        Ok(serde_json::json!({"status":status}))
                    } else {
                        Err(format!("unexpected URL: {url}"))
                    }
                },
            )
        };
        check(true, "ahead").unwrap();
        check(false, "ahead").unwrap_err();
        check(true, "diverged").unwrap_err();
        producing_head_on_protected_main("o/controller", "main", "invalid", "token", |_, _| {
            panic!("invalid SHA must not reach network")
        })
        .unwrap_err();
        for head in ["g".repeat(40), "a".repeat(39)] {
            producing_head_on_protected_main("o/controller", "main", &head, "token", |_, _| {
                panic!("invalid SHA must not reach network")
            })
            .unwrap_err();
        }
    }

    #[test]
    fn github_provenance_verify_refuses_a_diverged_producing_head() {
        fn context(
            reservation: &PendingRelease,
            status: &'static str,
        ) -> GithubProvenance<impl Fn(&str, &str) -> Result<serde_json::Value, String>> {
            let artifact = serde_json::json!({"id":7,"expired":false,
                "digest":reservation.artifact_digest,"name":artifact_name(reservation),
                "workflow_run":{"id":100}});
            let producing = serde_json::json!({"id":100,"run_attempt":1,
                "head_sha":"a".repeat(40),"head_repository":{"full_name":"o/controller"},
                "head_branch":"main","event":"workflow_dispatch","workflow_id":7});
            let signing = serde_json::json!({"id":101,"run_attempt":2,
                "head_sha":"c".repeat(40),"head_repository":{"full_name":"o/controller"},
                "head_branch":"main","event":"workflow_dispatch","workflow_id":7,
                "actor":{"id":42},"triggering_actor":{"id":42}});
            GithubProvenance {
                fetch: move |url: &str, _: &str| {
                    if url.ends_with("/actions/artifacts/7") {
                        Ok(artifact.clone())
                    } else if url.ends_with("/actions/runs/100/attempts/1") {
                        Ok(producing.clone())
                    } else if url.ends_with("/branches/main") {
                        Ok(serde_json::json!({"protected":true,"commit":{"sha":"b".repeat(40)}}))
                    } else if url.contains("/compare/") {
                        Ok(serde_json::json!({"status":status}))
                    } else if url.ends_with("/actions/runs/101/attempts/2") {
                        Ok(signing.clone())
                    } else {
                        Err(format!("unexpected URL: {url}"))
                    }
                },
                token: "token".into(),
                repo: "o/controller".into(),
                run_id: 101,
                run_attempt: 2,
                workflow_sha: "c".repeat(40),
                default_branch: "main".into(),
                workflow_id: 7,
                dispatch_actor_ids: vec![42],
            }
        }

        let pending = reservation();
        context(&pending, "ahead").verify(&pending).unwrap();
        let error = context(&pending, "diverged").verify(&pending).unwrap_err();
        assert!(format!("{error:?}").contains("Provenance"));
    }

    #[test]
    fn protected_source_decisions_refuse_wrong_json() {
        controller_branch_name(&serde_json::json!({"default_branch":"main"})).unwrap();
        controller_branch_name(&serde_json::json!({"default_branch":"../bad"})).unwrap_err();
        controller_branch_name(&serde_json::json!({})).unwrap_err();
        require_protected_branch(&serde_json::json!({"protected":true})).unwrap();
        require_protected_branch(&serde_json::json!({"protected":false})).unwrap_err();
        require_commit_ancestor(&serde_json::json!({"status":"ahead"})).unwrap();
        require_commit_ancestor(&serde_json::json!({"status":"identical"})).unwrap();
        require_commit_ancestor(&serde_json::json!({"status":"behind"})).unwrap_err();
        let r = reservation();
        let allowed = [AllowedSource {
            source_repo: "o/source".into(),
            mod_path: ".".into(),
            protected_branch: "release/v1".into(),
            required_checks: vec![RequiredCheck {
                name: "test".into(),
                app_id: 42,
            }],
            dispatch_actor_ids: vec![42],
        }];
        assert_eq!(
            allowed_source(&allowed, &r).unwrap().protected_branch,
            "release/v1"
        );
        let mut wrong = r;
        wrong.mod_path = "other".into();
        allowed_source(&allowed, &wrong).err().unwrap();
        let body = base64::engine::general_purpose::STANDARD
            .encode(br#"[{"source_repo":"o/source","mod_path":".","protected_branch":"main","required_checks":[{"name":"test","app_id":42}],"dispatch_actor_ids":[42]}]"#);
        let content = serde_json::json!({"encoding":"base64","content":body});
        assert_eq!(parse_allowlist_content(&content).unwrap().len(), 1);
        let mut bad = content.clone();
        bad["encoding"] = serde_json::json!("plain");
        parse_allowlist_content(&bad).err().unwrap();
        bad = content.clone();
        bad["content"] = serde_json::json!("%%%");
        parse_allowlist_content(&bad).err().unwrap();
        bad = content;
        bad["content"] = serde_json::json!(base64::engine::general_purpose::STANDARD.encode(b"{}"));
        parse_allowlist_content(&bad).err().unwrap();
    }
    #[test]
    fn s429_required_check_runs_bind_name_app_sha_and_success() {
        let checks = [RequiredCheck {
            name: "test (ubuntu-latest)".into(),
            app_id: 42,
        }];
        let sha = "a".repeat(40);
        let run = serde_json::json!({"name":"test (ubuntu-latest)","app":{"id":42},"head_sha":sha,"status":"completed","conclusion":"success"});
        required_checks_pass(&checks, std::slice::from_ref(&run), &sha).unwrap();
        for (path, changed) in [
            ("name", serde_json::json!("other")),
            ("head_sha", serde_json::json!("b".repeat(40))),
            ("status", serde_json::json!("queued")),
            ("conclusion", serde_json::json!("failure")),
        ] {
            let mut wrong = run.clone();
            wrong[path] = changed;
            required_checks_pass(&checks, &[wrong], &sha).unwrap_err();
        }
        let mut wrong_app = run.clone();
        wrong_app["app"]["id"] = serde_json::json!(43);
        required_checks_pass(&checks, &[wrong_app], &sha).unwrap_err();
        let plain_status =
            serde_json::json!({"context":"test (ubuntu-latest)","state":"success","sha":sha});
        required_checks_pass(&checks, &[plain_status], &sha).unwrap_err();
        required_checks_pass(&[], &[run], &sha).unwrap_err();
    }
    #[test]
    fn provider_pins_refuse_missing_duplicate_and_unlisted() {
        let public = watane_dist::PublicKey::from_bytes(&[
            0xd7, 0x5a, 0x98, 0x01, 0x82, 0xb1, 0x0a, 0xb7, 0xd5, 0x4b, 0xfe, 0xd3, 0xc9, 0x64,
            0x07, 0x3a, 0x0e, 0xe1, 0x72, 0xf3, 0xda, 0xa6, 0x23, 0x25, 0xaf, 0x02, 0x1a, 0x68,
            0xf7, 0x07, 0x51, 0x1a,
        ])
        .unwrap();
        let publisher = PublisherKey::from_bytes(*public.as_bytes());
        let slug: Slug = "provider".parse().unwrap();
        let other: Slug = "other".parse().unwrap();
        let reference: ReleaseRef = format!("{publisher}/{slug}@1.0.0").parse().unwrap();
        let link = Link::new(public, "https://provider.test/", Some(&slug)).unwrap();
        let pin = ProviderPin {
            reference: reference.to_string(),
            link: link.to_string(),
            entry: EntryId::from_bytes([0; 32]).to_string(),
            package: PackageId::from_bytes([0; 32]).to_string(),
        };
        let wanted = std::collections::BTreeSet::from([(publisher.clone(), slug.clone())]);
        let foreign = PublisherKey::from_bytes([1; 32]);
        select_provider_pins(&wanted, &[], &[], &foreign).unwrap_err();
        select_provider_pins(&wanted, std::slice::from_ref(&pin), &[], &foreign).unwrap_err();
        select_provider_pins(
            &wanted,
            std::slice::from_ref(&pin),
            std::slice::from_ref(&link),
            &foreign,
        )
        .unwrap();
        let two = std::collections::BTreeSet::from([(publisher.clone(), slug), (publisher, other)]);
        select_provider_pins(&two, &[pin.clone(), pin], &[link], &foreign).unwrap_err();
    }
    #[test]
    fn bounded_json_refuses_bad_status_and_oversize() {
        fn refusal(status: u16, body: Vec<u8>) {
            let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
            let url = format!("http://{}/", server.server_addr());
            let worker = std::thread::spawn(move || {
                server
                    .recv()
                    .unwrap()
                    .respond(tiny_http::Response::from_data(body).with_status_code(status))
                    .unwrap();
            });
            let agent = ureq::Agent::new_with_config(
                ureq::Agent::config_builder()
                    .http_status_as_error(false)
                    .build(),
            );
            let response = agent.get(&url).call().unwrap();
            bounded_json(response).unwrap_err();
            worker.join().unwrap();
        }
        refusal(404, b"{}".to_vec());
        refusal(200, vec![b'x'; 1_048_577]);
        refusal(200, b"{broken".to_vec());
    }
    #[test]
    fn seed_decoder_accepts_only_canonical_32_byte_value() {
        assert_eq!(
            decode_base64("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="),
            Some([0; 32])
        );
        assert_eq!(
            decode_base64("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=\n"),
            Some([0; 32])
        );
        assert_eq!(
            decode_base64("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAB="),
            None
        );
        assert_eq!(
            decode_base64("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"),
            None
        );
    }

    #[test]
    fn artifact_digest_binds_extracted_package_bytes() {
        let tmp = tempfile::tempdir().unwrap();
        let archive_path = tmp.path().join("artifact.zip");
        let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        writer
            .start_file("package.watane", zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"example package bytes").unwrap();
        let archive = writer.finish().unwrap().into_inner();
        let digest = format!("sha256:{:x}", Sha256::digest(&archive));
        std::fs::write(&archive_path, &archive).unwrap();
        assert_eq!(
            verified_artifact_package(&archive_path, &digest).unwrap(),
            b"example package bytes"
        );
        verified_artifact_package(&archive_path, "sha256:wrong").unwrap_err();
        let mut changed = archive;
        *changed.last_mut().unwrap() ^= 1;
        std::fs::write(&archive_path, changed).unwrap();
        verified_artifact_package(&archive_path, &digest).unwrap_err();
    }

    #[test]
    fn wrong_protected_tip_is_refused_before_seed_is_read() {
        let state = WriterState {
            version: 1,
            controller_repo: "owner/controller".into(),
            state_ref: "refs/heads/state".into(),
            control_ref: "refs/heads/control".into(),
            site: "https://example.test/".into(),
            channel: String::new(),
            participant_actor_id: 1,
            handoff_key: String::new(),
            revision: 1,
            last_generation: 0,
            head: None,
            mode: watane_dist::WriterMode::Unattended,
            pending: None,
        };
        check_authenticated_state(
            "owner/controller",
            "refs/heads/state",
            "expected",
            "different",
            &state,
        )
        .unwrap_err();
    }
    #[test]
    fn workflow_ref_must_name_controller_default_branch() {
        assert!(protected_workflow_ref(
            "o/controller",
            "main",
            "refs/heads/main",
            "o/controller/.github/workflows/release.yml@refs/heads/main"
        ));
        assert!(!protected_workflow_ref(
            "o/controller",
            "main",
            "refs/heads/pr",
            "o/controller/.github/workflows/release.yml@refs/heads/main"
        ));
        assert!(!protected_workflow_ref(
            "o/controller",
            "main",
            "refs/heads/main",
            "o/controller/.github/workflows/release.yml@refs/heads/pr"
        ));
    }
    #[test]
    fn workflow_sha_requires_protected_tip_even_when_tag_is_named_main() {
        let branch = serde_json::json!({"protected": true, "commit": {"sha": "protected"}});
        assert!(workflow_sha_is_protected_tip(&branch, "protected"));
        assert!(!workflow_sha_is_protected_tip(&branch, "tag-main"));
        assert!(!workflow_sha_is_protected_tip(
            &serde_json::json!({"protected": false, "commit": {"sha": "protected"}}),
            "protected"
        ));
    }
    #[test]
    fn source_comparison_uses_fetched_tip_not_ambiguous_branch_name() {
        let branch = serde_json::json!({"protected": true, "commit": {"sha":"protected-sha"}});
        assert_eq!(
            source_compare_url("o/source", "untrusted", &branch).unwrap(),
            "https://api.github.com/repos/o/source/compare/untrusted...protected-sha"
        );
        source_compare_url(
            "o/source",
            "untrusted",
            &serde_json::json!({"protected":false,"commit":{"sha":"tip"}}),
        )
        .unwrap_err();
    }
    #[test]
    fn changed_state_tip_is_refused_before_seed_loader() {
        let state = WriterState {
            version: 1,
            controller_repo: "owner/controller".into(),
            state_ref: "refs/heads/state".into(),
            control_ref: "refs/heads/control".into(),
            channel: String::new(),
            site: "https://example.test/".into(),
            participant_actor_id: 1,
            handoff_key: String::new(),
            revision: 1,
            last_generation: 0,
            head: None,
            mode: watane_dist::WriterMode::Unattended,
            pending: None,
        };
        check_state_unchanged("tip-one", &state, "tip-two", &state).unwrap_err();
        let mut changed = state.clone();
        changed.revision += 1;
        check_state_unchanged("tip-one", &state, "tip-one", &changed).unwrap_err();
        check_state_unchanged("tip-one", &state, "tip-one", &state).unwrap();
    }

    #[test]
    fn adv_s428_artifact_from_fork_pr_run_is_refused() {
        let r = PendingRelease {
            request_id: "r".into(),
            source_repo: "o/source".into(),
            source_commit: "a".repeat(40),
            mod_path: ".".into(),
            artifact_id: "7".into(),
            run_id: 100,
            run_attempt: 1,
            artifact_digest: format!("sha256:{}", "0".repeat(64)),
            package_digest: "0".repeat(64),
            body_hex: "00".into(),
            seq: 0,
            prev: None,
            time: 1,
            site: "https://example.test/".into(),
            signed_entry_hex: None,
        };
        let artifact = serde_json::json!({"id":7,"expired":false,"digest":r.artifact_digest,
            "name":artifact_name(&r),
            "workflow_run":{"id":100,"repository_id":1,"head_repository_id":999,
                "head_branch":"attacker-branch","head_sha":"b".repeat(40)}});
        assert!(
            artifact_metadata_matches(&r, &artifact).is_err(),
            "signer accepts an artifact whose run is not a protected controller run"
        );
    }
}
