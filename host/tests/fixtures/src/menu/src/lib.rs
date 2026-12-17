wit_bindgen::generate!({ path: "../../mods/menu/wit", world: "shell", generate_all });
struct Guest;
impl exports::mods::menu::api::Guest for Guest {
    async fn items() -> Vec<String> {
        mods::menu::menu::ask().await.expect("collect")
    }
    async fn ping() -> String {
        "pong".into()
    }
    async fn click(id: String) {
        mods::menu::menu::clicked(id).await.expect("event delivery");
    }
}
export!(Guest);
