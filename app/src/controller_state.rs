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

/// Why `channel_handoff_configure` refuses the fetched state, or `None`.
pub(crate) fn configure_refusal(
    channel: &str,
    writer: Option<&WriterState>,
    previous: Option<&ControllerConfig>,
    controller_repo: &str,
    state_ref: &str,
) -> Option<&'static str> {
    if writer.is_some_and(|w| w.channel != channel) {
        return Some("The controller state belongs to another channel.");
    }
    let revision = writer.map_or(0, |w| w.revision);
    if previous.is_some_and(|p| {
        p.controller_repo == controller_repo
            && p.state_ref == state_ref
            && revision < p.last_revision
    }) {
        return Some("Controller state is older than the last verified revision.");
    }
    None
}

fn state_refusal(config: &ControllerConfig, writer: &WriterState) -> Option<&'static str> {
    (writer.version != 1
        || writer.channel != config.channel
        || writer.revision < config.last_revision)
        .then_some("Controller state is stale or mismatched.")
}

fn holder_refusal(
    config: &ControllerConfig,
    writer: &WriterState,
    no_slot: &'static str,
) -> Option<&'static str> {
    match &writer.mode {
        WriterMode::App { holder, .. } if *holder == config.holder => None,
        WriterMode::App { .. } => Some("App holder differs."),
        _ => Some(no_slot),
    }
}

/// Why `channel_handoff_take` refuses the controller state, or `None`.
pub(crate) fn take_refusal(
    config: &ControllerConfig,
    writer: &WriterState,
) -> Option<&'static str> {
    state_refusal(config, writer)
        .or_else(|| holder_refusal(config, writer, "Controller has not granted an app slot."))
}

/// Why `channel_handoff_return` refuses the controller state, or `None`.
pub(crate) fn return_refusal(
    config: &ControllerConfig,
    writer: &WriterState,
) -> Option<&'static str> {
    state_refusal(config, writer)
        .or_else(|| holder_refusal(config, writer, "Controller has no app slot."))
}

/// Why `channel_handoff_return` refuses a closed slot, or `None`.
pub(crate) fn closed_slot_refusal(
    config: &ControllerConfig,
    slot: &AppSlot,
) -> Option<&'static str> {
    (slot.controller_repo != config.controller_repo
        || slot.state_ref != config.state_ref
        || slot.holder != config.holder)
        .then_some("Closed slot differs from controller configuration.")
}

/// The local-config half of the slot decision: channel, repo, ref and holder.
pub(crate) fn config_binds_slot(
    config: &ControllerConfig,
    channel: Option<&str>,
    slot: &AppSlot,
) -> bool {
    Some(config.channel.as_str()) == channel
        && config.controller_repo == slot.controller_repo
        && config.state_ref == slot.state_ref
        && config.holder == slot.holder
}

