//! host's integration tests as one test binary: each file of this folder is a module,
//! so a change links one binary instead of one per file (factory/README.md, test kinds).

mod adv_s443_nested;
mod adv_s443_r2;
#[cfg(unix)]
mod adv_s448;
#[cfg(unix)]
mod adv_s449;
mod adv_s568;
mod adv_s96;
mod agent_load;
#[cfg(unix)] // Its homes launch the fake Claude, a Unix script made executable by mode bits.
mod agent_tools;
mod binds;
#[cfg(unix)] // Uses the Unix Claude process-group fixtures.
mod claude;
#[cfg(unix)] // Uses the Unix Claude process-group fixtures.
mod claude_launch;
mod collect;
mod configuration;
#[cfg(unix)] // Uses the Unix Claude rig, Unix symlinks and the fake Claude script.
mod consent;
mod env;
mod follow;
mod followed_keys;
mod followed_read;
mod harness;
#[cfg(unix)] // Uses the Unix Claude process-group fixtures.
mod host_info;
mod https_stream;
mod json;
mod kept_state;
mod manage;
mod mcp;
#[cfg(unix)] // Writes the 0600 identity key of the test log.
mod p17;
mod preview_enable;
mod program;
mod r7;
mod regress_s443;
mod regress_s443_page;
mod regress_s443_r2;
mod regress_s443_r3;
mod regress_s450;
mod regress_s464;
mod regress_s466;
mod regress_s568;
mod requests;
mod runtime;
mod s443_bad_refusal_admission;
mod s443_nested_refusal_probe;
mod s443_sync_provider_link;
#[cfg(unix)]
mod s448_session;
mod s452;
mod s466;
mod s524;
mod s524_mismatch;
mod s524_r2_drop;
mod s524_r2_spin;
mod s524_review_fence;
mod s524_review_lifetime;
mod scope;
#[cfg(unix)]
mod scripted_preview;
mod streams;
mod verify;

mod folder_store;

mod folder;

fn active_root(home: &std::path::Path) -> std::path::PathBuf {
    match std::fs::read_to_string(home.join("catalog.current")) {
        Ok(id) => home.join("generations").join(id.trim()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => home.to_path_buf(),
        Err(error) => panic!("read catalog.current: {error}"),
    }
}

fn active_catalog(home: &std::path::Path) -> std::path::PathBuf {
    active_root(home).join("installed.json")
}

fn active_mods(home: &std::path::Path) -> std::path::PathBuf {
    active_root(home).join("mods")
}
