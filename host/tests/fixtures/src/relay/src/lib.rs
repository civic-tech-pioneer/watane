//! Timer and caller fixture for the 0.2.0 host imports.
wit_bindgen::generate!({ path: "../../mods/relay/wit", world: "relay", generate_all });

struct Guest;

fn lines(key: &str) -> Vec<String> {
    watane::host::state::get(key)
        .expect("state get")
        .map(|v| String::from_utf8(v).expect("utf8"))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

fn add_line(key: &str, line: String) {
    let mut all = lines(key);
    all.push(line);
    watane::host::state::put(key, all.join("\n").as_bytes()).expect("state put");
}

impl exports::mods::relay::api::Guest for Guest {
    async fn after(id: String, ms: u64) -> Result<(), String> {
        watane::host::timers::after(&id, ms).map_err(|e| match e {
            watane::host::timers::TimerError::TooMany => "too-many".into(),
            watane::host::timers::TimerError::BadId => "bad-id".into(),
            watane::host::timers::TimerError::BadDelay => "bad-delay".into(),
            watane::host::timers::TimerError::Refused(code) => format!("refused:{code:?}"),
        })
    }

    async fn cancel_timer(id: String) {
        watane::host::timers::cancel(&id).expect("timer cancel");
    }

    async fn after_then_fail(id: String, ms: u64) {
        let _ = watane::host::timers::after(&id, ms);
        panic!("failed after");
    }

    async fn fired() -> Vec<String> {
        lines("fired")
    }

    async fn who() -> String {
        watane::host::caller::identity().expect("caller identity")
    }

    async fn firing_origin() -> Option<String> {
        watane::host::timers::firing_origin().expect("firing origin")
    }

    async fn firing_context() -> Vec<String> {
        lines("firing-context")
    }
}

impl exports::watane::host::timer_sink::Guest for Guest {
    async fn fired(id: String) {
        if id == "origin-probe" {
            let origin = watane::host::timers::firing_origin().expect("firing origin");
            let nested = mods::latch::api::firing_origin().await;
            let caller = watane::host::caller::identity().expect("caller identity");
            add_line("firing-context", format!("{origin:?} {nested:?} {caller}"));
        }
        add_line("fired", id);
    }
}

export!(Guest);
