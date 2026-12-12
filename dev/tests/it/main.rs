//! dev's integration tests as one test binary: each file of this folder is a module,
//! so a change links one binary instead of one per file (factory/README.md, test kinds).

// Cargo 1.100 supplies binary paths to integration tests at run time. Keep the
// existing test call sites working across Cargo versions.
fn binary_path(name: &str) -> &'static str {
    Box::leak(std::env::var(name).expect(name).into_boxed_str())
}
macro_rules! env {
    ("CARGO_BIN_EXE_watane-dev") => {
        crate::binary_path("CARGO_BIN_EXE_watane-dev")
    };
    ("CARGO_BIN_EXE_fake-watane") => {
        crate::binary_path("CARGO_BIN_EXE_fake-watane")
    };
    ("CARGO_BIN_EXE_fake-claude") => {
        crate::binary_path("CARGO_BIN_EXE_fake-claude")
    };
    ("CARGO_BIN_EXE_fake-gh") => {
        crate::binary_path("CARGO_BIN_EXE_fake-gh")
    };
    ("CARGO_BIN_EXE_scripted-responses") => {
        crate::binary_path("CARGO_BIN_EXE_scripted-responses")
    };
    ($name:literal) => {
        ::core::env!($name)
    };
}

#[path = "../in_process/mod.rs"]
mod in_process;
#[path = "../support/mod.rs"]
mod support;

mod add;
mod build_on;
#[cfg(unix)] // Fixture toolchains use executable POSIX scripts.
mod builder;
mod check;
mod contract;
#[cfg(unix)] // Fixture programs use executable POSIX scripts.
mod doctor;
mod drift;
mod ed25519;
mod envelope;
#[cfg(unix)] // Session fixtures use POSIX symlinks and signals.
mod fake_claude;
mod install;
#[cfg(unix)] // The journey starts and stops Unix preview process groups.
mod journey;
#[cfg(unix)] // The journey starts and stops Unix preview process groups.
mod journey_s11;
mod p17;
mod publish;
#[cfg(unix)]
mod regress_s172;
mod regress_s402;
#[cfg(unix)]
mod regress_s429;
mod regress_s78;
mod s446;
mod s449;
mod s452;
mod s460;
mod s466;
mod scripted;
mod scripted_host;
#[cfg(all(unix, debug_assertions, feature = "fake-claude"))]
mod scripted_preview;
mod search;
#[cfg(unix)] // Preview start and stop depend on Unix process groups.
mod serve;
#[cfg(windows)] // Verifies both Windows preview commands fail before starting a process.
mod serve_windows;
mod share;
mod unit_tests;
mod vendor;
mod version;

mod folder;
mod pins;
