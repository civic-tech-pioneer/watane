//! Saving and importing a signed configuration (TECHNICAL 9.4.1, 9.2): the app reads installed
//! mods, shows the whole plan, and calls dist and host; it signs and verifies nothing itself.

use crate::consent::{ImportView, MissingPin, PlanMod, Withheld};
use crate::core::Core;
use crate::words::{self, Parties};
use crate::{CmdError, cause_chain};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use watane_dist::{
    ConfigBinding, ConfigBody, DistError, Fetched, PinDifference, PublicKey, ReleaseRef,
};
use watane_host::watane_pkg::Grant;
use watane_host::{Change, HostError, InstalledMod, LocalName, Plan};

/// What dist's `ConfigSave` request does not carry: the entries to show, filled by
/// `configuration_save` just before it calls dist, and taken once by `DistConfirm`.
pub(crate) struct SaveAsk {
    pub key: String,
    pub id: String,
    pub created_ms: u64,
    pub identity: String,
    pub entries: Vec<PlanMod>,
}
/// The three one-shot slots of a configuration; only `Core::configuration_*` fills them.
#[derive(Default)]
pub(crate) struct Pending {
    save: Mutex<Option<SaveAsk>>,
    import: Mutex<Option<([u8; 32], ImportView)>>,
    initial: Mutex<Option<[u8; 32]>>,
}
fn locked<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock()
        .expect("lock poisoned: another thread panicked while holding it")
}
impl Pending {
    pub(crate) fn take_save(&self) -> Option<SaveAsk> {
        locked(&self.save).take()
    }
    /// The import view for the whole-plan consent of the import in progress, only for the request
    /// of the plan it was built for (`digest` is that plan's digest).
    pub(crate) fn import_for(&self, digest: [u8; 32]) -> Option<ImportView> {
        locked(&self.import)
            .as_ref()
            .filter(|(plan, _)| *plan == digest)
            .map(|(_, view)| view.clone())
    }
    /// Host's `Confirm::initial_configuration`: true once, only for the digest armed by an import.
    pub(crate) fn initial_answer(&self, digest: [u8; 32]) -> bool {
        locked(&self.initial).take() == Some(digest)
    }
}

