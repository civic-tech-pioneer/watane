//! S452 subscription fixture answering an own collect (TECHNICAL 9.4).
wit_bindgen::generate!({ path: "../../mods/adv-s452-emptb/wit", world: "adv-s452-emptb", generate_all });

struct Guest;

use std::sync::atomic::{AtomicU32, Ordering};
static BUMPS: AtomicU32 = AtomicU32::new(0);

impl exports::mods::s452_offers::offers::Guest for Guest {
    fn proposed(id: String) -> Result<(), watane::host::refusal::Code> {
        watane::host::state::put("last", id.as_bytes()).expect("listener state put");
        if id == "no" {
            return Err(watane::host::refusal::Code::Conflict);
        }
        Ok(())
    }

    fn collect() -> Result<Vec<String>, watane::host::refusal::Code> {
        if watane::host::state::get("refuse-collect")
            .expect("listener state get")
            .as_deref()
            == Some(b"true")
        {
            return Err(watane::host::refusal::Code::Trap);
        }
        Ok(vec![String::new(); 1_700_000])
    }
}

impl exports::mods::adv_s452_emptb::api::Guest for Guest {
    async fn bump() -> u32 {
        BUMPS.fetch_add(1, Ordering::SeqCst) + 1
    }

    async fn refuse_collect(value: bool) {
        watane::host::state::put("refuse-collect", value.to_string().as_bytes())
            .expect("listener state put");
    }

    async fn received() -> Option<String> {
        watane::host::state::get("last")
            .expect("listener state get")
            .map(|bytes| String::from_utf8(bytes).expect("utf8 event id"))
    }
}

export!(Guest);
