wit_bindgen::generate!({ path: "../../recommendations/wit", world: "recommendations", generate_all });
struct Mod;
use watane::host::state;
impl exports::mods::recommendations::api::Guest for Mod {
    async fn all() -> Vec<String> {
        mods::reading_list::books::all().await
    }
    async fn list() -> Vec<String> {
        mods::reading_list::books::list().await
    }
    async fn received() -> Vec<String> {
        state::get("received")
            .expect("state get")
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }
}
impl exports::mods::reading_list::events::Guest for Mod {
    async fn added(title: String) -> Result<(), watane::host::refusal::Code> {
        let mut titles = <Self as exports::mods::recommendations::api::Guest>::received().await;
        titles.push(title.clone());
        state::put("received", &serde_json::to_vec(&titles).unwrap()).expect("state put");
        mods::recommendations::changes::received(title).await?;
        Ok(())
    }
}
export!(Mod);
