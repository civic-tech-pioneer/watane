//! Fixture for P17: a mod that calls the holder, which signs (TECHNICAL 6.12, 6.3).
wit_bindgen::generate!({ path: "../../mods/signer-caller/wit", world: "signer-caller", generate_all });
struct Guest;
impl exports::mods::signer_caller::api::Guest for Guest {
    async fn run() -> String {
        mods::signer_holder::api::sign("attitudes/vote".into(), b"yes".to_vec()).await
    }
}
export!(Guest);
