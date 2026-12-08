//! Local controller configuration and app slot verification.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use watane_dist::{AppSlot, Dist, DistError, WriterMode, WriterState};

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct ControllerConfig {
    pub(crate) controller_repo: String,
    pub(crate) state_ref: String,
    pub(crate) holder: String,
    pub(crate) channel: String,
    pub(crate) read_token: String,
    pub(crate) last_revision: u64,
}

fn config_path(home: &Path) -> PathBuf {
    home.join("handoff").join("controller.json")
}

pub(crate) fn read_config(home: &Path) -> std::io::Result<Option<ControllerConfig>> {
    let path = config_path(home);
    let metadata = match std::fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    if !metadata.file_type().is_file() {
        return Err(std::io::Error::other(
            "controller config is not a regular file",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err(std::io::Error::other("controller config is not private"));
        }
    }
    let bytes = std::fs::read(path)?;
    if bytes.len() > 8192 {
        return Err(std::io::Error::other("controller config is too large"));
    }
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(std::io::Error::other)
}

pub(crate) fn write_config(home: &Path, config: &ControllerConfig) -> std::io::Result<()> {
    let dir = home.join("handoff");
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)?;
        let metadata = std::fs::symlink_metadata(&dir)?;
        if metadata.file_type().is_symlink() || metadata.permissions().mode() & 0o077 != 0 {
            return Err(std::io::Error::other("handoff directory is not private"));
        }
    }
    #[cfg(not(unix))]
    std::fs::create_dir_all(&dir)?;
    let path = config_path(home);
    let mut suffix = [0u8; 16];
    getrandom::fill(&mut suffix).map_err(|e| std::io::Error::other(e.to_string()))?;
    let tmp_path = dir.join(format!(
        ".controller-{}",
        suffix
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    ));
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600)
    };
    let mut tmp = options.open(&tmp_path)?;
    use std::io::Write;
    tmp.write_all(&serde_json::to_vec(config).map_err(std::io::Error::other)?)?;
    tmp.sync_all()?;
    drop(tmp);
    std::fs::rename(tmp_path, path)?;
    std::fs::File::open(dir)?.sync_all()
}

pub(crate) fn slot_matches(
    state: &WriterState,
    slot: &AppSlot,
    channel: &str,
    handoff_key: &str,
    min_revision: u64,
) -> bool {
    if state.version != 1
        || state.revision < min_revision
        || state.channel != channel
        || state.handoff_key != handoff_key
        || state.controller_repo != slot.controller_repo
        || state.state_ref != slot.state_ref
        || state.pending.is_some()
    {
        return false;
    }
    let WriterMode::App {
        holder,
        generation,
        granted_head,
    } = &state.mode
    else {
        return false;
    };
    let selected = slot.granted_head.map(|h| (h.seq, h.id.to_string()));
    let record = granted_head.as_ref().map(|h| (h.seq, h.id.clone()));
    holder == &slot.holder
        && *generation == slot.generation
        && selected == record
        && state.head.as_ref() == granted_head.as_ref()
}

pub(crate) fn install_verifier(dist: &Arc<Dist>, home: &Path) {
    let home = home.to_owned();
    let channel = dist.identity().map(|key| key.to_string());
    dist.set_app_slot_verifier(Arc::new(move |slot| {
        let config = read_config(&home)
            .map_err(|_| DistError::WriterHandoff {
                cause: "controller configuration unreadable",
            })?
            .ok_or(DistError::WriterHandoff {
                cause: "controller not configured",
            })?;
        if Some(config.channel.as_str()) != channel.as_deref()
            || config.controller_repo != slot.controller_repo
            || config.state_ref != slot.state_ref
            || config.holder != slot.holder
        {
            return Ok(false);
        }
        let (_, state) = watane_dist::read_controller_state(
            &config.controller_repo,
            &config.state_ref,
            &config.read_token,
        )
        .map_err(|_| DistError::WriterHandoff {
            cause: "protected controller state unavailable",
        })?;
        let seed = crate::channel_handoff::load_or_create_seed(&home).map_err(|_| {
            DistError::WriterHandoff {
                cause: "handoff key unavailable",
            }
        })?;
        let handoff_key = crate::channel_handoff::public_key_hex(&seed).map_err(|_| {
            DistError::WriterHandoff {
                cause: "handoff key invalid",
            }
        })?;
        if !slot_matches(
            &state,
            slot,
            &config.channel,
            &handoff_key,
            config.last_revision,
        ) {
            return Ok(false);
        }
        if state.revision > config.last_revision {
            let mut next = config;
            next.last_revision = state.revision;
            write_config(&home, &next).map_err(|_| DistError::WriterHandoff {
                cause: "controller revision could not be persisted",
            })?;
        }
        Ok(true)
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> WriterState {
        serde_json::from_value(serde_json::json!({
            "version":1,"controller_repo":"owner/repo","state_ref":"refs/heads/state",
            "control_ref":"refs/heads/control","channel":"publisher","site":"https://example.test/","participant_actor_id":1,
            "handoff_key":"07".repeat(32),"revision":4,"last_generation":2,
            "head":null,"mode":{"kind":"app","holder":"my-app","generation":3,"granted_head":null},"pending":null
        })).unwrap()
    }

    fn slot() -> AppSlot {
        AppSlot {
            controller_repo: "owner/repo".into(),
            state_ref: "refs/heads/state".into(),
            holder: "my-app".into(),
            generation: 3,
            granted_head: None,
        }
    }

    #[test]
    fn slot_match_binds_remote_state_and_revision() {
        let s = state();
        let slot = slot();
        let handoff = "07".repeat(32);
        assert!(slot_matches(&s, &slot, "publisher", &handoff, 4));
        assert!(!slot_matches(&s, &slot, "publisher", &"08".repeat(32), 4));
        assert!(!slot_matches(&s, &slot, "other", &handoff, 4));
        assert!(!slot_matches(&s, &slot, "publisher", &handoff, 5));
        let mut wrong = slot.clone();
        wrong.holder = "other-app".into();
        assert!(!slot_matches(&s, &wrong, "publisher", &handoff, 4));
        wrong = slot.clone();
        wrong.generation = 2;
        assert!(!slot_matches(&s, &wrong, "publisher", &handoff, 4));
        wrong = slot.clone();
        wrong.controller_repo = "other/repo".into();
        assert!(!slot_matches(&s, &wrong, "publisher", &handoff, 4));
        wrong = slot.clone();
        wrong.state_ref = "refs/heads/other".into();
        assert!(!slot_matches(&s, &wrong, "publisher", &handoff, 4));
        let mut changed = s.clone();
        changed.mode = WriterMode::Paused;
        assert!(!slot_matches(&changed, &slot, "publisher", &handoff, 4));
    }
}
