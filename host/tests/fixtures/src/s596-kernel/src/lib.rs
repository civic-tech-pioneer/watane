//! C-session contract guest: two OpenAI-style tool sessions and one fake Claude start.

wit_bindgen::generate!({ path: "../../mods/s596-kernel/wit", world: "s596-kernel", generate_all });

struct Kernel;
static HELD: std::sync::Mutex<
    Option<(
        watane::host::agent_tools::Toolset,
        watane::host::claude_session::Session,
    )>,
> = std::sync::Mutex::new(None);

async fn tools() -> watane::host::agent_tools::Toolset {
    watane::host::agent_tools::open(&["t".into()])
        .expect("open t")
        .toolset
        .await
        .expect("consented t")
}

impl exports::mods::s596_kernel::api::Guest for Kernel {
    async fn openai_sessions() -> String {
        let toolset = tools().await;
        let first = toolset.open_session().expect("first session tools");
        let second = toolset.open_session().expect("second session tools");
        let first_id = first.identity().expect("first identity");
        let second_id = second.identity().expect("second identity");
        let first_call = first
            .call("1".into(), "tool_api_who".into(), "{}".into())
            .await
            .expect("first call");
        let first_again = first
            .call("2".into(), "tool_api_who".into(), "{}".into())
            .await
            .expect("first again");
        let second_call = second
            .call("3".into(), "tool_api_who".into(), "{}".into())
            .await
            .expect("second call");
        let refused = first
            .call("4".into(), "toolbox_api_spin".into(), r#"{"ms":1}"#.into())
            .await;
        format!("{first_id}|{second_id}|{first_call}|{first_again}|{second_call}|{refused:?}")
    }

    async fn openai_nested() -> String {
        let toolset = tools().await;
        let session = toolset.open_session().expect("session tools");
        let identity = session.identity().expect("identity");
        let seen = session
            .call("nested".into(), "relay-front_api_who".into(), "{}".into())
            .await
            .expect("nested tool call");
        format!("{identity}|{seen}")
    }

    async fn session_tools_after_drop() -> String {
        let toolset = tools().await;
        let session = toolset.open_session().expect("session tools");
        drop(toolset);
        format!(
            "{:?}|{:?}",
            session.identity(),
            session
                .call("dropped".into(), "tool_api_who".into(), "{}".into())
                .await
        )
    }

    async fn start_with_handle_refused() -> String {
        let toolset = tools().await;
        format!("{:?}", watane::host::claude_code::start_with_tools(
            "{\"version\":1,\"workspace\":\"scratch\",\"agent-handle\":\"0123456789abcdef0123456789abcdef\"}",
            &toolset,
        ).err())
    }

    async fn claude_start(launch: String) -> String {
        let toolset = tools().await;
        let starting = match watane::host::claude_code::start_with_tools(&launch, &toolset) {
            Ok(starting) => starting,
            Err(error) => return format!("start:{error:?}"),
        };
        let identified = match starting.session.await {
            Ok(identified) => identified,
            Err(error) => return format!("session:{error:?}"),
        };
        let identity = identified.identity.clone();
        *HELD.lock().expect("held lock") = Some((toolset, identified.session));
        identity
    }

    async fn claude_shell_start(launch: String) -> String {
        let toolset = tools().await;
        let starting = match watane::host::claude_code_shell::start_with_tools(&launch, &toolset) {
            Ok(starting) => starting,
            Err(error) => return format!("start:{error:?}"),
        };
        let identified = match starting.session.await {
            Ok(identified) => identified,
            Err(error) => return format!("session:{error:?}"),
        };
        let identity = identified.identity.clone();
        *HELD.lock().expect("held lock") = Some((toolset, identified.session));
        identity
    }

    fn claude_close() {
        HELD.lock().expect("held lock").take();
    }
}

export!(Kernel);
