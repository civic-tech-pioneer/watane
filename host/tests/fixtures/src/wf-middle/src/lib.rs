//! A middle mod that calls a provider's durable workflow (TECHNICAL 6.6).

wit_bindgen::generate!({ path: "../../mods/wf-middle/wit", world: "wf-middle", generate_all });

struct Middle;
impl exports::mods::wf_middle::api::Guest for Middle {
    async fn run(id: String, input: u32) -> String {
        let future =
            watane::workflow::workflow::start("review".into(), id, input.to_string().into_bytes())
                .await;
        match future.await {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(error) => format!("ERR:{error:?}"),
        }
    }
    async fn kick(id: String, input: u32) -> String {
        let future =
            watane::workflow::workflow::start("review".into(), id, input.to_string().into_bytes())
                .await;
        drop(future);
        "recorded".into()
    }
    async fn status(id: String) -> String {
        format!("{:?}", watane::workflow::workflow::status("review", &id))
    }
    async fn cancel(id: String) -> String {
        match watane::workflow::workflow::cancel("review".into(), id).await {
            Ok(()) => "cancelled".into(),
            Err(error) => format!("ERR:{error:?}"),
        }
    }
}

export!(Middle);
