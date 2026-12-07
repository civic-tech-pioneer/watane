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
    import: Mutex<Option<ImportView>>,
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
    /// The import view that goes with the whole-plan consent of the import in progress.
    pub(crate) fn import(&self) -> Option<ImportView> {
        locked(&self.import).clone()
    }
    /// Host's `Confirm::initial_configuration`: true once, only for the digest armed by an import.
    pub(crate) fn initial_answer(&self, digest: [u8; 32]) -> bool {
        locked(&self.initial).take() == Some(digest)
    }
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
            for link in &m.links {
                let Some(provider) = &link.provider else {
                    continue;
                };
                let target = mods.iter().find(|p| &p.local == provider);
                let Some(provider_release) = target.and_then(|p| p.release.clone()) else {
                    return Err(CmdError::new(
                        "configuration",
                        format!(
                            "{} is connected to {provider}, a local mod, which a saved configuration cannot hold.",
                            m.name
                        ),
                    ));
                };
                let provider_pin = self.dist.pin_for(&provider_release).map_err(pin_error)?;
                pin.bindings.push(ConfigBinding {
                    interface: link.interface.to_string(),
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
        let signed = self.dist.sign_configuration(ConfigBody {
            identity,
            id,
            created_ms,
            entries,
        });
        let _ = self.parties.config.take_save();
        let file = match signed {
            Ok(file) => file,
            Err(DistError::Refused) => return Ok(None),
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
        let (differences, notice) = (view.differences.clone(), view.notice.clone());
        let config = &self.parties.config;
        *locked(&config.import) = Some(view);
        // Only an exact, verified file into a home that has installed nothing asks host for the
        // one-shot answer; host also checks that the catalog revision is 0 (host 12.1).
        let result = match exact.filter(|_| self.host.mods().is_empty()) {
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
                    "notice": notice,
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
        if fetched.is_empty() {
            return Err(CmdError::new(
                "configuration",
                if missing.is_empty() {
                    "The file lists no mods.".to_owned()
                } else {
                    format!(
                        "Nothing in the file can be installed: {}",
                        missing
                            .iter()
                            .map(|m| format!("{} {}", m.release, m.cause))
                            .collect::<Vec<_>>()
                            .join("; ")
                    )
                },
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
        let mut exact = verified
            && view.missing.is_empty()
            && fetched.len() == pinned
            && plan.missing().is_empty()
            && plan.entries().len() == body.entries.len();
        let mut withhold = Vec::new();
        for entry in plan.entries() {
            let Some(pin) = pin_of(entry) else {
                exact = false;
                view.differences.push(format!(
                    "{} {} is added; the file does not pin it",
                    entry.name, entry.version
                ));
                continue;
            };
            if !matches!(entry.change, Change::New) || !entry.binds.is_empty() {
                exact = false;
            }
            if let Change::Update { from_version } = &entry.change {
                view.differences.push(format!(
                    "{}: version {from_version} is installed here; the file pins {}",
                    entry.name, entry.version
                ));
            }
            if !pin.approved.iter().all(|g| entry.grants.contains(g)) {
                exact = false;
            }
            let installed = self.host.get(&entry.local);
            for grant in &entry.grants {
                let text = || {
                    words::consent_grant_line(grant, &entry.binds, &self.parties, true, false).text
                };
                let held = installed
                    .as_ref()
                    .and_then(|m| m.grants.iter().find(|s| s.grant.same_authority(grant)));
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
                if !pin.approved.contains(grant) {
                    withhold.push((entry.local.clone(), grant.clone()));
                    if held.is_none() {
                        view.withheld.push(Withheld {
                            local: entry.local.to_string(),
                            key: grant.to_string(),
                        });
                    }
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
                exact = false;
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
            exact: exact.then_some(withhold),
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
}
