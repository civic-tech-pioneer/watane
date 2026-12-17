//! Fixture consumer calling the scoped provider (TECHNICAL 6.15).
wit_bindgen::generate!({ path: "../../mods/scope-recs/wit", world: "recs", generate_all });
struct Guest;
impl exports::mods::recs::api::Guest for Guest {
    async fn suggest() -> String {
        let title = mods::shelf::items::all().await
            .first()
            .cloned()
            .unwrap_or_default();
        mods::recs::events::suggested(title.clone()).await.expect("event delivery");
        title
    }
    async fn received() -> Vec<String> {
        watane::host::state::get("received").expect("state get")
            .map(|v| {
                String::from_utf8(v)
                    .unwrap()
                    .lines()
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default()
    }
    async fn ping() -> String {
        "pong".into()
    }
    async fn who_of_shelf() -> String {
        mods::shelf::items::who().await
    }
    async fn scope_of_shelf() -> Option<String> { mods::shelf::items::scope().await }
}
impl exports::mods::shelf::events::Guest for Guest {
    async fn added(title: String) -> Result<(), watane::host::refusal::Code> {
        let mut titles = <Self as exports::mods::recs::api::Guest>::received().await;
        titles.push(title);
        watane::host::state::put("received", titles.join("\n").as_bytes()).expect("state put");
        Ok(())
    }
}
export!(Guest);
