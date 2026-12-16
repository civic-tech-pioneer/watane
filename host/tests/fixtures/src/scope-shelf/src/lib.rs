//! Fixture provider exposing the approved caller scope (TECHNICAL 6.15).
wit_bindgen::generate!({ path: "../../mods/scope-shelf/wit", world: "shelf", generate_all });
struct Guest;
impl exports::mods::shelf::items::Guest for Guest {
    async fn all() -> Vec<String> {
        watane::host::state::get("items").expect("state get")
            .map(|v| {
                String::from_utf8(v)
                    .unwrap()
                    .lines()
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default()
    }
    async fn add(title: String) {
        let mut titles = Self::all().await;
        titles.push(title.clone());
        watane::host::state::put("items", titles.join("\n").as_bytes()).expect("state put");
        mods::shelf::events::added(title).await.expect("event delivery");
    }
    async fn add_then_fail(title: String) {
        Self::add(title).await;
        panic!("failed add");
    }
    async fn who() -> String {
        watane::host::caller::who().expect("caller who")
    }
    async fn scope() -> Option<String> { watane::host::caller::request_scope().expect("caller scope") }
}
export!(Guest);
