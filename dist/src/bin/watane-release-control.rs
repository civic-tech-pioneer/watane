//! Validates participant-only state transitions from a protected control ref.
use base64::Engine;
use serde::Deserialize;
use std::path::Path;
use watane_dist::{
    Entry, HandoffProof, TrustedControlContext, WriterMode, WriterState, WriterStateError,
    check_site_prefix,
};

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Request {
    Enroll {
        channel: String,
        site: String,
        participant_actor_id: u64,
        export: Vec<String>,
        proof: Proof,
    },
    Pause,
    Take {
        holder: String,
        generation: u64,
    },
    Return {
        continuation: Vec<String>,
        proof: Proof,
    },
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Proof {
    #[serde(rename = "publicKey")]
    public_key: String,
    signature: String,
}
fn decode_hex(s: &str) -> Result<Vec<u8>, String> {
    if !s.len().is_multiple_of(2) {
        return Err("odd hex length".into());
    }
    s.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| {
            let text = std::str::from_utf8(p).map_err(|e| e.to_string())?;
            let b = u8::from_str_radix(text, 16).map_err(|e| e.to_string())?;
            if format!("{b:02x}") != text {
                return Err("non-canonical hex".into());
            }
            Ok(b)
        })
        .collect()
}
fn proof(value: Proof) -> Result<HandoffProof, String> {
    let public_key: [u8; 32] = base64::engine::general_purpose::STANDARD
        .decode(&value.public_key)
        .map_err(|_| "bad handoff key encoding")?
        .try_into()
        .map_err(|_| "bad handoff key")?;
    let signature: [u8; 64] = base64::engine::general_purpose::STANDARD
        .decode(&value.signature)
        .map_err(|_| "bad handoff signature encoding")?
        .try_into()
        .map_err(|_| "bad handoff signature")?;
    Ok(HandoffProof {
        public_key,
        signature,
    })
}
fn entries(values: &[String]) -> Result<Vec<Entry>, String> {
    values
        .iter()
        .map(|value| Entry::decode(&decode_hex(value)?).map_err(|e| e.to_string()))
        .collect()
}
fn transition(
    previous: Option<WriterState>,
    request: Request,
    context: &TrustedControlContext,
    state_ref: &str,
    control_ref: &str,
) -> Result<WriterState, String> {
    match request {
        Request::Enroll {
            channel,
            site,
            participant_actor_id,
            export,
            proof: raw_proof,
        } => {
            let proof = proof(raw_proof)?;
            let export = entries(&export)?;
            let published_channel = channel.clone();
            let published_repo = context.controller_repo.clone();
            let published_state_ref = state_ref.to_owned();
            let published_control_ref = control_ref.to_owned();
            let published_handoff_key = raw_hex(&proof.public_key);
            let published = move |site: &str, history: &[Entry]| -> Result<(), WriterStateError> {
                let head = history.last().map(|entry| watane_dist::HeadRecord {
                    seq: entry.seq(),
                    id: entry.id().to_string(),
                });
                let candidate = WriterState {
                    version: 1,
                    controller_repo: published_repo.clone(),
                    state_ref: published_state_ref.clone(),
                    control_ref: published_control_ref.clone(),
                    channel: published_channel.clone(),
                    site: site.into(),
                    participant_actor_id,
                    handoff_key: published_handoff_key.clone(),
                    revision: 0,
                    last_generation: 0,
                    head,
                    mode: WriterMode::Unattended,
                    pending: None,
                };
                check_site_prefix(&candidate, history)
                    .map_err(|_| WriterStateError::Invalid("published enrollment prefix differs"))
            };
            WriterState::enroll(
                previous.as_ref(),
                context,
                &context.controller_repo,
                state_ref,
                control_ref,
                &channel,
                &site,
                participant_actor_id,
                &export,
                &proof,
                &published,
            )
            .map_err(|e| e.to_string())
        }
        Request::Pause => {
            let mut state = previous.ok_or("no enrolled state")?;
            state.pause(context).map_err(|e| e.to_string())?;
            Ok(state)
        }
        Request::Take { holder, generation } => {
            let mut state = previous.ok_or("no enrolled state")?;
            state
                .take_app_slot(context, holder, generation)
                .map_err(|e| e.to_string())?;
            Ok(state)
        }
        Request::Return {
            continuation,
            proof: raw_proof,
        } => {
            let mut state = previous.ok_or("no enrolled state")?;
            state
                .return_app_slot(context, &entries(&continuation)?, &proof(raw_proof)?)
                .map_err(|e| e.to_string())?;
            Ok(state)
        }
    }
}
fn raw_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().collect();
    if args.len() != 6 {
        return Err(
            "usage: watane-release-control STATE.json REQUEST.json STATE_REF CONTROL_REF OUT.json"
                .into(),
        );
    }
    let previous = match std::fs::read(&args[1]) {
        Ok(bytes) => {
            Some(serde_json::from_slice::<WriterState>(&bytes).map_err(|e| e.to_string())?)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.to_string()),
    };
    let request: Request =
        serde_json::from_slice(&std::fs::read(&args[2]).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let repo = std::env::var("WATANE_CONTROLLER_REPO").map_err(|e| e.to_string())?;
    let control_ref = args[4].to_str().ok_or("invalid control ref")?;
    let context = TrustedControlContext {
        controller_repo: repo,
        control_ref: control_ref.into(),
        initiating_actor_id: std::env::var("WATANE_INITIATING_ACTOR_ID")
            .map_err(|e| e.to_string())?
            .parse()
            .map_err(|_| "bad initiating actor id")?,
        triggering_actor_id: std::env::var("WATANE_TRIGGERING_ACTOR_ID")
            .map_err(|e| e.to_string())?
            .parse()
            .map_err(|_| "bad triggering actor id")?,
    };
    let state = transition(
        previous,
        request,
        &context,
        args[3].to_str().ok_or("invalid state ref")?,
        control_ref,
    )?;
    state.validate().map_err(|e| e.to_string())?;
    let bytes = serde_json::to_vec(&state).map_err(|e| e.to_string())?;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(Path::new(&args[5]))
        .and_then(|mut file| {
            use std::io::Write;
            file.write_all(&bytes)?;
            file.sync_all()
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}
fn main() {
    if let Err(error) = run() {
        eprintln!("watane-release-control: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn state() -> WriterState {
        WriterState {
            version: 1,
            controller_repo: "o/controller".into(),
            state_ref: "refs/heads/state".into(),
            control_ref: "refs/heads/control".into(),
            channel: "9wm1eqn4wddis385xdgsym7b5ge9549zpcjhmdszymicopxj6acy".into(),
            site: "https://example.test/".into(),
            participant_actor_id: 42,
            handoff_key: "ea4a6c63e29c520abef5507b132ec5f9954776aebebe7b92421eea691446d22c".into(),
            revision: 0,
            last_generation: 0,
            head: None,
            mode: WriterMode::Unattended,
            pending: None,
        }
    }
    fn context(actor: u64) -> TrustedControlContext {
        TrustedControlContext {
            controller_repo: "o/controller".into(),
            control_ref: "refs/heads/control".into(),
            initiating_actor_id: actor,
            triggering_actor_id: actor,
        }
    }
    #[test]
    fn s429_dispatch_actor_cannot_pause_or_take_and_participant_can() {
        let denied = transition(
            Some(state()),
            Request::Pause,
            &context(7),
            "refs/heads/state",
            "refs/heads/control",
        );
        assert!(denied.unwrap_err().contains("participant"));
        let paused = transition(
            Some(state()),
            Request::Pause,
            &context(42),
            "refs/heads/state",
            "refs/heads/control",
        )
        .unwrap();
        assert!(matches!(paused.mode, WriterMode::Paused));
        let denied = transition(
            Some(paused.clone()),
            Request::Take {
                holder: "app".into(),
                generation: 1,
            },
            &context(7),
            "refs/heads/state",
            "refs/heads/control",
        );
        assert!(denied.unwrap_err().contains("participant"));
        let taken = transition(
            Some(paused),
            Request::Take {
                holder: "app".into(),
                generation: 1,
            },
            &context(42),
            "refs/heads/state",
            "refs/heads/control",
        )
        .unwrap();
        assert!(matches!(taken.mode, WriterMode::App { .. }));
    }
}
