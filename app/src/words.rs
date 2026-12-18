//! Grant words (TECHNICAL 4), the parties cache (TECHNICAL 9.2), and account settings words
//! (TECHNICAL 19).

use crate::consent::{AgentWhat, Asker, ConsentLine, GrantKind, GrantLine, Party};
use std::collections::BTreeMap;
use watane_host::watane_pkg::{Grant, Provider};
use watane_host::{GrantState, Host, LocalName};

pub fn env_overlap_names(host: &Host, current: &LocalName, prefix: &str) -> Vec<String> {
    let mut names: Vec<_> = host
        .mods()
        .into_iter()
        .filter(|other| {
            other.local != *current
                && other.grants.iter().any(|state| {
                    state.granted
                        && matches!(&state.grant,
                            Grant::Env { prefix: other_prefix }
                            if prefix.starts_with(other_prefix) || other_prefix.starts_with(prefix))
                })
        })
        .map(|other| other.name)
        .collect();
    names.sort();
    names
}

pub fn add_env_overlap(line: &mut GrantLine, host: &Host, current: &LocalName, prefix: &str) {
    let names = env_overlap_names(host, current, prefix);
    if !names.is_empty() {
        line.text
            .push_str(&format!(" Also granted to {}.", names.join(", ")));
    }
}
#[derive(Default)]
pub struct Parties {
    pub(crate) channels: crate::core::ChannelMemo,
    names: std::sync::RwLock<BTreeMap<String, String>>,
    own: std::sync::RwLock<Option<String>>,
    /// The one-shot state of saving and importing a configuration (9.4.1), shared by the adapters.
    pub(crate) config: crate::configuration::Pending,
}
impl std::fmt::Debug for Parties {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Parties").finish_non_exhaustive()
    }
}
impl Parties {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn set_own(&self, key: String) {
        *self
            .own
            .write()
            .expect("lock poisoned: another thread panicked while holding it") = Some(key);
    }
    #[cfg(test)]
    pub fn insert(&self, key: String, name: String) {
        self.names
            .write()
            .expect("lock poisoned: another thread panicked while holding it")
            .insert(key, name);
    }
    pub fn remember(&self, views: &[watane_dist::ChannelView]) {
        self.names
            .write()
            .expect("lock poisoned: another thread panicked while holding it")
            .extend(
                views
                    .iter()
                    .filter_map(|v| v.name.clone().map(|n| (v.channel.to_string(), n)))
                    .collect::<BTreeMap<_, _>>(),
            );
    }
}

