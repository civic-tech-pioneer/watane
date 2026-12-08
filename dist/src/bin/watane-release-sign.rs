//! Protected controller signer. The identity seed is read only from the
//! participant-provisioned environment secret and is never written to disk.
use base64::Engine;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::Path;
use watane_dist::{
    ArtifactProvenance, Dist, Entry, EntryId, Link, Options, PackageId, PendingRelease, Release,
    ReleasePreflight, ReleaseRef, SignError, WriterState, read_controller_state,
    sign_reserved_release,
};
use zeroize::Zeroizing;

#[derive(Deserialize)]
struct ProviderPin {
    reference: String,
    link: String,
    entry: String,
    package: String,
}

struct LivePreflight {
    pins: Vec<ProviderPin>,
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
        if wanted.len() != self.pins.len() {
            return Err(SignError::Preflight("provider pin count differs".into()));
        }
        if self.pins.is_empty() {
            return Ok(());
        }
        let home = tempfile::tempdir().map_err(|e| SignError::Preflight(e.to_string()))?;
        let dist = Dist::open_keyless(home.path(), Options::default())
            .map_err(|e| SignError::Preflight(e.to_string()))?;
        let own_listings = watane_dist::live_listings_for_signing(own_history)
            .map_err(|e| SignError::Preflight(e.to_string()))?;
        let mut seen = std::collections::BTreeSet::new();
        for pin in &self.pins {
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
            if !wanted.contains(&(reference.publisher.clone(), reference.slug.clone()))
                || !seen.insert((reference.publisher.clone(), reference.slug.clone()))
                || !own_listings.iter().any(|listed| listed == &link)
            {
                return Err(SignError::Preflight(
                    "provider has no matching live own listing".into(),
                ));
            }
            dist.fetch_exact_live(&reference, &link, entry, &package)
                .map_err(|e| SignError::Preflight(e.to_string()))?;
        }
        Ok(())
    }
}

struct GithubProvenance {
    token: String,
    repo: String,
    run_id: u64,
    run_attempt: u64,
    workflow_sha: String,
    default_branch: String,
}
fn reserved_artifact_run_matches(
    reservation: &PendingRelease,
    artifact_run_id: u64,
    signer_run_id: u64,
    signer_attempt: u64,
) -> bool {
    reservation.run_id == signer_run_id
        && reservation.run_attempt == signer_attempt
        && artifact_run_id == reservation.run_id
}
impl ArtifactProvenance for GithubProvenance {
    fn verify(&self, reservation: &PendingRelease) -> Result<(), SignError> {
        let url = format!(
            "https://api.github.com/repos/{}/actions/artifacts/{}",
            self.repo, reservation.artifact_id
        );
        let agent =
            ureq::Agent::new_with_config(ureq::Agent::config_builder().max_redirects(0).build());
        let response = agent
            .get(&url)
            .header("Authorization", &format!("Bearer {}", self.token))
            .header("Accept", "application/vnd.github+json")
            .call()
            .map_err(|e| SignError::Provenance(format!("artifact API: {e}")))?;
        let artifact = bounded_json(response).map_err(SignError::Provenance)?;
        if !reserved_artifact_run_matches(
            reservation,
            artifact["workflow_run"]["id"].as_u64().unwrap_or_default(),
            self.run_id,
            self.run_attempt,
        ) || artifact["id"].as_u64().map(|n| n.to_string())
            != Some(reservation.artifact_id.clone())
            || artifact["expired"] != false
            || artifact["digest"].as_str() != Some(&reservation.artifact_digest)
            || artifact["workflow_run"]["id"].as_u64() != Some(reservation.run_id)
        {
            return Err(SignError::Provenance(
                "artifact metadata differs from reservation".into(),
            ));
        }
        let binding = format!(
            "{}\0{}\0{}\0{}",
            reservation.source_repo,
            reservation.source_commit,
            reservation.mod_path,
            reservation.package_digest
        );
        let expected_name = format!(
            "watane-release-{}-{}-{}",
            reservation.run_id,
            reservation.run_attempt,
            blake3::hash(binding.as_bytes()).to_hex()
        );
        if artifact["name"].as_str() != Some(&expected_name) {
            return Err(SignError::Provenance(
                "artifact name does not bind admitted source and attempt".into(),
            ));
        }
        let run_url = format!(
            "https://api.github.com/repos/{}/actions/runs/{}/attempts/{}",
            self.repo, self.run_id, self.run_attempt
        );
        let response = agent
            .get(&run_url)
            .header("Authorization", &format!("Bearer {}", self.token))
            .header("Accept", "application/vnd.github+json")
            .call()
            .map_err(|e| SignError::Provenance(format!("run API: {e}")))?;
        let run = bounded_json(response).map_err(SignError::Provenance)?;
        if run["id"].as_u64() != Some(self.run_id)
            || run["run_attempt"].as_u64() != Some(self.run_attempt)
            || run["head_sha"].as_str() != Some(&self.workflow_sha)
            || run["head_repository"]["full_name"].as_str() != Some(&self.repo)
            || run["head_branch"].as_str() != Some(&self.default_branch)
            || !matches!(run["event"].as_str(), Some("workflow_dispatch"))
        {
            return Err(SignError::Provenance(
                "run attempt or protected workflow commit differs".into(),
            ));
        }
        Ok(())
    }
}

