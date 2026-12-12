//! Async source with a typed event outlet (TECHNICAL 9.2).
wit_bindgen::generate!({ path: "../../mods/s466-source/wit", world: "s466-source", generate_all });

struct Guest;
impl exports::mods::s466_source::api::Guest for Guest {
    async fn emit(value: u32) -> u32 {
        mods::s466_source::changes::counted(value)
            .await
            .expect("source event");
        value
    }
    async fn add() -> u32 {
        let n = Self::count().await + 1;
        watane::host::state::put("n", &n.to_le_bytes()).expect("source put");
        mods::s466_source::changes::counted(n)
            .await
            .expect("source event");
        n
    }
    async fn count() -> u32 {
        let bytes = watane::host::state::get("n").expect("source get");
        bytes
            .map(|b| u32::from_le_bytes(b.try_into().expect("count bytes")))
            .unwrap_or(0)
    }
}
export!(Guest);
