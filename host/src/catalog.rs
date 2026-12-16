//! The catalog (TECHNICAL 4): sources, plans, install, update, remove, grants,
//! binds and `installed.json`, the record of what this home has installed.

use crate::state::State;
use crate::{HostError, LocalName, VerifyCheck, home};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use watane_pkg::{
    Grant, InterfaceName, Mod, Package, PackageId, Provider, PublisherKey, RELEASE_KIND, Release,
    ReleaseRef, Slug, Version,
};

#[expect(
    clippy::large_enum_variant,
    reason = "the public source interface carries checked package and entry values directly"
)]
#[derive(Debug)]
pub enum Source {
    Folder(PathBuf),
    Release {
        package: Package,
        entry: watane_log::Entry,
    },
}
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Change {
    New,
    Update { from_version: Version },
    Unchanged,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bind {
    pub consumer: String,
    pub provider: Provider,
    pub to: String,
}
#[derive(Clone, Debug, Serialize)]
pub struct PlanEdge {
    pub consumer: LocalName,
    pub interface: InterfaceName,
    pub required: Provider,
    pub selected: LocalName,
}
#[derive(Clone, Debug, Serialize)]
pub struct PlanEntry {
    pub local: LocalName,
    pub identity: String,
    pub slug: Slug,
    pub name: String,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub object_methods_without_gone: Vec<String>,
    pub version: Version,
    pub publisher: Option<PublisherKey>,
    pub package: PackageId,
    pub release: Option<ReleaseRef>,
    pub origin: Option<ReleaseRef>,
    pub change: Change,
    pub grants: Vec<Grant>,
    pub new_grants: Vec<Grant>,
    /// Checked metadata from the package or release; an empty list means all grants are required.
    pub optional_grants: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub request_scopes: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub installed_request_scopes: BTreeMap<String, String>,
    /// Each withheld grant's affected installed or planned dependents.
    pub affected_by_withheld: BTreeMap<String, Vec<LocalName>>,
    pub providers: Vec<LocalName>,
    pub edges: Vec<PlanEdge>,
    pub binds: Vec<Bind>,
    pub kept_state: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub kept_folder: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MissingProvider {
    pub provider: Provider,
    pub version: Version,
    pub release: Option<ReleaseRef>,
    pub needed_by: String,
}
#[derive(Debug, Serialize)]
pub struct Plan {
    entries: Vec<PlanEntry>,
    missing: Vec<MissingProvider>,
    #[serde(skip)]
    prepared: Vec<Prepared>,
    #[serde(skip)]
    next: Vec<InstalledMod>,
    #[serde(skip)]
    generation: u64,
    #[serde(skip)]
    home: PathBuf,
    #[serde(skip)]
    confirmation: bool,
    /// Identities of the sources the install was given; a bind-only entry is not among them.
    #[serde(skip)]
    supplied: BTreeSet<String>,
    #[serde(skip)]
    digest: [u8; 32],
}
#[derive(Debug)]
struct Prepared(
    Stage,
    InstalledMod,
    bool,
    Option<std::sync::Arc<crate::runtime::Compiled>>,
);
impl Plan {
    /// Whether the install was given the mod itself, not only a bind that names it (4.3).
    pub(crate) fn supplies(&self, identity: &str) -> bool {
        self.supplied.contains(identity)
    }
    pub fn entries(&self) -> &[PlanEntry] {
        &self.entries
    }
    pub fn missing(&self) -> &[MissingProvider] {
        &self.missing
    }
    pub fn needs_confirmation(&self) -> bool {
        self.confirmation
    }
    pub fn digest(&self) -> [u8; 32] {
        self.digest
    }
    /// The digest of the one-shot initial-configuration answer (4.2): BLAKE3 of the plan digest
    /// and the deterministic CBOR of each withheld pair `[local, grant]`, sorted bytewise by the
    /// encoded pair. It binds the plan and the exact withheld set.
    pub fn initial_digest(&self, withhold: &[(LocalName, Grant)]) -> [u8; 32] {
        let mut pairs: Vec<Vec<u8>> = withhold
            .iter()
            .map(|(local, grant)| {
                let mut encoder = minicbor::Encoder::new(Vec::new());
                encoder
                    .array(2)
                    .expect("Vec encoder is infallible")
                    .str(local.as_ref())
                    .expect("Vec encoder is infallible");
                encode_grant(&mut encoder, grant);
                encoder.into_writer()
            })
            .collect();
        pairs.sort();
        let mut hasher = blake3::Hasher::new();
        hasher.update(&self.digest);
        for pair in &pairs {
            hasher.update(pair);
        }
        *hasher.finalize().as_bytes()
    }
}

/// A grant as pkg 7.2 encodes it.
fn encode_grant(e: &mut minicbor::Encoder<Vec<u8>>, grant: &Grant) {
    const OK: &str = "Vec encoder is infallible";
    match grant {
        Grant::Storage => e.array(1).expect(OK).u8(0).expect(OK),
        Grant::Http { host } => e
            .array(2)
            .expect(OK)
            .u8(1)
            .expect(OK)
            .str(host.as_str())
            .expect(OK),
        Grant::Call {
            interface,
            provider,
        }
        | Grant::Subscribe {
            interface,
            provider,
        } => {
            let kind = if matches!(grant, Grant::Call { .. }) {
                2
            } else {
                3
            };
            let workflow = matches!(grant, Grant::Call { .. })
                && interface.to_string() == "watane:workflow/workflow@0.1.0";
            let e = e
                .array(if workflow { 4 } else { 3 })
                .expect(OK)
                .u8(kind)
                .expect(OK)
                .str(&interface.to_string())
                .expect(OK);
            match &provider.publisher {
                Some(key) => e.bytes(key.as_bytes()).expect(OK),
                None => e.null().expect(OK),
            };
            if workflow {
                e.str(provider.slug.as_str()).expect(OK);
            }
            e
        }
        Grant::Manage => e.array(1).expect(OK).u8(4).expect(OK),
        Grant::ClaudeCode => e.array(1).expect(OK).u8(5).expect(OK),
        Grant::ClaudeCodeShell => e.array(1).expect(OK).u8(6).expect(OK),
        Grant::FollowedKeys => e.array(1).expect(OK).u8(7).expect(OK),
        Grant::IdentitySign => e.array(1).expect(OK).u8(8).expect(OK),
        Grant::PickedFolder => e.array(1).expect(OK).u8(9).expect(OK),
        Grant::FollowedRead => e.array(1).expect(OK).u8(10).expect(OK),
        Grant::Env { prefix } => e
            .array(2)
            .expect(OK)
            .u8(11)
            .expect(OK)
            .str(prefix)
            .expect(OK),
        Grant::HttpAny => e.array(1).expect(OK).u8(12).expect(OK),
    };
}

fn plan_digest(
    generation: u64,
    entries: &[PlanEntry],
    next: &[InstalledMod],
) -> Result<[u8; 32], HostError> {
    let mut ordered: Vec<_> = entries.iter().collect();
    ordered.sort_by(|a, b| a.local.cmp(&b.local));
    let mut edges: Vec<_> = next
        .iter()
        .flat_map(|m| {
            m.links.iter().filter_map(move |link| {
                link.provider.as_ref().map(|provider| {
                    (
                        &m.local,
                        &link.interface,
                        provider,
                        &link.provider_interface,
                    )
                })
            })
        })
        .collect();
    edges.sort_by(|a, b| (&a.0, a.1.to_string(), &a.2).cmp(&(&b.0, b.1.to_string(), &b.2)));
    let mut encoder = minicbor::Encoder::new(Vec::new());
    encoder
        .array(3)
        .expect("Vec encoder is infallible")
        .u64(generation)
        .expect("Vec encoder is infallible");
    encoder
        .array(ordered.len() as u64)
        .expect("Vec encoder is infallible");
    for entry in ordered {
        // Fixed-position arrays and sorted collections make the CBOR canonical.
        encoder
            .array(9)
            .expect("Vec encoder is infallible")
            .str(entry.local.as_ref())
            .expect("Vec encoder is infallible")
            .str(&entry.identity)
            .expect("Vec encoder is infallible")
            .bytes(entry.package.as_bytes())
            .expect("Vec encoder is infallible");
        match &entry.release {
            Some(release) => {
                encoder
                    .str(&release.to_string())
                    .expect("Vec encoder is infallible");
            }
            None => {
                encoder.null().expect("Vec encoder is infallible");
            }
        }
        encoder
            .str(&serde_json::to_string(&entry.change)?)
            .expect("Vec encoder is infallible");
        encoder
            .array(entry.grants.len() as u64)
            .expect("Vec encoder is infallible");
        for grant in &entry.grants {
            encoder
                .str(&serde_json::to_string(grant)?)
                .expect("Vec encoder is infallible");
        }
        encoder
            .array(entry.new_grants.len() as u64)
            .expect("Vec encoder is infallible");
        for grant in &entry.new_grants {
            encoder
                .str(&serde_json::to_string(grant)?)
                .expect("Vec encoder is infallible");
        }
        encoder
            .array(entry.optional_grants.len() as u64)
            .expect("Vec encoder is infallible");
        for mark in &entry.optional_grants {
            encoder.str(mark).expect("Vec encoder is infallible");
        }
        encoder
            .array(entry.binds.len() as u64)
            .expect("Vec encoder is infallible");
        for bind in &entry.binds {
            encoder
                .str(&serde_json::to_string(bind)?)
                .expect("Vec encoder is infallible");
        }
    }
    encoder
        .array(edges.len() as u64)
        .expect("Vec encoder is infallible");
    for (consumer, interface, provider, selected_interface) in edges {
        encoder
            .array(4)
            .expect("Vec encoder is infallible")
            .str(consumer.as_ref())
            .expect("Vec encoder is infallible")
            .str(&interface.to_string())
            .expect("Vec encoder is infallible")
            .str(provider.as_ref())
            .expect("Vec encoder is infallible");
        match selected_interface {
            Some(selected) => {
                encoder
                    .str(&selected.to_string())
                    .expect("Vec encoder is infallible");
            }
            None => {
                encoder.null().expect("Vec encoder is infallible");
            }
        }
    }
    Ok(*blake3::hash(&encoder.into_writer()).as_bytes())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InstalledMod {
    pub local: LocalName,
    pub identity: String,
    pub slug: Slug,
    pub name: String,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub object_methods_without_gone: Vec<String>,
    pub version: Version,
    pub publisher: Option<PublisherKey>,
    pub package: PackageId,
    pub release: Option<ReleaseRef>,
    pub origin: Option<ReleaseRef>,
    pub enabled: bool,
    pub has_logic: bool,
    pub page: Option<String>,
    pub grants: Vec<GrantState>,
    #[serde(default)]
    pub optional_grants: Vec<String>,
    #[serde(default)]
    pub request_scopes: BTreeMap<String, String>,
    pub links: Vec<LinkView>,
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picked_folder: Option<PathBuf>,
    #[serde(skip)]
    pub folder_binding: Option<crate::picked_folder::FolderBinding>,
    #[serde(default)]
    pub binds: Vec<Bind>,
    /// The consents the mod holds as an origin client (3.3, 19.7).
    #[serde(default)]
    pub consents: Vec<crate::Consent>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GrantState {
    pub grant: Grant,
    pub granted: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LinkView {
    pub kind: LinkKind,
    pub interface: InterfaceName,
    pub provider: Option<LocalName>,
    pub provider_interface: Option<InterfaceName>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LinkKind {
    Call,
    Subscribe,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct FolderOrphan {
    pub identity: String,
    pub binding: crate::picked_folder::FolderBinding,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Catalog {
    generation: u64,
    /// The install generation of each local name, in memory only: every install, update and
    /// removal gives the name a new number, never used before. An effect that records it at its
    /// call and finds another at apply ran against an install that is gone (19.6, At apply).
    installs: BTreeMap<LocalName, u64>,
    install_counter: u64,
    /// For each local name, the number of the last drop of its names from the toolset consents
    /// (a removal, or a mod that gained `Manage`), in memory only. A question that waits compares
    /// it with the number it noted (19.5, Limits).
    drops: BTreeMap<LocalName, u64>,
    drop_counter: u64,
    pub components: BTreeMap<LocalName, std::sync::Arc<crate::runtime::Compiled>>,
    pub mods: Vec<InstalledMod>,
    pub kept_folders: BTreeMap<String, crate::picked_folder::FolderBinding>,
    pub orphan_folders: Vec<FolderOrphan>,
}

#[derive(Serialize, Deserialize)]
struct DiskCatalog {
    watane_installed: u32,
    generation: u64,
    mods: Vec<Record>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    kept_folders: BTreeMap<String, crate::picked_folder::FolderBinding>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    orphan_folders: Vec<FolderOrphan>,
}
#[derive(Serialize, Deserialize)]
struct Record {
    local: LocalName,
    identity: String,
    package: PackageId,
    release: Option<ReleaseRef>,
    enabled: bool,
    grants: Vec<GrantState>,
    #[serde(default)]
    optional_grants: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    request_scopes: BTreeMap<String, String>,
    links: Vec<LinkView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    folder_binding: Option<crate::picked_folder::FolderBinding>,
    #[serde(default)]
    binds: Vec<Bind>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    consents: Vec<crate::Consent>,
}

impl From<&InstalledMod> for Record {
    fn from(m: &InstalledMod) -> Self {
        Self {
            local: m.local.clone(),
            identity: m.identity.clone(),
            package: m.package.clone(),
            release: m.release.clone(),
            enabled: m.enabled,
            grants: m.grants.clone(),
            optional_grants: m.optional_grants.clone(),
            request_scopes: m.request_scopes.clone(),
            links: m.links.clone(),
            folder_binding: m.folder_binding.clone(),
            binds: m.binds.clone(),
            consents: m.consents.clone(),
        }
    }
}

fn invalid(input: &Path, reason: impl ToString) -> HostError {
    HostError::InvalidMod {
        input: input.display().to_string(),
        reason: reason.to_string(),
    }
}

fn catalog_root(home: &Path) -> Result<PathBuf, HostError> {
    let pointer_path = home.join("catalog.current");
    if fs::symlink_metadata(&pointer_path).is_ok_and(|meta| meta.file_type().is_symlink()) {
        return Err(HostError::BadHome {
            path: home.to_path_buf(),
            reason: "catalog.current is a link".into(),
        });
    }
    let pointer = match read_pointer(&pointer_path) {
        Ok(pointer) => pointer,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(home.to_path_buf()),
        Err(e) => return Err(e.into()),
    };
    let id = pointer.trim_end_matches('\n');
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) || pointer != format!("{id}\n") {
        return Err(HostError::BadHome {
            path: home.to_path_buf(),
            reason: "invalid catalog.current".into(),
        });
    }
    let generations = home.join("generations");
    if !fs::symlink_metadata(&generations).is_ok_and(|meta| meta.file_type().is_dir()) {
        return Err(HostError::BadHome {
            path: home.to_path_buf(),
            reason: "generations is not a directory".into(),
        });
    }
    let root = generations.join(id);
    if !fs::symlink_metadata(&root).is_ok_and(|meta| meta.file_type().is_dir()) {
        return Err(HostError::BadHome {
            path: home.to_path_buf(),
            reason: format!("missing active generation {id}"),
        });
    }
    Ok(root)
}

fn read_pointer(path: &Path) -> std::io::Result<String> {
    #[cfg(unix)]
    {
        use rustix::fs::{Mode, OFlags, openat};
        use std::io::Read;
        let parent = fs::File::open(path.parent().expect("pointer has parent"))?;
        let fd = openat(
            &parent,
            "catalog.current",
            OFlags::RDONLY | OFlags::NOFOLLOW,
            Mode::empty(),
        )?;
        let mut file = fs::File::from(fd);
        let mut result = String::new();
        file.read_to_string(&mut result)?;
        Ok(result)
    }
    #[cfg(not(unix))]
    {
        if fs::symlink_metadata(path)?.file_type().is_symlink() {
            return Err(std::io::Error::other("catalog.current is a link"));
        }
        fs::read_to_string(path)
    }
}

pub(crate) fn mods_root(home: &Path) -> Result<PathBuf, HostError> {
    Ok(catalog_root(home)?.join("mods"))
}

fn copy_tree(from: &Path, to: &Path) -> Result<(), HostError> {
    fs::create_dir(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let src = entry.path();
        let dst = to.join(entry.file_name());
        let ty = entry.file_type()?;
        if ty.is_dir() {
            copy_tree(&src, &dst)?;
        } else if ty.is_file() {
            fs::copy(&src, &dst)?;
            sync_file(&dst)?;
        } else {
            return Err(HostError::Internal(format!(
                "non-file in package tree: {}",
                src.display()
            )));
        }
    }
    sync_directory(to)?;
    Ok(())
}

fn sync_file(path: &Path) -> Result<(), HostError> {
    // FlushFileBuffers needs a writable handle on Windows. Unix accepts a read handle.
    #[cfg(windows)]
    fs::OpenOptions::new().write(true).open(path)?.sync_all()?;
    #[cfg(not(windows))]
    fs::File::open(path)?.sync_all()?;
    Ok(())
}

fn sync_directory(path: &Path) -> Result<(), HostError> {
    #[cfg(unix)]
    fs::File::open(path)?.sync_all()?;
    #[cfg(windows)]
    {
        // std File::open cannot open a directory for FlushFileBuffers on Windows.
        // Every staged file is flushed; publish() makes the pointer rename write-through.
        let _ = path;
    }
    Ok(())
}

fn publish_pointer(from: &Path, to: &Path) -> Result<(), HostError> {
    #[cfg(windows)]
    watane_log_windows_fs::publish(from, to, true)?;
    #[cfg(not(windows))]
    fs::rename(from, to)?;
    Ok(())
}

fn migrate_legacy(home: &Path) -> Result<(), HostError> {
    if home.join("catalog.current").exists() || !home.join("installed.json").exists() {
        return Ok(());
    }
    let (id, generation) = loop {
        let mut random = [0; 8];
        getrandom::fill(&mut random).map_err(|e| HostError::Internal(e.to_string()))?;
        let id = u64::from_be_bytes(random).to_string();
        let path = home.join("generations").join(&id);
        match fs::create_dir(&path) {
            Ok(()) => break (id, path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    };
    copy_tree(&home.join("mods"), &generation.join("mods"))?;
    let mut disk: DiskCatalog = serde_json::from_slice(&fs::read(home.join("installed.json"))?)?;
    disk.generation = disk.generation.max(1);
    home::write_json(&generation.join("installed.json"), &disk)?;
    sync_directory(&generation)?;
    sync_directory(&home.join("generations"))?;
    let pointer = Stage::new(home)?;
    let pointer_file = pointer.0.join("catalog.current");
    use std::io::Write;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&pointer_file)?;
    file.write_all(format!("{id}\n").as_bytes())?;
    file.sync_all()?;
    drop(file);
    sync_directory(&pointer.0)?;
    publish_pointer(&pointer_file, &home.join("catalog.current"))?;
    sync_directory(home)?;
    Ok(())
}

fn preview_mod(dir: &Path) -> Result<Mod, HostError> {
    Mod::read(dir).map_err(|e| invalid(dir, e))
}

fn view(m: &Mod, local: LocalName, package: PackageId) -> InstalledMod {
    InstalledMod {
        local,
        identity: format!("local/{}", m.slug()),
        slug: m.slug().clone(),
        name: m.name().into(),
        summary: m.summary().into(),
        object_methods_without_gone: m.object_methods_without_gone().to_vec(),
        version: m.version().clone(),
        publisher: None,
        package,
        release: None,
        origin: m.origin().cloned(),
        enabled: true,
        has_logic: m.logic().is_some(),
        // A relative marker becomes the origin URL at the transport boundary.
        page: m.page().map(|_| "/".into()),
        grants: m
            .grants()
            .into_iter()
            .map(|grant| GrantState {
                grant,
                granted: true,
            })
            .collect(),
        optional_grants: m.optional_grants().to_vec(),
        request_scopes: m.request_scopes().clone(),
        links: vec![],
        error: None,
        picked_folder: None,
        folder_binding: None,
        binds: vec![],
        consents: vec![],
    }
}

impl Catalog {
    /// Drops the names `<local>_…` from the function list of every toolset consent (4.4, 19.5).
    pub(crate) fn drop_toolset_names(&mut self, local: &LocalName) {
        self.note_drop(local);
        for m in &mut self.mods {
            crate::agent::tools::drop_names(&mut m.consents, local.as_ref());
        }
    }
    fn note_drop(&mut self, local: &LocalName) {
        self.drop_counter += 1;
        self.drops.insert(local.clone(), self.drop_counter);
    }
    /// The number of the latest drop of names; a later drop has a greater one.
    pub(crate) fn drop_mark(&self) -> u64 {
        self.drop_counter
    }
    /// `functions` without the names of the mods whose names were dropped after `mark`.
    pub(crate) fn without_dropped(&self, mark: u64, functions: &[String]) -> Vec<String> {
        let prefixes: Vec<String> = self
            .drops
            .iter()
            .filter(|(_, n)| **n > mark)
            .map(|(local, _)| format!("{}_", local.as_ref() as &str))
            .collect();
        functions
            .iter()
            .filter(|f| !prefixes.iter().any(|p| f.starts_with(p)))
            .cloned()
            .collect()
    }
    /// The durable catalog revision (3.3); 0 until something first commits.
    pub fn revision(&self) -> u64 {
        self.generation
    }
    /// The install generation of a local name (19.6, At apply).
    pub fn install_of(&self, local: &LocalName) -> Option<u64> {
        self.installs.get(local).copied()
    }
    /// Gives a local name a new install generation: install, update or removal.
    pub fn bump_install(&mut self, local: &LocalName) {
        self.install_counter += 1;
        self.installs.insert(local.clone(), self.install_counter);
    }
    pub fn open(home: &Path, engine: &wasmtime::Engine) -> Result<Self, HostError> {
        migrate_legacy(home)?;
        let root = catalog_root(home)?;
        for entry in fs::read_dir(home.join("generations"))? {
            let entry = entry?;
            if entry.path() != root {
                home::remove_entry(&entry.path())?;
            }
        }
        let disk = match fs::read(root.join("installed.json")) {
            Ok(bytes) => serde_json::from_slice::<DiskCatalog>(&bytes)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && root == home => DiskCatalog {
                watane_installed: 1,
                generation: 0,
                mods: vec![],
                kept_folders: BTreeMap::new(),
                orphan_folders: Vec::new(),
            },
            Err(e) => return Err(e.into()),
        };
        let bad = |reason: &str| HostError::BadHome {
            path: home.into(),
            reason: reason.into(),
        };
        if disk.watane_installed != 1 {
            return Err(bad("unknown installed.json version"));
        }
        let mut names = BTreeSet::new();
        let mut identities = BTreeSet::new();
        for r in &disk.mods {
            if !names.insert(r.local.clone()) || !identities.insert(r.identity.clone()) {
                return Err(bad("duplicate installed mod"));
            }
            let current = root.join("mods").join(r.local.as_ref());
            let old = current.with_extension("old");
            if root == home
                && old.is_dir()
                && watane_pkg::pack(&current, r.release.is_some())
                    .map(|p| p.id())
                    .ok()
                    .as_ref()
                    != Some(&r.package)
                && watane_pkg::pack(&old, r.release.is_some())
                    .map(|p| p.id())
                    .ok()
                    .as_ref()
                    == Some(&r.package)
            {
                if current.exists() {
                    home::remove_entry(&current)?;
                }
                fs::rename(old, current)?;
            }
        }
        if root == home {
            for entry in fs::read_dir(root.join("mods"))? {
                let entry = entry?;
                if !names.iter().any(|n| entry.file_name() == n.as_ref()) {
                    home::remove_entry(&entry.path())?;
                }
            }
        }
        let mut mods = Vec::new();
        let mut components = BTreeMap::new();
        for r in disk.mods {
            let (slug, publisher) = match &r.release {
                Some(release) => {
                    let provider = Provider {
                        slug: release.slug.clone(),
                        publisher: Some(release.publisher.clone()),
                    };
                    if r.identity != provider.to_string() {
                        return Err(bad("installed identity differs from release"));
                    }
                    (release.slug.clone(), Some(release.publisher.clone()))
                }
                None => (
                    r.identity
                        .strip_prefix("local/")
                        .ok_or_else(|| bad("nonlocal identity has no release"))?
                        .parse::<Slug>()
                        .map_err(|_| bad("invalid local identity"))?,
                    None,
                ),
            };
            let dir = root.join("mods").join(r.local.as_ref());
            let mut installed = match preview_mod(&dir) {
                Ok(m) if m.slug() == &slug => {
                    let mut installed = view(&m, r.local.clone(), r.package.clone());
                    match crate::runtime::compile(engine, &m) {
                        Ok(Some(component)) => {
                            components.insert(installed.local.clone(), component);
                        }
                        Ok(None) => (),
                        Err(e) => installed.error = Some(e.to_string()),
                    }
                    installed
                }
                result => InstalledMod {
                    local: r.local,
                    identity: r.identity.clone(),
                    slug: slug.clone(),
                    name: slug.to_string(),
                    summary: String::new(),
                    object_methods_without_gone: vec![],
                    version: Version {
                        major: 0,
                        minor: 0,
                        patch: 0,
                    },
                    publisher: None,
                    package: r.package,
                    release: None,
                    origin: None,
                    enabled: r.enabled,
                    has_logic: false,
                    page: None,
                    grants: vec![],
                    optional_grants: vec![],
                    request_scopes: BTreeMap::new(),
                    links: vec![],
                    binds: vec![],
                    consents: vec![],
                    picked_folder: None,
                    folder_binding: None,
                    error: Some(match result {
                        Err(e) => e.to_string(),
                        Ok(_) => "installed slug differs from identity".into(),
                    }),
                },
            };
            installed.identity = r.identity;
            installed.folder_binding = r.folder_binding;
            installed.picked_folder = installed
                .folder_binding
                .as_ref()
                .map(|b| home.join("folders").join(&b.name));
            installed.publisher = publisher;
            installed.release = r.release;
            installed.enabled = r.enabled;
            installed.grants = r.grants;
            installed.optional_grants = r.optional_grants;
            installed.request_scopes = r.request_scopes;
            installed.links = r.links;
            installed.binds = r.binds;
            installed.consents = r.consents;
            mods.push(installed);
        }
        // Keep the committed provider-first order.
        let mut catalog = Self {
            generation: disk.generation,
            installs: BTreeMap::new(),
            install_counter: 0,
            drops: BTreeMap::new(),
            drop_counter: 0,
            components,
            mods,
            kept_folders: disk.kept_folders,
            orphan_folders: disk.orphan_folders,
        };
        // A mod found on disk is an install too: without a number its calls would skip the check.
        for local in catalog
            .mods
            .iter()
            .map(|m| m.local.clone())
            .collect::<Vec<_>>()
        {
            catalog.bump_install(&local);
        }
        Ok(catalog)
    }

    pub fn plan(
        &mut self,
        home: &Path,
        sources: &[Source],
        engine: &wasmtime::Engine,
        state: &State,
        preview: bool,
        harness: bool,
    ) -> Result<Plan, HostError> {
        self.plan_with(home, sources, engine, state, preview, harness, &[])
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "the planning inputs of one call, with the state database for kept_state"
    )]
    pub fn plan_with(
        &mut self,
        home: &Path,
        sources: &[Source],
        engine: &wasmtime::Engine,
        state: &State,
        preview: bool,
        harness: bool,
        binds: &[Bind],
    ) -> Result<Plan, HostError> {
        let mut entries = Vec::new();
        let mut prepared = Vec::new();
        let mut seen = BTreeSet::new();
        let mut seen_packages = BTreeMap::new();
        let mut worlds = BTreeMap::new();
        for installed in &self.mods {
            if let Ok(m) = Mod::read(&mods_root(home)?.join(installed.local.as_ref())) {
                worlds.insert(installed.local.clone(), m.world().clone());
            }
        }
        let mut names: BTreeSet<_> = self.mods.iter().map(|m| m.local.clone()).collect();
        for source in sources {
            let (package, release_body, release) = match source {
                Source::Folder(folder) => (
                    watane_pkg::pack(folder, false).map_err(|e| invalid(folder, e))?,
                    None,
                    None,
                ),
                Source::Release { package, entry } => {
                    if entry.kind() != RELEASE_KIND {
                        return Err(HostError::Verify {
                            check: VerifyCheck::Kind,
                            reason: format!("expected {RELEASE_KIND}, found {}", entry.kind()),
                        });
                    }
                    let body = Release::decode(entry.body()).map_err(|e| HostError::Verify {
                        check: VerifyCheck::ReleaseBody,
                        reason: e.to_string(),
                    })?;
                    if body.package != package.id() {
                        return Err(HostError::Verify {
                            check: VerifyCheck::PackageHash,
                            reason: format!(
                                "release names {}, package is {}",
                                body.package,
                                package.id()
                            ),
                        });
                    }
                    let release = ReleaseRef {
                        publisher: PublisherKey::from_bytes(*entry.author().as_bytes()),
                        slug: body.slug.clone(),
                        version: body.version.clone(),
                    };
                    (package.clone(), Some(body), Some(release))
                }
            };
            let input = match source {
                Source::Folder(folder) => folder.clone(),
                Source::Release { .. } => PathBuf::from(
                    release
                        .as_ref()
                        .expect("a release source carries its release")
                        .to_string(),
                ),
            };
            let folder = input.as_path();
            let staging = Stage::new(home)?;
            let m = package
                .unpack(&staging.0.join("mod"))
                .map_err(|e| invalid(folder, e))?;
            if let Some(body) = release_body {
                body.check(&m, &package).map_err(|e| HostError::Verify {
                    check: VerifyCheck::Mismatch,
                    reason: e.to_string(),
                })?;
            }
            let publisher = release.as_ref().map(|r| r.publisher.clone());
            let identity = Provider {
                slug: m.slug().clone(),
                publisher: publisher.clone(),
            }
            .to_string();
            let package_id = package.id();
            if let Some(first) = seen_packages.insert(identity.clone(), package_id.clone()) {
                if first != package_id {
                    return Err(HostError::PlanConflict {
                        consumer: prepared
                            .iter()
                            .find_map(|Prepared(_, installed, _, _)| {
                                (installed.identity == identity).then(|| installed.local.clone())
                            })
                            .expect("the first source has a prepared entry"),
                        reason: format!("{identity} has two different packages in one plan"),
                    });
                }
                return Err(invalid(folder, "twice in one plan"));
            }
            seen.insert(identity.clone());
            let component = crate::runtime::compile(engine, &m)?;
            let package = package.id();
            let old = self.mods.iter().find(|m| m.identity == identity);
            let local = match old {
                Some(m) => m.local.clone(),
                None => derive_local(m.slug().as_str(), &names)?,
            };
            worlds.insert(local.clone(), m.world().clone());
            names.insert(local.clone());
            let same = old.is_some_and(|m| m.package == package);
            // A mod in the error state is installed again whole: its component loads now.
            let unchanged = same && old.is_some_and(|m| m.error.is_none());
            let mut installed = view(&m, local, package);
            installed.identity = identity.clone();
            installed.publisher = publisher;
            installed.release = release;
            let change = match old {
                None => Change::New,
                Some(_) if same => Change::Unchanged,
                Some(old) => Change::Update {
                    from_version: old.version.clone(),
                },
            };
            let kept_state = old.is_none() && state.has_records(&identity)?;
            let grants = m.grants();
            let new_grants = grants
                .iter()
                .filter(|g| {
                    old.is_none_or(|old| {
                        !old.grants.iter().any(|p| {
                            watane_pkg::same_consent(
                                (
                                    &p.grant,
                                    old.request_scopes
                                        .get(p.grant.optional_mark().trim_start_matches("call "))
                                        .map(String::as_str),
                                ),
                                (
                                    g,
                                    m.request_scopes()
                                        .get(g.optional_mark().trim_start_matches("call "))
                                        .map(String::as_str),
                                ),
                            )
                        })
                    })
                })
                .cloned()
                .collect();
            if let Some(old) = old {
                installed.enabled = old.enabled;
            }
            entries.push(PlanEntry {
                local: installed.local.clone(),
                identity: identity.clone(),
                slug: installed.slug.clone(),
                name: installed.name.clone(),
                summary: installed.summary.clone(),
                object_methods_without_gone: installed.object_methods_without_gone.clone(),
                version: installed.version.clone(),
                publisher: installed.publisher.clone(),
                package: installed.package.clone(),
                release: installed.release.clone(),
                origin: installed.origin.clone(),
                change,
                grants,
                new_grants,
                optional_grants: m.optional_grants().to_vec(),
                request_scopes: m.request_scopes().clone(),
                installed_request_scopes: old.map(|o| o.request_scopes.clone()).unwrap_or_default(),
                affected_by_withheld: BTreeMap::new(),
                providers: vec![],
                edges: vec![],
                binds: vec![],
                kept_state,
                kept_folder: old.is_some_and(|m| m.folder_binding.is_some())
                    || self.kept_folders.contains_key(&identity),
            });
            prepared.push(Prepared(staging, installed, unchanged, component));
        }
        let supplied = seen.clone();
        let mut next = self.mods.clone();
        for Prepared(_, installed, _, _) in &prepared {
            next.retain(|m| m.identity != installed.identity);
            next.push(installed.clone());
        }
        for (index, pick) in binds.iter().enumerate() {
            let consumer = next.iter().find(|m| m.identity == pick.consumer);
            let valid = consumer.is_some_and(|m| declares(m, &pick.provider))
                && parse_identity(&pick.to).is_some_and(|p| p.slug == pick.provider.slug)
                && next.iter().any(|m| m.identity == pick.to)
                && !binds[..index]
                    .iter()
                    .any(|b| b.consumer == pick.consumer && b.provider == pick.provider)
                && pick.to != pick.provider.to_string();
            if !valid {
                return Err(HostError::BadRequest(format!(
                    "invalid bind: {} from {} to {}",
                    pick.consumer, pick.provider, pick.to
                )));
            }
        }
        for m in &mut next {
            let old = self.mods.iter().find(|old| old.identity == m.identity);
            let mut picks = Vec::new();
            for pick in binds
                .iter()
                .filter(|b| b.consumer == m.identity)
                .chain(old.into_iter().flat_map(|m| &m.binds))
            {
                if declares(m, &pick.provider)
                    && !picks.iter().any(|b: &Bind| b.provider == pick.provider)
                {
                    picks.push(pick.clone());
                }
            }
            m.binds = picks;
            if let Some(old) = old
                && m.binds != old.binds
                && !seen.contains(&m.identity)
            {
                seen.insert(m.identity.clone());
                entries.push(PlanEntry {
                    local: m.local.clone(),
                    identity: m.identity.clone(),
                    slug: m.slug.clone(),
                    name: m.name.clone(),
                    summary: m.summary.clone(),
                    object_methods_without_gone: m.object_methods_without_gone.clone(),
                    version: m.version.clone(),
                    publisher: m.publisher.clone(),
                    package: m.package.clone(),
                    release: m.release.clone(),
                    origin: m.origin.clone(),
                    change: Change::Unchanged,
                    grants: m.grants.iter().map(|g| g.grant.clone()).collect(),
                    new_grants: vec![],
                    optional_grants: m.optional_grants.clone(),
                    request_scopes: m.request_scopes.clone(),
                    installed_request_scopes: old.request_scopes.clone(),
                    affected_by_withheld: BTreeMap::new(),
                    providers: vec![],
                    edges: vec![],
                    binds: vec![],
                    kept_state: false,
                    kept_folder: m.folder_binding.is_some(),
                });
                prepared.push(Prepared(
                    Stage::new(home)?,
                    m.clone(),
                    true,
                    self.components.get(&m.local).cloned(),
                ));
            }
        }
        let missing = bind(&mut next, &worlds, &seen, harness, preview, true)?;
        let mut available = self.components.clone();
        for Prepared(_, installed, _, component) in &prepared {
            if let Some(component) = component {
                available.insert(installed.local.clone(), std::sync::Arc::clone(component));
            } else {
                available.remove(&installed.local);
            }
        }
        check_async_provider_links(&mut next, &available, false)?;
        let order = provider_order(&next, &worlds)?;
        next.sort_by_key(|m| {
            order
                .iter()
                .position(|n| n == &m.local)
                .expect("the order names every planned mod")
        });
        for Prepared(_, installed, _, _) in &mut prepared {
            let resolved = next
                .iter()
                .find(|m| m.local == installed.local)
                .expect("the plan holds every installed mod");
            installed.links = resolved.links.clone();
            installed.binds = resolved.binds.clone();
        }
        for e in &mut entries {
            let resolved = next
                .iter()
                .find(|m| m.local == e.local)
                .expect("the plan holds every entry");
            e.binds = resolved.binds.clone();
            if let Some(old) = self.mods.iter().find(|m| m.identity == e.identity)
                && old.binds != e.binds
                && matches!(e.change, Change::Unchanged)
            {
                e.change = Change::Update {
                    from_version: old.version.clone(),
                };
            }
            e.providers = next
                .iter()
                .find(|m| m.local == e.local)
                .expect("the plan holds every entry")
                .links
                .iter()
                .filter_map(|l| l.provider.clone())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            e.edges = resolved
                .links
                .iter()
                .filter_map(|link| {
                    let selected = link.provider.as_ref()?;
                    let required = e.grants.iter().find_map(|grant| match grant {
                        Grant::Call {
                            interface,
                            provider,
                        }
                        | Grant::Subscribe {
                            interface,
                            provider,
                        } if interface == &link.interface => Some(provider.clone()),
                        _ => None,
                    })?;
                    Some(PlanEdge {
                        consumer: e.local.clone(),
                        interface: link.interface.clone(),
                        required,
                        selected: selected.clone(),
                    })
                })
                .collect();
        }
        prepared.sort_by_key(|p| {
            order
                .iter()
                .position(|n| n == &p.1.local)
                .expect("the order names every planned mod")
        });
        entries.sort_by_key(|e| {
            order
                .iter()
                .position(|n| n == &e.local)
                .expect("the order names every planned mod")
        });
        for entry in &mut entries {
            for grant in &entry.grants {
                let key = grant.optional_mark();
                if entry.optional_grants.contains(&key) {
                    continue;
                }
                let mut affected = BTreeSet::from([entry.local.clone()]);
                loop {
                    let before = affected.len();
                    for dependent in &next {
                        if dependent
                            .links
                            .iter()
                            .filter_map(|link| link.provider.as_ref())
                            .any(|provider| affected.contains(provider))
                        {
                            affected.insert(dependent.local.clone());
                        }
                    }
                    if affected.len() == before {
                        break;
                    }
                }
                entry
                    .affected_by_withheld
                    .insert(key, affected.into_iter().collect());
            }
        }
        let digest = plan_digest(self.generation, &entries, &next)?;
        let confirmation = !preview
            && entries.iter().any(|e| {
                matches!(e.change, Change::New)
                    || matches!(e.change, Change::Update { .. }) && !e.new_grants.is_empty()
                    || self
                        .mods
                        .iter()
                        .any(|m| m.identity == e.identity && m.binds != e.binds)
            });
        Ok(Plan {
            entries,
            missing,
            prepared,
            next,
            generation: self.generation,
            home: home.into(),
            confirmation,
            supplied,
            digest,
        })
    }

    pub fn validate(&self, plan: &Plan, home: &Path) -> Result<(), HostError> {
        if plan.generation != self.generation || plan.home != home {
            return Err(HostError::StalePlan);
        }
        if !plan.missing.is_empty() {
            return Err(HostError::MissingProviders(plan.missing.clone()));
        }
        Ok(())
    }
    pub fn commit(
        &mut self,
        home: &Path,
        mut plan: Plan,
        withhold: &[(LocalName, Grant)],
        preview: bool,
    ) -> Result<Vec<InstalledMod>, HostError> {
        self.validate(&plan, home)?;
        let mut gained_manage: Vec<LocalName> = vec![];
        let mut kept_folders = self.kept_folders.clone();
        let folder_store = crate::picked_folder::FolderStore::new(home)
            .map_err(|e| HostError::Internal(format!("folder parent: {e:?}")))?;
        for Prepared(_, installed, _, _) in &mut plan.prepared {
            let old = self.mods.iter().find(|m| m.identity == installed.identity);
            // Consents follow the record, like grants: kept across an update (3.3).
            installed.consents = old.map(|m| m.consents.clone()).unwrap_or_default();
            // A preview's install enables every mod it was supplied (4.3, D002).
            if preview && plan.supplied.contains(&installed.identity) {
                installed.enabled = true;
            }
            for state in &mut installed.grants {
                let withheld = withhold
                    .iter()
                    .any(|(local, g)| local == &installed.local && g == &state.grant);
                state.granted = if preview {
                    true
                } else if withheld {
                    false
                } else {
                    match old.and_then(|m| {
                        m.grants.iter().find(|g| {
                            watane_pkg::same_consent(
                                (
                                    &g.grant,
                                    m.request_scopes
                                        .get(g.grant.optional_mark().trim_start_matches("call "))
                                        .map(String::as_str),
                                ),
                                (
                                    &state.grant,
                                    installed
                                        .request_scopes
                                        .get(
                                            state.grant.optional_mark().trim_start_matches("call "),
                                        )
                                        .map(String::as_str),
                                ),
                            )
                        })
                    }) {
                        Some(previous) => previous.granted,
                        None => true,
                    }
                };
            }
            installed.folder_binding = old
                .and_then(|m| m.folder_binding.clone())
                .or_else(|| kept_folders.remove(&installed.identity));
            if installed.folder_binding.is_none()
                && installed
                    .grants
                    .iter()
                    .any(|g| g.grant == Grant::PickedFolder && g.granted)
            {
                installed.folder_binding = Some(
                    folder_store
                        .create()
                        .map_err(|e| HostError::Internal(format!("create folder: {e:?}")))?,
                );
            }
            installed.picked_folder = installed
                .folder_binding
                .as_ref()
                .map(|b| home.join("folders").join(&b.name));
            // A mod that became a manager reaches no agent until a new consent (4.4, S68).
            let manages = |m: &InstalledMod| {
                m.grants
                    .iter()
                    .any(|g| g.granted && g.grant == Grant::Manage)
            };
            let gained = manages(installed) && !old.is_some_and(manages);
            *plan
                .next
                .iter_mut()
                .find(|m| m.local == installed.local)
                .expect("the plan holds every installed mod") = installed.clone();
            if gained {
                gained_manage.push(installed.local.clone());
            }
        }
        for local in &gained_manage {
            self.note_drop(local);
            for m in &mut plan.next {
                crate::agent::tools::drop_names(&mut m.consents, local.as_ref());
            }
        }
        let prepared = plan.prepared;
        let next = plan.next;
        let changed = prepared.iter().any(|Prepared(_, m, unchanged, _)| {
            !unchanged
                || self.mods.iter().any(|old| {
                    old.identity == m.identity && (old.binds != m.binds || old.enabled != m.enabled)
                })
        });
        if changed {
            let previous = mods_root(home)?;
            let (id, generation_dir) = loop {
                let mut random = [0; 8];
                getrandom::fill(&mut random).map_err(|e| HostError::Internal(e.to_string()))?;
                let id = u64::from_be_bytes(random).to_string();
                let dir = home.join("generations").join(&id);
                match fs::create_dir(&dir) {
                    Ok(()) => break (id, dir),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(e.into()),
                }
            };
            let stage_result = (|| -> Result<(), HostError> {
                let mods = generation_dir.join("mods");
                fs::create_dir(&mods)?;
                for installed in &next {
                    let source = prepared
                        .iter()
                        .find(|Prepared(_, m, _, _)| m.local == installed.local);
                    let from = match source {
                        Some(Prepared(stage, _, false, _)) => stage.0.join("mod"),
                        _ => previous.join(installed.local.as_ref()),
                    };
                    copy_tree(&from, &mods.join(installed.local.as_ref())).map_err(|e| {
                        HostError::StageFailure {
                            local: installed.local.clone(),
                            reason: e.to_string(),
                        }
                    })?;
                }
                home::write_json(
                    &generation_dir.join("installed.json"),
                    &DiskCatalog {
                        watane_installed: 1,
                        generation: self.generation + 1,
                        mods: next.iter().map(Record::from).collect(),
                        kept_folders: kept_folders.clone(),
                        orphan_folders: self.orphan_folders.clone(),
                    },
                )?;
                sync_directory(&mods)?;
                sync_directory(&generation_dir)?;
                sync_directory(&home.join("generations"))?;
                let pointer = Stage::new(home)?;
                let pointer_file = pointer.0.join("catalog.current");
                let mut file = fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&pointer_file)?;
                use std::io::Write;
                file.write_all(format!("{id}\n").as_bytes())?;
                file.sync_all()?;
                drop(file);
                sync_directory(&pointer.0)?;
                // The catalog mutex is held for the whole stage; this is the
                // final revision check immediately before the commit point.
                if self.generation != plan.generation {
                    return Err(HostError::StalePlan);
                }
                publish_pointer(&pointer_file, &home.join("catalog.current"))?;
                if let Err(error) = sync_directory(home) {
                    // The rename has committed in the running process; keep the
                    // in-memory catalog aligned with the visible pointer.
                    eprintln!("watane: sync catalog pointer: {error}");
                }
                Ok(())
            })();
            if let Err(error) = stage_result {
                // The old pointer still owns the catalog unless the rename happened.
                if catalog_root(home)? != generation_dir {
                    let _ = fs::remove_dir_all(&generation_dir);
                }
                return Err(error);
            }
        }
        for Prepared(_, installed, unchanged, component) in &prepared {
            if !unchanged {
                self.bump_install(&installed.local);
                self.components.remove(&installed.local);
                if let Some(component) = component {
                    self.components
                        .insert(installed.local.clone(), Arc::clone(component));
                }
            }
        }
        self.mods = next;
        self.kept_folders = kept_folders;
        if changed {
            self.generation += 1;
            if let (Ok(active), Ok(entries)) =
                (catalog_root(home), fs::read_dir(home.join("generations")))
            {
                for entry in entries {
                    match entry {
                        Ok(entry) if entry.path() != active => {
                            if let Err(error) = home::remove_entry(&entry.path()) {
                                eprintln!("watane: remove former catalog generation: {error}");
                            }
                        }
                        Err(error) => eprintln!("watane: list former catalog generation: {error}"),
                        _ => {}
                    }
                }
            }
        }
        Ok(prepared.into_iter().map(|Prepared(_, m, _, _)| m).collect())
    }
    pub fn relink(&mut self, home: &Path, preview: bool) -> Result<(), HostError> {
        let mods_root = mods_root(home)?;
        let worlds = self
            .mods
            .iter()
            .filter_map(|m| {
                Mod::read(&mods_root.join(m.local.as_ref()))
                    .ok()
                    .map(|v| (m.local.clone(), v.world().clone()))
            })
            .collect();
        bind(
            &mut self.mods,
            &worlds,
            &BTreeSet::new(),
            false,
            preview,
            false,
        )?;
        check_async_provider_links(&mut self.mods, &self.components, true)?;
        provider_order(&self.mods, &worlds)?;
        Ok(())
    }
    pub fn retry_orphans(&mut self, home: &Path) {
        let store = match crate::picked_folder::FolderStore::new(home) {
            Ok(store) => store,
            Err(error) => {
                eprintln!("watane: cannot open folder parent for orphan retry: {error:?}");
                return;
            }
        };
        let before = self.orphan_folders.len();
        self.orphan_folders.retain(|orphan| {
            if let Err(error) = store.delete(&orphan.binding) {
                eprintln!(
                    "watane: cannot remove orphan folder for {}: {error:?}",
                    orphan.identity
                );
                true
            } else {
                false
            }
        });
        if self.orphan_folders.len() != before
            && let Err(error) = self.save(home)
        {
            eprintln!("watane: cannot record folder orphan retry: {error}");
        }
    }
    pub fn save(&mut self, home: &Path) -> Result<(), HostError> {
        home::write_json(
            &catalog_root(home)?.join("installed.json"),
            &DiskCatalog {
                watane_installed: 1,
                generation: self.generation + 1,
                mods: self.mods.iter().map(Record::from).collect(),
                kept_folders: self.kept_folders.clone(),
                orphan_folders: self.orphan_folders.clone(),
            },
        )?;
        self.generation += 1;
        Ok(())
    }

    /// Publish a removal as a new tree, so the active folder set agrees with installed.json.
    pub fn save_removed(&mut self, home: &Path) -> Result<(), HostError> {
        let previous = mods_root(home)?;
        let (id, generation_dir) = loop {
            let mut random = [0; 8];
            getrandom::fill(&mut random).map_err(|e| HostError::Internal(e.to_string()))?;
            let id = u64::from_be_bytes(random).to_string();
            let dir = home.join("generations").join(&id);
            match fs::create_dir(&dir) {
                Ok(()) => break (id, dir),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            }
        };
        let stage_result = (|| -> Result<(), HostError> {
            let mods = generation_dir.join("mods");
            fs::create_dir(&mods)?;
            for installed in &self.mods {
                copy_tree(
                    &previous.join(installed.local.as_ref()),
                    &mods.join(installed.local.as_ref()),
                )
                .map_err(|e| HostError::StageFailure {
                    local: installed.local.clone(),
                    reason: e.to_string(),
                })?;
            }
            home::write_json(
                &generation_dir.join("installed.json"),
                &DiskCatalog {
                    watane_installed: 1,
                    generation: self.generation + 1,
                    mods: self.mods.iter().map(Record::from).collect(),
                    kept_folders: self.kept_folders.clone(),
                    orphan_folders: self.orphan_folders.clone(),
                },
            )?;
            sync_directory(&mods)?;
            sync_directory(&generation_dir)?;
            sync_directory(&home.join("generations"))?;
            let pointer = Stage::new(home)?;
            let pointer_file = pointer.0.join("catalog.current");
            use std::io::Write;
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&pointer_file)?;
            file.write_all(format!("{id}\n").as_bytes())?;
            file.sync_all()?;
            drop(file);
            sync_directory(&pointer.0)?;
            publish_pointer(&pointer_file, &home.join("catalog.current"))?;
            if let Err(error) = sync_directory(home) {
                eprintln!("watane: sync catalog pointer: {error}");
            }
            Ok(())
        })();
        if let Err(error) = stage_result {
            if catalog_root(home)? != generation_dir {
                let _ = fs::remove_dir_all(&generation_dir);
            }
            return Err(error);
        }
        self.generation += 1;
        Ok(())
    }
}

fn declares(m: &InstalledMod, provider: &Provider) -> bool {
    m.grants.iter().any(|g| {
        matches!(&g.grant,
        Grant::Call { provider: p, .. } | Grant::Subscribe { provider: p, .. } if p == provider)
    })
}

pub(crate) fn parse_identity(identity: &str) -> Option<Provider> {
    let (publisher, slug) = identity.split_once('/')?;
    Some(Provider {
        slug: slug.parse().ok()?,
        publisher: if publisher == "local" {
            None
        } else {
            Some(publisher.parse().ok()?)
        },
    })
}

fn fits(
    consumer: &InstalledMod,
    provider: &Provider,
    candidate: &InstalledMod,
    worlds: &BTreeMap<LocalName, watane_pkg::World>,
) -> bool {
    let Some(world) = worlds.get(&candidate.local) else {
        return false;
    };
    consumer.grants.iter().all(|g| match &g.grant {
        Grant::Call {
            interface,
            provider: p,
        } if p == provider => world.exports.iter().any(|i| interface.satisfied_by(i)),
        Grant::Subscribe {
            interface,
            provider: p,
        } if p == provider => world.events.iter().any(|i| interface.satisfied_by(i)),
        _ => true,
    })
}

/// A consumer's WIT copy cannot certify the installed provider's ABI.
/// Check the actual compiled components before a selected link is committed.
fn check_async_provider_links(
    mods: &mut [InstalledMod],
    components: &BTreeMap<LocalName, std::sync::Arc<crate::runtime::Compiled>>,
    unbind_incompatible: bool,
) -> Result<(), HostError> {
    for consumer in mods {
        let Some(caller) = components.get(&consumer.local) else {
            continue;
        };
        for link in &mut consumer.links {
            if matches!(&link.kind, LinkKind::Call) && !caller.async_model() {
                continue;
            }
            let (Some(provider_local), Some(provider_interface)) =
                (&link.provider, &link.provider_interface)
            else {
                continue;
            };
            let Some(provider) = components.get(provider_local) else {
                continue;
            };
            let error = match &link.kind {
                LinkKind::Call => caller.incompatible_call_export(
                    &link.interface.to_string(),
                    provider,
                    &provider_interface.to_string(),
                ),
                LinkKind::Subscribe => provider.incompatible_subscription_export(
                    &provider_interface.to_string(),
                    caller,
                    &link.interface.to_string(),
                ),
            };
            if let Some(error) = error {
                let description = match &link.kind {
                    LinkKind::Call => format!(
                        "linked async caller {} has {error} from {provider_local}",
                        consumer.local
                    ),
                    LinkKind::Subscribe => format!(
                        "subscription {} of {} differs from {} outlet of {}: {error}",
                        link.interface, consumer.local, provider_interface, provider_local
                    ),
                };
                if unbind_incompatible {
                    eprintln!("watane: unbound {description}");
                    link.provider = None;
                    link.provider_interface = None;
                    continue;
                }
                return Err(match &link.kind {
                    LinkKind::Call => HostError::NoFunction(description),
                    LinkKind::Subscribe => HostError::Refused(description),
                });
            }
        }
    }
    Ok(())
}

fn bind(
    mods: &mut [InstalledMod],
    worlds: &BTreeMap<LocalName, watane_pkg::World>,
    supplied: &BTreeSet<String>,
    harness: bool,
    preview: bool,
    // A plan refuses two candidates; a relink after remove leaves the link unbound (4.5 rule 4).
    refuse_ambiguous: bool,
) -> Result<Vec<MissingProvider>, HostError> {
    let providers = mods.to_vec();
    let mut missing = Vec::new();
    for m in mods {
        m.links.clear();
        for g in &m.grants {
            let (kind, interface, provider) = match &g.grant {
                Grant::Call {
                    interface,
                    provider,
                } => (LinkKind::Call, interface, provider),
                Grant::Subscribe {
                    interface,
                    provider,
                } => (LinkKind::Subscribe, interface, provider),
                _ => continue,
            };
            let mut candidates = Vec::new();
            for p in &providers {
                let pick = m
                    .binds
                    .iter()
                    .find(|b| b.provider == *provider)
                    .filter(|b| providers.iter().any(|p| p.identity == b.to));
                if p.slug != provider.slug
                    || match pick {
                        Some(pick) => p.identity != pick.to || !fits(m, provider, p, worlds),
                        None => !preview && p.publisher != provider.publisher,
                    }
                {
                    continue;
                }
                let Some(world) = worlds.get(&p.local) else {
                    continue;
                };
                let offered = match kind {
                    LinkKind::Call => &world.exports,
                    LinkKind::Subscribe => &world.events,
                };
                for i in offered {
                    if interface.satisfied_by(i) {
                        candidates.push((p.local.clone(), i.clone()));
                    }
                }
            }
            if candidates.len() > 1 {
                if refuse_ambiguous {
                    return Err(ambiguous(&m.local, provider, &candidates));
                }
                candidates.clear();
            }
            let candidate = candidates.pop();
            if candidate.is_none()
                && supplied.contains(&m.identity)
                && !harness
                && !missing.iter().any(|m: &MissingProvider| {
                    m.provider == *provider && m.version == interface.version()
                })
            {
                missing.push(MissingProvider {
                    provider: provider.clone(),
                    version: interface.version().clone(),
                    release: provider.publisher.as_ref().map(|publisher| ReleaseRef {
                        publisher: publisher.clone(),
                        slug: provider.slug.clone(),
                        version: interface.version().clone(),
                    }),
                    needed_by: m.identity.clone(),
                });
            }
            m.links.push(LinkView {
                kind,
                interface: interface.clone(),
                provider: candidate.as_ref().map(|c| c.0.clone()),
                provider_interface: candidate.map(|c| c.1),
            });
        }
    }
    Ok(missing)
}

fn ambiguous(
    consumer: &LocalName,
    provider: &Provider,
    candidates: &[(LocalName, InterfaceName)],
) -> HostError {
    let names: BTreeSet<LocalName> = candidates.iter().map(|c| c.0.clone()).collect();
    let mut candidates: Vec<LocalName> = names.into_iter().collect();
    candidates.sort_by(|a, b| crate::error::natural_cmp(a.as_ref(), b.as_ref()));
    HostError::AmbiguousProvider {
        consumer: consumer.clone(),
        provider: provider.clone(),
        candidates,
    }
}

fn provider_order(
    mods: &[InstalledMod],
    worlds: &BTreeMap<LocalName, watane_pkg::World>,
) -> Result<Vec<LocalName>, HostError> {
    fn visit(
        local: &LocalName,
        mods: &[InstalledMod],
        worlds: &BTreeMap<LocalName, watane_pkg::World>,
        path: &mut Vec<LocalName>,
        done: &mut BTreeSet<LocalName>,
    ) -> Result<(), HostError> {
        if let Some(start) = path.iter().position(|n| n == local) {
            let mut cycle = path[start..].to_vec();
            cycle.push(local.clone());
            return Err(HostError::Cycle(
                cycle
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(" -> "),
            ));
        }
        if done.contains(local) {
            return Ok(());
        }
        path.push(local.clone());
        let m = mods
            .iter()
            .find(|m| &m.local == local)
            .expect("linked mod exists");
        let mut providers: Vec<_> = m
            .links
            .iter()
            .filter(|l| matches!(l.kind, LinkKind::Call))
            .filter_map(|l| l.provider.as_ref())
            .collect();
        // A collect calls into the subscriber, so it is an edge too (4.2 step 8).
        let collects = worlds.get(local).map(|w| &*w.collects).unwrap_or(&[]);
        providers.extend(mods.iter().filter_map(|s| {
            s.links
                .iter()
                .any(|l| {
                    matches!(l.kind, LinkKind::Subscribe)
                        && l.provider.as_ref() == Some(local)
                        && l.provider_interface
                            .as_ref()
                            .is_some_and(|i| collects.contains(i))
                })
                .then_some(&s.local)
        }));
        providers.sort();
        providers.dedup();
        for p in providers {
            visit(p, mods, worlds, path, done)?;
        }
        path.pop();
        done.insert(local.clone());
        Ok(())
    }
    let mut names: Vec<_> = mods.iter().map(|m| &m.local).collect();
    names.sort();
    let mut done = BTreeSet::new();
    for n in names {
        visit(n, mods, worlds, &mut Vec::new(), &mut done)?;
    }
    // Call edges must be acyclic. Subscription edges only prefer providers
    // first; a subscription cycle cannot impose a total dependency order.
    let mut remaining: BTreeSet<_> = mods.iter().map(|m| m.local.clone()).collect();
    let mut ordered = Vec::new();
    while !remaining.is_empty() {
        let ready = |local: &&LocalName, calls_only: bool| {
            let m = mods
                .iter()
                .find(|m| &m.local == *local)
                .expect("remaining holds only names from mods");
            m.links
                .iter()
                .filter(|l| !calls_only || matches!(l.kind, LinkKind::Call))
                .filter_map(|l| l.provider.as_ref())
                .all(|p| !remaining.contains(p))
        };
        let next = remaining
            .iter()
            .find(|n| ready(n, false))
            .or_else(|| remaining.iter().find(|n| ready(n, true)))
            .expect("call cycle was checked")
            .clone();
        remaining.remove(&next);
        ordered.push(next);
    }
    Ok(ordered)
}

fn derive_local(slug: &str, names: &BTreeSet<LocalName>) -> Result<LocalName, HostError> {
    let base = slug[..slug.len().min(21)].trim_end_matches('-');
    let local = LocalName::parse(base)?;
    if !names.contains(&local) {
        return Ok(local);
    }
    for n in 2.. {
        let suffix = format!("-{n}");
        let base = base[..base.len().min(24 - suffix.len())].trim_end_matches('-');
        let name = LocalName::parse(&format!("{base}{suffix}"))?;
        if !names.contains(&name) {
            return Ok(name);
        }
    }
    unreachable!()
}

#[derive(Debug)]
struct Stage(PathBuf);
impl Stage {
    fn new(home: &Path) -> Result<Self, HostError> {
        loop {
            let mut random = [0; 8];
            getrandom::fill(&mut random).map_err(|e| HostError::Internal(e.to_string()))?;
            let name: String = random.iter().map(|b| format!("{b:02x}")).collect();
            let path = home.join("staging").join(name);
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            }
        }
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[cfg(test)]
mod ambiguous_tests {
    use super::*;

    #[test]
    fn s524_installed_mod_keeps_checked_object_warning_without_rereading_folder() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods/s524-maker");
        let source = Mod::read(&folder).unwrap();
        let package = watane_pkg::pack(&folder, false).unwrap().id();
        let installed = view(&source, LocalName::parse("s524-maker").unwrap(), package);
        assert_eq!(
            installed.object_methods_without_gone,
            source.object_methods_without_gone()
        );
        assert!(!installed.object_methods_without_gone.is_empty());
        assert!(
            installed
                .object_methods_without_gone
                .iter()
                .any(|name| name == "mods:s524-maker/api@0.1.0.counter.get")
        );
        let retained = installed.clone();
        drop(source);
        assert_eq!(
            retained.object_methods_without_gone,
            installed.object_methods_without_gone
        );
    }

    #[test]
    // HOST-F-29 (part): checks that a derived local name is unique in the home, cut to 21 bytes and suffixed `-2` when taken; not the grammar table, which a sibling checks.
    fn ac1_derived_local_name_is_unique_host_f_29() {
        let name = |s: &str| LocalName::parse(s).unwrap();
        let taken = |names: &[&str]| names.iter().map(|n| name(n)).collect::<BTreeSet<_>>();
        assert_eq!(
            derive_local("reading-list", &taken(&[])).unwrap(),
            name("reading-list")
        );
        assert_eq!(
            derive_local("notes", &taken(&["notes"])).unwrap(),
            name("notes-2")
        );
        assert_eq!(
            derive_local("notes", &taken(&["notes", "notes-2"])).unwrap(),
            name("notes-3")
        );
        let long = "abcdefghijklmnopqrstuvwxyz0123456789abcd";
        assert_eq!(long.len(), 40);
        assert_eq!(
            derive_local(long, &taken(&[])).unwrap(),
            name("abcdefghijklmnopqrstu")
        );
        assert_eq!(
            derive_local(long, &taken(&["abcdefghijklmnopqrstu"])).unwrap(),
            name("abcdefghijklmnopqrstu-2")
        );
    }

    #[test]
    fn ac2_candidate_through_two_interfaces_is_named_once() {
        let name = |s: &str| LocalName::parse(s).unwrap();
        let i = |s: &str| s.parse::<InterfaceName>().unwrap();
        let provider = Provider {
            slug: "shelf".parse().unwrap(),
            publisher: None,
        };
        let error = ambiguous(
            &name("recs"),
            &provider,
            &[
                (name("shelf-2"), i("watane:shelf/a@1.0.0")),
                (name("shelf"), i("watane:shelf/a@1.0.0")),
                (name("shelf"), i("watane:shelf/b@1.0.0")),
            ],
        );
        assert_eq!(
            error.to_string(),
            "recs needs local/shelf and 2 installed or planned mods fit: shelf, shelf-2; pick one to settle it"
        );
        let error = ambiguous(
            &name("recs"),
            &provider,
            &[
                (name("shelf-10"), i("watane:shelf/a@1.0.0")),
                (name("shelf-2"), i("watane:shelf/a@1.0.0")),
                (name("shelf"), i("watane:shelf/a@1.0.0")),
            ],
        );
        let HostError::AmbiguousProvider { candidates, .. } = &error else {
            panic!("not ambiguous")
        };
        assert_eq!(
            candidates
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            ["shelf", "shelf-2", "shelf-10"]
        );
        assert!(error.to_string().contains("fit: shelf, shelf-2, shelf-10;"));
    }
}