pub fn party(publisher: &str, parties: &Parties) -> Party {
    Party {
        name: parties
            .names
            .read()
            .expect("lock poisoned: another thread panicked while holding it")
            .get(publisher)
            .cloned(),
        you: parties
            .own
            .read()
            .expect("lock poisoned: another thread panicked while holding it")
            .as_deref()
            == Some(publisher),
        fingerprint: publisher.chars().take(10).collect(), // PublicKey::fingerprint
    }
}
pub(crate) fn party_label(p: &Party) -> String {
    if p.you {
        "you".into()
    } else {
        p.name
            .as_ref()
            .map(|n| format!("{n} ({})", p.fingerprint))
            .unwrap_or_else(|| p.fingerprint.clone())
    }
}
pub(crate) fn asker_label(asker: &crate::consent::Asker) -> String {
    match &asker.publisher {
        Some(p) => format!("{} by {}", asker.name, party_label(p)),
        None => format!("{} (local)", asker.name),
    }
}
pub(crate) fn release_label(r: &watane_dist::ReleaseRef, parties: &Parties) -> String {
    format!(
        "{r} by {}",
        party_label(&party(&r.publisher.to_string(), parties))
    )
}
/// "<name> <version> by <party> — <reference>": the readable part first (S58 AC2).
pub(crate) fn origin_line(name: &str, r: &watane_dist::ReleaseRef, parties: &Parties) -> String {
    format!(
        "{name} {} by {} — {r}",
        r.version,
        party_label(&party(&r.publisher.to_string(), parties))
    )
}
/// The creation time as the consent windows word it (`Date.toISOString`), from Unix milliseconds.
pub(crate) fn iso_time(ms: u64) -> String {
    let (days, rest) = ((ms / 86_400_000) as i64, ms % 86_400_000);
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        rest / 3_600_000,
        rest / 60_000 % 60,
        rest / 1000 % 60,
        rest % 1000
    )
}
/// What an exact new-home import started from (9.4.1): the file's creation time and each pinned release.
pub(crate) fn new_home_notice(created_ms: u64, releases: &[String]) -> String {
    format!(
        "Started from a saved configuration created {}: {}.",
        iso_time(created_ms),
        releases.join(", ")
    )
}
pub(crate) fn already_listed(include: bool) -> &'static str {
    if include {
        "This channel is already in the index."
    } else {
        "already listed"
    }
}
pub(crate) fn index_read(index: &str, cause: &str) -> String {
    format!("Could not read {index}: {cause}")
}
pub(crate) fn wrong_channel(url: &str, expected: &str, found: &str, parties: &Parties) -> String {
    format!(
        "{} serves {}, not {}",
        url.escape_debug(),
        party_label(&party(found, parties)),
        party_label(&party(expected, parties))
    )
}
pub(crate) fn channel_read_problem(cause: &watane_dist::DistError) -> String {
    use watane_dist::DistError;
    match cause {
        DistError::Network { .. } => "Could not connect to the publisher's site",
        DistError::Timeout { .. } => "The publisher's site took too long to respond",
        DistError::NotFound { .. } | DistError::Http { status: 404, .. } => {
            "The publisher's site did not have the channel"
        }
        DistError::Http { status, .. } => {
            return format!("The publisher's site returned an error (HTTP {status})");
        }
        _ => "Could not read the channel data",
    }
    .into()
}
pub(crate) fn channel_read(channel: &str, cause: &str, parties: &Parties) -> String {
    let p = party(channel, parties);
    index_read(p.name.as_deref().unwrap_or(&p.fingerprint), cause)
}
pub(crate) fn provider(provider: &Provider, parties: &Parties) -> String {
    match &provider.publisher {
        None => format!("{} (local)", provider.slug),
        Some(key) => {
            let p = party(&key.to_string(), parties);
            let label = party_label(&p);
            format!("{} by {label}", provider.slug)
        }
    }
}
fn bound_target(bind: &watane_host::Bind, parties: &Parties) -> String {
    let Some((publisher, slug)) = bind.to.split_once('/') else {
        return bind.to.clone();
    };
    if publisher == "local" {
        return format!("{slug} (local)");
    }
    let p = party(publisher, parties);
    let label = party_label(&p);
    format!("{slug} by {label}")
}
pub(crate) fn bind_line(bind: &watane_host::Bind, parties: &Parties) -> String {
    format!(
        "{} in place of {} (your pick)",
        bound_target(bind, parties),
        provider(&bind.provider, parties)
    )
}
pub(crate) fn provider_bound(
    p: &Provider,
    binds: &[watane_host::Bind],
    parties: &Parties,
) -> String {
    match binds.iter().find(|b| b.provider == *p) {
        Some(bind) => format!(
            "{} (in place of {})",
            bound_target(bind, parties),
            provider(p, parties)
        ),
        None => provider(p, parties),
    }
}
pub fn grant_line(grant: &Grant, parties: &Parties, granted: bool, new: bool) -> GrantLine {
    grant_line_bound(grant, &[], parties, granted, new)
}
pub fn grant_line_bound(
    grant: &Grant,
    binds: &[watane_host::Bind],
    parties: &Parties,
    granted: bool,
    new: bool,
) -> GrantLine {
    let (kind, text) = match grant {
        Grant::Storage => (
            GrantKind::Storage,
            "Keep its own data on this device".into(),
        ),
        Grant::Manage => (
            GrantKind::Manage,
            "Manage your mods: see every mod and its grants, turn mods off, withdraw grants, and ask you to add, turn on or remove mods".into(),
        ),
        Grant::ClaudeCode => (
            GrantKind::ClaudeCode,
            "Can start Claude Code with your Claude account, to read and change files in folders you choose. Not checked by watane.".into(),
        ),
        Grant::ClaudeCodeShell => (
            GrantKind::ClaudeCodeShell,
            "Can start Claude Code with your stored Claude login and let it run programs in the workspace folders, inside Claude's sandbox. Shell reads stay in those folders, needed system files and Claude's own folders in ~/.claude. Programs and WebFetch reach only domains you allow, and WebFetch also asks claude.ai whether a domain is safe; those domains may lead to local network addresses. WebSearch runs on Anthropic's servers. Not checked by watane.".into(),
        ),
        Grant::FollowedKeys => (
            GrantKind::FollowedKeys,
            "Read the public keys and web locations of the channels you follow, including the publisher of each mod you installed. This tells it whom you follow and whose mods you use.".into(),
        ),
        Grant::FollowedRead => (
            GrantKind::FollowedRead,
            "Read public files from web locations you explicitly followed, except compromised channels. Local and private network addresses are blocked. The file names this mod requests can carry your data to those locations. Its requests tell the mod and those hosts whom you follow; the mod may share what it reads.".into(),
        ),
        Grant::Env { prefix } => (
            GrantKind::Env,
            format!("Read environment variables whose names begin with {prefix}. Values may contain private data and can be kept or shared by this mod."),
        ),
        Grant::IdentitySign => (
            GrantKind::IdentitySign,
            "Ask you to sign bytes this mod chooses with your identity. Each signature needs a separate yes. Anyone given a signature can show that you signed those bytes, even after you remove this grant. This mod can also read your public key.".into(),
        ),
        Grant::PickedFolder => (
            GrantKind::PickedFolder,
            "Read, change and delete files in one folder watane makes for this mod. Withdrawing access keeps its files. Removing the mod with Delete its data deletes them.".into(),
        ),
        Grant::Http { host } => (GrantKind::Http, format!("Send data to {host} and receive from it; requests can carry your data there")),
        Grant::HttpAny => (
            GrantKind::HttpAny,
            "Send data to any HTTPS host this mod chooses and receive its response. This broad access can expose your data to any site. Prefer a gateway mod that sends only to the hosts you need.".into(),
        ),
        Grant::Call {
            interface,
            provider: p,
        } => (
            GrantKind::Call,
            format!("Call {interface} of {}", provider_bound(p, binds, parties)),
        ),
        Grant::Subscribe {
            interface,
            provider: p,
        } => (
            GrantKind::Subscribe,
            format!(
                "Receive the {interface} events of {} and answer its requests",
                provider_bound(p, binds, parties)
            ),
        ),
    };
    GrantLine {
        short: String::new(),
        key: grant.to_string(),
        kind,
        text,
        granted,
        held: false,
        new,
        previously_withdrawn: false,
        optional: false,
        affected: Vec::new(),
        picked_folder: None,
        request_scope: None,
        approved_request_scope: None,
        env_names: Vec::new(),
        kept: false,
    }
}

