//! Authenticated exact-tip read of the protected controller state ref.

use crate::WriterState;
use base64::Engine;
use serde::Deserialize;
use std::io::Read;

#[derive(Debug, thiserror::Error)]
pub enum ControllerReadError {
    #[error("invalid controller repository or state ref")]
    InvalidTarget,
    #[error("controller API request failed: {0}")]
    Request(String),
    #[error("controller API returned an unexpected response")]
    BadResponse,
    #[error("controller state does not match the requested repository and ref")]
    Mismatch,
}

#[derive(Deserialize)]
struct RefResponse {
    object: RefObject,
}
#[derive(Deserialize)]
struct RefObject {
    sha: String,
    #[serde(rename = "type")]
    kind: String,
}
#[derive(Deserialize)]
struct ContentResponse {
    encoding: String,
    content: String,
}
#[derive(Deserialize)]
struct BranchResponse {
    protected: bool,
}

fn target_ok(repo: &str, state_ref: &str) -> bool {
    let Some((owner, name)) = repo.split_once('/') else {
        return false;
    };
    let component = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
            && s != "."
            && s != ".."
    };
    component(owner)
        && component(name)
        && state_ref.starts_with("refs/heads/")
        && state_ref.split('/').all(component)
}

fn response_json<T: for<'a> Deserialize<'a>>(
    response: ureq::http::Response<ureq::Body>,
) -> Result<T, ControllerReadError> {
    if response.status() != 200 {
        return Err(ControllerReadError::BadResponse);
    }
    let mut limited = response.into_body().into_reader().take(1_048_577);
    let mut bytes = Vec::new();
    limited
        .read_to_end(&mut bytes)
        .map_err(|e| ControllerReadError::Request(e.to_string()))?;
    if bytes.len() > 1_048_576 {
        return Err(ControllerReadError::BadResponse);
    }
    serde_json::from_slice(&bytes).map_err(|_| ControllerReadError::BadResponse)
}

/// Return the exact ref tip and the state file from that immutable commit.
/// `api_base` is fixed to api.github.com in production; tests can use a local fake.
fn read_exact_tip_at(
    api_base: &str,
    repo: &str,
    state_ref: &str,
    token: &str,
) -> Result<(String, Option<WriterState>), ControllerReadError> {
    if !target_ok(repo, state_ref) || token.is_empty() {
        return Err(ControllerReadError::InvalidTarget);
    }
    let agent = ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .max_redirects_will_error(false)
            .timeout_connect(Some(std::time::Duration::from_secs(10)))
            .timeout_global(Some(std::time::Duration::from_secs(30)))
            .build(),
    );
    let short_ref = state_ref
        .strip_prefix("refs/")
        .ok_or(ControllerReadError::InvalidTarget)?;
    let branch = state_ref
        .strip_prefix("refs/heads/")
        .ok_or(ControllerReadError::InvalidTarget)?;
    let encoded_branch = branch
        .bytes()
        .map(|b| match b {
            b'/' => "%2F".to_owned(),
            _ => (b as char).to_string(),
        })
        .collect::<String>();
    let branch_url = format!("{api_base}/repos/{repo}/branches/{encoded_branch}");
    let branch: BranchResponse = response_json(
        agent
            .get(&branch_url)
            .header("Authorization", &format!("Bearer {token}"))
            .header("Accept", "application/vnd.github+json")
            .call()
            .map_err(|e| ControllerReadError::Request(e.to_string()))?,
    )?;
    if !branch.protected {
        return Err(ControllerReadError::BadResponse);
    }
    let ref_url = format!("{api_base}/repos/{repo}/git/ref/{short_ref}");
    let reference: RefResponse = response_json(
        agent
            .get(&ref_url)
            .header("Authorization", &format!("Bearer {token}"))
            .header("Accept", "application/vnd.github+json")
            .call()
            .map_err(|e| ControllerReadError::Request(e.to_string()))?,
    )?;
    if reference.object.kind != "commit"
        || reference.object.sha.len() != 40
        || !reference
            .object
            .sha
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
    {
        return Err(ControllerReadError::BadResponse);
    }
    let url = format!(
        "{api_base}/repos/{repo}/contents/state.json?ref={}",
        reference.object.sha
    );
    let response = agent
        .get(&url)
        .header("Authorization", &format!("Bearer {token}"))
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| ControllerReadError::Request(e.to_string()))?;
    if response.status() == 404 {
        return Ok((reference.object.sha, None));
    }
    let content: ContentResponse = response_json(response)?;
    if content.encoding != "base64" {
        return Err(ControllerReadError::BadResponse);
    }
    let packed = content
        .content
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect::<Vec<_>>();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(packed)
        .map_err(|_| ControllerReadError::BadResponse)?;
    if bytes.len() > 1_048_576 {
        return Err(ControllerReadError::BadResponse);
    }
    let state: WriterState =
        serde_json::from_slice(&bytes).map_err(|_| ControllerReadError::BadResponse)?;
    state
        .validate()
        .map_err(|_| ControllerReadError::BadResponse)?;
    if serde_json::to_vec(&state).map_err(|_| ControllerReadError::BadResponse)? != bytes {
        return Err(ControllerReadError::BadResponse);
    }
    if state.version != 1
        || state.controller_repo != repo
        || state.state_ref != state_ref
        || state.channel.parse::<crate::PublisherKey>().is_err()
    {
        return Err(ControllerReadError::Mismatch);
    }
    Ok((reference.object.sha, Some(state)))
}

