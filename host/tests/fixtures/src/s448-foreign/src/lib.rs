wit_bindgen::generate!({ path: "../../mods/s448-foreign/wit", world: "s448-foreign", generate_all });
struct Foreign;
impl exports::mods::s448_foreign::api::Guest for Foreign {
    async fn try_forward(launch: String) -> String {
        match mods::s448_client::api::relay(launch).await {
            Ok(_) => "moved twice".into(),
            Err(error) => format!("refused:{error}"),
        }
    }
}
export!(Foreign);
