wit_bindgen::generate!({ path: "../../mods/async-bad-refusal/wit", world: "async-bad-refusal", generate_all });

struct Guest;

impl exports::mods::async_bad_refusal::api::Guest for Guest {
    async fn refuse_state() -> u32 {
        let _ = watane::host::state::put("too-large", &[1, 2]);
        1
    }

    async fn quick() -> u32 { 42 }
}

export!(Guest);
