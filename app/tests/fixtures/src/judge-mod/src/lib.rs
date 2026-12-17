//! Declared judge fixture that holds an HTTP grant without Claude Code (TECHNICAL 19.6).
wit_bindgen::generate!({ path: "../../judge-mod/wit", world: "https", generate_all });
struct Mod;
impl exports::mods::https::api::Guest for Mod {
    async fn ping() -> u32 { 1 }
}
export!(Mod);
