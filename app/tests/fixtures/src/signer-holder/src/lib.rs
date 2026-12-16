//! Fixture for P17 identity signing (host TECHNICAL 6.12): reads the key and asks for one signature.
wit_bindgen::generate!({ path: "../../signer-holder/wit", world: "signer-holder", generate_all });
struct Guest;
impl exports::mods::signer_holder::api::Guest for Guest {
    async fn key() -> String {
        match watane::host::identity_sign::own_public_key() {
            Ok(key) => format!("{{\"ok\":\"{key}\"}}"),
            Err(error) => format!("{{\"err\":\"{}\"}}", error_text(error)),
        }
    }
    async fn sign(purpose: String, bytes: Vec<u8>) -> String {
        show_signed(watane::host::identity_sign::sign(purpose, bytes).await)
    }
    #[allow(clippy::empty_loop)]
    async fn spin() {
        loop {}
    }
    /// One signature, then a spin: the consent wait pauses the clock only while it waits.
    #[allow(clippy::empty_loop)]
    async fn sign_spin() {
        let _ = watane::host::identity_sign::sign("attitudes/vote".into(), b"yes".to_vec()).await;
        loop {}
    }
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
        Error::HostRefused(_) => "host-refused",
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