/// The whole slot decision, pure: the local config binds the slot and the
/// protected state matches it under this app's own key.
pub(crate) fn slot_ok(
    config: &ControllerConfig,
    channel: Option<&str>,
    state: &WriterState,
    own_key: &str,
    slot: &AppSlot,
) -> bool {
    config_binds_slot(config, channel, slot)
        && slot_matches(state, slot, &config.channel, own_key, config.last_revision)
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
        if !config_binds_slot(&config, channel.as_deref(), slot) {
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
        if !slot_ok(&config, channel.as_deref(), &state, &handoff_key, slot) {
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

    fn config() -> ControllerConfig {
        ControllerConfig {
            controller_repo: "owner/repo".into(),
            state_ref: "refs/heads/state".into(),
            holder: "my-app".into(),
            channel: "publisher".into(),
            read_token: "t".into(),
            last_revision: 4,
        }
    }

    // #506 AC1
    #[test]
    fn ac1_slot_ok_decides_each_mismatch() {
        let (c, s, sl) = (config(), state(), slot());
        let key = "07".repeat(32);
        let ch = Some("publisher");
        assert!(slot_ok(&c, ch, &s, &key, &sl));
        assert!(!slot_ok(&c, Some("other"), &s, &key, &sl));
        assert!(!slot_ok(&c, None, &s, &key, &sl));
        let mut w = sl.clone();
        w.controller_repo = "other/repo".into();
        assert!(!slot_ok(&c, ch, &s, &key, &w));
        let mut w = sl.clone();
        w.state_ref = "refs/heads/other".into();
        assert!(!slot_ok(&c, ch, &s, &key, &w));
        let mut w = sl.clone();
        w.holder = "other-app".into();
        assert!(!slot_ok(&c, ch, &s, &key, &w));
        assert!(!slot_ok(&c, ch, &s, &"08".repeat(32), &sl));
        // The local config alone differs: the slot and state still agree.
        let mut d = c.clone();
        d.controller_repo = "other/repo".into();
        assert!(!slot_ok(&d, ch, &s, &key, &sl));
        let mut d = c.clone();
        d.state_ref = "refs/heads/other".into();
        assert!(!slot_ok(&d, ch, &s, &key, &sl));
        let mut d = c.clone();
        d.holder = "other-app".into();
        assert!(!slot_ok(&d, ch, &s, &key, &sl));
    }

    // #506 AC3
    #[test]
    fn ac3_configure_refusals() {
        let (c, s) = (config(), state());
        assert_eq!(
            configure_refusal(
                "publisher",
                Some(&s),
                None,
                "owner/repo",
                "refs/heads/state"
            ),
            None
        );
        assert_eq!(
            configure_refusal("publisher", None, None, "owner/repo", "refs/heads/state"),
            None
        );
        assert_eq!(
            configure_refusal("other", Some(&s), None, "owner/repo", "refs/heads/state"),
            Some("The controller state belongs to another channel.")
        );
        let mut newer = c.clone();
        newer.last_revision = 5;
        let older = "Controller state is older than the last verified revision.";
        assert_eq!(
            configure_refusal(
                "publisher",
                Some(&s),
                Some(&newer),
                "owner/repo",
                "refs/heads/state"
            ),
            Some(older)
        );
        assert_eq!(
            configure_refusal(
                "publisher",
                None,
                Some(&newer),
                "owner/repo",
                "refs/heads/state"
            ),
            Some(older)
        );
        // the same revision as the last verified one is no rollback
        assert_eq!(
            configure_refusal(
                "publisher",
                Some(&s),
                Some(&c),
                "owner/repo",
                "refs/heads/state"
            ),
            None
        );
        // another repo or ref is a different controller: no rollback claim
        assert_eq!(
            configure_refusal(
                "publisher",
                Some(&s),
                Some(&newer),
                "x/y",
                "refs/heads/state"
            ),
            None
        );
        assert_eq!(
            configure_refusal(
                "publisher",
                Some(&s),
                Some(&newer),
                "owner/repo",
                "refs/heads/z"
            ),
            None
        );
    }

    // #506 AC3
    #[test]
    fn ac3_take_and_return_refusals() {
        let c = config();
        let stale = "Controller state is stale or mismatched.";
        for f in [take_refusal, return_refusal] {
            assert_eq!(f(&c, &state()), None);
            let mut s = state();
            s.version = 2;
            assert_eq!(f(&c, &s), Some(stale));
            let mut s = state();
            s.channel = "other".into();
            assert_eq!(f(&c, &s), Some(stale));
            let mut s = state();
            s.revision = 3;
            assert_eq!(f(&c, &s), Some(stale));
            let mut s = state();
            s.mode = WriterMode::App {
                holder: "x".into(),
                generation: 3,
                granted_head: None,
            };
            assert_eq!(f(&c, &s), Some("App holder differs."));
        }
        let mut paused = state();
        paused.mode = WriterMode::Paused;
        assert_eq!(
            take_refusal(&c, &paused),
            Some("Controller has not granted an app slot.")
        );
        assert_eq!(
            return_refusal(&c, &paused),
            Some("Controller has no app slot.")
        );
    }

    // #506 AC3
    #[test]
    fn ac3_closed_slot_refusal() {
        let c = config();
        assert_eq!(closed_slot_refusal(&c, &slot()), None);
        let msg = Some("Closed slot differs from controller configuration.");
        let mut s = slot();
        s.controller_repo = "x/y".into();
        assert_eq!(closed_slot_refusal(&c, &s), msg);
        let mut s = slot();
        s.state_ref = "refs/heads/z".into();
        assert_eq!(closed_slot_refusal(&c, &s), msg);
        let mut s = slot();
        s.holder = "x".into();
        assert_eq!(closed_slot_refusal(&c, &s), msg);
    }
}
