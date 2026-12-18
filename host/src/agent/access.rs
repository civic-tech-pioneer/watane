//! Ephemeral profile questions and manager leases (TECHNICAL 19.7).

use super::ModRef;
use crate::runtime::call::{Invocation, Who};
use crate::{CallCode, CallError, Caller, Consent, ConsentAnswer, ConsentRequest, Host};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{mpsc, watch};
use wasmtime::component::Val;

#[derive(Clone, Debug)]
pub(crate) enum Question {
    Manage,
    Allow {
        client: String,
        profile: String,
        reach: String,
        install: u64,
    },
    Store {
        profile: String,
        text: String,
    },
    Remove {
        profile: String,
    },
    SkillStore {
        name: String,
        summary: String,
    },
    SkillRemove {
        name: String,
    },
}
#[derive(Clone, Debug)]
pub(crate) struct Open {
    pub owner: String,
    pub connection: String,
    pub code: Option<String>,
    pub granted: bool,
}
#[derive(Debug)]
pub(crate) struct Direct {
    send: Mutex<Option<mpsc::Sender<Vec<u8>>>>,
    receive: Mutex<Option<mpsc::Receiver<Vec<u8>>>>,
    stop: watch::Sender<bool>,
}
impl Direct {
    fn new() -> Arc<Self> {
        let (send, receive) = mpsc::channel(1);
        let (stop, _) = watch::channel(false);
        Arc::new(Self {
            send: Mutex::new(Some(send)),
            receive: Mutex::new(Some(receive)),
            stop,
        })
    }
    fn emit(&self, bytes: Vec<u8>) -> bool {
        let Some(send) = self.send.lock().expect("direct access send lock").clone() else {
            return false;
        };
        loop {
            match send.try_send(bytes.clone()) {
                Ok(()) => return true,
                Err(mpsc::error::TrySendError::Closed(_)) => return false,
                Err(mpsc::error::TrySendError::Full(_)) => {
                    if *self.stop.borrow() {
                        return false;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
            }
        }
    }
    fn close(&self) {
        self.send.lock().expect("direct access send lock").take();
    }
    fn stop(&self) {
        self.stop.send_replace(true);
        self.close();
    }
}
fn bad() -> CallError {
    CallError::new(CallCode::Trap, "agent-access.ask: bad question")
}
fn string(v: &Val) -> Result<String, CallError> {
    if let Val::String(s) = v {
        Ok(s.clone())
    } else {
        Err(bad())
    }
}
fn profile(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}
fn skill_name(s: &str) -> bool {
    (1..=64).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
fn text(s: &str) -> bool {
    s.len() <= 4096
}
pub(crate) fn ask(inv: &Invocation, who: &Who, args: &[Val]) -> Result<Value, CallError> {
    let Some(connection) = inv.chain.connection.clone() else {
        return Ok(json!({"err":"not-page"}));
    };
    if inv.depth != 0 || !matches!(who, Who::Caller(Caller::Page)) {
        return Ok(json!({"err":"not-page"}));
    }
    let Some(Val::Variant(kind, payload)) = args.first() else {
        return Err(bad());
    };
    let question = match (kind.as_str(), payload.as_deref()) {
        ("manage", None) => Question::Manage,
        ("allow", Some(Val::Tuple(fields))) if fields.len() == 3 => {
            let client = string(&fields[0])?;
            let name = string(&fields[1])?;
            let reach = string(&fields[2])?;
            if !profile(&name) || !text(&reach) {
                return Ok(json!({"err":"too-large"}));
            }
            let install = if client == "page" {
                0
            } else {
                let Some(m) = inv.chain.snapshot.mods.iter().find(|m| {
                    m.identity == client
                        && m.identity != inv.identity
                        && m.enabled
                        && m.error.is_none()
                }) else {
                    return Ok(json!({"err":"no-mod"}));
                };
                inv.chain.snapshot.install_of(&m.local).unwrap_or(0)
            };
            Question::Allow {
                client,
                profile: name,
                reach,
                install,
            }
        }
        ("store", Some(Val::Tuple(fields))) if fields.len() == 2 => {
            let name = string(&fields[0])?;
            let body = string(&fields[1])?;
            if !profile(&name) || !text(&body) {
                return Ok(json!({"err":"too-large"}));
            }
            Question::Store {
                profile: name,
                text: body,
            }
        }
        ("remove", Some(v)) => {
            let name = string(v)?;
            if !profile(&name) {
                return Ok(json!({"err":"too-large"}));
            }
            Question::Remove { profile: name }
        }
        ("skill-store", Some(Val::Tuple(fields))) if fields.len() == 2 => {
            let name = string(&fields[0])?;
            let summary = string(&fields[1])?;
            if !skill_name(&name) || !text(&summary) {
                return Ok(json!({"err":"too-large"}));
            }
            Question::SkillStore { name, summary }
        }
        ("skill-remove", Some(v)) => {
            let name = string(v)?;
            if !skill_name(&name) {
                return Ok(json!({"err":"too-large"}));
            }
            Question::SkillRemove { name }
        }
        _ => return Err(bad()),
    };
    let host = inv.chain.host()?;
    let open = host
        .access
        .lock()
        .expect("access lock")
        .values()
        .filter(|value| value.owner == inv.identity)
        .count();
    if open >= 4 {
        return Ok(json!({"err":"too-many"}));
    }
    let id = super::streams::random_id();
    let owner = ModRef {
        local: inv.local.clone(),
        identity: inv.identity.clone(),
    };
    let owner_gen = inv.chain.snapshot.install_of(&inv.local);
    let valid = {
        let catalog = host.catalog.lock().expect("catalog lock");
        super::live_mod(&catalog, Some(&owner.local), &owner.identity, owner_gen)
            && host.page_connection_live(&connection, &owner.local)
    };
    host.access_start_v2(id.clone(), owner, owner_gen, connection, question, valid);
    inv.chain
        .immediate(crate::runtime::call::Immediate::Access { id: id.clone() });
    Ok(json!({"ok": id}))
}
impl Question {
    fn denied_item(&self) -> Vec<u8> {
        match self {
            Self::SkillStore { .. } | Self::SkillRemove { .. } => {
                json!({"type":"consent-refused","what":self.refusal()})
                    .to_string()
                    .into_bytes()
            }
            _ => br#"{"type":"consent-refused"}"#.to_vec(),
        }
    }
    fn consent(&self, code: Option<&str>) -> Consent {
        match self {
            Self::Manage => Consent::ProfileManager {
                code: code.unwrap_or_default().into(),
            },
            Self::Allow {
                client,
                profile,
                reach,
                ..
            } => Consent::ProfileAccess {
                client: client.clone(),
                profile: profile.clone(),
                reach: reach.clone(),
            },
            Self::Store { profile, text } => Consent::ProfileChange {
                profile: profile.clone(),
                text: Some(text.clone()),
            },
            Self::Remove { profile } => Consent::ProfileChange {
                profile: profile.clone(),
                text: None,
            },
            Self::SkillStore { name, summary } => Consent::SkillChange {
                name: name.clone(),
                summary: Some(summary.clone()),
            },
            Self::SkillRemove { name } => Consent::SkillChange {
                name: name.clone(),
                summary: None,
            },
        }
    }
    fn kind(&self) -> &'static str {
        match self {
            Self::Manage => "profile-manager",
            Self::Allow { .. } => "profile-access",
            Self::Store { .. } | Self::Remove { .. } => "profile-change",
            Self::SkillStore { .. } => "skill-store",
            Self::SkillRemove { .. } => "skill-remove",
        }
    }
    fn refusal(&self) -> String {
        match self {
            Self::Manage => "manage".into(),
            Self::Allow {
                client, profile, ..
            } => format!("profile:{client}:{profile}"),
            Self::Store { profile, .. } => format!("store:{profile}"),
            Self::Remove { profile } => format!("remove:{profile}"),
            Self::SkillStore { name, .. } => format!("skill-store:{name}"),
            Self::SkillRemove { name } => format!("skill-remove:{name}"),
        }
    }
}
impl Host {
    pub(crate) fn page_connection_live(&self, id: &str, local: &crate::LocalName) -> bool {
        self.page_connections
            .lock()
            .expect("page connections lock")
            .get(id)
            .is_some_and(|connection| &connection.local == local)
            || self.hub.conn_live(id, local)
    }
    pub(crate) async fn push_page_message(&self, id: &str, message: String) -> bool {
        let sender = self
            .page_connections
            .lock()
            .expect("page connections lock")
            .get(id)
            .map(|connection| connection.sender.clone());
        if let Some(sender) = sender {
            sender.send(message).await.is_ok()
        } else {
            self.hub.push_async_message(id, message)
        }
    }
    fn access_start_v2(
        &self,
        id: String,
        owner: ModRef,
        _owner_gen: Option<u64>,
        connection: String,
        question: Question,
        valid: bool,
    ) {
        let direct = Direct::new();
        self.v2_access
            .lock()
            .expect("direct access lock")
            .insert(id.clone(), Arc::clone(&direct));
        if !valid || !self.client_current(&question) {
            direct.emit(question.denied_item());
            direct.close();
            return;
        }
        if self
            .access
            .lock()
            .expect("access lock")
            .values()
            .filter(|v| v.owner == owner.identity)
            .count()
            >= 4
        {
            direct.emit(question.denied_item());
            direct.close();
            return;
        }
        let code = matches!(question, Question::Manage).then(|| pairing_code(&connection));
        self.access.lock().expect("access lock").insert(
            id.clone(),
            Open {
                owner: owner.identity.clone(),
                connection: connection.clone(),
                code: code.clone(),
                granted: false,
            },
        );
        let request = ConsentRequest {
            origin: owner.local.clone(),
            via: owner.local.clone(),
            consent: question.consent(code.as_deref()),
            profile: None,
            functions: vec![],
        };
        let Some(host) = self.weak.upgrade() else {
            direct.stop();
            return;
        };
        let _ = direct.emit(
            format!(
                "{{\"type\":\"consent-pending\",\"what\":{}}}",
                serde_json::to_string(&question.refusal()).unwrap_or_default()
            )
            .into_bytes(),
        );
        std::thread::spawn(move || {
            let fake = host
                .fake_access
                .lock()
                .expect("access lock")
                .get(question.kind())
                .copied();
            let answer = fake
                .map(|answer| {
                    if answer == ConsentAnswer::Granted {
                        super::consent::Asked::Granted
                    } else {
                        super::consent::Asked::Refused
                    }
                })
                .unwrap_or_else(|| {
                    super::consent::ask_direct(
                        &host.home.mode,
                        || {
                            *direct.stop.borrow()
                                || !host.client_current(&question)
                                || !host.page_connection_live(&connection, &owner.local)
                        },
                        request,
                    )
                });
            if *direct.stop.borrow()
                || !host.client_current(&question)
                || !host.page_connection_live(&connection, &owner.local)
            {
                direct.emit(question.denied_item());
                direct.close();
                return;
            }
            if matches!(answer, super::consent::Asked::Granted) {
                if matches!(question, Question::Manage)
                    && let Some(open) = host.access.lock().expect("access lock").get_mut(&id)
                {
                    open.granted = true;
                }
                direct.emit(br#"{"type":"granted"}"#.to_vec());
                if matches!(question, Question::Manage) {
                    let deadline = std::time::Instant::now() + Duration::from_secs(30 * 60);
                    while !*direct.stop.borrow()
                        && host.page_connection_live(&connection, &owner.local)
                        && host.client_current(&question)
                        && std::time::Instant::now() < deadline
                    {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                }
            } else {
                direct.emit(question.denied_item());
            }
            direct.close();
        });
    }

    pub(crate) fn take_access_v2(&self, id: &str) -> Option<mpsc::Receiver<Vec<u8>>> {
        self.v2_access
            .lock()
            .expect("direct access lock")
            .get(id)?
            .receive
            .lock()
            .expect("direct access receive lock")
            .take()
    }

    pub(crate) fn finish_access_v2(&self, id: &str) -> bool {
        let direct = self
            .v2_access
            .lock()
            .expect("direct access lock")
            .remove(id);
        if let Some(direct) = direct {
            direct.stop();
            self.access.lock().expect("access lock").remove(id);
            true
        } else {
            false
        }
    }
    fn client_current(&self, question: &Question) -> bool {
        let Question::Allow {
            client, install, ..
        } = question
        else {
            return true;
        };
        if client == "page" {
            return true;
        }
        let catalog = self.catalog.lock().expect("catalog lock");
        catalog.mods.iter().any(|m| {
            m.identity == *client
                && m.enabled
                && m.error.is_none()
                && catalog.install_of(&m.local) == Some(*install)
        })
    }
    pub fn end_profile_manager(&self, connection: &str) {
        let ids: Vec<_> = self
            .access
            .lock()
            .expect("access lock")
            .iter()
            .filter(|(_, v)| v.connection == connection && v.granted)
            .map(|(id, _)| id.clone())
            .collect();
        for id in ids {
            self.finish_access_v2(&id);
        }
    }
    pub(crate) fn close_access_connection(&self, connection: &str) {
        let ids: Vec<_> = self
            .access
            .lock()
            .expect("access lock")
            .iter()
            .filter(|(_, v)| v.connection == connection)
            .map(|(id, _)| id.clone())
            .collect();
        for id in ids {
            self.finish_access_v2(&id);
        }
    }
    pub fn profile_manager_leases(&self) -> Vec<(String, String)> {
        self.access
            .lock()
            .expect("access lock")
            .values()
            .filter_map(|v| {
                if v.granted {
                    v.code
                        .as_ref()
                        .map(|code| (v.connection.clone(), code.clone()))
                } else {
                    None
                }
            })
            .collect()
    }
    pub fn set_fake_agent_access(&self, kind: &'static str, answer: ConsentAnswer) {
        if matches!(self.home.mode, crate::Mode::Preview)
            && matches!(
                kind,
                "profile-manager"
                    | "profile-access"
                    | "profile-change"
                    | "skill-store"
                    | "skill-remove"
            )
        {
            self.fake_access
                .lock()
                .expect("access lock")
                .insert(kind, answer);
        }
    }
}
fn pairing_code(connection: &str) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(connection.as_bytes());
    const B32: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    (0..6)
        .map(|i| {
            let bit = i * 5;
            let value = ((u16::from(digest[bit / 8]) << 8) | u16::from(digest[bit / 8 + 1]))
                >> (11 - bit % 8);
            B32[usize::from(value & 31)] as char
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    // S574 F1.4: `client_current` is the check that a profile-access ask still names the same
    // live install of its client mod. The 0.2.0 ask runs it at the start and after the answer.
    #[tokio::test]
    async fn s574_profile_access_client_must_be_the_same_live_install() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), crate::Mode::Preview, crate::Limits::default()).unwrap();
        let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        host.install_folders(&[fixtures.join("async-provider")], 0)
            .unwrap();
        let local = crate::LocalName::parse("async-provider").unwrap();
        let install = host.catalog.lock().unwrap().install_of(&local).unwrap();
        let allow = |client: &str, install: u64| Question::Allow {
            client: client.into(),
            profile: "p".into(),
            reach: "r".into(),
            install,
        };
        assert!(host.client_current(&allow("local/async-provider", install)));
        assert!(!host.client_current(&allow("local/async-provider", install + 1)));
        assert!(!host.client_current(&allow("local/missing", install)));
        assert!(host.client_current(&allow("page", 0)));
        host.disable(&local).unwrap();
        assert!(!host.client_current(&allow("local/async-provider", install)));
        assert!(host.client_current(&Question::Manage));
    }
    /// A consent the test answers when it chooses: the ask stays pending until then.
    struct HeldConsent(std::sync::Mutex<Option<tokio::sync::oneshot::Receiver<ConsentAnswer>>>);
    impl crate::Confirm for HeldConsent {
        fn install(
            &self,
            request: crate::InstallRequest,
        ) -> std::pin::Pin<Box<dyn std::future::Future<Output = crate::Answer> + Send>> {
            let digest = request.digest;
            Box::pin(async move {
                crate::Answer::Approve {
                    digest,
                    withhold: vec![],
                }
            })
        }
        fn consent(
            &self,
            _: ConsentRequest,
        ) -> std::pin::Pin<Box<dyn std::future::Future<Output = ConsentAnswer> + Send>> {
            let held = self.0.lock().unwrap().take();
            Box::pin(async move {
                match held {
                    Some(answer) => answer.await.unwrap_or(ConsentAnswer::Refused),
                    None => ConsentAnswer::Refused,
                }
            })
        }
    }
    // S574 r1 C1: through the 0.2.0 ask, a client updated while its profile-access consent
    // is pending is refused, even when the person then grants.
    #[tokio::test(flavor = "multi_thread")]
    async fn s574_profile_access_ask_refuses_a_client_updated_while_pending() {
        let home = tempfile::tempdir().unwrap();
        let (grant, held) = tokio::sync::oneshot::channel();
        let mode = crate::Mode::Home {
            app: Some(Arc::new(HeldConsent(std::sync::Mutex::new(Some(held))))),
        };
        let host = Host::open(home.path(), mode, crate::Limits::default()).unwrap();
        let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mods");
        let install_it = |name: &str| {
            let plan = host
                .plan(vec![crate::Source::Folder(fixtures.join(name))])
                .unwrap();
            host.install(plan, crate::Requester::App)
        };
        install_it("async-provider-sync").await.unwrap();
        let local = crate::LocalName::parse("async-provider").unwrap();
        let install = host.catalog.lock().unwrap().install_of(&local).unwrap();
        let owner_local = crate::LocalName::parse("owner").unwrap();
        let conn = host.hub.open_conn(&owner_local);
        let owner = ModRef {
            local: owner_local,
            identity: "local/owner".into(),
        };
        let question = Question::Allow {
            client: "local/async-provider".into(),
            profile: "p".into(),
            reach: "r".into(),
            install,
        };
        host.access_start_v2("a".into(), owner, None, conn.id().into(), question, true);
        let mut events = host.take_access_v2("a").unwrap();
        let mut next = || {
            let deadline = std::time::Instant::now() + Duration::from_secs(10);
            loop {
                if let Ok(bytes) = events.try_recv() {
                    return String::from_utf8(bytes).unwrap();
                }
                assert!(std::time::Instant::now() < deadline, "no event");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        assert!(next().contains("consent-pending"));
        // An update of the client (0.1.0 to 0.1.1, same local name) while the ask is pending.
        install_it("async-provider-sync-next").await.unwrap();
        assert_ne!(
            host.catalog.lock().unwrap().install_of(&local),
            Some(install),
            "the update gives the client a new install"
        );
        // The person grants; the ask may already have stopped waiting, which drops the answer.
        let _ = grant.send(ConsentAnswer::Granted);
        assert_eq!(next(), r#"{"type":"consent-refused"}"#);
    }
    #[test]
    fn pairing_code_uses_sha256_base32_prefix() {
        assert_eq!(pairing_code("0123456789abcdef0123456789abcdef"), "H2Y32Q");
    }
    #[test]
    fn profile_questions_cannot_enter_installed_json() {
        serde_json::to_string(&Consent::ProfileManager {
            code: "H2Y32Q".into(),
        })
        .unwrap_err();
        serde_json::from_str::<Consent>(r#"{"kind":"profilemanager","code":"H2Y32Q"}"#)
            .unwrap_err();
        serde_json::to_string(&Consent::ProfileAccess {
            client: "page".into(),
            profile: "p".into(),
            reach: "x".into(),
        })
        .unwrap_err();
    }

    #[test]
    // HOST-F-86 (part): distinct skill refusal keys, ephemeral consents and byte bound; the page gate is covered by the existing agent-access integration tests.
    fn s580_skill_questions_have_distinct_refusal_keys_and_are_ephemeral() {
        let store = Question::SkillStore {
            name: "research".into(),
            summary: "Untrusted summary".into(),
        };
        let remove = Question::SkillRemove {
            name: "research".into(),
        };
        assert_eq!(store.kind(), "skill-store");
        assert_eq!(remove.kind(), "skill-remove");
        assert_eq!(store.refusal(), "skill-store:research");
        assert_eq!(remove.refusal(), "skill-remove:research");
        assert_eq!(
            store.consent(None),
            Consent::SkillChange {
                name: "research".into(),
                summary: Some("Untrusted summary".into())
            }
        );
        assert_eq!(
            remove.consent(None),
            Consent::SkillChange {
                name: "research".into(),
                summary: None
            }
        );
        assert_ne!(
            store.refusal(),
            Question::Store {
                profile: "research".into(),
                text: "x".into()
            }
            .refusal()
        );
        for summary in [Some("Untrusted summary".to_string()), None] {
            let consent = Consent::SkillChange {
                name: "research".into(),
                summary,
            };
            serde_json::to_string(&consent).unwrap_err();
        }
        assert!(profile("research"));
        assert!(!profile("not/a/skill"));
        assert!(skill_name("research-2"));
        assert!(!skill_name("Research"));
        assert!(!skill_name("not/a/skill"));
        assert!(text(&"é".repeat(2048)));
        assert!(!text(&"é".repeat(2049)));
    }

    #[test]
    // HOST-F-86 (part): both skill preview answers use the existing direct stream.
    fn s580_preview_fakes_answer_both_skill_questions() {
        let home = tempfile::tempdir().unwrap();
        let host = Host::open(home.path(), crate::Mode::Preview, crate::Limits::default()).unwrap();
        host.set_fake_agent_access("skill-store", ConsentAnswer::Granted);
        host.set_fake_agent_access("skill-remove", ConsentAnswer::Refused);
        let owner_local = crate::LocalName::parse("owner").unwrap();
        let conn = host.hub.open_conn(&owner_local);
        let owner = ModRef {
            local: owner_local,
            identity: "local/owner".into(),
        };
        for (id, question, key, answer) in [
            (
                "store",
                Question::SkillStore {
                    name: "research".into(),
                    summary: "x".into(),
                },
                "skill-store:research",
                r#"{"type":"granted"}"#,
            ),
            (
                "remove",
                Question::SkillRemove {
                    name: "research".into(),
                },
                "skill-remove:research",
                r#"{"type":"consent-refused","what":"skill-remove:research"}"#,
            ),
        ] {
            host.access_start_v2(
                id.into(),
                owner.clone(),
                None,
                conn.id().into(),
                question,
                true,
            );
            let mut events = host.take_access_v2(id).unwrap();
            let pending = events.blocking_recv().unwrap();
            let pending: Value = serde_json::from_slice(&pending).unwrap();
            assert_eq!(pending, json!({"type":"consent-pending","what":key}));
            assert_eq!(
                String::from_utf8(events.blocking_recv().unwrap()).unwrap(),
                answer
            );
            host.finish_access_v2(id);
        }
    }

    #[test]
    // F-AGENT-10: the app sees the local skill name and store summary before it answers each question.
    fn f_agent_10_app_answers_skill_store_and_remove_questions() {
        struct SkillApp(std::sync::mpsc::Sender<ConsentRequest>);
        impl crate::Confirm for SkillApp {
            fn install(
                &self,
                request: crate::InstallRequest,
            ) -> std::pin::Pin<Box<dyn std::future::Future<Output = crate::Answer> + Send>>
            {
                Box::pin(async move {
                    crate::Answer::Approve {
                        digest: request.digest,
                        withhold: vec![],
                    }
                })
            }

            fn consent(
                &self,
                request: ConsentRequest,
            ) -> std::pin::Pin<Box<dyn std::future::Future<Output = ConsentAnswer> + Send>>
            {
                let answer = match &request.consent {
                    Consent::SkillChange {
                        summary: Some(_), ..
                    } => ConsentAnswer::Granted,
                    Consent::SkillChange { summary: None, .. } => ConsentAnswer::Refused,
                    _ => panic!("unexpected app question"),
                };
                self.0.send(request).unwrap();
                Box::pin(async move { answer })
            }
        }

        let home = tempfile::tempdir().unwrap();
        let (sent, asked) = std::sync::mpsc::channel();
        let host = Host::open(
            home.path(),
            crate::Mode::Home {
                app: Some(Arc::new(SkillApp(sent))),
            },
            crate::Limits::default(),
        )
        .unwrap();
        let local = crate::LocalName::parse("agent").unwrap();
        let connection = host.hub.open_conn(&local);
        let owner = ModRef {
            local: local.clone(),
            identity: "local/agent".into(),
        };
        for (id, question, expected_consent, expected_answer) in [
            (
                "store",
                Question::SkillStore {
                    name: "research".into(),
                    summary: "Find reliable sources".into(),
                },
                Consent::SkillChange {
                    name: "research".into(),
                    summary: Some("Find reliable sources".into()),
                },
                json!({"type":"granted"}),
            ),
            (
                "remove",
                Question::SkillRemove {
                    name: "research".into(),
                },
                Consent::SkillChange {
                    name: "research".into(),
                    summary: None,
                },
                json!({"type":"consent-refused","what":"skill-remove:research"}),
            ),
        ] {
            host.access_start_v2(
                id.into(),
                owner.clone(),
                None,
                connection.id().into(),
                question,
                true,
            );
            let mut events = host.take_access_v2(id).unwrap();
            let request = asked.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(request.origin, local);
            assert_eq!(request.via, local);
            assert_eq!(request.consent, expected_consent);
            assert_eq!(request.profile, None);
            assert!(request.functions.is_empty());
            let pending: Value = serde_json::from_slice(&events.blocking_recv().unwrap()).unwrap();
            assert_eq!(pending["type"], "consent-pending");
            let answer: Value = serde_json::from_slice(&events.blocking_recv().unwrap()).unwrap();
            assert_eq!(answer, expected_answer);
            host.finish_access_v2(id);
        }
    }
}
