//! pkg's integration tests as one test binary: each file of this folder is a module,
//! so a change links one binary instead of one per file (factory/README.md, test kinds).

#[path = "../support/release.rs"]
mod support;

mod add_provider;
mod agent_layer_world;
mod async_world;
mod component;
mod deps_json;
mod env;
mod folder;
mod followed_keys_grant;
mod followed_read_grant;
mod grant_claude_code;
mod grant_manage;
mod grants;
mod inputs;
mod lock;
mod mod_toml_judge;
mod mod_toml_main;
mod mod_toml_repository;
mod names;
mod outlet_functions;
mod p16_picked_folder;
mod p17_identity_sign_grant;
mod package;
mod release_agent_grants;
mod release_check;
mod release_golden;
mod release_refusals;
mod s22;
mod s46;
mod s49;
mod s57;
mod s91;
mod unpack_umask;
mod validation;
