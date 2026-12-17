wit_bindgen::generate!({ path: "../../mods/s574-host-info/wit", world: "s574-host-info", generate_all });
struct Guest;
impl exports::mods::s574_host_info::api::Guest for Guest {
    async fn generation() -> u64 {
        watane::host::host_info::generation().expect("generation")
    }
    async fn start(launch: String) -> String {
        match watane::host::claude_code::start(&launch) {
            Ok(starting) => match starting.session.await {
                Ok(_session) => "started".into(),
                Err(error) => format!("{error:?}"),
            },
            Err(error) => format!("{error:?}"),
        }
    }
}
export!(Guest);
