//! S443 user-sim fixture: a 0.2.0 mod that grows memory, writes stderr and puts large values.
wit_bindgen::generate!({ path: "../../mods/async-limits/wit", world: "async-limits", generate_all });
use std::sync::Mutex;
use watane::host::{refusal::Code, state};
static HOG: Mutex<Vec<Vec<u8>>> = Mutex::new(Vec::new());
struct Limits;
impl exports::mods::async_limits::api::Guest for Limits {
    async fn grow(mib: u32) -> u32 {
        let mut hog = HOG.lock().unwrap();
        hog.push(vec![1; (mib as usize) << 20]);
        hog.len() as u32
    }
    async fn say() -> u32 { eprintln!("a 0.2.0 mod writes a log line"); 5 }
    async fn put_n(n: u32) -> u32 {
        match state::put("n", &vec![0; n as usize]) {
            Ok(()) => 0,
            Err(state::StateError::Refused(Code::LimitStateSize)) => 1,
            Err(_) => 2,
        }
    }
    async fn quick() -> u32 { 42 }
}
export!(Limits);
