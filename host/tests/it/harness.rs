use serde_json::json;
use std::path::{Path, PathBuf};
use watane_host::{EventRecord, Fakes, Harness, Outcome};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mods")
        .join(name)
}

// HOST-F-82 (part): the Harness reopens the same durable state after a test restart.
#[test]
fn s450_host_f_82_harness_restart_keeps_state() {
    let harness = Harness::open(&fixture("counter"), Fakes::new()).unwrap();
    assert_eq!(harness.call("api.add", json!({})).unwrap().value, json!(1));
    let home = harness.home().to_path_buf();
    let harness = harness.restart().unwrap();
    assert_eq!(harness.home(), home);
    assert_eq!(harness.call("api.get", json!({})).unwrap().value, json!(1));
}

#[test]
fn s449_harness_wasi_http_returns_chunks_and_failed_read() {
    let absent = Harness::open(&fixture("accounts-v2"), Fakes::new()).unwrap();
    assert_eq!(
        absent
            .call(
                "api.direct",
                json!({
                    "url":"https://api.openai.com/v1/responses", "method":"GET", "body":""
                })
            )
            .unwrap()
            .value,
        json!("ErrorCode::HttpRequestDenied")
    );
    let fakes = serde_json::from_value(json!({"wasi:http/client": {"send": {
        "status": 200, "body": ["ab", "cd"]
    }}}))
    .unwrap();
    let harness = Harness::open(&fixture("accounts-v2"), fakes).unwrap();
    assert_eq!(
        harness
            .call(
                "api.direct",
                json!({
                    "url":"https://api.openai.com/v1/responses", "method":"GET", "body":""
                })
            )
            .unwrap()
            .value,
        json!(r#"{"status":200,"body":"abcd"}"#)
    );

    let fakes = serde_json::from_value(json!({"wasi:http/client": {"send": {
        "status": 200, "body": ["ab", "cd"], "read-error": true
    }}}))
    .unwrap();
    let harness = Harness::open(&fixture("accounts-v2"), fakes).unwrap();
    let error = harness
        .call(
            "api.direct",
            json!({
                "url":"https://api.openai.com/v1/responses", "method":"GET", "body":""
            }),
        )
        .unwrap_err();
    assert!(
        matches!(error.code, watane_host::CallCode::Trap),
        "{error:?}"
    );
}

#[test]
fn s446_harness_reads_async_stream_to_its_end() {
    let harness = Harness::open(&fixture("async-provider"), Fakes::new()).unwrap();
    assert_eq!(
        harness.call("api.bytes-two", json!({})).unwrap().value,
        json!({"stream": ["first", "second"]})
    );
    assert_eq!(
        harness
            .call("api.cancelled-count", json!({}))
            .unwrap()
            .value,
        json!(0)
    );
}

#[test]
#[ignore = "slow: S457 finite async import fixture and host lifecycle"]
fn s446_harness_uses_finite_async_import_fakes() {
    let fakes = serde_json::from_value(json!({
        "mods:async-provider/api": {
            "bytes-two": {"stream": ["data: a\n\n", {"hex": "ff00"}]},
            "future-hold": {"future": [1, 2, 3]}
        }
    }))
    .unwrap();
    let harness = Harness::open(&fixture("async-page"), fakes).unwrap();
    assert_eq!(
        harness.call("api.read", json!({})).unwrap().value,
        json!({"stream": ["data: a\n\n", {"hex": "ff00"}]})
    );
    assert_eq!(
        harness.call("api.future-hold", json!({})).unwrap().value,
        json!({"future": [1, 2, 3]})
    );
    let missing = Harness::open(&fixture("async-page"), Fakes::new()).unwrap();
    let error = missing.call("api.read", json!({})).unwrap_err();
    assert!(
        error
            .message
            .contains("no fake for mods:async-provider/api.bytes-two"),
        "{error:?}"
    );
}

#[test]
fn regress_s446_f1_6_fake_byte_stream() {
    let fakes = serde_json::from_value(json!({
        "mods:async-provider/api": {"words": {"stream": ["part"]}}
    }))
    .unwrap();
    let harness = Harness::open(&fixture("async-page"), fakes).unwrap();
    assert_eq!(
        harness.call("api.read-words", json!({})).unwrap().value,
        json!({"stream": ["part"]})
    );
    assert_eq!(
        harness.call("api.count-words", json!({})).unwrap().value,
        json!(4)
    );
}

#[test]
fn regress_s446_p2_4_empty_fake_chunk_is_refused() {
    let fakes = serde_json::from_value(json!({
        "mods:async-provider/api": {"words": {"stream": [""]}}
    }))
    .unwrap();
    let harness = Harness::open(&fixture("async-page"), fakes).unwrap();
    let error = harness.call("api.count-words", json!({})).unwrap_err();
    assert!(
        error
            .message
            .contains("fake stream chunk must not be empty"),
        "{error:?}"
    );
}

#[test]
fn ac1_counter_returns_values_and_exact_events_for_each_call() {
    let harness = Harness::open(&fixture("counter"), Fakes::new()).unwrap();
    assert_eq!(
        harness.call("api.get", json!({})).unwrap(),
        Outcome {
            value: json!(0),
            events: vec![],
            manages: vec![],
            requests: vec![],
        }
    );
    assert_eq!(
        harness.call("api.add", json!({})).unwrap(),
        Outcome {
            value: json!(1),
            events: vec![EventRecord {
                interface: "mods:counter/changes@0.1.0".parse().unwrap(),
                function: "counted".into(),
                args: json!({"count":1}),
            }],
            manages: vec![],
            requests: vec![],
        }
    );
    assert_eq!(
        harness.call("api.add", json!({})).unwrap(),
        Outcome {
            value: json!(2),
            events: vec![EventRecord {
                interface: "mods:counter/changes@0.1.0".parse().unwrap(),
                function: "counted".into(),
                args: json!({"count":2}),
            }],
            manages: vec![],
            requests: vec![],
        }
    );
    assert_eq!(
        harness.call("api.who", json!({})).unwrap(),
        Outcome {
            value: json!("page"),
            events: vec![],
            manages: vec![],
            requests: vec![],
        }
    );
}

#[test]
fn ac2_fresh_and_simultaneous_harnesses_have_independent_state() {
    let first = Harness::open(&fixture("counter"), Fakes::new()).unwrap();
    assert_eq!(first.call("api.add", json!({})).unwrap().value, json!(1));
    assert_eq!(first.call("api.add", json!({})).unwrap().value, json!(2));
    let second = Harness::open(&fixture("counter"), Fakes::new()).unwrap();
    assert_eq!(second.call("api.get", json!({})).unwrap().value, json!(0));
    assert_eq!(second.call("api.add", json!({})).unwrap().value, json!(1));
    assert_eq!(first.call("api.get", json!({})).unwrap().value, json!(2));
    drop(first);
    let third = Harness::open(&fixture("counter"), Fakes::new()).unwrap();
    assert_eq!(third.call("api.get", json!({})).unwrap().value, json!(0));
    assert_eq!(second.call("api.get", json!({})).unwrap().value, json!(1));
}

#[test]
fn ac3_failed_call_rolls_back_state_and_events_and_unknown_function_fails() {
    let harness = Harness::open(&fixture("counter"), Fakes::new()).unwrap();
    assert_eq!(harness.call("api.add", json!({})).unwrap().value, json!(1));
    let error = harness.call("api.add-then-fail", json!({})).unwrap_err();
    assert_eq!(serde_json::to_value(error).unwrap()["code"], "trap");
    assert_eq!(
        harness.call("api.get", json!({})).unwrap(),
        Outcome {
            value: json!(1),
            events: vec![],
            manages: vec![],
            requests: vec![],
        }
    );
    assert_eq!(
        harness.call("api.add", json!({})).unwrap(),
        Outcome {
            value: json!(2),
            events: vec![EventRecord {
                interface: "mods:counter/changes@0.1.0".parse().unwrap(),
                function: "counted".into(),
                args: json!({"count":2}),
            }],
            manages: vec![],
            requests: vec![],
        }
    );
    let error = harness.call("api.unknown", json!({})).unwrap_err();
    assert_eq!(serde_json::to_value(error).unwrap()["code"], "no_function");
}

#[test]
fn ac4_echo_accepts_named_and_positional_arguments() {
    let harness = Harness::open(&fixture("echo"), Fakes::new()).unwrap();
    for args in [json!({"x":"hello"}), json!(["hello"])] {
        assert_eq!(
            harness.call("api.id-string", args).unwrap(),
            Outcome {
                value: json!("hello"),
                events: vec![],
                manages: vec![],
                requests: vec![],
            }
        );
    }
    // Two parameters also prove positional order.
    harness.call("api.put", json!(["key", [65, 66]])).unwrap();
    assert_eq!(
        harness
            .call("api.read", json!({"key":"key"}))
            .unwrap()
            .value,
        json!([65, 66])
    );
}

#[test]
fn ac5_drop_removes_the_temporary_home_after_use_on_another_thread() {
    let harness = Harness::open(&fixture("counter"), Fakes::new()).unwrap();
    let home = harness.home().to_path_buf();
    assert!(home.is_dir());
    assert!(!home.join("run.json").exists());
    std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(move || {
            assert_eq!(harness.call("api.add", json!({})).unwrap().value, json!(1));
            assert!(home.join("state/state.redb").is_file());
            assert!(!home.join("run.json").exists());
            drop(harness);
            assert!(!home.exists());
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn ac6_invalid_mod_returns_a_host_error_naming_the_problem() {
    let folder = tempfile::tempdir().unwrap();
    let error = Harness::open(folder.path(), Fakes::new()).unwrap_err();
    assert_eq!(error.code(), "invalid_mod");
    let message = error.to_string();
    assert!(message.contains("mod.toml"), "{message}");
    assert!(message.contains("wit/world.wit"), "{message}");
    assert!(
        message.contains(&folder.path().display().to_string()),
        "{message}"
    );
}

#[test]
// HOST-F-19 (part): checks a fake for each import that the mod calls, and the error for a missing or mistyped one; not that it runs on the same runtime as an installed mod.
fn ac9_s11_fake_import_returns_typed_value_and_records_emission_host_f_19() {
    let fakes = serde_json::from_value(json!({"mods:shelf/items":{"all":["Dune"]}})).unwrap();
    let harness = Harness::open(&fixture("recs"), fakes).unwrap();
    assert_eq!(
        harness.call("api.suggest", json!(null)).unwrap(),
        Outcome {
            value: json!("Dune"),
            events: vec![EventRecord {
                interface: "mods:recs/events@0.1.0".parse().unwrap(),
                function: "suggested".into(),
                args: json!({"title":"Dune"})
            }],
            manages: vec![],
            requests: vec![],
        }
    );
    let harness = Harness::open(&fixture("recs"), Fakes::new()).unwrap();
    let error = harness.call("api.suggest", json!(null)).unwrap_err();
    assert_eq!(error.code, watane_host::CallCode::Trap);
    assert!(
        error.message.contains("no fake for mods:shelf/items.all"),
        "{error}"
    );
    let fakes = serde_json::from_value(json!({"mods:shelf/items":{"all":42}})).unwrap();
    let harness = Harness::open(&fixture("recs"), fakes).unwrap();
    let error = harness.call("api.suggest", json!(null)).unwrap_err();
    assert_eq!(error.code, watane_host::CallCode::Trap);
    assert!(error.message.contains("mods:shelf/items.all"), "{error}");
}

#[test]
fn ac10_s11_deliver_accepts_only_subscription_functions() {
    let harness = Harness::open(&fixture("recs"), Fakes::new()).unwrap();
    assert_eq!(
        harness
            .deliver("events.added", json!({"title":"Emma"}))
            .unwrap(),
        Outcome {
            value: json!({"ok":null}),
            events: vec![],
            manages: vec![],
            requests: vec![],
        }
    );
    assert_eq!(
        harness.call("api.received", json!(null)).unwrap().value,
        json!(["Emma"])
    );
    for name in ["api.ping", "events.nope"] {
        assert_eq!(
            harness.deliver(name, json!(null)).unwrap_err().code,
            watane_host::CallCode::NoFunction
        );
    }
    assert_eq!(
        harness
            .call("events.added", json!({"title":"lost"}))
            .unwrap_err()
            .code,
        watane_host::CallCode::NoFunction
    );
    assert_eq!(
        harness
            .deliver("events.added", json!({"title":42}))
            .unwrap_err()
            .code,
        watane_host::CallCode::BadRequest
    );
    assert_eq!(
        harness.call("api.received", json!(null)).unwrap().value,
        json!(["Emma"])
    );
}

#[test]
fn s588_qualified_delivery_runs_as_each_named_provider() {
    let harness = Harness::open(&fixture("s588-dual"), Fakes::new()).unwrap();
    assert_eq!(
        harness
            .deliver("mods:alpha/events@0.1.0.added", json!(null))
            .unwrap()
            .value,
        json!("mod:alpha")
    );
    assert_eq!(
        harness
            .deliver("mods:beta/events@0.1.0.added", json!(null))
            .unwrap()
            .value,
        json!("mod:beta")
    );
}

#[test]
fn s588_ambiguous_short_delivery_names_the_ambiguity() {
    let harness = Harness::open(&fixture("s588-dual"), Fakes::new()).unwrap();
    let error = harness.deliver("events.added", json!(null)).unwrap_err();
    assert_eq!(error.code, watane_host::CallCode::NoFunction);
    assert!(error.message.contains("ambiguous"), "{error}");
}

#[test]
fn s588_unknown_provider_delivery_names_the_missing_subscription() {
    let harness = Harness::open(&fixture("s588-dual"), Fakes::new()).unwrap();
    let error = harness
        .deliver("mods:unknown/events@0.1.0.added", json!(null))
        .unwrap_err();
    assert_eq!(error.code, watane_host::CallCode::NoFunction);
    assert!(
        error
            .message
            .starts_with("unknown provider or subscription export"),
        "{error}"
    );
}

#[test]
fn s588_page_export_is_not_a_subscription() {
    let harness = Harness::open(&fixture("s588-dual"), Fakes::new()).unwrap();
    for name in ["mods:s588-dual/api@0.1.0.ping", "api.ping"] {
        let error = harness.deliver(name, json!(null)).unwrap_err();
        assert_eq!(error.code, watane_host::CallCode::NoFunction);
        assert!(
            error
                .message
                .starts_with(&format!("{name} is not a subscription export")),
            "{error}"
        );
    }
}

#[test]
fn ac10_s11_delivery_records_its_outbox_and_commits_state() {
    let harness = Harness::open(&fixture("loop-a"), Fakes::new()).unwrap();
    assert_eq!(
        harness.deliver("events.ping", json!({"n":1})).unwrap(),
        Outcome {
            value: json!({"ok":null}),
            events: vec![EventRecord {
                interface: "mods:loop-a/events@0.1.0".parse().unwrap(),
                function: "ping".into(),
                args: json!({"n":2})
            }],
            manages: vec![],
            requests: vec![],
        }
    );
    assert_eq!(
        harness.call("api.count", json!(null)).unwrap().value,
        json!(1)
    );
}
#[test]
fn regress_s449_account_send_plain_http_is_destination_not_trap() {
    let harness = Harness::open(&fixture("accounts-v2"), Fakes::new()).unwrap();
    let result = harness.call(
        "api.send",
        json!({"account":"openai","url":"http://api.openai.com/v1/responses",
            "method":"POST","body":""}),
    );
    assert_eq!(
        result
            .map(|outcome| outcome.value)
            .map_err(|error| format!("{error:?}")),
        Ok(json!("Error::Destination"))
    );
}
