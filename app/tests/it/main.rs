//! app's integration tests as one test binary: each file of this folder is a module,
//! so a change links one binary instead of one per file (factory/README.md, test kinds).

#[path = "../support/mod.rs"]
mod support;

mod agent;
mod api;
mod async_page;
mod build_on;
mod channels;
mod configuration;
mod find;
mod fixtures;
mod folder;
mod followed_read;
mod gui_isolation;
mod gui_shell;
mod identity;
mod j10;
mod j2;
mod j3;
mod j4;
mod j5;
mod j8;
mod j9;
#[cfg(unix)] // The Linux runner harness uses executable Bash fixtures.
mod linux_runner;
mod local_api;
mod look;
mod machines;
mod manage;
mod manager;
mod p17;
mod publish_all;
mod regress_s193;
mod regress_s55;
mod scope;
mod settings_dom;
mod static_config;
mod static_style;
mod support_selftest;
mod tokens;
mod two_machines;

mod contrast;
