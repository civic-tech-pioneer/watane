#![allow(clippy::unwrap_used, reason = "tests may panic")]
//! Current 0.2.0 agent toolset resources: consent, grants, origin, and borrowed authority.

use crate::streams::{fixture, local};
use serde_json::{Value, json};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use watane_host::{
    Caller, Confirm, Consent, ConsentAnswer, ConsentRequest, Host, Limits, Mode, ToolsetName,
};

// HOST-F-80: the current WIT skill cases travel through a bound page question and its direct answer stream.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn s580_skill_store_and_remove_page_questions() {
    use crate::streams::{Channel, serve_s580_skill};
    let served = serve_s580_skill().await;
    served
        .host()
        .set_fake_agent_access("skill-store", ConsentAnswer::Granted);
    served
        .host()
        .set_fake_agent_access("skill-remove", ConsentAnswer::Refused);
    let mut page = Channel::open(&served).await;
    for (function, args, key, answer) in [
        (
            "api.ask-skill-store",
            json!({"name":"research","summary":"Untrusted summary"}),
            "skill-store:research",
            "granted",
        ),
        (
            "api.ask-skill-remove",
            json!({"name":"research"}),
            "skill-remove:research",
            "consent-refused",
        ),
    ] {
        page.send_call(function, args).await;
        let mut got_reply = false;
        let mut got_pending = false;
        let mut got_answer = false;
        tokio::time::timeout(Duration::from_secs(20), async {
            while !(got_reply && got_pending && got_answer) {
                let frame = page.next().await;
                if frame["id"] == "1" {
                    assert!(frame["value"]["stream"].is_string(), "{frame}");
                    got_reply = true;
                }
                if frame["stream"].is_string() && frame["value"].is_array() {
                    let bytes = frame["value"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|n| n.as_u64().unwrap() as u8)
                        .collect::<Vec<_>>();
                    let item: Value = serde_json::from_slice(&bytes).unwrap();
                    got_pending |= item == json!({"type":"consent-pending","what":key});
                    got_answer |= item
                        == if answer == "consent-refused" {
                            json!({"type":answer,"what":key})
                        } else {
                            json!({"type":answer})
                        };
                }
            }
        })
        .await
        .expect("skill consent answer");
    }
    let over = page
        .call(
            "api.skill-store-error",
            json!({"name":"research","summary":"é".repeat(2049)}),
        )
        .await;
    assert!(
        over["value"]
            .as_str()
            .unwrap_or_default()
            .contains("TooLarge"),
        "{over}"
    );
    let bad_name = page
        .call(
            "api.skill-store-error",
            json!({"name":"not/a/skill","summary":"x"}),
        )
        .await;
    assert!(
        bad_name["value"]
            .as_str()
            .unwrap_or_default()
            .contains("TooLarge"),
        "{bad_name}"
    );
    let bad_case = page
        .call(
            "api.skill-store-error",
            json!({"name":"Research","summary":"x"}),
        )
        .await;
    assert!(
        bad_case["value"]
            .as_str()
            .unwrap_or_default()
            .contains("TooLarge"),
        "{bad_case}"
    );
    drop(page);
    served.served.shutdown().await;
}

type Held = tokio::sync::oneshot::Sender<ConsentAnswer>;

#[derive(Default)]
struct App {
    asked: Mutex<Vec<ConsentRequest>>,
    held: Mutex<Vec<Option<Held>>>,
}
struct Asking(Arc<App>);
impl Confirm for Asking {
    fn install(
        &self,
        request: watane_host::InstallRequest,
    ) -> Pin<Box<dyn std::future::Future<Output = watane_host::Answer> + Send>> {
        let digest = request.digest;
        Box::pin(async move {
            watane_host::Answer::Approve {
                digest,
                withhold: vec![],
            }
        })
    }
    fn consent(
        &self,
        request: ConsentRequest,
    ) -> Pin<Box<dyn std::future::Future<Output = ConsentAnswer> + Send>> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.0.held.lock().unwrap().push(Some(tx));
        self.0.asked.lock().unwrap().push(request);
        Box::pin(async move { rx.await.unwrap_or(ConsentAnswer::Refused) })
    }
}

