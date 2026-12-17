//! A 0.2.0 Claude fixture whose page stream carries consent progress, events and its end.
wit_bindgen::generate!({ path: "../../mods/claude/wit", world: "claude", generate_all });

use wit_bindgen::rt::async_support::{StreamReader, spawn_local};

struct Claude;

impl exports::mods::claude::api::Guest for Claude {
    async fn start(launch: String) -> StreamReader<Vec<u8>> {
        let (mut writer, reader) = wit_stream::new();
        drop(spawn_local(async move {
            let starting = match watane::host::claude_code::start(&launch) {
                Ok(starting) => starting,
                Err(error) => {
                    let _ = writer
                        .write_one(format!("end:{error:?}").into_bytes())
                        .await;
                    return;
                }
            };
            let mut progress = starting.progress;
            while let Some(watane::host::claude_types::Progress::ConsentPending(what)) =
                progress.next().await
            {
                if writer
                    .write_one(format!("consent-pending:{what}").into_bytes())
                    .await
                    .is_some()
                {
                    return;
                }
            }
            let session = match starting.session.await {
                Ok(session) => session,
                Err(watane::host::claude_types::StartError::ConsentRefused(what)) => {
                    let _ = writer
                        .write_one(format!("end:consent-refused({what})").into_bytes())
                        .await;
                    return;
                }
                Err(error) => {
                    let _ = writer
                        .write_one(format!("end:{error:?}").into_bytes())
                        .await;
                    return;
                }
            };
            let (mut events, ended) = match session.events() {
                Ok(pair) => pair,
                Err(error) => {
                    let _ = writer
                        .write_one(format!("end:{error:?}").into_bytes())
                        .await;
                    return;
                }
            };
            while let Some(item) = events.next().await {
                if writer.write_one(item).await.is_some() {
                    return;
                }
            }
            let reason = match ended.await {
                Err(watane::host::claude_types::End::Gone) => "gone".to_owned(),
                Err(watane::host::claude_types::End::ConsentRefused(what)) => {
                    format!("consent-refused({what})")
                }
                Ok(()) => "closed".to_owned(),
                other => format!("{other:?}"),
            };
            let _ = writer.write_one(format!("end:{reason}").into_bytes()).await;
        }));
        reader
    }
}

export!(Claude);
