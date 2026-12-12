//! `watane_dev`, the maker tools of watane; every module is public (TECHNICAL 1).

pub mod allowlist;
pub mod api;
pub mod build_on;
pub mod builder;
pub mod check;
pub mod cli;
pub mod contract;
pub mod deps;
pub mod doctor;
pub mod env;
pub mod json_eq;
pub mod outcome;
pub(crate) mod pins;
pub mod preview;
pub mod release;
#[cfg(feature = "fake-claude")]
pub mod scripted;
pub mod scripted_format;
pub mod share;
pub mod template;
pub mod toolchain;
pub mod unit;
