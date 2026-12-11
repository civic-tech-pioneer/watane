//! Initial M arms a timer under W's origin; the package is then updated.

wit_bindgen::generate!({ path: "../../mods/wf-m-initial/wit", world: "wf-middle", generate_all });

struct M;
impl exports::mods::wf_middle::api::Guest for M {
    async fn arm() -> String {
        watane::host::timers::after("to-w", 0).expect("arm timer");
        "armed".into()
    }
}
export!(M);
