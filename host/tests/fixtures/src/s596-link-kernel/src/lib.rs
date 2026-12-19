//! A kernel receives an identified Claude session through a provider mod link.
wit_bindgen::generate!({ path: "../../mods/s596-link-kernel/wit", world: "s596-link-kernel", generate_all });
struct Kernel;
impl exports::mods::s596_link_kernel::api::Guest for Kernel {
    async fn begin(launch: String) -> String {
        let identified = match mods::s596_link_provider::api::start(launch).await {
            Ok(value) => value,
            Err(error) => return format!("provider:{error}"),
        };
        let identity = identified.identity;
        let session = identified.session;
        let (mut events, _) = match session.events() {
            Ok(pair) => pair,
            Err(error) => return format!("events:{error:?}"),
        };
        let first = events
            .next()
            .await
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .unwrap_or_else(|| "no-event".into());
        format!("{identity}|{first}")
    }
    async fn begin_wrong(launch: String) -> String {
        match mods::s596_link_provider::api::start_wrong(launch).await {
            Ok(value) => format!("accepted:{}", value.identity),
            Err(error) => format!("rejected:{error}"),
        }
    }
}
export!(Kernel);