/// The title and the question of one agent consent (19.2). `origin` is named as an asker is.
pub(crate) fn agent_consent(what: &AgentWhat, origin: &Asker) -> (String, String) {
    agent_words(what, &asker_label(origin))
}
/// A provider of an identity `<publisher>/<slug>` or `local/<slug>`, as section 4 writes it.
fn identity_provider(identity: &str, parties: &Parties) -> String {
    match identity.split_once('/') {
        Some(("local", slug)) => format!("{slug} (local)"),
        Some((publisher, slug)) => format!("{slug} by {}", party_label(&party(publisher, parties))),
        None => identity.into(),
    }
}
/// One consent a mod holds, in the words of its question for the mod itself (19.2, Shown).
pub(crate) fn consent_line(
    consent: &watane_host::Consent,
    name: &str,
    parties: &Parties,
) -> ConsentLine {
    use watane_host::Consent;
    let (kind, what) = match consent {
        Consent::Workspace { via, folder } => (
            "workspace",
            AgentWhat::Workspace {
                folder: folder.clone(),
                profile: None,
                provider: identity_provider(via, parties),
            },
        ),
        Consent::Account { .. } => ("account", AgentWhat::Account),
        Consent::Toolset { toolset, functions } => (
            "toolset",
            AgentWhat::Toolset {
                name: toolset.clone(),
                functions: functions.clone(),
            },
        ),
        Consent::ProfileManager { code } => (
            "profile-manager",
            AgentWhat::ProfileManager { code: code.clone() },
        ),
        Consent::ProfileAccess {
            client,
            profile,
            reach,
        } => (
            "profile-access",
            AgentWhat::ProfileAccess {
                client: client.to_string(),
                profile: profile.clone(),
                reach: reach.clone(),
            },
        ),
        Consent::ProfileChange { profile, text } => (
            "profile-change",
            AgentWhat::ProfileChange {
                profile: profile.clone(),
                text: text.clone(),
            },
        ),
        Consent::SkillChange { name, summary } => (
            "skill-change",
            AgentWhat::SkillChange {
                name: name.clone(),
                summary: summary.clone(),
            },
        ),
    };
    ConsentLine {
        key: consent.to_string(),
        kind: kind.into(),
        text: agent_words(&what, name).1,
    }
}
fn agent_words(what: &AgentWhat, origin: &str) -> (String, String) {
    match what {
        AgentWhat::Workspace {
            folder,
            profile,
            provider,
        } => {
            let how = match profile {
                Some(profile) => format!("{profile}, through {provider}"),
                None => format!("through {provider}"),
            };
            (
                "Agents in a folder".into(),
                format!("Let {origin} have agents work in {folder} ({how})?"),
            )
        }
        AgentWhat::Account => (
            "Your ChatGPT plan".into(),
            format!("Let {origin} use your ChatGPT plan?"),
        ),
        AgentWhat::Toolset { functions, .. } => (
            "Tools for agents".into(),
            format!("Let {origin}'s agents call: {}?", functions.join(", ")),
        ),
        AgentWhat::ProfileManager { code } => (
            "Profile manager".into(),
            format!(
                "Open {origin}'s profile manager with the code {code}? Grant it only if your manager window shows {code}. It shows your agent profiles and which mods may use them. Each change asks you here."
            ),
        ),
        AgentWhat::ProfileAccess {
            client,
            profile,
            reach,
        } => (
            "Agent profile access".into(),
            format!(
                "Let {client} start agents with {origin}'s profile \"{profile}\"? It can: {reach}"
            ),
        ),
        AgentWhat::ProfileChange {
            profile,
            text: Some(text),
        } => (
            "Change an agent profile".into(),
            format!("Save {origin}'s profile \"{profile}\"? It can: {text}"),
        ),
        AgentWhat::ProfileChange {
            profile,
            text: None,
        } => (
            "Delete an agent profile".into(),
            format!("Delete {origin}'s profile \"{profile}\"?"),
        ),
        AgentWhat::SkillChange {
            name,
            summary: Some(_),
        } => (
            "Save an agent skill".into(),
            format!("Save {origin}'s skill \"{name}\"?"),
        ),
        AgentWhat::SkillChange {
            name,
            summary: None,
        } => (
            "Delete an agent skill".into(),
            format!("Delete {origin}'s skill \"{name}\"?"),
        ),
    }
}

pub(crate) fn consent_grant_line(
    grant: &Grant,
    binds: &[watane_host::Bind],
    parties: &Parties,
    granted: bool,
    new: bool,
) -> GrantLine {
    let mut line = grant_line_bound(grant, binds, parties, granted, new);
    if let Grant::Call {
        interface,
        provider,
    } = grant
    {
        let interface = interface.to_string();
        let target = provider_bound(provider, binds, parties);
        line.short = format!("Call {} of {target}", interface_word(&interface));
    }
    line
}

fn interface_word(interface: &str) -> &str {
    interface
        .split_once('/')
        .expect("an interface id contains '/'")
        .1
        .split('@')
        .next()
        .expect("split always yields a first part")
}

// Names are keyed by provider identity so publishers sharing a slug stay distinct.
pub fn grant_short(grant: &Grant, parties: &Parties, names: &BTreeMap<String, String>) -> String {
    grant_short_bound(grant, &[], parties, names)
}
pub fn grant_short_bound(
    grant: &Grant,
    binds: &[watane_host::Bind],
    parties: &Parties,
    names: &BTreeMap<String, String>,
) -> String {
    let (interface, p) = match grant {
        Grant::Call {
            interface,
            provider,
        }
        | Grant::Subscribe {
            interface,
            provider,
        } => (interface, provider),
        _ => return grant_line(grant, parties, false, false).text,
    };
    let label = |identity: &str| {
        let (publisher, slug) = identity.split_once('/').expect("provider identity");
        let name = names.get(identity).map(String::as_str).unwrap_or(slug);
        if publisher == "local" {
            return format!("{name} (local)");
        }
        let party = party(publisher, parties);
        let author = if party.you {
            "you"
        } else {
            party.name.as_deref().unwrap_or(&party.fingerprint)
        };
        format!("{name} by {author}")
    };
    let pinned = label(&p.to_string());
    let target = match binds.iter().find(|b| b.provider == *p) {
        Some(bind) => format!("{} (in place of {pinned})", label(&bind.to)),
        None => pinned,
    };
    let text = interface.to_string();
    let interface = interface_word(&text);
    match grant {
        Grant::Call { .. } => format!("Call {interface} of {target}"),
        _ if interface == "events" => format!("Receive the events of {target}"),
        _ => format!("Receive the {interface} events of {target} and answer its requests"),
    }
}

pub(crate) const COMPROMISED: &str = "The publisher's channel is compromised";
pub(crate) fn withdrawn(reason: &str) -> String {
    format!("Withdrawn by the publisher: {reason}")
}
pub(crate) fn update_failed(version: &str, cause: &str) -> String {
    format!("Update to {version} failed: {cause}")
}

pub(crate) fn port_in_use(port: u16) -> String {
    format!(
        "Port {port} is in use, maybe by another watane app. Start this one with --port <n> or WATANE_PORT=<n> to use another port, or --port 0 for any free port."
    )
}
pub(crate) fn bad_reason(cause: &str) -> String {
    if cause == "invalid character count" {
        "Give a reason of 1 to 280 characters.".into()
    } else {
        format!("This reason cannot be used: {cause}.")
    }
}
pub(crate) fn update_declined(version: &str) -> String {
    format!("You declined the update to {version}.")
}

