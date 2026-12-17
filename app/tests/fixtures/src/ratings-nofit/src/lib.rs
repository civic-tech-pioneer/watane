wit_bindgen::generate!({ path: "../../ratings-nofit/wit", world: "ratings", generate_all });
struct Mod;
impl exports::mods::ratings::other::Guest for Mod {
    async fn score() -> u32 {
        let count: u32 = watane::host::state::get("calls").unwrap().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(0) + 1;
        watane::host::state::put("calls", &serde_json::to_vec(&count).unwrap()).unwrap();
        count
    }
}
export!(Mod);
