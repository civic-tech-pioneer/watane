//! Two same-named provider subscriptions for Harness delivery tests (TECHNICAL 2.6).
wit_bindgen::generate!({ path: "../../mods/s588-dual/wit", world: "s588-dual", generate_all });
struct Guest;
impl exports::mods::alpha::events::Guest for Guest {
    async fn added() -> String {
        watane::host::caller::who().expect("caller")
    }
}
impl exports::mods::beta::events::Guest for Guest {
    async fn added() -> String {
        watane::host::caller::who().expect("caller")
    }
}
impl exports::mods::s588_dual::api::Guest for Guest {
    async fn ping() -> String {
        "page".into()
    }
}
export!(Guest);