#[derive(Deserialize)]
struct AllowedSource {
    source_repo: String,
    mod_path: String,
    protected_branch: String,
}

fn github_get_json(url: &str, token: &str) -> Result<serde_json::Value, String> {
    let agent =
        ureq::Agent::new_with_config(ureq::Agent::config_builder().max_redirects(0).build());
    let response = agent
        .get(url)
        .header("Authorization", &format!("Bearer {token}"))
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())?;
    bounded_json(response)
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
    let branch = response["default_branch"]
        .as_str()
        .ok_or("controller default branch missing")?;
    if branch.is_empty()
        || !branch
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/'))
    {
        return Err("invalid controller default branch".into());
    }
    let branch_path: String = url::form_urlencoded::byte_serialize(branch.as_bytes()).collect();
    let protected = github_get_json(
        &format!("https://api.github.com/repos/{repo}/branches/{branch_path}"),
        token,
    )?;
    if protected["protected"] != true {
        return Err("controller default branch is not protected".into());
    }
    Ok(branch.into())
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

fn protected_source_check(
    repo: &str,
    workflow_sha: &str,
    token: &str,
    pending: &PendingRelease,
) -> Result<(), String> {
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
    let content = github_get_json(&config_url, token)?;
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
    let allowed: Vec<AllowedSource> =
        serde_json::from_slice(&bytes).map_err(|_| "invalid protected allowlist")?;
    let source = allowed
        .iter()
        .find(|a| a.source_repo == pending.source_repo && a.mod_path == pending.mod_path)
        .ok_or("source and mod are not protected allowlist entries")?;
    if !source
        .protected_branch
        .split('/')
        .all(|part| component(part) && part != "." && part != "..")
    {
        return Err("invalid protected branch name".into());
    }
    let branch_path: String =
        url::form_urlencoded::byte_serialize(source.protected_branch.as_bytes()).collect();
    let source_branch = github_get_json(
        &format!(
            "https://api.github.com/repos/{}/branches/{}",
            pending.source_repo, branch_path
        ),
        token,
    )?;
    if source_branch["protected"] != true {
        return Err("source release branch is not protected".into());
    }
    let compare_url = format!(
        "https://api.github.com/repos/{}/compare/{}...{}",
        pending.source_repo, pending.source_commit, branch_path
    );
    let comparison = github_get_json(&compare_url, token)?;
    if !matches!(comparison["status"].as_str(), Some("ahead" | "identical")) {
        return Err("source commit is not on authorized release branch".into());
    }
    Ok(())
}

fn decode_base64(input: &str) -> Option<[u8; 32]> {
    let value = input.trim_end_matches('=');
    if input.len() != 44 || !input.ends_with('=') || value.len() != 43 {
        return None;
    }
    let mut bytes = Vec::with_capacity(32);
    let mut accumulator = 0u32;
    let mut bits = 0u8;
    for byte in value.bytes() {
        let digit = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        accumulator = (accumulator << 6) | u32::from(digit);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((accumulator >> bits) as u8);
            accumulator &= (1 << bits) - 1;
        }
    }
    if bits != 2 || accumulator != 0 {
        return None;
    }
    bytes.try_into().ok()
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
    if member.name() != "package.watane"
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
    protected_source_check(repo, &workflow_sha, &token, pending)?;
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
        &LivePreflight { pins },
        &GithubProvenance {
            token: token.clone(),
            repo: repo.into(),
            run_id,
            run_attempt,
            workflow_sha,
            default_branch,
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
        LivePreflight { pins: vec![] }
            .verify(&release, &[])
            .unwrap();
    }
    #[test]
    fn reserved_artifact_can_be_signed_by_a_later_protected_run() {
        let reservation = PendingRelease {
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
        assert!(reserved_artifact_run_matches(&reservation, 100, 101, 2));
    }
    #[test]
    fn seed_decoder_accepts_only_canonical_32_byte_value() {
        assert_eq!(
            decode_base64("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="),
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
}
