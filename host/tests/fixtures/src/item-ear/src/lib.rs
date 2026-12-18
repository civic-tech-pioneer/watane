wit_bindgen::generate!({ path: "../../mods/item-ear/wit", world: "item-ear", generate_all });
struct Guest;
fn heard() -> Vec<String> {
    watane::host::state::get("heard")
        .expect("state get")
        .map(|bytes| {
            String::from_utf8(bytes)
                .expect("heard utf8")
                .lines()
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}
impl exports::mods::item_ear::api::Guest for Guest {
    async fn heard() -> Vec<String> {
        heard()
    }
}
impl exports::mods::item_loud::loud::Guest for Guest {
    async fn noted(marker: String) -> Result<(), watane::host::refusal::Code> {
        let mut history = heard();
        history.push(marker);
        watane::host::state::put("heard", history.join("\n").as_bytes()).expect("state put");
        Ok(())
    }
}
export!(Guest);
