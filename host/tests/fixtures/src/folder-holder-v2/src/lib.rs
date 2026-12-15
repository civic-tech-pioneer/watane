//! P16 host-made folder fixture (TECHNICAL 6.13).
wit_bindgen::generate!({ path: "../../mods/folder-holder-v2/wit", world: "folder-holder-v2", generate_all });
struct Guest;
impl exports::mods::folder_holder_v2::api::Guest for Guest {
    fn read(path: String) -> String {
        match watane::host::picked_folder::read(&path) {
            Ok(bytes) => format!("{{\"ok\":[{}]}}", bytes.iter().map(u8::to_string).collect::<Vec<_>>().join(",")),
            Err(error) => format!("{{\"err\":\"{}\"}}", error_text(error)),
        }
    }
    fn write(path: String, bytes: Vec<u8>) -> String {
        match watane::host::picked_folder::write(&path, &bytes) {
            Ok(()) => "{\"ok\":null}".into(),
            Err(error) => format!("{{\"err\":\"{}\"}}", error_text(error)),
        }
    }
    fn list(path: String) -> String {
        match watane::host::picked_folder::list(&path) {
            Ok(names) => format!("{{\"ok\":[{}]}}", names.iter().map(|n| format!("\"{n}\"")).collect::<Vec<_>>().join(",")),
            Err(error) => format!("{{\"err\":\"{}\"}}", error_text(error)),
        }
    }
}
fn error_text(error: watane::host::picked_folder::Error) -> &'static str {
    use watane::host::picked_folder::Error;
    match error {
        Error::BadPath => "bad-path", Error::OutsideRoot => "outside-root", Error::NotFound => "not-found",
        Error::NotRegular => "not-regular", Error::TooLarge => "too-large", Error::Exists => "exists",
        Error::NotEmpty => "not-empty", Error::Io => "io", Error::Refused(_) => "refused",
    }
}
export!(Guest);
