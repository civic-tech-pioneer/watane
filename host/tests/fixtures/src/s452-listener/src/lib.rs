//! S452 subscription fixture answering an own collect (TECHNICAL 9.4).
wit_bindgen::generate!({ path: "../../mods/s452-listener/wit", world: "s452-listener", generate_all });

struct Guest;

impl exports::mods::s452_offers::offers::Guest for Guest {
    fn proposed(id: String) -> Result<(), watane::host::refusal::Code> {
        watane::host::state::put("last", id.as_bytes()).expect("listener state put");
        Ok(())
    }

    fn collect() -> Result<Vec<String>, watane::host::refusal::Code> {
        Ok(vec!["a".into(), "b".into()])
    }
}

impl exports::mods::s452_listener::api::Guest for Guest {
    async fn received() -> Option<String> {
        watane::host::state::get("last")
            .expect("listener state get")
            .map(|bytes| String::from_utf8(bytes).expect("utf8 event id"))
    }
}

export!(Guest);
