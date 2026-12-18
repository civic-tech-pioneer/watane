wit_bindgen::generate!({ path: "../../mods/recs/wit", world: "recs", generate_all });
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
}
impl exports::mods::shelf::events::Guest for Guest {
    async fn added(title: String) -> Result<(), watane::host::refusal::Code> {
        let mut titles = <Self as exports::mods::recs::api::Guest>::received().await;
        let hold = title == "__S579_STUCK_SUBSCRIBER__";
        titles.push(title);
        watane::host::state::put("received", titles.join("\n").as_bytes()).expect("state put");
        if hold {
            // The test observes this committed entry, then disables the
            // subscriber to release its in-flight delivery.
            watane::host::state::commit().expect("entry commit");
            std::future::pending::<()>().await;
        }
        Ok(())
    }
}
export!(Guest);