pub(crate) const CHATGPT_PORT_BUSY: &str =
    "Port 1455 is in use; close the program that uses it and sign in again.";
pub(crate) const CHATGPT_NO_CLIENT: &str = "ChatGPT issued no client for watane.";
pub(crate) const CHATGPT_OTHER_CLIENT: &str = "ChatGPT answered for another client.";
pub(crate) const CHATGPT_NO_PLAN_SCOPE: &str = "ChatGPT did not allow watane to use your plan.";
pub(crate) const CHATGPT_SIGNED_OUT: &str =
    "Signed out: OpenAI no longer accepts this sign-in. Sign in again.";
pub(crate) const CHATGPT_CALLBACK_PAGE: &str = "You can return to watane.";
pub(crate) const CHATGPT_CALLBACK_REFUSED_PAGE: &str =
    "Sign-in did not finish. Return to watane to see why.";

pub(crate) fn judge_origin(origin: &str) -> String {
    format!("The key will go only to {origin}.")
}

pub(crate) fn chatgpt_sign_in_refused(error: &str) -> String {
    format!("sign-in refused: {error}")
}

pub(crate) fn chatgpt_id_token_check_error(cause: &str) -> String {
    format!("the ID token did not check: {cause}")
}

pub(crate) fn chatgpt_account_read_error(error: &std::io::Error) -> String {
    format!("Could not read the ChatGPT account: {error}")
}

pub(crate) enum ClaudeBinary<'a> {
    NotProgram(&'a std::path::Path),
    NoAnswer(&'a std::path::Path),
    TooOld { found: &'a str, need: &'a str },
}

impl std::fmt::Display for ClaudeBinary<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotProgram(path) => write!(f, "{} is not a program you can run.", path.display()),
            Self::NoAnswer(path) => write!(f, "{} did not answer --version.", path.display()),
            Self::TooOld { found, need } => {
                write!(
                    f,
                    "Claude Code {found} is too old; watane needs {need} or later."
                )
            }
        }
    }
}

pub(crate) const OWN_INDEX: &str = "Your own channel is always your index.";
pub(crate) fn bad_note(cause: &str) -> String {
    if cause == "invalid character count" {
        "Give a note of at most 280 characters.".into()
    } else {
        format!("This note cannot be used: {cause}.")
    }
}

/// The named reason a saved configuration file has no consent authority (9.4.1). `signer` is the
/// label of the identity the file names, when its body decoded.
pub(crate) fn config_error(error: &watane_dist::ConfigError, signer: Option<&str>) -> String {
    use watane_dist::ConfigError;
    match error {
        ConfigError::Malformed => {
            "This file is malformed: it is not a saved configuration this version can read.".into()
        }
        ConfigError::NotCanonical => {
            "This file is malformed: it is not in the canonical form of a saved configuration."
                .into()
        }
        ConfigError::BadSignature => {
            "This file has a bad signature: it was changed after it was signed, or it is not signed."
                .into()
        }
        ConfigError::ForeignIdentity => format!(
            "This file was signed by another identity{}, not by this home's. Its approvals cannot be reused here. To use them, restore the identity that signed it first (Settings, Back up or restore identity).",
            signer.map(|s| format!(" ({s})")).unwrap_or_default()
        ),
        ConfigError::UnsupportedEntryKind(kind) => format!(
            "This file holds an entry of kind {kind}, such as a local mod, which this version cannot install."
        ),
    }
}
/// A pinned release the file names that could not be fetched, as a disabled difference.
pub(crate) fn pin_cause(difference: &watane_dist::PinDifference) -> (String, String) {
    use watane_dist::PinDifference as P;
    match difference {
        P::Missing { pin, cause } => (pin.release.to_string(), format!("not found: {cause}")),
        P::Withdrawn { pin, reason } => (
            pin.release.to_string(),
            format!("withdrawn by its publisher: {reason}"),
        ),
        P::Unavailable { pin, cause } => (
            pin.release.to_string(),
            format!("could not be read: {cause}"),
        ),
        P::Mismatched { pin, cause } => (
            pin.release.to_string(),
            format!("does not match the file: {cause}"),
        ),
    }
}

/// The participant declined the exact signing action, rather than a dist failure.
pub(crate) fn sign_denied(kind: &str, target: &str) -> String {
    format!(
        "You denied {}; nothing was signed.",
        sign_action(kind, target)
    )
}

fn sign_action(kind: &str, target: &str) -> String {
    let verb = match kind {
        "withdraw" => "withdrawing",
        "profile" => "setting your name to",
        "list" => "listing",
        "include" => "including",
        "unlist" => "unlisting",
        "publish" => "publishing",
        "configuration" => "saving",
        _ => unreachable!("known signing command"),
    };
    format!("{verb} {target}")
}

/// The message of a refused signing request: a denial, or its cause when the
/// person was never able to answer.
pub(crate) fn sign_refusal(
    kind: &str,
    target: &str,
    unanswered: Option<crate::consent::Unanswered>,
) -> String {
    match unanswered {
        Some(cause) => sign_unanswered(kind, target, cause),
        None => sign_denied(kind, target),
    }
}

/// A signing request that ended with no answer from the person: its cause, not a denial.
pub(crate) fn sign_unanswered(
    kind: &str,
    target: &str,
    cause: crate::consent::Unanswered,
) -> String {
    format!(
        "Nothing was signed: {} ({}).",
        cause.cause(),
        sign_action(kind, target)
    )
}

