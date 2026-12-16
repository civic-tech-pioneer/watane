//! Fixture holder reading a granted environment prefix (TECHNICAL 6.15).
wit_bindgen::generate!({ path: "../../mods/env-shelf/wit", world: "shelf", generate_all });
struct Guest;
impl exports::mods::shelf::items::Guest for Guest {
    fn all() -> Vec<String> {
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
    fn add(title: String) {
        let mut titles = Self::all();
        titles.push(title.clone());
        watane::host::state::put("items", titles.join("\n").as_bytes()).expect("state put");
        mods::shelf::events::added(&title).expect("event delivery");
    }
    fn add_then_fail(title: String) {
        Self::add(title);
        panic!("failed add");
    }
    fn who() -> String {
        watane::host::caller::who().expect("caller who")
    }
    fn scope() -> Option<String> { watane::host::caller::request_scope().expect("caller scope") }
    fn env_get(name: String) -> Option<String> { watane::host::env::get(&name).expect("environment get") }
    fn env_names() -> Vec<String> { watane::host::env::names().expect("environment names") }
}
export!(Guest);
