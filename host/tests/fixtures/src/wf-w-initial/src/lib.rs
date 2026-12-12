//! Initial W -> M link before W becomes the workflow provider.

wit_bindgen::generate!({ path: "../../mods/wf-w-initial/wit", world: "wf-provider", generate_all });

struct W;
impl exports::mods::wf_provider::api::Guest for W {
    async fn arm() -> String {
        mods::wf_middle::api::arm().await
    }
}
export!(W);
