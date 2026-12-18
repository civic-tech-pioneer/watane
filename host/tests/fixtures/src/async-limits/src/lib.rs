//! S443 user-sim fixture: a 0.2.0 mod that grows memory, writes stderr and puts large values.
wit_bindgen::generate!({ path: "../../mods/async-limits/wit", world: "async-limits", generate_all });
use std::sync::Mutex;
use watane::host::refusal::Code;
use watane::host::state;
static HOG: Mutex<Vec<Vec<u8>>> = Mutex::new(Vec::new());
struct Limits;
impl exports::mods::async_limits::api::Guest for Limits {
    async fn grow(mib: u32) -> u32 {
        let mut hog = HOG.lock().unwrap();
        hog.push(vec![1; (mib as usize) << 20]);
        hog.len() as u32
    }
    async fn say() -> u32 {
        eprintln!("a 0.2.0 mod writes a log line");
        5
    }
    async fn put_n(n: u32) -> u32 {
        match state::put("n", &vec![0; n as usize]) {
            Ok(()) => 0,
            Err(state::StateError::Refused(Code::LimitStateSize)) => 1,
            Err(_) => 2,
        }
    }
    async fn put_twice(n: u32) -> String {
        let value = vec![7; n as usize];
        state::put("first", &value).expect("first write fits");
        // The host fails the call on the second put, before guest code can observe its error.
        match state::put("second", &value) {
            Err(state::StateError::Refused(Code::LimitStateSize)) => "LimitStateSize".into(),
            other => format!("unexpected: {other:?}"),
        }
    }
    async fn first_size() -> u32 {
        state::get("first")
            .expect("first read")
            .map_or(0, |v| v.len() as u32)
    }
    async fn n_size() -> u32 {
        state::get("n")
            .expect("n read")
            .map_or(0, |v| v.len() as u32)
    }
    async fn quick() -> u32 {
        42
    }
}
export!(Limits);