pub fn read_controller_state(
    repo: &str,
    state_ref: &str,
    token: &str,
) -> Result<(String, WriterState), ControllerReadError> {
    let (tip, state) = read_exact_tip_at("https://api.github.com", repo, state_ref, token)?;
    Ok((tip, state.ok_or(ControllerReadError::BadResponse)?))
}

/// A state ref may exist before its first enrollment record. The absence is
/// only accepted when the exact tip was read and its state file returned 404.
pub fn read_controller_state_optional(
    repo: &str,
    state_ref: &str,
    token: &str,
) -> Result<(String, Option<WriterState>), ControllerReadError> {
    read_exact_tip_at("https://api.github.com", repo, state_ref, token)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    fn fake_api(
        state: WriterState,
        redirect: bool,
        absent: bool,
        protected: bool,
    ) -> (String, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let count = if redirect || !protected { 1 } else { 3 };
            for index in 0..count {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if index == 0 {
                    assert!(line.starts_with("GET /repos/owner/repo/branches/state "));
                } else if index == 1 {
                    assert!(line.starts_with("GET /repos/owner/repo/git/ref/heads/state "));
                } else {
                    assert!(line.starts_with("GET /repos/owner/repo/contents/state.json?ref=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa "));
                }
                let mut authorized = false;
                loop {
                    line.clear();
                    reader.read_line(&mut line).unwrap();
                    if line == "\r\n" {
                        break;
                    }
                    if line.eq_ignore_ascii_case("authorization: Bearer read-token\r\n") {
                        authorized = true;
                    }
                }
                assert!(authorized);
                let body = if index == 0 {
                    serde_json::json!({"protected": protected}).to_string()
                } else if index == 1 {
                    serde_json::json!({"object":{"type":"commit","sha":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}}).to_string()
                } else {
                    let encoded = base64::engine::general_purpose::STANDARD
                        .encode(serde_json::to_vec(&state).unwrap());
                    serde_json::json!({"encoding":"base64","content":encoded}).to_string()
                };
                if redirect {
                    stream.write_all(b"HTTP/1.1 302 Found\r\nLocation: https://evil.example/\r\nContent-Length: 0\r\n\r\n").unwrap();
                } else if index == 2 && absent {
                    stream
                        .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n")
                        .unwrap();
                } else {
                    write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}", body.len(), body).unwrap();
                }
            }
        });
        (url, server)
    }

    fn state() -> WriterState {
        use ring::signature::KeyPair;
        let pair = ring::signature::Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        let channel = crate::PublicKey::from_bytes(pair.public_key().as_ref().try_into().unwrap())
            .unwrap()
            .to_string();
        serde_json::from_value(serde_json::json!({"version":1,"controller_repo":"owner/repo","state_ref":"refs/heads/state","control_ref":"refs/heads/control","channel":channel,"site":"https://example.test/","participant_actor_id":1,"handoff_key":"07".repeat(32),"revision":1,"last_generation":0,"head":null,"mode":{"kind":"paused"},"pending":null})).unwrap()
    }

    #[test]
    fn reads_state_from_exact_commit_with_token() {
        let (url, server) = fake_api(state(), false, false, true);
        let (tip, state) =
            read_exact_tip_at(&url, "owner/repo", "refs/heads/state", "read-token").unwrap();
        assert_eq!(tip, "a".repeat(40));
        assert_eq!(state.unwrap().revision, 1);
        server.join().unwrap();
    }

    #[test]
    fn rejects_redirects_and_mismatched_state() {
        let (url, server) = fake_api(state(), true, false, true);
        assert!(read_exact_tip_at(&url, "owner/repo", "refs/heads/state", "read-token").is_err());
        server.join().unwrap();
        let mut wrong = state();
        wrong.state_ref = "refs/heads/other".into();
        let (url, server) = fake_api(wrong, false, false, true);
        assert!(matches!(
            read_exact_tip_at(&url, "owner/repo", "refs/heads/state", "read-token"),
            Err(ControllerReadError::Mismatch)
        ));
        server.join().unwrap();
    }

    #[test]
    fn authenticated_ref_with_no_state_file_is_absent() {
        let (url, server) = fake_api(state(), false, true, true);
        let (_, found) =
            read_exact_tip_at(&url, "owner/repo", "refs/heads/state", "read-token").unwrap();
        assert!(found.is_none());
        server.join().unwrap();
    }

    #[test]
    fn unprotected_state_branch_is_refused_before_reading_tip() {
        let (url, server) = fake_api(state(), false, false, false);
        assert!(matches!(
            read_exact_tip_at(&url, "owner/repo", "refs/heads/state", "read-token"),
            Err(ControllerReadError::BadResponse)
        ));
        server.join().unwrap();
    }
}
