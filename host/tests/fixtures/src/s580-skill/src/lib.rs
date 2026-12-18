//! Skill consent WIT probe (host agent TECHNICAL 19.7).
wit_bindgen::generate!({ path: "../../mods/s580-skill/wit", world: "agent", generate_all });

struct Agent;
static POST_CANCEL_STARTED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static POST_CANCEL_AWOKE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static POST_CANCEL_DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static POST_CANCEL_RESULT: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
impl exports::mods::agent::api::Guest for Agent {
    async fn ask_manage() -> wit_bindgen::rt::async_support::StreamReader<Vec<u8>> {
        watane::host::agent_access::ask(watane::host::agent_access::Question::Manage)
            .await
            .expect("manage ask")
    }
    async fn ask_skill_store(
        name: String,
        summary: String,
    ) -> wit_bindgen::rt::async_support::StreamReader<Vec<u8>> {
        watane::host::agent_access::ask(watane::host::agent_access::Question::SkillStore((
            name, summary,
        )))
        .await
        .expect("skill store ask")
    }
    async fn ask_skill_remove(
        name: String,
    ) -> wit_bindgen::rt::async_support::StreamReader<Vec<u8>> {
        watane::host::agent_access::ask(watane::host::agent_access::Question::SkillRemove(name))
            .await
            .expect("skill remove ask")
    }
    async fn skill_store_error(name: String, summary: String) -> String {
        format!(
            "{:?}",
            watane::host::agent_access::ask(watane::host::agent_access::Question::SkillStore((
                name, summary
            )))
            .await
        )
    }
    async fn post_cancel_ask() -> wit_bindgen::rt::async_support::StreamReader<Vec<u8>> {
        POST_CANCEL_STARTED.store(false, std::sync::atomic::Ordering::SeqCst);
        POST_CANCEL_DONE.store(false, std::sync::atomic::Ordering::SeqCst);
        let (writer, reader) = wit_stream::new();
        drop(wit_bindgen::rt::async_support::spawn_local(async move {
            let mut writer = writer;
            let _ = writer.write_one(vec![1]).await;
            POST_CANCEL_STARTED.store(true, std::sync::atomic::Ordering::SeqCst);
            watane::host::caller::on_cancel().await;
            POST_CANCEL_AWOKE.store(true, std::sync::atomic::Ordering::SeqCst);
            let answer =
                watane::host::agent_access::ask(watane::host::agent_access::Question::Manage).await;
            *POST_CANCEL_RESULT.lock().expect("result lock") = format!("{answer:?}");
            POST_CANCEL_DONE.store(true, std::sync::atomic::Ordering::SeqCst);
        }));
        reader
    }
    async fn post_cancel_started() -> bool {
        POST_CANCEL_STARTED.load(std::sync::atomic::Ordering::SeqCst)
    }
    async fn post_cancel_awoke() -> bool {
        POST_CANCEL_AWOKE.load(std::sync::atomic::Ordering::SeqCst)
    }
    async fn post_cancel_done() -> bool {
        POST_CANCEL_DONE.load(std::sync::atomic::Ordering::SeqCst)
    }
    async fn post_cancel_result() -> String {
        POST_CANCEL_RESULT.lock().expect("result lock").clone()
    }
}
export!(Agent);
