wit_bindgen::generate!({ path: "../../report/wit", world: "report", generate_all });
struct Mod;
impl exports::mods::report::api::Guest for Mod { fn total() -> u32 { mods::stats::api::result() } }
export!(Mod);
