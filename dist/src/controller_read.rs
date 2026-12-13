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
    struct FakeServer {
        done: std::sync::mpsc::Sender<()>,
        thread: std::thread::JoinHandle<()>,
    }
    impl FakeServer {
        fn join(self) -> std::thread::Result<()> {
            let _ = self.done.send(());
            self.thread.join()
        }
    }
    fn fake_api(
        state: WriterState,
        redirect: bool,
        absent: bool,
        protected: bool,
        state_ref: &str,
    ) -> (String, FakeServer) {
        let state_ref = state_ref.to_owned();
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let url = format!("http://{}", server.server_addr());
        let (done, consumed) = std::sync::mpsc::channel();
        let handle = std::thread::spawn(move || {
            // Answers by path and stops after the last request the case expects. Each request
            // and response is logged: #552/#524 failed with the client's `Connection reset by
            // peer`, cause not found, and the log names the step it hit when it recurs.
            let branch = state_ref
                .strip_prefix("refs/heads/")
                .unwrap()
                .replace('/', "%2F");
            let branch_path = format!("/repos/owner/repo/branches/{branch}");
            let ref_path = format!(
                "/repos/owner/repo/git/ref/{}",
                state_ref.strip_prefix("refs/").unwrap()
            );
            let contents_path = "/repos/owner/repo/contents/state.json?ref=aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
            let last = if redirect || !protected {
                &branch_path
            } else {
                contents_path
            };
            let json =
                || tiny_http::Header::from_bytes("Content-Type", "application/json").unwrap();
            loop {
                let request = server.recv().unwrap();
                let url = request.url().to_owned();
                eprintln!("fake_api: received {url}");
                assert!(
                    request
                        .headers()
                        .iter()
                        .any(|header| header.field.equiv("Authorization")
                            && header.value.as_str() == "Bearer read-token"),
                    "{url}"
                );
                let response = if redirect {
                    tiny_http::Response::empty(302)
                        .with_header(
                            tiny_http::Header::from_bytes("Location", "https://evil.example/")
                                .unwrap(),
                        )
                        .boxed()
                } else if url == branch_path {
                    tiny_http::Response::from_string(
                        serde_json::json!({"protected": protected}).to_string(),
                    )
                    .with_header(json())
                    .boxed()
                } else if url == ref_path {
                    tiny_http::Response::from_string(
                        serde_json::json!({"object":{"type":"commit","sha":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}}).to_string(),
                    )
                    .with_header(json())
                    .boxed()
                } else if url == contents_path && absent {
                    tiny_http::Response::empty(404).boxed()
                } else if url == contents_path {
                    let encoded = base64::engine::general_purpose::STANDARD
                        .encode(serde_json::to_vec(&state).unwrap());
                    tiny_http::Response::from_string(
                        serde_json::json!({"encoding":"base64","content":encoded}).to_string(),
                    )
                    .with_header(json())
                    .boxed()
                } else {
                    panic!("unexpected request {url}");
                };
                request.respond(response).unwrap();
                eprintln!("fake_api: answered {url}");
                if url == *last {
                    break;
                }
            }
            // `respond` returns before the client necessarily consumes the
            // last response. Keep the listener alive until the test's read
            // completes, including its 404 and redirect cases.
            let _ = consumed.recv();
        });
        (
            url,
            FakeServer {
                done,
                thread: handle,
            },
        )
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
        let (url, server) = fake_api(state(), false, false, true, "refs/heads/state");
        let (tip, state) =
            read_exact_tip_at(&url, "owner/repo", "refs/heads/state", "read-token").unwrap();
        assert_eq!(tip, "a".repeat(40));
        assert_eq!(state.unwrap().revision, 1);
        server.join().unwrap();
    }

    #[test]
    fn rejects_redirects_and_mismatched_state() {
        let (url, server) = fake_api(state(), true, false, true, "refs/heads/state");
        read_exact_tip_at(&url, "owner/repo", "refs/heads/state", "read-token").unwrap_err();
        server.join().unwrap();
        let mut wrong = state();
        wrong.state_ref = "refs/heads/other".into();
        let (url, server) = fake_api(wrong, false, false, true, "refs/heads/state");
        assert!(matches!(
            read_exact_tip_at(&url, "owner/repo", "refs/heads/state", "read-token"),
            Err(ControllerReadError::Mismatch)
        ));
        server.join().unwrap();
    }

    #[test]
    fn authenticated_ref_with_no_state_file_is_absent() {
        let (url, server) = fake_api(state(), false, true, true, "refs/heads/state");
        let (_, found) =
            read_exact_tip_at(&url, "owner/repo", "refs/heads/state", "read-token").unwrap();
        assert!(found.is_none());
        server.join().unwrap();
    }

    #[test]
    fn unprotected_state_branch_is_refused_before_reading_tip() {
        let (url, server) = fake_api(state(), false, false, false, "refs/heads/state");
        assert!(matches!(
            read_exact_tip_at(&url, "owner/repo", "refs/heads/state", "read-token"),
            Err(ControllerReadError::BadResponse)
        ));
        server.join().unwrap();
    }

    #[test]
    fn target_rejects_traversal_tags_and_wrong_repo() {
        assert!(target_ok("owner/repo", "refs/heads/state"));
        for reference in [
            "refs/tags/state",
            "refs/heads/../state",
            "refs/heads/.hidden/..",
        ] {
            assert!(!target_ok("owner/repo", reference), "{reference}");
        }
        for repo in ["owner/../repo", "other/repo/extra", "owner//repo"] {
            assert!(!target_ok(repo, "refs/heads/state"), "{repo}");
        }
    }

    #[test]
    fn nested_branch_is_encoded_and_state_must_match_repo_and_ref() {
        let mut nested = state();
        nested.state_ref = "refs/heads/release/state".into();
        let (url, server) = fake_api(nested, false, false, true, "refs/heads/release/state");
        let (_, found) =
            read_exact_tip_at(&url, "owner/repo", "refs/heads/release/state", "read-token")
                .unwrap();
        assert!(found.is_some());
        server.join().unwrap();

        let mut wrong = state();
        wrong.controller_repo = "other/repo".into();
        let (url, server) = fake_api(wrong, false, false, true, "refs/heads/state");
        assert!(matches!(
            read_exact_tip_at(&url, "owner/repo", "refs/heads/state", "read-token"),
            Err(ControllerReadError::Mismatch)
        ));
        server.join().unwrap();
    }

    #[test]
    fn response_json_accepts_limit_and_rejects_valid_json_over_one_mib() {
        for (size, accepted) in [(1_048_576, true), (1_048_577, false)] {
            let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
            let url = format!("http://{}", server.server_addr());
            let body = format!("\"{}\"", "a".repeat(size - 2));
            let handle = std::thread::spawn(move || {
                server
                    .recv()
                    .unwrap()
                    .respond(tiny_http::Response::from_string(body))
                    .unwrap();
            });
            let response = ureq::get(&url).call().unwrap();
            let result = response_json::<serde_json::Value>(response);
            assert_eq!(
                result.is_ok(),
                accepted,
                "body size {size}: is_ok {}, error {:?}",
                result.is_ok(),
                result.as_ref().err()
            );
            handle.join().unwrap();
        }
    }
}
