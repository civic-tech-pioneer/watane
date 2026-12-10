wit_bindgen::generate!({ path: "../../mods/s448-signer/wit", world: "s448-signer", generate_all });
struct Signer;
impl exports::mods::s448_signer::api::Guest for Signer {
    async fn sign() -> String {
        format!("{:?}", watane::host::identity_sign::sign("attitudes/vote".into(), b"yes".to_vec()).await)
    }
    async fn quick() -> u32 { 42 }
}
export!(Signer);
