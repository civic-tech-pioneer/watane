//! Agent access fixture for host case 85 (TECHNICAL 19.7).
use watane::host::{agent_access, caller, state, timers};
use watane::host::agent_access::{Question, AccessError};
use watane::host::streams::{Item, Outcome, SinkOutcome};

wit_bindgen::generate!({ path: "../../mods/agent/wit", world: "agent", generate_all });
struct Guest;
fn error(error: AccessError) -> String {
    match error {
        AccessError::NotPage => "not-page",
        AccessError::NoMod => "no-mod",
        AccessError::TooLarge => "too-large",
        AccessError::TooMany => "too-many",
    }.into()
}
impl exports::mods::agent::api::Guest for Guest {
    fn manage() -> Result<String, String> { agent_access::ask(&Question::Manage).map_err(error) }
    fn allow(client: String, profile: String, reach: String) -> Result<String, String> {
        agent_access::ask(&Question::Allow((client, profile, reach))).map_err(error)
    }
    fn store(profile: String, text: String) -> Result<String, String> {
        agent_access::ask(&Question::Store((profile, text))).map_err(error)
    }
    fn remove(profile: String) -> Result<String, String> {
        agent_access::ask(&Question::Remove(profile)).map_err(error)
    }
    fn connection() -> Option<String> { caller::connection() }
    fn after() { timers::after("probe", 1).unwrap(); }
    fn read_result(stream: String) -> Option<String> {
        state::get(&stream).map(|bytes| String::from_utf8(bytes).unwrap())
    }
}
impl exports::watane::host::stream_sink::Guest for Guest {
    fn items(s: String, items: Vec<Item>) -> SinkOutcome {
        for item in items {
            state::put(&s, &item.body);
        }
        SinkOutcome::Taken
    }
    fn ended(s: String, outcome: Outcome) {
        let name = match outcome {
            Outcome::Closed => "closed".into(),
            Outcome::ConsentRefused(what) => format!("consent-refused:{what}"),
            other => format!("{other:?}"),
        };
        state::put(&format!("ended/{s}"), name.as_bytes());
    }
}
impl exports::watane::host::timer_sink::Guest for Guest {
    fn fired(_: String) {
        let answer = agent_access::ask(&Question::Manage).map_err(error).err().unwrap();
        state::put("timer-result", answer.as_bytes());
    }
}
export!(Guest);
