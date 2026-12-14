//! Async subscriber that awaits its event source (TECHNICAL 9.2).
wit_bindgen::generate!({ path: "../../mods/s466-listener/wit", world: "s466-listener", generate_all });
use std::sync::atomic::{AtomicBool, Ordering};
use wit_bindgen::rt::async_support::{spawn_local, yield_async};

static RELEASE: AtomicBool = AtomicBool::new(false);

async fn after_root_return() {
    while !RELEASE.load(Ordering::Acquire) {
        yield_async().await;
    }
}

struct Guest;
impl exports::mods::s466_listener::api::Guest for Guest {
    async fn trigger() -> u32 {
        if Self::heard().await.contains(&98) {
            drop(spawn_local(async {
                after_root_return().await;
                mods::s466_source::api::emit(7).await;
            }));
            return 0;
        }
        // The sentinel asks the fixture to let the export return before the
        // linked write. It exercises the task group kept after task.return.
        if Self::heard().await.contains(&99) {
            drop(spawn_local(async {
                after_root_return().await;
                mods::s466_source::api::add().await;
            }));
            return 0;
        }
        mods::s466_source::api::add().await
    }
    async fn release() {
        RELEASE.store(true, Ordering::Release);
    }
    async fn heard() -> Vec<u32> {
        watane::host::state::get("heard")
            .expect("heard get")
            .unwrap_or_default()
            .chunks_exact(4)
            .map(|b| u32::from_le_bytes(b.try_into().expect("heard bytes")))
            .collect()
    }
}
impl exports::mods::s466_source::changes::Guest for Guest {
    async fn counted(value: u32) -> Result<(), watane::host::refusal::Code> {
        let actual = mods::s466_source::api::count().await;
        if value <= 2 && actual != value {
            return Err(watane::host::refusal::Code::Conflict);
        }
        let mut bytes = watane::host::state::get("heard")
            .expect("heard get")
            .unwrap_or_default();
        bytes.extend(value.to_le_bytes());
        watane::host::state::put("heard", &bytes).expect("heard put");
        Ok(())
    }
}
export!(Guest);
