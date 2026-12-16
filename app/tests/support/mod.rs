#[allow(
    dead_code,
    reason = "Each window test binary uses a different subset of the driver"
)]
pub mod driver;
#[allow(
    dead_code,
    reason = "gui_shell includes support but does not use fixture servers"
)]
pub mod pages;

#[allow(
    dead_code,
    reason = "shared by several test binaries, each using only part of it"
)]
pub mod journey;

#[allow(
    dead_code,
    reason = "shared by several test binaries, each using only part of it"
)]
pub mod publish;

#[allow(
    dead_code,
    reason = "shared by several test binaries, each using only part of it"
)]
pub mod dev;

#[allow(
    dead_code,
    reason = "shared by several test binaries, each using only part of it"
)]
pub mod github;

#[allow(
    dead_code,
    reason = "shared by several test binaries, each using only part of it"
)]
pub mod node;

#[allow(
    dead_code,
    reason = "shared by several test binaries, each using only part of it"
)]
pub mod manage;

/// Serializes the window tests of gui_shell, gui_isolation, j2 and manage. Each file had its own
/// lock when it was its own binary, and binaries never ran at the same time; one lock keeps that.
#[cfg(feature = "driver")]
pub static GUI: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// An empty app home with its marker, so the test can seed Eve's dist before the app starts.
#[cfg(feature = "driver")]
pub fn app_home() -> tempfile::TempDir {
    let home = tempfile::tempdir().expect("create temporary app home");
    drop(
        watane_host::Host::open(
            home.path(),
            watane_host::Mode::Home { app: None },
            Default::default(),
        )
        .expect("initialize the app home"),
    );
    home
}

/// One spec document of `app` with the same document of each capability appended, in the order of
/// the capability table (TECHNICAL 20), so a test finds a fact wherever the split put it.
pub fn app_spec(name: &str) -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    ["", "consent", "windows", "channels", "machines", "agents"]
        .iter()
        .map(|cap| {
            std::fs::read_to_string(root.join(cap).join(name)).expect("read an app spec document")
        })
        .collect::<Vec<_>>()
        .join("\n")
}
