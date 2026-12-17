wit_bindgen::generate!({ path: "../../report/wit", world: "report", generate_all });
struct Mod;
impl exports::mods::report::api::Guest for Mod { async fn total() -> u32 { mods::stats::api::result().await } }
export!(Mod);
