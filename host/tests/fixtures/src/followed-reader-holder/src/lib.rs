//! P21 fixture that asks the followed-read host interface (TECHNICAL 6.14).
wit_bindgen::generate!({ path: "../../mods/followed-reader-holder/wit", world: "reader", generate_all });
struct Guest;
impl exports::mods::followed_reader_holder::api::Guest for Guest {
    fn read(key: String, path: String) -> String {
        match watane::host::followed_read::get(&key, &path) {
            Ok(response) => format!("{}:{}", response.status, String::from_utf8_lossy(&response.body)),
            Err(error) => format!("error:{}", error_text(error)),
        }
    }
}
fn error_text(error: watane::host::followed_read::Error) -> &'static str {
    use watane::host::followed_read::Error;
    match error {
        Error::NoApp => "no-app",
        Error::Unavailable => "unavailable",
        Error::NotEligible => "not-eligible",
        Error::InvalidBase => "invalid-base",
        Error::InvalidPath => "invalid-path",
        Error::TooLarge => "too-large",
        Error::Timeout => "timeout",
        Error::Failed => "failed",
        Error::Refused(_) => "refused",
    }
}
export!(Guest);
