//! Origin client Y -> M -> workflow.

wit_bindgen::generate!({ path: "../../mods/wf-y/wit", world: "wf-y", generate_all });

struct Client;
impl exports::mods::wf_y::api::Guest for Client {
    async fn run(id: String, input: u32) -> String {
        mods::wf_middle::api::run(id, input).await
    }
    async fn kick(id: String, input: u32) -> String {
        mods::wf_middle::api::kick(id, input).await
    }
    async fn status(id: String) -> String {
        mods::wf_middle::api::status(id).await
    }
    async fn cancel(id: String) -> String {
        mods::wf_middle::api::cancel(id).await
    }
}

export!(Client);
