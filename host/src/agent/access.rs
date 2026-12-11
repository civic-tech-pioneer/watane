//! Ephemeral profile questions and manager leases (TECHNICAL 19.7).

use super::{Effect, ModRef};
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
}
#[derive(Clone, Debug)]
pub(crate) struct Open {
    pub owner: String,
    pub connection: String,
    pub code: Option<String>,
    pub granted: bool,
    pub manage: bool,
    pub refusal: String,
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
fn text(s: &str) -> bool {
    s.len() <= 4096
}
pub(crate) fn ask(inv: &Invocation, who: &Who, args: &[Val], v2: bool) -> Result<Value, CallError> {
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
        _ => return Err(bad()),
    };
    if v2 {
        let host = &inv.chain.host;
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
        host.access_start(
            id.clone(),
            owner,
            owner_gen,
            connection,
            question,
            true,
            valid,
        );
        inv.chain
            .immediate(crate::runtime::call::Immediate::Access { id: id.clone() });
        return Ok(json!({"ok":id}));
    }
    let gate = inv.gate();
    let mut pending = 0;
    gate.each(&mut |e: &Effect| {
        if matches!(e, Effect::AccessStart { owner, .. } if owner.identity == inv.identity) {
            pending += 1;
        }
    });
    let mut log = inv.log();
    pending += log
        .iter()
        .filter(
            |e| matches!(e, Effect::AccessStart { owner, .. } if owner.identity == inv.identity),
        )
        .count();
    let open = inv
        .chain
        .host
        .access
        .lock()
        .expect("access lock")
        .values()
        .filter(|v| v.owner == inv.identity)
        .count();
    if pending + open >= 4 {
        return Ok(json!({"err":"too-many"}));
    }
    let id = super::streams::random_id();
    log.push(Effect::AccessStart {
        id: id.clone(),
        owner: ModRef {
            local: inv.local.clone(),
            identity: inv.identity.clone(),
        },
        owner_gen: inv.chain.snapshot.install_of(&inv.local),
        connection,
        question,
        v2,
    });
    Ok(json!({"ok": id}))
}
impl Question {
    fn kind(&self) -> &'static str {
        match self {
            Self::Manage => "profile-manager",
            Self::Allow { .. } => "profile-access",
            Self::Store { .. } | Self::Remove { .. } => "profile-change",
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
    #[expect(
        clippy::too_many_arguments,
        reason = "the access lease records its source and lifecycle context"
    )]
    pub(crate) fn access_start(
        &self,
        id: String,
        owner: ModRef,
        owner_gen: Option<u64>,
        connection: String,
        question: Question,
        v2: bool,
        valid: bool,
    ) {
        if v2 {
            self.access_start_v2(id, owner, owner_gen, connection, question, valid);
            return;
        }
        let weak = std::sync::Weak::<Host>::clone(&self.weak);
        let ended = id.clone();
        let on_end = Box::new(move || {
            if let Some(host) = weak.upgrade() {
                host.access.lock().expect("access lock").remove(&ended);
            }
        });
        self.hub.open_host(
            id.clone(),
            owner.clone(),
            (owner.identity.clone(), owner_gen),
            on_end,
        );
        if !valid || !self.client_current(&question) {
            self.hub
                .finish(&id, json!({"consent-refused":question.refusal()}));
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
            self.hub
                .finish(&id, json!({"consent-refused":question.refusal()}));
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
                manage: matches!(question, Question::Manage),
                refusal: question.refusal(),
            },
        );
        let request = ConsentRequest {
            origin: owner.local.clone(),
            via: owner.local.clone(),
            consent: match &question {
                Question::Manage => Consent::ProfileManager {
                    code: code.unwrap_or_default(),
                },
                Question::Allow {
                    client,
                    profile,
                    reach,
                    ..
                } => Consent::ProfileAccess {
                    client: client.clone(),
                    profile: profile.clone(),
                    reach: reach.clone(),
                },
                Question::Store { profile, text } => Consent::ProfileChange {
                    profile: profile.clone(),
                    text: Some(text.clone()),
                },
                Question::Remove { profile } => Consent::ProfileChange {
                    profile: profile.clone(),
                    text: None,
                },
            },
            profile: None,
            functions: vec![],
        };
        let Some(host) = self.weak.upgrade() else {
            return;
        };
        if v2 {
            let _ = self.hub.host_push(
                &id,
                format!(
                    "{{\"type\":\"consent-pending\",\"what\":{}}}",
                    serde_json::to_string(&question.refusal()).unwrap_or_default()
                )
                .as_bytes(),
            );
        }
        std::thread::spawn(move || {
            let fake = host
                .fake_access
                .lock()
                .expect("access lock")
                .get(question.kind())
                .copied();
            let answer = if let Some(answer) = fake {
                answer
            } else {
                match super::consent::ask(
                    &host.home.mode,
                    &host.hub,
                    || {
                        host.hub.info(&id).is_none()
                            || !host.hub.conn_live(&connection, &owner.local)
                            || !host.client_current(&question)
                    },
                    request,
                ) {
                    super::consent::Asked::Granted => ConsentAnswer::Granted,
                    _ => ConsentAnswer::Refused,
                }
            };
            if host.hub.info(&id).is_none() {
                return;
            }
            if !host.hub.conn_live(&connection, &owner.local) || !host.client_current(&question) {
                host.hub
                    .finish(&id, json!({"consent-refused":question.refusal()}));
                return;
            }
            if answer == ConsentAnswer::Granted {
                let _ = host.hub.host_push(&id, br#"{"type":"granted"}"#);
                if matches!(question, Question::Manage) {
                    if let Some(open) = host.access.lock().expect("access lock").get_mut(&id) {
                        open.granted = true;
                    }
                    let deadline = host.hub.now() + Duration::from_secs(1800);
                    while host.hub.info(&id).is_some()
                        && host.hub.conn_live(&connection, &owner.local)
                        && host.hub.now() < deadline
                    {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    host.hub.finish(&id, json!("closed"));
                } else {
                    host.hub.finish(&id, json!("closed"));
                }
            } else {
                if v2 {
                    let _ = host.hub.host_push(&id, br#"{"type":"consent-refused"}"#);
                }
                host.hub
                    .finish(&id, json!({"consent-refused":question.refusal()}));
            }
        });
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
            direct.emit(br#"{"type":"consent-refused"}"#.to_vec());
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
            direct.emit(br#"{"type":"consent-refused"}"#.to_vec());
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
                manage: matches!(question, Question::Manage),
                refusal: question.refusal(),
            },
        );
        let request = ConsentRequest {
            origin: owner.local.clone(),
            via: owner.local.clone(),
            consent: match &question {
                Question::Manage => Consent::ProfileManager {
                    code: code.unwrap_or_default(),
                },
                Question::Allow {
                    client,
                    profile,
                    reach,
                    ..
                } => Consent::ProfileAccess {
                    client: client.clone(),
                    profile: profile.clone(),
                    reach: reach.clone(),
                },
                Question::Store { profile, text } => Consent::ProfileChange {
                    profile: profile.clone(),
                    text: Some(text.clone()),
                },
                Question::Remove { profile } => Consent::ProfileChange {
                    profile: profile.clone(),
                    text: None,
                },
            },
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
                direct.emit(br#"{"type":"consent-refused"}"#.to_vec());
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
                direct.emit(br#"{"type":"consent-refused"}"#.to_vec());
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
            if !self.finish_access_v2(&id) {
                self.hub.finish(&id, json!("closed"));
            }
        }
    }
    pub(crate) fn close_access_connection(&self, connection: &str) {
        let ends: Vec<_> = self
            .access
            .lock()
            .expect("access lock")
            .iter()
            .filter(|(_, v)| v.connection == connection)
            .map(|(id, v)| {
                (
                    id.clone(),
                    if v.manage && v.granted {
                        json!("closed")
                    } else {
                        json!({"consent-refused":v.refusal})
                    },
                )
            })
            .collect();
        for (id, outcome) in ends {
            if !self.finish_access_v2(&id) {
                self.hub.finish(&id, outcome);
            }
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
                "profile-manager" | "profile-access" | "profile-change"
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
}