/// What a mod lacks to enter or replace a judge key, in order, joined with ` and ` (19.4);
/// empty when it lacks nothing. The page builds the same list.
pub fn judge_missing(grants: &[GrantState], declared: bool) -> String {
    let granted = |test: fn(&Grant) -> bool| grants.iter().any(|g| g.granted && test(&g.grant));
    let mut missing = Vec::new();
    if !declared && !granted(|g| matches!(g, Grant::ClaudeCode | Grant::ClaudeCodeShell)) {
        missing
            .push("a judge mark (judge = true in its mod.toml) or permission to use Claude Code");
    }
    if !granted(|g| matches!(g, Grant::Http { .. })) {
        missing.push("permission to connect to a judge");
    }
    missing.join(" and ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s405_fix1_ac1_new_home_notice_names_creation_time_and_pinned_releases() {
        assert_eq!(iso_time(1_700_000_000_123), "2023-11-14T22:13:20.123Z");
        assert_eq!(iso_time(951_782_400_000), "2000-02-29T00:00:00.000Z");
        assert_eq!(
            new_home_notice(
                0,
                &["Ratings 0.1.0 by you".into(), "Stats 1.2.0 by AB12".into()]
            ),
            "Started from a saved configuration created 1970-01-01T00:00:00.000Z: Ratings 0.1.0 by you, Stats 1.2.0 by AB12."
        );
    }

    #[test]
    fn ac1_shell_grant_names_the_claude_folders_and_the_preflight() {
        assert_eq!(
            grant_line(&Grant::ClaudeCodeShell, &Parties::new(), true, false).text,
            "Can start Claude Code with your stored Claude login and let it run programs in the workspace folders, inside Claude's sandbox. Shell reads stay in those folders, needed system files and Claude's own folders in ~/.claude. Programs and WebFetch reach only domains you allow, and WebFetch also asks claude.ai whether a domain is safe; those domains may lead to local network addresses. WebSearch runs on Anthropic's servers. Not checked by watane."
        );
    }

    #[test]
    fn judge_origin_explains_the_canonical_destination_and_invalid_input() {
        for text in ["https://Judge.Example:443", "https://Judge.Example:443/"] {
            let parsed = watane_host::judge_origin(text).expect("valid judge origin");
            assert_eq!(
                judge_origin(&parsed),
                "The key will go only to https://judge.example."
            );
        }
        for text in [
            "https://judge.example/a",
            "https://judge.example/?query",
            "https://judge.example/#anchor",
            "https://alice@judge.example",
            "http://judge.example",
            "https://judge.example.",
        ] {
            let refused = watane_host::judge_origin(text).unwrap_err();
            let explanation = refused.to_string();
            let error = crate::CmdError::from(refused);
            assert_eq!(error.code, "bad_request", "{text}");
            assert_eq!(error.message, explanation, "{text}");
        }
    }

    #[test]
    fn channel_read_problem_uses_plain_words() {
        use watane_dist::DistError;

        let url = "https://publisher.example/head";
        let cases = [
            (
                DistError::Network {
                    url: url.into(),
                    cause: "Connection refused (os error 61)".into(),
                },
                "Could not connect to the publisher's site",
            ),
            (
                DistError::NotFound { url: url.into() },
                "The publisher's site did not have the channel",
            ),
            (
                DistError::Http {
                    url: url.into(),
                    status: 404,
                },
                "The publisher's site did not have the channel",
            ),
            (
                DistError::Http {
                    url: url.into(),
                    status: 500,
                },
                "The publisher's site returned an error (HTTP 500)",
            ),
            (
                DistError::HeadMismatch { url: url.into() },
                "Could not read the channel data",
            ),
        ];
        for (error, expected) in cases {
            assert_eq!(channel_read_problem(&error), expected, "{error}");
        }
    }
    #[test]
    // APP-F-77 (part): checks that the consent line keeps the exact grant words beside the short form; not the switch in the details.
    fn s113_bound_call_consent_keeps_exact_words_and_storage_has_no_short_form_app_f_77() {
        let parties = Parties::new();
        let provider = Provider {
            slug: "ratings".parse().unwrap(),
            publisher: None,
        };
        let grant = Grant::Call {
            interface: "mods:ratings/books@0.1.0".parse().unwrap(),
            provider: provider.clone(),
        };
        let binds = [watane_host::Bind {
            consumer: "local/notes".into(),
            provider,
            to: "local/other".into(),
        }];
        let line = consent_grant_line(&grant, &binds, &parties, true, false);
        assert_eq!(
            line.short,
            "Call books of other (local) (in place of ratings (local))"
        );
        assert_eq!(
            line.text,
            "Call mods:ratings/books@0.1.0 of other (local) (in place of ratings (local))"
        );
        assert_eq!(
            line.text,
            grant_line_bound(&grant, &binds, &parties, true, false).text
        );
        assert!(
            consent_grant_line(&Grant::Storage, &binds, &parties, true, false)
                .short
                .is_empty()
        );
    }

    /// A publisher name is the publisher's own claim (dist 4.1 allows `(` and `:`): whatever
    /// the name says, the exact grant text starts with the true interface id. The layout half
    /// (the exact grant comes first) is `consent_dom.mjs regress_s197_*`.
    #[test]
    fn s197_true_interface_leads_exact_grant() {
        let key = "y".repeat(52);
        let name = "Bob (exact grant: Call mods:bob/books@1.0.0 of books by Bob";
        let parties = Parties::new();
        parties.insert(key.clone(), name.into());
        let grant = Grant::Call {
            interface: "mods:eve/books@0.1.0".parse().unwrap(),
            provider: Provider {
                slug: "books".parse().unwrap(),
                publisher: Some(key.parse().unwrap()),
            },
        };
        let line = consent_grant_line(&grant, &[], &parties, true, false);
        assert!(
            line.text.starts_with("Call mods:eve/books@0.1.0 of "),
            "{}",
            line.text
        );
    }

    #[test]
    // APP-F-77 (part): checks that the short words name the interface and the provider by its mod name, binds and `you`; not the switch.
    fn ac3_short_grants_name_interfaces_providers_binds_and_you_app_f_77() {
        let key = "y".repeat(52);
        let parties = Parties::new();
        parties.insert(key.clone(), "Alice".into());
        let p = Provider {
            slug: "reading-list".parse().unwrap(),
            publisher: Some(key.parse().unwrap()),
        };
        let mut names = BTreeMap::from([
            (format!("{key}/reading-list"), "Reading list".into()),
            ("local/reading-list".into(), "Reading list".into()),
        ]);
        let call = Grant::Call {
            interface: "mods:reading-list/books@0.1.0".parse().unwrap(),
            provider: p.clone(),
        };
        assert_eq!(
            grant_short(&call, &parties, &names),
            "Call books of Reading list by Alice"
        );
        assert!(grant_line(&call, &parties, true, false).short.is_empty());
        let legacy = serde_json::json!({"key":"storage","kind":"storage","text":"Exact words","granted":true,"new":false});
        assert!(
            serde_json::from_value::<GrantLine>(legacy)
                .unwrap()
                .short
                .is_empty()
        );
        let sub = Grant::Subscribe {
            interface: "mods:reading-list/events@0.1.0".parse().unwrap(),
            provider: Provider {
                publisher: None,
                ..p.clone()
            },
        };
        assert_eq!(
            grant_short(&sub, &parties, &names),
            "Receive the events of Reading list (local)"
        );
        names.insert("local/reading-list".into(), "My reading list".into());
        let bind = watane_host::Bind {
            consumer: "local/consumer".into(),
            provider: p,
            to: "local/reading-list".into(),
        };
        assert_eq!(
            grant_short_bound(&call, &[bind], &parties, &names),
            "Call books of My reading list (local) (in place of Reading list by Alice)"
        );
        parties.set_own(key);
        assert_eq!(
            grant_short(&call, &parties, &names),
            "Call books of Reading list by you"
        );
        names.clear();
        assert_eq!(
            grant_short(&call, &parties, &names),
            "Call books of reading-list by you"
        );
        for grant in [
            Grant::Storage,
            Grant::Http {
                host: "example.org".parse().unwrap(),
            },
            Grant::Manage,
        ] {
            assert_eq!(
                grant_short(&grant, &parties, &names),
                grant_line(&grant, &parties, true, false).text
            );
        }
    }
    #[test]
    fn ac1_agent_consent_words() {
        let local = Asker {
            local: "desk".into(),
            name: "Desk".into(),
            publisher: None,
        };
        let by = Asker {
            publisher: Some(Party {
                you: false,
                name: Some("Ivy".into()),
                fingerprint: "abcdefghij".into(),
            }),
            ..local.clone()
        };
        let workspace = |profile: Option<&str>| AgentWhat::Workspace {
            folder: "/Users/a/notes".into(),
            profile: profile.map(Into::into),
            provider: "claude (local)".into(),
        };
        assert_eq!(
            agent_consent(&workspace(Some("coder")), &local),
            (
                "Agents in a folder".into(),
                "Let Desk (local) have agents work in /Users/a/notes (coder, through claude (local))?".into()
            )
        );
        assert_eq!(
            agent_consent(&workspace(None), &by).1,
            "Let Desk by Ivy (abcdefghij) have agents work in /Users/a/notes (through claude (local))?"
        );
        assert_eq!(
            agent_consent(&AgentWhat::Account, &local),
            (
                "Your ChatGPT plan".into(),
                "Let Desk (local) use your ChatGPT plan?".into()
            )
        );
        let toolset = |n: usize| AgentWhat::Toolset {
            name: "t".into(),
            functions: (1..=n).map(|i| format!("f{i}")).collect(),
        };
        assert_eq!(
            agent_consent(&toolset(2), &by),
            (
                "Tools for agents".into(),
                "Let Desk by Ivy (abcdefghij)'s agents call: f1, f2?".into()
            )
        );
        assert_eq!(
            agent_consent(&toolset(12), &local).1,
            "Let Desk (local)'s agents call: f1, f2, f3, f4, f5, f6, f7, f8, f9, f10, f11, f12?"
        );
        for n in [13, 40] {
            let names = (1..=n).map(|i| format!("f{i}")).collect::<Vec<_>>();
            let text = agent_consent(&toolset(n), &local).1;
            assert_eq!(
                text,
                format!("Let Desk (local)'s agents call: {}?", names.join(", "))
            );
            assert!(!text.contains("more"));
        }
    }
    #[test]
    fn s172_profile_consent_words_are_plain_and_complete() {
        let kernel = Asker {
            local: "agent".into(),
            name: "Agents".into(),
            publisher: None,
        };
        assert_eq!(
            agent_consent(
                &AgentWhat::ProfileManager {
                    code: "ABC234".into()
                },
                &kernel
            )
            .1,
            "Open Agents (local)'s profile manager with the code ABC234? Grant it only if your manager window shows ABC234. It shows your agent profiles and which mods may use them. Each change asks you here."
        );
        assert_eq!(
            agent_consent(
                &AgentWhat::ProfileAccess {
                    client: "Notes (local)".into(),
                    profile: "writer".into(),
                    reach: "Read notes and write drafts".into()
                },
                &kernel
            )
            .1,
            "Let Notes (local) start agents with Agents (local)'s profile \"writer\"? It can: Read notes and write drafts"
        );
        assert_eq!(
            agent_consent(
                &AgentWhat::ProfileChange {
                    profile: "writer".into(),
                    text: Some("Read notes. Changed: model".into())
                },
                &kernel
            )
            .1,
            "Save Agents (local)'s profile \"writer\"? It can: Read notes. Changed: model"
        );
        assert_eq!(
            agent_consent(
                &AgentWhat::ProfileChange {
                    profile: "writer".into(),
                    text: None
                },
                &kernel
            )
            .1,
            "Delete Agents (local)'s profile \"writer\"?"
        );
    }
    #[test]
    fn s580_skill_consent_words_name_the_skill() {
        let kernel = Asker {
            local: "agent".into(),
            name: "Agents".into(),
            publisher: None,
        };
        assert_eq!(
            agent_consent(
                &AgentWhat::SkillChange {
                    name: "research".into(),
                    summary: Some("Untrusted summary".into()),
                },
                &kernel,
            ),
            (
                "Save an agent skill".into(),
                "Save Agents (local)'s skill \"research\"?".into()
            )
        );
        assert_eq!(
            agent_consent(
                &AgentWhat::SkillChange {
                    name: "research".into(),
                    summary: None,
                },
                &kernel,
            ),
            (
                "Delete an agent skill".into(),
                "Delete Agents (local)'s skill \"research\"?".into()
            )
        );
    }
    #[test]
    fn ac4_consent_lines_use_the_mods_own_name_and_key() {
        use watane_host::Consent;
        let parties = Parties::new();
        let key = "a".repeat(52);
        parties.insert(key.clone(), "Ivy".into());
        let workspace = Consent::Workspace {
            via: "local/claude".into(),
            folder: "/w/notes".into(),
        };
        let line = consent_line(&workspace, "Desk", &parties);
        assert_eq!(line.key, "workspace:local/claude:/w/notes");
        assert_eq!(line.kind, "workspace");
        assert_eq!(
            line.text,
            "Let Desk have agents work in /w/notes (through claude (local))?"
        );
        let published = Consent::Workspace {
            via: format!("{key}/claude"),
            folder: "/w".into(),
        };
        assert_eq!(
            consent_line(&published, "Desk", &parties).text,
            "Let Desk have agents work in /w (through claude by Ivy (aaaaaaaaaa))?"
        );
        let account = Consent::Account {
            via: "local/chat".into(),
            account: "openai".into(),
        };
        let line = consent_line(&account, "Desk", &parties);
        assert_eq!(
            (line.key.as_str(), line.kind.as_str(), line.text.as_str()),
            (
                "account:local/chat:openai",
                "account",
                "Let Desk use your ChatGPT plan?"
            )
        );
        let toolset = Consent::Toolset {
            toolset: "t".into(),
            functions: vec!["a_b_c".into(), "a_b_d".into()],
        };
        let line = consent_line(&toolset, "Desk", &parties);
        assert_eq!(
            (line.key.as_str(), line.kind.as_str(), line.text.as_str()),
            (
                "toolset:t",
                "toolset",
                "Let Desk's agents call: a_b_c, a_b_d?"
            )
        );
    }
    #[test]
    // APP-F-70 (part): checks the words of the manage grant; not how the details view shows them.
    // APP-F-71 (part): checks the asker labels `Desk (local)`, `Desk by Ivy (…)` and `Desk by you`; not the consent view.
    fn ac1_manager_words_and_asker_labels_app_f_70_app_f_71() {
        let line = grant_line(&Grant::Manage, &Parties::new(), true, true);
        assert_eq!(line.key, "manage");
        assert_eq!(line.kind, GrantKind::Manage);
        assert_eq!(
            line.text,
            "Manage your mods: see every mod and its grants, turn mods off, withdraw grants, and ask you to add, turn on or remove mods"
        );
        let mut asker = crate::consent::Asker {
            local: "desk".into(),
            name: "Desk".into(),
            publisher: None,
        };
        assert_eq!(asker_label(&asker), "Desk (local)");
        asker.publisher = Some(Party {
            you: false,
            name: Some("Ivy".into()),
            fingerprint: "abcdefghij".into(),
        });
        assert_eq!(asker_label(&asker), "Desk by Ivy (abcdefghij)");
        asker.publisher.as_mut().unwrap().you = true;
        assert_eq!(asker_label(&asker), "Desk by you");
        asker.publisher.as_mut().unwrap().you = false;
        asker.publisher.as_mut().unwrap().name = None;
        assert_eq!(asker_label(&asker), "Desk by abcdefghij");
    }
    #[test]
    fn ac3_wrong_channel_names_both_parties() {
        let named = "a".repeat(52);
        let unnamed = "b".repeat(52);
        let parties = Parties::new();
        parties.insert(named.clone(), "Alice".into());
        assert_eq!(
            wrong_channel("https://site/head", &named, &unnamed, &parties),
            "https://site/head serves bbbbbbbbbb, not Alice (aaaaaaaaaa)"
        );
        parties.set_own(unnamed.clone());
        assert_eq!(
            wrong_channel("https://site/head", &unnamed, &named, &parties),
            "https://site/head serves Alice (aaaaaaaaaa), not you"
        );
    }
    #[test]
    fn ac4_mod_refresh_notice_names_channel_or_fingerprint() {
        let key = "a".repeat(52);
        let parties = Parties::new();
        assert_eq!(
            channel_read(&key, "offline", &parties),
            "Could not read aaaaaaaaaa: offline"
        );
        parties.insert(key.clone(), "Alice".into());
        assert_eq!(
            channel_read(&key, "offline", &parties),
            "Could not read Alice: offline"
        );
    }
    #[test]
    fn ac1_party_cache_names_an_unfollowed_channel_view() {
        struct Approve;
        impl watane_dist::Confirm for Approve {
            fn confirm(&self, _: &watane_dist::SignRequest) -> watane_dist::Decision {
                watane_dist::Decision::Approve
            }
        }
        let home = tempfile::tempdir().unwrap();
        let dist = watane_dist::Dist::open(
            home.path(),
            std::sync::Arc::new(Approve),
            Default::default(),
        )
        .unwrap();
        dist.set_name("Frank").unwrap();
        let view = dist.channel(&dist.identity().unwrap()).unwrap();
        assert!(!view.followed);
        let parties = Parties::new();
        parties.remember(&[view]);
        let label = party_label(&party(&dist.identity().unwrap().to_string(), &parties));
        assert_eq!(label, format!("Frank ({})", dist.fingerprint().unwrap()));
    }
    #[test]
    fn ac5_index_errors_are_plain_and_name_the_index() {
        assert_eq!(
            index_read("Ivy", "request timed out"),
            "Could not read Ivy: request timed out"
        );
        assert_eq!(
            index_read("abcd", "offline"),
            "Could not read abcd: offline"
        );
        assert_eq!(already_listed(false), "already listed");
        assert_eq!(
            already_listed(true),
            "This channel is already in the index."
        );
    }
    #[test]
    fn ac2_own_party_provider_and_bind_say_you() {
        let key = "y".repeat(52);
        let parties = Parties::new();
        parties.set_own(key.clone());
        parties.insert(key.clone(), "Carol".into());
        assert!(party(&key, &parties).you);
        let p = Provider {
            slug: "ratings".parse().unwrap(),
            publisher: Some(key.parse().unwrap()),
        };
        assert_eq!(provider(&p, &parties), "ratings by you");
        let bind = watane_host::Bind {
            consumer: "local/stats".into(),
            provider: p,
            to: format!("{key}/ratings"),
        };
        assert_eq!(
            bind_line(&bind, &parties),
            "ratings by you in place of ratings by you (your pick)"
        );
    }
    #[test]
    fn ac3_bound_grants_and_bind_lines_name_both_parties() {
        let carol = "47pjoycnsrfmxikm95jh13y88e8qnhzu5kungjpxyepgt7a8krpy";
        let frank = "59dc6y8s5c95d6jiotx5czp8b7sb5o7e4cquc54i8yo81xdubf6y";
        let p = Provider {
            slug: "ratings".parse().unwrap(),
            publisher: Some(carol.parse().unwrap()),
        };
        let bind = watane_host::Bind {
            consumer: "local/stats".into(),
            provider: p.clone(),
            to: format!("{frank}/ratings"),
        };
        let parties = Parties::new();
        for known in [false, true] {
            if known {
                parties.insert(carol.into(), "Carol".into());
                parties.insert(frank.into(), "Frank".into());
            }
            let from = if known {
                "Carol (47pjoycnsr)"
            } else {
                "47pjoycnsr"
            };
            let to = if known {
                "Frank (59dc6y8s5c)"
            } else {
                "59dc6y8s5c"
            };
            let target = format!("ratings by {to} (in place of ratings by {from})");
            assert_eq!(
                provider_bound(&p, std::slice::from_ref(&bind), &parties),
                target
            );
            assert_eq!(
                bind_line(&bind, &parties),
                format!("ratings by {to} in place of ratings by {from} (your pick)")
            );
            let interface: watane_host::watane_pkg::InterfaceName =
                "mods:ratings/scores@1.0.0".parse().unwrap();
            for (grant, expected) in [
                (
                    Grant::Call {
                        interface: interface.clone(),
                        provider: p.clone(),
                    },
                    format!("Call {interface} of {target}"),
                ),
                (
                    Grant::Subscribe {
                        interface: interface.clone(),
                        provider: p.clone(),
                    },
                    format!("Receive the {interface} events of {target} and answer its requests"),
                ),
                (Grant::Storage, "Keep its own data on this device".into()),
                (
                    Grant::Http {
                        host: "example.org".parse().unwrap(),
                    },
                    "Send data to example.org and receive from it; requests can carry your data there".into(),
                ),
            ] {
                assert_eq!(
                    grant_line_bound(&grant, std::slice::from_ref(&bind), &parties, false, true)
                        .text,
                    expected
                );
                let plain = grant_line(&grant, &parties, false, true);
                assert_eq!(grant_line_bound(&grant, &[], &parties, false, true), plain);
                let bound =
                    grant_line_bound(&grant, std::slice::from_ref(&bind), &parties, false, true);
                assert_eq!(
                    (bound.key, bound.kind, bound.granted, bound.new),
                    (plain.key, plain.kind, plain.granted, plain.new)
                );
            }
        }
    }
    #[test]
    // APP-F-19 (part): checks the words of each grant kind; not the order, the heading or the other fields.
    // APP-F-22 (part): checks the words of each grant kind; not the name, version, publisher, page origin or package id.
    fn ac1_grant_words_match_section_four_app_f_19_app_f_22() {
        let interface: watane_host::watane_pkg::InterfaceName =
            "mods:reading-list/books@0.1.0".parse().unwrap();
        let provider = Provider {
            slug: "reading-list".parse().unwrap(),
            publisher: None,
        };
        let rows = [
            (
                Grant::Storage,
                "storage",
                "storage",
                "Keep its own data on this device",
            ),
            (
                Grant::Http {
                    host: "example.org".parse().unwrap(),
                },
                "http example.org",
                "http",
                "Send data to example.org and receive from it; requests can carry your data there",
            ),
            (
                Grant::HttpAny,
                "http-any",
                "http_any",
                "Send data to any HTTPS host this mod chooses and receive its response. This broad access can expose your data to any site. Prefer a gateway mod that sends only to the hosts you need.",
            ),
            (
                Grant::FollowedKeys,
                "followed-keys",
                "followed-keys",
                "Read the public keys and web locations of the channels you follow, including the publisher of each mod you installed. This tells it whom you follow and whose mods you use.",
            ),
            (
                Grant::FollowedRead,
                "followed-read",
                "followed-read",
                "Read public files from web locations you explicitly followed, except compromised channels. Local and private network addresses are blocked. The file names this mod requests can carry your data to those locations. Its requests tell the mod and those hosts whom you follow; the mod may share what it reads.",
            ),
            (
                Grant::IdentitySign,
                "identity-sign",
                "identity-sign",
                "Ask you to sign bytes this mod chooses with your identity. Each signature needs a separate yes. Anyone given a signature can show that you signed those bytes, even after you remove this grant. This mod can also read your public key.",
            ),
            (
                Grant::Call {
                    interface: interface.clone(),
                    provider: provider.clone(),
                },
                "call mods:reading-list/books@0.1.0 from local/reading-list",
                "call",
                "Call mods:reading-list/books@0.1.0 of reading-list (local)",
            ),
            (
                Grant::Subscribe {
                    interface,
                    provider,
                },
                "subscribe mods:reading-list/books@0.1.0 from local/reading-list",
                "subscribe",
                "Receive the mods:reading-list/books@0.1.0 events of reading-list (local) and answer its requests",
            ),
        ];
        for (grant, key, kind, text) in rows {
            let line = grant_line(&grant, &Parties::new(), false, true);
            assert_eq!(line.key, key);
            assert_eq!(serde_json::to_value(line.kind).unwrap(), kind);
            assert_eq!(line.text, text);
            assert!(!line.granted);
            assert!(line.new);
        }
    }
    #[test]
    fn ac1_party_uses_the_first_ten_key_characters_before_stage_c() {
        let key = "y".repeat(52);
        let parties = Parties::new();
        assert_eq!(
            party(&key, &parties),
            Party {
                you: false,
                name: None,
                fingerprint: "yyyyyyyyyy".into()
            }
        );
        parties.insert(key.clone(), "Alice".into());
        let provider_key = Provider {
            slug: "reading-list".parse().unwrap(),
            publisher: Some(key.parse().unwrap()),
        };
        assert_eq!(
            provider(&provider_key, &parties),
            "reading-list by Alice (yyyyyyyyyy)"
        );
    }
}
