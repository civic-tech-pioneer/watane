//! `watane-pkg`: what a mod, a package and a release are (TECHNICAL 1).
//! Re-exports only; no logic.

mod add;
pub use add::{add_provider, is_local_preview_sidecar, provider_copy_version, wit_package_name};
mod inputs;
pub use inputs::materialize_inputs;
mod component;
mod deps;
mod folder;
mod grant;
mod meta;
mod names;
mod open;
mod package;
mod refusal;
mod release;
mod world;

pub use deps::Deps;
pub use folder::{Mod, ModError, Rule, Violation};
pub use grant::{Grant, Provider, Requirement, same_consent};
pub mod env;
pub use names::{
    HttpHost, InterfaceName, NameError, PackageId, PublisherKey, ReleaseRef, Slug, Version,
    compatible,
};
pub use package::{MAX_PACKAGE_BYTES, Package, PackageError, pack};
pub use release::{MAX_RELEASE_BYTES, RELEASE_KIND, Release, ReleaseError};
pub use world::World;