const TOOL_NAMES: [&str; 6] = [
    "tool_api_boom",
    "tool_api_double",
    "tool_api_hello",
    "tool_api_refuse",
    "tool_api_slow",
    "tool_api_who",
];

async fn wait_questions(app: &App, count: usize) {
    tokio::time::timeout(Duration::from_secs(8), async {
        while app.asked.lock().unwrap().len() < count {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("toolset consent question");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn s574_v2_toolset_requires_configuration_and_consent() {
    let dir = tempfile::tempdir().unwrap();
    let app = Arc::new(App::default());
    let confirm: Arc<dyn Confirm> = Arc::new(Asking(Arc::clone(&app)));
    let host = Host::open(
        dir.path(),
        Mode::Home { app: Some(confirm) },
        Limits::default(),
    )
    .unwrap();
    let plan = host
        .plan(
            ["toolbox", "toolbox-front", "tool"]
                .iter()
                .map(|name| watane_host::Source::Folder(fixture(name)))
                .collect(),
        )
        .unwrap();
    tokio::time::timeout(
        Duration::from_secs(8),
        host.install(plan, watane_host::Requester::App),
    )
    .await
    .expect("install current toolset fixtures")
    .unwrap();

    let absent = tokio::time::timeout(
        Duration::from_secs(8),
        host.call_async(
            Caller::Page,
            local("toolbox"),
            "api.probe".into(),
            json!({"toolsets": []}),
        ),
    )
    .await
    .expect("absent toolset reply")
    .unwrap();
    assert!(
        absent.as_str().unwrap().contains("NotGranted"),
        "{absent:?}"
    );
    assert!(app.asked.lock().unwrap().is_empty());

    host.set_toolset(&ToolsetName::parse("t").unwrap(), vec!["tool:api".into()])
        .unwrap();
    let caller = Arc::clone(&host);
    let pending = tokio::spawn(async move {
        caller
            .call_async(
                Caller::Page,
                local("toolbox"),
                "api.probe".into(),
                json!({"toolsets": ["t"]}),
            )
            .await
    });
    tokio::time::timeout(Duration::from_secs(20), async {
        while app.asked.lock().unwrap().is_empty() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert_eq!(app.asked.lock().unwrap().len(), 1);
    app.held.lock().unwrap()[0]
        .take()
        .unwrap()
        .send(ConsentAnswer::Granted)
        .unwrap();
    let ready = tokio::time::timeout(Duration::from_secs(20), pending)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(
        ready.as_str().unwrap().contains("tool_api_hello"),
        "{ready:?}"
    );
    let tools = ready.as_str().unwrap();
    assert!(tools.contains("tool_api_double"), "{tools}");
    assert!(tools.contains("idempotent: true"), "{tools}");
    assert!(tools.contains("description:"), "{tools}");
    assert!(tools.contains("input-schema:"), "{tools}");

    let unknown = tokio::time::timeout(
        Duration::from_secs(8),
        host.call_async(
            Caller::Page,
            local("toolbox"),
            "api.call".into(),
            json!({"toolsets": ["t"], "key": "bad", "tool": "not_a_tool", "args": "{}"}),
        ),
    )
    .await
    .expect("unknown tool reply")
    .unwrap();
    assert!(
        unknown.as_str().unwrap().contains("UnknownTool"),
        "{unknown:?}"
    );

    let called = tokio::time::timeout(
        Duration::from_secs(8),
        host.call_async(
            Caller::Page,
            local("toolbox"),
            "api.call".into(),
            json!({"toolsets": ["t"], "key": "hello", "tool": "tool_api_hello", "args": "{\"name\":\"Ada\"}"}),
        ),
    )
        .await
        .expect("allowed tool reply")
        .unwrap();
    assert!(called.as_str().unwrap().contains("Ada"), "{called:?}");

    assert_eq!(app.asked.lock().unwrap().len(), 1);
}

// AGT-F-26 (part), HOST-F-7 (part): host/runtime/TECHNICAL.md 6.2 and
// host/agent/TECHNICAL.md 19.5. Each toolset call gets its own state-write
// allowance; memory and handles remain shared by the tool mod's instance.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ac1_ac2_s578_tool_calls_have_separate_write_allowances() {
    let dir = tempfile::tempdir().unwrap();
    let app = Arc::new(App::default());
    let confirm: Arc<dyn Confirm> = Arc::new(Asking(Arc::clone(&app)));
    let host = Host::open(
        dir.path(),
        Mode::Home { app: Some(confirm) },
        Limits {
            call_write_bytes: 20,
            ..Limits::default()
        },
    )
    .unwrap();
    let plan = host
        .plan(
            ["s578-caller", "async-limits"]
                .iter()
                .map(|name| watane_host::Source::Folder(fixture(name)))
                .collect(),
        )
        .unwrap();
    host.install(plan, watane_host::Requester::App)
        .await
        .unwrap();
    host.set_toolset(
        &ToolsetName::parse("budget").unwrap(),
        vec!["async-limits:api".into()],
    )
    .unwrap();

    let caller = Arc::clone(&host);
    let pending = tokio::spawn(async move {
        caller
            .call_async(
                Caller::Page,
                local("s578-caller"),
                "api.both".into(),
                json!({"toolsets": ["budget"], "mine": 16}),
            )
            .await
    });
    wait_questions(&app, 1).await;
    app.held.lock().unwrap()[0]
        .take()
        .unwrap()
        .send(ConsentAnswer::Granted)
        .unwrap();
    let exhausted = tokio::time::timeout(Duration::from_secs(8), pending)
        .await
        .expect("tool calls completed")
        .unwrap()
        .unwrap();
    assert_eq!(
        exhausted,
        json!(
            "a:Err(ToolsError::Refused(Code::LimitStateSize)) b:Ok(\"0\") c:Ok(\"0\") mine:Ok(())"
        )
    );

    // All tool calls and the caller write ran in one caller invoke. The failed
    // tool call rolled back; two 17-byte tool writes and the caller committed.
    for (name, function, expected) in [
        ("async-limits", "api.first-size", json!(0)),
        ("async-limits", "api.n-size", json!(16)),
        ("s578-caller", "api.mine-size", json!(16)),
    ] {
        let value = host
            .call_async(Caller::Page, local(name), function.into(), Value::Null)
            .await
            .unwrap();
        assert_eq!(value, expected, "{name} {function}");
    }
    assert_eq!(app.asked.lock().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn s574_borrowed_toolset_open_reaches_guest_without_consent() {
    let dir = tempfile::tempdir().unwrap();
    let app = Arc::new(App::default());
    let confirm: Arc<dyn Confirm> = Arc::new(Asking(Arc::clone(&app)));
    let host = Host::open(
        dir.path(),
        Mode::Home { app: Some(confirm) },
        Limits::default(),
    )
    .unwrap();
    let plan = host
        .plan(
            ["toolbox", "toolc", "tool"]
                .iter()
                .map(|name| watane_host::Source::Folder(fixture(name)))
                .collect(),
        )
        .unwrap();
    tokio::time::timeout(
        Duration::from_secs(8),
        host.install(plan, watane_host::Requester::App),
    )
    .await
    .expect("install borrowed toolset fixtures")
    .unwrap();
    host.set_toolset(&ToolsetName::parse("t").unwrap(), vec!["tool:api".into()])
        .unwrap();
    host.set_toolset(&ToolsetName::parse("c").unwrap(), vec!["toolc:api".into()])
        .unwrap();
    let caller = Arc::clone(&host);
    let grant = tokio::spawn(async move {
        caller
            .call_async(
                Caller::Page,
                local("toolbox"),
                "api.probe".into(),
                json!({"toolsets": ["c"]}),
            )
            .await
    });
    tokio::time::timeout(Duration::from_secs(8), async {
        while app.asked.lock().unwrap().is_empty() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("toolc consent question");
    app.held.lock().unwrap()[0]
        .take()
        .unwrap()
        .send(ConsentAnswer::Granted)
        .unwrap();
    tokio::time::timeout(Duration::from_secs(8), grant)
        .await
        .expect("toolc consent completes")
        .unwrap()
        .unwrap();
    let caller = Arc::clone(&host);
    let pending = tokio::spawn(async move {
        caller
            .call_async(
                Caller::Page,
                local("toolbox"),
                "api.call".into(),
                json!({"toolsets": ["c"], "key": "borrowed", "tool": "toolc_api_open", "args": "{\"toolsets\":[\"t\"]}"}),
            )
            .await
    });
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            let entered = host
                .call_async(
                    Caller::Page,
                    local("toolc"),
                    "api.attempted".into(),
                    Value::Null,
                )
                .await
                .unwrap();
            if entered == json!(true) {
                break;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("borrowed call reaches toolc");
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(app.asked.lock().unwrap().len(), 1);
    assert!(host.get(&local("toolc")).unwrap().consents.is_empty());
    host.disable(&local("toolc")).unwrap();
    pending.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn s574_relay_question_names_front_origin_and_toolbox_via() {
    let dir = tempfile::tempdir().unwrap();
    let app = Arc::new(App::default());
    let confirm: Arc<dyn Confirm> = Arc::new(Asking(Arc::clone(&app)));
    let host = Host::open(
        dir.path(),
        Mode::Home { app: Some(confirm) },
        Limits::default(),
    )
    .unwrap();
    let plan = host
        .plan(
            ["toolbox", "toolbox-front", "tool"]
                .iter()
                .map(|name| watane_host::Source::Folder(fixture(name)))
                .collect(),
        )
        .unwrap();
    tokio::time::timeout(
        Duration::from_secs(8),
        host.install(plan, watane_host::Requester::App),
    )
    .await
    .expect("install relay fixtures")
    .unwrap();
    host.set_toolset(&ToolsetName::parse("t").unwrap(), vec!["tool:api".into()])
        .unwrap();
    let caller = Arc::clone(&host);
    let pending = tokio::spawn(async move {
        caller
            .call_async(
                Caller::Page,
                local("toolbox-front"),
                "api.probe".into(),
                json!({"toolsets": ["t"]}),
            )
            .await
    });
    tokio::time::timeout(Duration::from_secs(8), async {
        while app.asked.lock().unwrap().is_empty() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("relay toolset question");
    let request = app.asked.lock().unwrap()[0].clone();
    assert_eq!(request.origin, local("toolbox-front"));
    assert_eq!(request.via, local("toolbox"));
    assert_eq!(request.functions, TOOL_NAMES.map(str::to_owned));
    assert!(host.get(&local("toolbox")).unwrap().consents.is_empty());
    host.disable(&local("toolbox-front")).unwrap();
    pending.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn s574_refusal_stores_no_consent_and_a_later_open_asks_again() {
    let dir = tempfile::tempdir().unwrap();
    let app = Arc::new(App::default());
    let confirm: Arc<dyn Confirm> = Arc::new(Asking(Arc::clone(&app)));
    let host = Host::open(
        dir.path(),
        Mode::Home { app: Some(confirm) },
        Limits::default(),
    )
    .unwrap();
    let plan = host
        .plan(
            ["toolbox", "tool"]
                .iter()
                .map(|name| watane_host::Source::Folder(fixture(name)))
                .collect(),
        )
        .unwrap();
    tokio::time::timeout(
        Duration::from_secs(8),
        host.install(plan, watane_host::Requester::App),
    )
    .await
    .expect("install refusal fixtures")
    .unwrap();
    host.set_toolset(&ToolsetName::parse("t").unwrap(), vec!["tool:api".into()])
        .unwrap();

    for attempt in 0..2 {
        let caller = Arc::clone(&host);
        let pending = tokio::spawn(async move {
            caller
                .call_async(
                    Caller::Page,
                    local("toolbox"),
                    "api.probe".into(),
                    json!({"toolsets": ["t"]}),
                )
                .await
        });
        tokio::time::timeout(Duration::from_secs(8), async {
            while app.asked.lock().unwrap().len() <= attempt {
                tokio::task::yield_now().await;
            }
        })
        .await
        .expect("a fresh consent question");
        {
            let asked = app.asked.lock().unwrap();
            let request = &asked[attempt];
            assert_eq!(request.origin, local("toolbox"));
            assert_eq!(request.via, local("toolbox"));
            assert_eq!(request.functions, TOOL_NAMES.map(str::to_owned))
        };
        app.held.lock().unwrap()[attempt]
            .take()
            .unwrap()
            .send(ConsentAnswer::Refused)
            .unwrap();
        let result = tokio::time::timeout(Duration::from_secs(8), pending)
            .await
            .expect("refused call finishes")
            .unwrap();
        assert!(
            result.unwrap().as_str().unwrap().contains("ConsentRefused"),
            "refusal should reach the future"
        );
        assert!(host.get(&local("toolbox")).unwrap().consents.is_empty());
    }
    assert_eq!(app.asked.lock().unwrap().len(), 2);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn s574_manage_grant_drops_toolset_names_and_requires_new_consent() {
    let dir = tempfile::tempdir().unwrap();
    let app = Arc::new(App::default());
    let confirm: Arc<dyn Confirm> = Arc::new(Asking(Arc::clone(&app)));
    let host = Host::open(
        dir.path(),
        Mode::Home { app: Some(confirm) },
        Limits::default(),
    )
    .unwrap();
    let plan = host
        .plan(
            ["toolbox", "manager"]
                .iter()
                .map(|name| watane_host::Source::Folder(fixture(name)))
                .collect(),
        )
        .unwrap();
    tokio::time::timeout(
        Duration::from_secs(8),
        host.install(plan, watane_host::Requester::App),
    )
    .await
    .expect("install manager fixtures")
    .unwrap();
    let manage = watane_host::watane_pkg::Grant::Manage;
    host.revoke(&local("manager"), &manage).unwrap();
    host.set_toolset(
        &ToolsetName::parse("m").unwrap(),
        vec!["manager:api".into()],
    )
    .unwrap();

    let caller = Arc::clone(&host);
    let first = tokio::spawn(async move {
        caller
            .call_async(
                Caller::Page,
                local("toolbox"),
                "api.probe".into(),
                json!({"toolsets": ["m"]}),
            )
            .await
    });
    tokio::time::timeout(Duration::from_secs(8), async {
        while app.asked.lock().unwrap().is_empty() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("manager toolset consent");
    let names = app.asked.lock().unwrap()[0].functions.clone();
    assert!(!names.is_empty());
    assert_eq!(app.asked.lock().unwrap()[0].origin, local("toolbox"));
    app.held.lock().unwrap()[0]
        .take()
        .unwrap()
        .send(ConsentAnswer::Granted)
        .unwrap();
    let result = tokio::time::timeout(Duration::from_secs(8), first)
        .await
        .expect("first manager describe")
        .unwrap()
        .unwrap();
    assert!(result.as_str().unwrap().contains("manager_api_who"));
    let stored = &host.get(&local("toolbox")).unwrap().consents;
    assert!(!stored.is_empty());

    host.grant(&local("manager"), &manage).unwrap();
    let stored = &host.get(&local("toolbox")).unwrap().consents;
    assert_eq!(
        stored,
        &[Consent::Toolset {
            toolset: "m".into(),
            functions: vec![]
        }]
    );

    let caller = Arc::clone(&host);
    let second = tokio::spawn(async move {
        caller
            .call_async(
                Caller::Page,
                local("toolbox"),
                "api.probe".into(),
                json!({"toolsets": ["m"]}),
            )
            .await
    });
    tokio::time::timeout(Duration::from_secs(8), async {
        while app.asked.lock().unwrap().len() < 2 {
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("new consent after manage grant");
    assert_eq!(app.asked.lock().unwrap()[1].functions, names);
    app.held.lock().unwrap()[1]
        .take()
        .unwrap()
        .send(ConsentAnswer::Granted)
        .unwrap();
    let result = tokio::time::timeout(Duration::from_secs(8), second)
        .await
        .expect("renewed manager describe")
        .unwrap()
        .unwrap();
    assert!(result.as_str().unwrap().contains("manager_api_who"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn s574_pending_consent_cannot_restore_names_after_provider_change() {
    let dir = tempfile::tempdir().unwrap();
    let app = Arc::new(App::default());
    let confirm: Arc<dyn Confirm> = Arc::new(Asking(Arc::clone(&app)));
    let host = Host::open(
        dir.path(),
        Mode::Home { app: Some(confirm) },
        Limits::default(),
    )
    .unwrap();
    let plan = host
        .plan(
            ["toolbox", "tool", "manager"]
                .iter()
                .map(|name| watane_host::Source::Folder(fixture(name)))
                .collect(),
        )
        .unwrap();
    tokio::time::timeout(
        Duration::from_secs(8),
        host.install(plan, watane_host::Requester::App),
    )
    .await
    .expect("install pending-consent fixtures")
    .unwrap();
    let manage = watane_host::watane_pkg::Grant::Manage;
    host.revoke(&local("manager"), &manage).unwrap();
    for (name, provider) in [("m", "manager:api"), ("t", "tool:api")] {
        host.set_toolset(&ToolsetName::parse(name).unwrap(), vec![provider.into()])
            .unwrap();
    }

    let caller = Arc::clone(&host);
    let pending_manage = tokio::spawn(async move {
        caller
            .call_async(
                Caller::Page,
                local("toolbox"),
                "api.probe".into(),
                json!({"toolsets": ["m"]}),
            )
            .await
    });
    wait_questions(&app, 1).await;
    assert!(
        app.asked.lock().unwrap()[0]
            .functions
            .contains(&"manager_api_who".into())
    );
    host.grant(&local("manager"), &manage).unwrap();
    app.held.lock().unwrap()[0]
        .take()
        .unwrap()
        .send(ConsentAnswer::Granted)
        .unwrap();
    let _ = tokio::time::timeout(Duration::from_secs(8), pending_manage)
        .await
        .expect("pending manager call settles")
        .unwrap();
    let manager_names = host.get(&local("toolbox")).unwrap().consents;
    assert!(manager_names.iter().all(|consent| match consent {
        Consent::Toolset { toolset, functions } if toolset == "m" => functions.is_empty(),
        _ => true,
    }));

    let caller = Arc::clone(&host);
    let pending_tool = tokio::spawn(async move {
        caller
            .call_async(
                Caller::Page,
                local("toolbox"),
                "api.probe".into(),
                json!({"toolsets": ["t"]}),
            )
            .await
    });
    wait_questions(&app, 2).await;
    assert_eq!(
        app.asked.lock().unwrap()[1].functions,
        TOOL_NAMES.map(str::to_owned)
    );
    host.remove(&local("tool"), false).unwrap();
    app.held.lock().unwrap()[1]
        .take()
        .unwrap()
        .send(ConsentAnswer::Granted)
        .unwrap();
    let _ = tokio::time::timeout(Duration::from_secs(8), pending_tool)
        .await
        .expect("pending removed-provider call settles")
        .unwrap();
    let consents = host.get(&local("toolbox")).unwrap().consents;
    assert!(consents.iter().all(|consent| match consent {
        Consent::Toolset { toolset, functions } if toolset == "t" => functions.is_empty(),
        _ => true,
    }));

    let plan = host
        .plan(vec![watane_host::Source::Folder(fixture("tool"))])
        .unwrap();
    tokio::time::timeout(
        Duration::from_secs(8),
        host.install(plan, watane_host::Requester::App),
    )
    .await
    .expect("reinstall tool provider")
    .unwrap();
    let caller = Arc::clone(&host);
    let after_reinstall = tokio::spawn(async move {
        caller
            .call_async(
                Caller::Page,
                local("toolbox"),
                "api.probe".into(),
                json!({"toolsets": ["t"]}),
            )
            .await
    });
    wait_questions(&app, 3).await;
    assert_eq!(
        app.asked.lock().unwrap()[2].functions,
        TOOL_NAMES.map(str::to_owned)
    );
    app.held.lock().unwrap()[2]
        .take()
        .unwrap()
        .send(ConsentAnswer::Refused)
        .unwrap();
    tokio::time::timeout(Duration::from_secs(8), after_reinstall)
        .await
        .expect("reinstall question settles")
        .unwrap()
        .unwrap();
}
