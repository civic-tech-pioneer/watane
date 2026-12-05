//! Fixture for P17: a collect subscriber that signs (TECHNICAL 6.12, 6.3).
wit_bindgen::generate!({ path: "../../mods/signer-item/wit", world: "signer-item", generate_all });
struct Guest;
impl exports::mods::menu::menu::Guest for Guest {
    fn ask() -> Vec<String> {
        vec![show_signed(watane::host::identity_sign::sign("attitudes/vote", b"yes"))]
    }
    fn clicked(_id: String) {}
}

fn error_text(error: watane::host::identity_sign::Error) -> &'static str {
    use watane::host::identity_sign::Error;
    match error {
        Error::NoApp => "no-app",
        Error::NoIdentity => "no-identity",
        Error::OwnHeadUnconfirmed => "own-head-unconfirmed",
        Error::Compromised => "compromised",
        Error::Refused => "refused",
        Error::Unavailable => "unavailable",
        Error::InvalidRequest => "invalid-request",
    }
}
fn show_signed(result: Result<watane::host::identity_sign::Signed, watane::host::identity_sign::Error>) -> String {
    match result {
        Ok(signed) => format!(
            "{{\"ok\":{{\"asker\":\"{}\",\"signature\":[{}]}}}}",
            signed.asker,
            signed.signature.iter().map(u8::to_string).collect::<Vec<_>>().join(",")
        ),
        Err(error) => format!("{{\"err\":\"{}\"}}", error_text(error)),
    }
}
export!(Guest);
