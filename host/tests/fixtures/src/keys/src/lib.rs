//! Fixture for followed keys host calls (TECHNICAL 6.11).
wit_bindgen::generate!({ path: "../../mods/keys/wit", world: "keys", generate_all });
struct Guest;
impl exports::mods::keys::api::Guest for Guest {
    fn read() -> String {
        match watane::host::followed_keys::list() {
            Ok(keys) => keys.into_iter().map(|k| format!("{}|{}|{}", k.key, k.location.unwrap_or_default(), k.compromised)).collect::<Vec<_>>().join(","),
            Err(error) => format!("error:{error:?}"),
        }
    }
}
export!(Guest);
