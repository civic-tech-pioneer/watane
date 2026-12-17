//! Timer adversary fixture on watane:host@0.2.0.
wit_bindgen::generate!({ path: "../../mods/advo/wit", world: "advo", generate_all });
struct Guest;

fn sleep(ms: u64) {
    std::thread::sleep(std::time::Duration::from_millis(ms));
}
fn get(key: &str) -> Option<Vec<u8>> {
    watane::host::state::get(key).expect("state get")
}
fn put(key: &str, value: &[u8]) {
    watane::host::state::put(key, value).expect("state put");
}
fn fired_list() -> Vec<String> {
    get("fired")
        .map(|v| {
            String::from_utf8(v)
                .expect("utf8")
                .lines()
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}
impl exports::mods::advo::api::Guest for Guest {
    async fn done() -> bool {
        get("done").is_some()
    }
    async fn after(id: String, ms: u64) -> Result<(), String> {
        watane::host::timers::after(&id, ms).map_err(|error| format!("{error:?}"))
    }
    async fn cancel_slowly(id: String) {
        let ms = get("slow").map_or(800, |v| u64::from_le_bytes(v.try_into().expect("u64")));
        sleep(ms);
        watane::host::timers::cancel(&id).expect("timer cancel");
        put("spun", &ms.to_le_bytes());
    }
    async fn fired() -> Vec<String> {
        fired_list()
    }
    async fn try_after(id: String, ms: u64) -> String {
        match watane::host::timers::after(&id, ms) {
            Ok(()) => "ok".into(),
            Err(error) => format!("{error:?}"),
        }
    }
    async fn sleep_then_after(id: String, ms: u64, sleep_ms: u64) -> String {
        sleep(sleep_ms);
        Self::try_after(id, ms).await
    }
    async fn after_many(n: u32, ms: u64) {
        for i in 0..n {
            watane::host::timers::after(&format!("t{i}"), ms).expect("timer after");
        }
    }
    async fn set_slow(ms: u64) {
        put("slow", &ms.to_le_bytes());
    }
}
impl exports::watane::host::timer_sink::Guest for Guest {
    async fn fired(id: String) {
        if id == "probe" {
            let _ = watane::host::timers::after("leak2", 3_600_000);
        }
        let mut all = fired_list();
        all.push(id);
        put("fired", all.join("\n").as_bytes());
    }
}
export!(Guest);