/// The most dist reads: 1 MiB (4.1.1).
const MAX_FILE: u64 = 1024 * 1024;
/// Reads a chosen file, never more than one byte past dist's limit; a bigger file is dist's
/// named malformed refusal.
pub(crate) fn read_capped(path: &std::path::Path) -> Result<Vec<u8>, CmdError> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(MAX_FILE + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_FILE {
        return Err(CmdError::new(
            "configuration",
            words::config_error(&watane_dist::ConfigError::Malformed, None),
        ));
    }
    Ok(bytes)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
fn channel_key(release: &ReleaseRef) -> Result<PublicKey, CmdError> {
    PublicKey::from_bytes(release.publisher.as_bytes())
        .map_err(|e| CmdError::new("configuration", cause_chain(&e)))
}

/// One installed published mod as the save question shows it: every grant with its current state.
fn save_entry(m: &InstalledMod, mods: &[InstalledMod], parties: &Parties) -> PlanMod {
    let release = m.release.as_ref().expect("published mod");
    PlanMod {
        local: m.local.to_string(),
        name: m.name.clone(),
        slug: m.slug.to_string(),
        version: m.version.to_string(),
        release: Some(release.to_string()),
        publisher: Some(words::party(&release.publisher.to_string(), parties)),
        becomes_main: false,
        object_methods_without_gone: Vec::new(),
        replaces: None,
        grants: m
            .grants
            .iter()
            .map(|g| words::consent_grant_line(&g.grant, &m.binds, parties, g.granted, false))
            .collect(),
        uses: Vec::new(),
        origin: None,
        binds: Vec::new(),
        agents_via: Vec::new(),
        edges: m
            .links
            .iter()
            .filter_map(|link| {
                let provider = mods
                    .iter()
                    .find(|p| Some(&p.local) == link.provider.as_ref())?;
                Some(format!(
                    "{} needs {} from {}",
                    m.local,
                    link.interface,
                    provider
                        .release
                        .as_ref()
                        .map(|r| words::release_label(r, parties))
                        .unwrap_or_else(|| provider.local.to_string())
                ))
            })
            .collect(),
    }
}

/// Each resolved connection of `m` as (interface, the provider's release); a provider that is a
/// local mod cannot be saved and is named (9.4.1).
pub(crate) fn link_providers(
    m: &InstalledMod,
    mods: &[InstalledMod],
) -> Result<Vec<(String, ReleaseRef)>, CmdError> {
    let mut found = Vec::new();
    for link in &m.links {
        let Some(provider) = &link.provider else {
            continue;
        };
        let release = mods
            .iter()
            .find(|p| &p.local == provider)
            .and_then(|p| p.release.clone())
            .ok_or_else(|| {
                CmdError::new(
                    "configuration",
                    format!(
                        "{} is connected to {provider}, a local mod, which a saved configuration cannot hold.",
                        m.name
                    ),
                )
            })?;
        found.push((link.interface.to_string(), release));
    }
    Ok(found)
}

/// A private temporary file, file sync, rename, parent sync (9.4.1).
fn write_private(dir: &std::path::Path, name: &str, bytes: &[u8]) -> Result<PathBuf, CmdError> {
    use std::io::Write;
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    std::fs::set_permissions(dir, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
    let mut random = [0u8; 8];
    getrandom::fill(&mut random).map_err(|e| CmdError::new("io", e.to_string()))?;
    let temp = dir.join(format!(".{name}.{}.tmp", hex(&random)));
    let result = (|| -> std::io::Result<PathBuf> {
        #[cfg(unix)]
        let mut file = {
            use std::os::unix::fs::OpenOptionsExt;
            std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(&temp)?
        };
        #[cfg(windows)]
        let mut file = watane_log_windows_fs::open_or_create_private_file(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        let path = dir.join(name);
        std::fs::rename(&temp, &path)?;
        #[cfg(unix)]
        std::fs::File::open(dir)?.sync_all()?;
        Ok(path)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    Ok(result?)
}

/// What the initial path needs to know of one plan entry (9.4.1).
#[derive(Clone)]
pub(crate) struct EntryFacts {
    pub local: LocalName,
    pub release: Option<ReleaseRef>,
    pub package: watane_dist::PackageId,
    pub is_new: bool,
    pub has_binds: bool,
    pub grants: Vec<Grant>,
    /// Each plan edge as (interface text, the selected provider's release).
    pub edges: Vec<(String, Option<ReleaseRef>)>,
}
/// The facts outside the entries that the initial path needs.
pub(crate) struct Gate {
    pub verified: bool,
    pub missing_pins: usize,
    pub fetched: usize,
    pub pinned: usize,
    pub plan_missing: usize,
}
/// The consent guard of the one-shot answer: `Some(withhold)` only for a verified file whose every
/// pin was fetched and whose completed plan matches the signed pins and bindings one to one
/// (9.4.1); the withheld set is each release's grants minus its signed approved grants.
pub(crate) fn exact_withhold(
    gate: &Gate,
    pins: &[watane_dist::ConfigPin],
    entries: &[EntryFacts],
) -> Option<Vec<(LocalName, Grant)>> {
    if !gate.verified
        || gate.missing_pins != 0
        || gate.fetched != gate.pinned
        || gate.pinned != pins.len()
        || gate.plan_missing != 0
        || entries.len() != pins.len()
    {
        return None;
    }
    let mut withhold = Vec::new();
    let mut used = Vec::new();
    for entry in entries {
        let index = pins.iter().position(|p| {
            entry.release.as_ref() == Some(&p.release) && entry.package == p.package_id
        })?;
        if used.contains(&index) {
            return None;
        }
        used.push(index);
        let pin = &pins[index];
        if !entry.is_new
            || entry.has_binds
            || !pin.approved.iter().all(|g| entry.grants.contains(g))
        {
            return None;
        }
        let mut actual = entry.edges.clone();
        actual.sort();
        let mut signed: Vec<_> = pin
            .bindings
            .iter()
            .map(|b| (b.interface.clone(), Some(b.provider.clone())))
            .collect();
        signed.sort();
        if actual != signed {
            return None;
        }
        withhold.extend(
            entry
                .grants
                .iter()
                .filter(|g| !pin.approved.contains(g))
                .map(|g| (entry.local.clone(), g.clone())),
        );
    }
    Some(withhold)
}

/// Everything the participant is shown and what host is called with, from one import file.
struct Prepared {
    plan: Plan,
    fetched: Vec<Fetched>,
    /// `Some` only for an exact verified file: the release grants minus the signed approved set.
    exact: Option<Vec<(LocalName, Grant)>>,
    view: ImportView,
}

impl Core {
    /// `configuration_save` (9.4.1). `Ok(None)`: the participant denied; nothing was written.
    /// A request nobody answered is an error that names its cause.
    pub(crate) fn configuration_save(&self) -> Result<Option<PathBuf>, CmdError> {
        let Some(identity) = self.dist.identity() else {
            return Err(CmdError::new(
                "configuration",
                "This home has no identity to sign a configuration with.",
            ));
        };
        if !self.dist.own_confirmed()? {
            return Err(CmdError::new(
                "configuration",
                "Confirm your restored identity first (Settings, Identity); a configuration is signed only from a confirmed own channel.",
            ));
        }
        let mods = self.host.mods();
        let mut entries = Vec::new();
        for m in &mods {
            let Some(release) = &m.release else {
                return Err(CmdError::new(
                    "configuration",
                    format!(
                        "{} is a local mod. A saved configuration holds published mods only; publish it or remove it first.",
                        m.name
                    ),
                ));
            };
            let pin_error = |e: DistError| {
                CmdError::new(
                    "configuration",
                    format!("{} cannot be saved: {}", m.name, cause_chain(&e)),
                )
            };
            let mut pin = self.dist.pin_for(release).map_err(pin_error)?;
            pin.approved = m
                .grants
                .iter()
                .filter(|g| g.granted)
                .map(|g| g.grant.clone())
                .collect();
            pin.approved.sort();
            for (interface, provider_release) in link_providers(m, &mods)? {
                let provider_pin = self.dist.pin_for(&provider_release).map_err(pin_error)?;
                pin.bindings.push(ConfigBinding {
                    interface,
                    provider: provider_release,
                    entry_id: provider_pin.entry_id,
                });
            }
            pin.bindings.sort_by(|a, b| {
                (
                    &a.interface,
                    a.provider.publisher.as_bytes(),
                    &a.provider.slug,
                )
                    .cmp(&(
                        &b.interface,
                        b.provider.publisher.as_bytes(),
                        &b.provider.slug,
                    ))
            });
            if pin
                .bindings
                .windows(2)
                .any(|w| w[0].interface == w[1].interface)
            {
                return Err(CmdError::new(
                    "configuration",
                    format!(
                        "{} has two providers for one interface, which a saved configuration cannot hold.",
                        m.name
                    ),
                ));
            }
            entries.push(pin);
        }
        entries.sort_by(|a, b| {
            (a.release.publisher.as_bytes(), a.release.slug.as_str())
                .cmp(&(b.release.publisher.as_bytes(), b.release.slug.as_str()))
        });
        let keys = mods
            .iter()
            .filter_map(|m| m.release.as_ref())
            .map(channel_key)
            .collect::<Result<Vec<_>, _>>()?;
        crate::core::cache_channels(
            &self.dist,
            &self.parties,
            keys.into_iter().chain(std::iter::once(identity)),
        )?;
        let mut id = [0u8; 16];
        getrandom::fill(&mut id).map_err(|e| CmdError::new("io", e.to_string()))?;
        let created_ms = now_ms();
        let key = identity.to_string();
        self.parties.config.save_ask(SaveAsk {
            identity: format!(
                "{} — {key}",
                words::party_label(&words::party(&key, &self.parties))
            ),
            key,
            id: hex(&id),
            created_ms,
            entries: entries
                .iter()
                .filter_map(|pin| {
                    mods.iter()
                        .find(|m| m.release.as_ref() == Some(&pin.release))
                })
                .map(|m| save_entry(m, &mods, &self.parties))
                .collect(),
        });
        crate::consent::note_unanswered(None);
        let signed = self.dist.sign_configuration(ConfigBody {
            identity,
            id,
            created_ms,
            entries,
        });
        let _ = self.parties.config.take_save();
        let file = match signed {
            Ok(file) => file,
            // The person's no is `Ok(None)`; a request nobody answered names its cause (APP-F-18).
            Err(DistError::Refused) => {
                return match crate::consent::take_unanswered() {
                    Some(cause) => Err(CmdError::new(
                        "dist",
                        words::sign_unanswered("configuration", "this configuration", cause),
                    )),
                    None => Ok(None),
                };
            }
            Err(e) => return Err(e.into()),
        };
        let name = format!("configuration-{created_ms}-{}.watane-config", hex(&id));
        write_private(&self.host.home().join("configurations"), &name, &file.file).map(Some)
    }

    /// `configuration_import` (9.4.1): the participant started it in the main window.
    pub(crate) async fn configuration_import(
        self: &Arc<Self>,
        bytes: Vec<u8>,
    ) -> Result<Value, CmdError> {
        let me = Arc::clone(self);
        let Prepared {
            plan,
            fetched,
            exact,
            view,
        } = tauri::async_runtime::spawn_blocking(move || me.prepare_import(&bytes))
            .await
            .map_err(|e| CmdError::new("io", e.to_string()))??;
        let (differences, declined_notice) = (view.differences.clone(), view.notice.clone());
        let mut notice = declined_notice.clone();
        let started_new = exact.is_some() && self.host.mods().is_empty();
        if started_new {
            let releases: Vec<String> = plan
                .entries()
                .iter()
                .map(|e| {
                    let by = e.release.as_ref().map_or_else(
                        || "an unknown publisher".to_owned(),
                        |r| {
                            words::party_label(&words::party(
                                &r.publisher.to_string(),
                                &self.parties,
                            ))
                        },
                    );
                    format!("{} {} by {by}", e.name, e.version)
                })
                .collect();
            notice = Some(words::new_home_notice(view.created_ms, &releases));
        }
        let config = &self.parties.config;
        *locked(&config.import) = Some((plan.digest(), view));
        // Only an exact, verified file into a home that has installed nothing asks host for the
        // one-shot answer; host also checks that the catalog revision is 0 (host 12.1).
        let result = match exact.filter(|_| started_new) {
            Some(withhold) => {
                *locked(&config.initial) = Some(plan.initial_digest(&withhold));
                self.host
                    .install_initial_configuration(plan, withhold)
                    .await
            }
            None => self.host.install_existing_configuration(plan).await,
        };
        *locked(&config.import) = None;
        *locked(&config.initial) = None;
        let installed = match result {
            Ok(installed) => installed,
            Err(HostError::Refused(_)) => {
                return Ok(json!({
                    "declined": "You declined the saved configuration; nothing changed.",
                    "differences": differences,
                    "notice": declined_notice,
                }));
            }
            Err(error) => return Err(error.into()),
        };
        self.clear_update_failures(&installed);
        let follower = Arc::clone(self);
        tauri::async_runtime::spawn_blocking(move || follower.follow_fetched(&fetched))
            .await
            .map_err(|e| CmdError::new("io", e.to_string()))?;
        Ok(json!({
            "installed": installed.into_iter().map(|m| m.local).collect::<Vec<_>>(),
            "differences": differences,
            "notice": notice,
        }))
    }

    fn prepare_import(&self, bytes: &[u8]) -> Result<Prepared, CmdError> {
        let (body, verified, notice) = match self.dist.verify_configuration(bytes) {
            Ok(v) => (v.body, true, None),
            Err(DistError::Configuration(error)) => match self.dist.decode_configuration(bytes) {
                Ok(body) => {
                    let signer = words::party_label(&words::party(
                        &body.identity.to_string(),
                        &self.parties,
                    ));
                    let text = words::config_error(&error, Some(&signer));
                    (body, false, Some(text))
                }
                Err(undecoded) => {
                    // The body does not decode (malformed, noncanonical or a local entry): name
                    // the decoder's reason and show no plan.
                    return Err(CmdError::new(
                        "configuration",
                        words::config_error(&undecoded, None),
                    ));
                }
            },
            Err(other) => return Err(other.into()),
        };
        let mut fetched = Vec::new();
        let mut missing = Vec::new();
        for pin in &body.entries {
            match self.dist.fetch_pinned(pin) {
                Ok(mut item) => {
                    item.link = Some(pin.base.clone());
                    fetched.push(item);
                }
                Err(difference) => missing.push(difference),
            }
        }
        let missing: Vec<MissingPin> = missing
            .iter()
            .map(|d: &PinDifference| {
                let (release, cause) = words::pin_cause(d);
                MissingPin { release, cause }
            })
            .collect();
        // A file whose every pin is unavailable still opens whole-plan consent, empty but for its
        // disabled differences, so the participant sees each cause and cancels (9.4.1).
        if fetched.is_empty() && missing.is_empty() {
            return Err(CmdError::new(
                "configuration",
                "The file lists no mods.".to_owned(),
            ));
        }
        let pinned = fetched.len();
        let (plan, fetched) = self.plan_fetched_all(fetched, Some(&self.broker), None)?;
        let pin_of = |entry: &watane_host::PlanEntry| {
            body.entries.iter().find(|p| {
                entry.release.as_ref() == Some(&p.release) && entry.package == p.package_id
            })
        };
        let selected = |local: &LocalName| {
            plan.entries()
                .iter()
                .find(|e| &e.local == local)
                .and_then(|e| e.release.clone())
                .or_else(|| self.host.get(local).and_then(|m| m.release))
        };
        let signer = words::party_label(&words::party(&body.identity.to_string(), &self.parties));
        let mut view = ImportView {
            signer,
            created_ms: body.created_ms,
            verified,
            notice,
            missing,
            absent: Vec::new(),
            differences: Vec::new(),
            withheld: Vec::new(),
        };
        view.differences.extend(
            view.missing
                .iter()
                .map(|m| format!("{}: {}", m.release, m.cause)),
        );
        let facts: Vec<EntryFacts> = plan
            .entries()
            .iter()
            .map(|e| EntryFacts {
                local: e.local.clone(),
                release: e.release.clone(),
                package: e.package.clone(),
                is_new: matches!(e.change, Change::New),
                has_binds: !e.binds.is_empty(),
                grants: e.grants.clone(),
                edges: e
                    .edges
                    .iter()
                    .map(|edge| (edge.interface.to_string(), selected(&edge.selected)))
                    .collect(),
            })
            .collect();
        let exact = exact_withhold(
            &Gate {
                verified,
                missing_pins: view.missing.len(),
                fetched: fetched.len(),
                pinned,
                plan_missing: plan.missing().len(),
            },
            &body.entries,
            &facts,
        );
        for entry in plan.entries() {
            let Some(pin) = pin_of(entry) else {
                view.differences.push(format!(
                    "{} {} is added; the file does not pin it",
                    entry.name, entry.version
                ));
                continue;
            };
            if let Change::Update { from_version } = &entry.change {
                view.differences.push(format!(
                    "{}: version {from_version} is installed here; the file pins {}",
                    entry.name, entry.version
                ));
            }
            let installed = self.host.get(&entry.local);
            for grant in &entry.grants {
                let text = || {
                    words::consent_grant_line(grant, &entry.binds, &self.parties, true, false).text
                };
                let held = installed.as_ref().and_then(|m| {
                    m.grants.iter().find(|s| {
                        watane_host::watane_pkg::same_consent(
                            (
                                &s.grant,
                                m.request_scopes
                                    .get(s.grant.optional_mark().trim_start_matches("call "))
                                    .map(String::as_str),
                            ),
                            (
                                grant,
                                entry
                                    .request_scopes
                                    .get(grant.optional_mark().trim_start_matches("call "))
                                    .map(String::as_str),
                            ),
                        )
                    })
                });
                match (pin.approved.contains(grant), held) {
                    (true, Some(state)) if !state.granted => view.differences.push(format!(
                        "{}: the file allowed \"{}\"; it is withdrawn here",
                        entry.name,
                        text()
                    )),
                    (false, Some(state)) if state.granted => view.differences.push(format!(
                        "{}: the file withheld \"{}\"; it is allowed here",
                        entry.name,
                        text()
                    )),
                    _ => {}
                }
                if !pin.approved.contains(grant) && held.is_none() {
                    view.withheld.push(Withheld {
                        local: entry.local.to_string(),
                        key: grant.to_string(),
                    });
                }
            }
            let mut actual: Vec<(String, Option<ReleaseRef>)> = entry
                .edges
                .iter()
                .map(|e| (e.interface.to_string(), selected(&e.selected)))
                .collect();
            actual.sort();
            let mut signed: Vec<(String, Option<ReleaseRef>)> = pin
                .bindings
                .iter()
                .map(|b| (b.interface.clone(), Some(b.provider.clone())))
                .collect();
            signed.sort();
            if actual != signed {
                for (interface, provider) in &actual {
                    if !signed
                        .iter()
                        .any(|s| s == &(interface.clone(), provider.clone()))
                    {
                        view.differences.push(format!(
                            "{}: needs {interface} from {}, which the file does not bind",
                            entry.name,
                            provider
                                .as_ref()
                                .map_or_else(|| "another provider".into(), |p| p.to_string())
                        ));
                    }
                }
                for (interface, provider) in &signed {
                    if !actual
                        .iter()
                        .any(|a| a == &(interface.clone(), provider.clone()))
                    {
                        view.differences.push(format!(
                            "{}: the file binds {interface} to {}, which this plan does not use",
                            entry.name,
                            provider
                                .as_ref()
                                .map_or_else(String::new, ToString::to_string)
                        ));
                    }
                }
            }
        }
        for m in self.host.mods() {
            let pinned = m.release.as_ref().is_some_and(|r| {
                body.entries
                    .iter()
                    .any(|p| p.release.publisher == r.publisher && p.release.slug == r.slug)
            });
            if !pinned {
                view.absent.push(m.name.clone());
                view.differences.push(format!(
                    "{} is installed here and not in the file; it stays installed",
                    m.name
                ));
            }
        }
        if !verified {
            view.withheld.clear();
        }
        Ok(Prepared {
            exact,
            plan,
            fetched,
            view,
        })
    }
}

impl Pending {
    pub(crate) fn save_ask(&self, ask: SaveAsk) {
        *locked(&self.save) = Some(ask);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    // APP-F-89 (part): checks that the one-shot initial answer is true once, only for the armed digest, and false again after a wrong digest has used it up; not who arms it (the static test of the commands).
    fn ac3_initial_answer_is_one_shot_for_the_armed_digest() {
        let pending = Pending::default();
        assert!(!pending.initial_answer([1; 32]));
        *locked(&pending.initial) = Some([1; 32]);
        assert!(!pending.initial_answer([2; 32]));
        assert!(!pending.initial_answer([1; 32]));
        *locked(&pending.initial) = Some([1; 32]);
        assert!(pending.initial_answer([1; 32]));
        assert!(!pending.initial_answer([1; 32]));
    }

    fn release(slug: &str) -> ReleaseRef {
        let key = watane_dist::PublisherKey::from_bytes([3; 32]);
        format!("{key}/{slug}@1.0.0").parse().unwrap()
    }
    fn pin(slug: &str, bindings: Vec<ConfigBinding>) -> watane_dist::ConfigPin {
        let release = release(slug);
        watane_dist::ConfigPin {
            base: watane_dist::Link::new(key(), "http://127.0.0.1:1/", Some(&release.slug))
                .unwrap(),
            release,
            entry_id: watane_dist::EntryId::from_bytes([1; 32]),
            package_id: "11".repeat(32).parse().unwrap(),
            approved: vec![Grant::Storage],
            bindings,
        }
    }
    fn key() -> PublicKey {
        let mut bytes = [0x66; 32];
        bytes[0] = 0x58;
        PublicKey::from_bytes(&bytes).unwrap()
    }
    fn facts(slug: &str) -> EntryFacts {
        EntryFacts {
            local: LocalName::parse(slug).unwrap(),
            release: Some(release(slug)),
            package: "11".repeat(32).parse().unwrap(),
            is_new: true,
            has_binds: false,
            grants: vec![Grant::Storage],
            edges: Vec::new(),
        }
    }
    fn gate() -> Gate {
        Gate {
            verified: true,
            missing_pins: 0,
            fetched: 1,
            pinned: 1,
            plan_missing: 0,
        }
    }

    #[test]
    // APP-F-89 (part): checks that the initial path (the consent guard) is granted only for a verified, fully fetched file whose plan matches the pins and bindings one to one, with the withheld set of release grants minus approved ones, and that each disqualifier alone refuses it; not host's own checks.
    fn ac3_exact_withhold_is_refused_by_each_disqualifier() {
        let pins = [pin("ratings", Vec::new())];
        let good = [facts("ratings")];
        assert_eq!(exact_withhold(&gate(), &pins, &good), Some(vec![]));
        let mut more = facts("ratings");
        more.grants.push(Grant::ClaudeCode);
        assert_eq!(
            exact_withhold(&gate(), &pins, &[more]).unwrap(),
            vec![(LocalName::parse("ratings").unwrap(), Grant::ClaudeCode)]
        );
        let refused = |gate: Gate, pins: &[watane_dist::ConfigPin], entries: &[EntryFacts]| {
            assert_eq!(exact_withhold(&gate, pins, entries), None);
        };
        refused(
            Gate {
                verified: false,
                ..gate()
            },
            &pins,
            &good,
        );
        refused(
            Gate {
                missing_pins: 1,
                ..gate()
            },
            &pins,
            &good,
        );
        refused(
            Gate {
                fetched: 2,
                ..gate()
            },
            &pins,
            &good,
        );
        refused(
            Gate {
                plan_missing: 1,
                ..gate()
            },
            &pins,
            &good,
        );
        // An extra entry the file does not pin, or an entry that is another release or package.
        refused(gate(), &pins, &[facts("ratings"), facts("stats")]);
        refused(gate(), &pins, &[facts("stats")]);
        let mut other = facts("ratings");
        other.package = "22".repeat(32).parse().unwrap();
        refused(gate(), &pins, &[other]);
        let mut twice = [pin("ratings", Vec::new()), pin("stats", Vec::new())];
        twice[1].release = twice[0].release.clone();
        refused(
            Gate {
                fetched: 2,
                pinned: 2,
                ..gate()
            },
            &twice,
            &[facts("ratings"), facts("ratings")],
        );
        // Not new, a pick's bind, an approved grant the release does not declare.
        let mut update = facts("ratings");
        update.is_new = false;
        refused(gate(), &pins, &[update]);
        let mut bound = facts("ratings");
        bound.has_binds = true;
        refused(gate(), &pins, &[bound]);
        let mut undeclared = facts("ratings");
        undeclared.grants.clear();
        refused(gate(), &pins, &[undeclared]);
        // A plan edge the file does not bind, a binding the plan does not use, another provider.
        let binding = ConfigBinding {
            interface: "mods:ratings/api@0.1.0".into(),
            provider: release("ratings"),
            entry_id: watane_dist::EntryId::from_bytes([1; 32]),
        };
        let mut edge = facts("stats");
        edge.edges = vec![("mods:ratings/api@0.1.0".into(), Some(release("ratings")))];
        let both = [
            pin("ratings", Vec::new()),
            pin("stats", vec![binding.clone()]),
        ];
        let two = Gate {
            fetched: 2,
            pinned: 2,
            ..gate()
        };
        assert!(exact_withhold(&two, &both, &[facts("ratings"), edge.clone()]).is_some());
        let mut unbound = edge.clone();
        unbound.edges.clear();
        refused(two_gate(), &both, &[facts("ratings"), unbound]);
        let unsigned = [pin("ratings", Vec::new()), pin("stats", Vec::new())];
        refused(two_gate(), &unsigned, &[facts("ratings"), edge.clone()]);
        let mut elsewhere = edge;
        elsewhere.edges[0].1 = Some(release("other"));
        refused(two_gate(), &both, &[facts("ratings"), elsewhere]);
    }
    fn two_gate() -> Gate {
        Gate {
            fetched: 2,
            pinned: 2,
            ..gate()
        }
    }

    #[test]
    // APP-F-89 (part): checks that a chosen file is read at most 1 MiB plus one byte and that a bigger one is refused with the named malformed error; not the verification of what it holds.
    fn ac8_read_capped_refuses_over_one_mib_with_the_named_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f");
        std::fs::write(&path, vec![7u8; 1024 * 1024]).unwrap();
        assert_eq!(read_capped(&path).unwrap().len(), 1024 * 1024);
        std::fs::write(&path, vec![7u8; 1024 * 1024 + 1]).unwrap();
        let error = read_capped(&path).unwrap_err();
        assert_eq!(error.code, "configuration");
        assert!(error.message.contains("malformed"), "{}", error.message);
        std::fs::write(&path, vec![7u8; 4 * 1024 * 1024]).unwrap();
        assert_eq!(read_capped(&path).unwrap_err().code, "configuration");
    }

    #[test]
    // APP-F-89 (part): checks that a binding to a local provider is refused by naming the consumer, that a published provider gives its release, and that an unresolved link is skipped; not dist's pin.
    fn ac2_link_providers_name_a_local_provider() {
        let installed = |local: &str, release: Option<ReleaseRef>, provider: Option<&str>| {
            let mut m: InstalledMod = serde_json::from_value(serde_json::json!({
                "local": local, "identity": format!("local/{local}"), "slug": local,
                "name": format!("Mod {local}"), "summary": "", "version": "1.0.0",
                "publisher": null, "package": "11".repeat(32), "release": release,
                "origin": null, "enabled": true, "has_logic": false, "page": null,
                "grants": [], "links": provider.map(|p| vec![serde_json::json!({
                    "kind": "call", "interface": "mods:ratings/api@0.1.0",
                    "provider": p, "provider_interface": null})]).unwrap_or_default(),
                "error": null
            }))
            .unwrap();
            m.binds.clear();
            m
        };
        let consumer = installed("stats", Some(release("stats")), Some("ratings"));
        let local = installed("ratings", None, None);
        let error = link_providers(&consumer, &[consumer.clone(), local]).unwrap_err();
        assert!(error.message.contains("Mod stats"), "{}", error.message);
        assert!(error.message.contains("local mod"), "{}", error.message);
        let published = installed("ratings", Some(release("ratings")), None);
        assert_eq!(
            link_providers(&consumer, &[consumer.clone(), published.clone()]).unwrap(),
            vec![("mods:ratings/api@0.1.0".to_owned(), release("ratings"))]
        );
        assert!(
            link_providers(&published, std::slice::from_ref(&published))
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    // APP-F-89 (part): checks that the import view goes only to the request of the plan it was built for; not the view's contents.
    fn ac3_import_view_is_for_its_own_plan_digest_only() {
        let pending = Pending::default();
        assert!(pending.import_for([1; 32]).is_none());
        *locked(&pending.import) = Some(([1; 32], ImportView::default()));
        assert!(pending.import_for([2; 32]).is_none());
        assert!(pending.import_for([1; 32]).is_some());
    }
}
