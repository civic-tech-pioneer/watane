//! The program `watane` (TECHNICAL 12.2): parses the arguments, opens the home
//! or a preview, and serves it until shutdown.

use std::io::Write;
use std::path::PathBuf;
use watane_host::{DEFAULT_PORT, Host, Mode, default_home};

#[cfg(all(unix, watane_dev_profile, debug_assertions))]
#[path = "watane/scripted_openai.rs"]
mod scripted_openai;

#[cfg(all(unix, watane_dev_profile, debug_assertions))]
const USAGE: &str = "use watane [--home <dir>] [--port <n>], --preview <dir> [--port <n>] [--install <folder>] [--fake-claude <path>] [--followed-keys <file>] [--followed-read <file>] [--env-fixture <file>] [--caller-scope-fixture <file>] [--fake-profile-manager-answer allow|deny] [--fake-profile-access-answer allow|deny] [--fake-profile-change-answer allow|deny] [--fake-skill-store-answer allow|deny] [--fake-skill-remove-answer allow|deny] [--scripted-openai <program> [--openai-script <file>]], or --version";
#[cfg(not(all(unix, watane_dev_profile, debug_assertions)))]
const USAGE: &str = "use watane [--home <dir>] [--port <n>], --preview <dir> [--port <n>] [--install <folder>] [--fake-claude <path>] [--followed-keys <file>] [--followed-read <file>] [--env-fixture <file>] [--caller-scope-fixture <file>] [--fake-profile-manager-answer allow|deny] [--fake-profile-access-answer allow|deny] [--fake-profile-change-answer allow|deny] [--fake-skill-store-answer allow|deny] [--fake-skill-remove-answer allow|deny], or --version";

struct Args {
    home: Option<PathBuf>,
    mode: Mode,
    port: u16,
    folders: Vec<PathBuf>,
    fake_claude: Option<PathBuf>,
    followed_keys: Option<PathBuf>,
    followed_read: Option<PathBuf>,
    env_fixture: Option<PathBuf>,
    caller_scope_fixture: Option<PathBuf>,
    fake_access: Vec<(&'static str, watane_host::ConsentAnswer)>,
    #[cfg(all(unix, watane_dev_profile, debug_assertions))]
    scripted_openai: scripted_openai::Options,
}

fn arguments() -> Result<Option<Args>, &'static str> {
    parse(std::env::args_os().skip(1).collect())
}

fn parse(args: Vec<std::ffi::OsString>) -> Result<Option<Args>, &'static str> {
    if args.as_slice() == ["--version"] {
        return Ok(None);
    }
    let mut args = args.into_iter();
    let mut home = None;
    let mut mode = Mode::Home { app: None };
    let mut port = None;
    let mut folders = Vec::new();
    let mut fake_claude = None;
    let mut followed_keys = None;
    let mut followed_read = None;
    let mut env_fixture = None;
    let mut caller_scope_fixture = None;
    let mut fake_access = Vec::new();
    #[cfg(all(unix, watane_dev_profile, debug_assertions))]
    let mut scripted_openai = scripted_openai::Options::default();
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some(option @ ("--preview" | "--home")) if home.is_none() => {
                mode = if option == "--preview" {
                    Mode::Preview
                } else {
                    Mode::Home { app: None }
                };
                let path = args.next().ok_or("home option needs a directory")?;
                if path.to_str().is_some_and(|s| s.starts_with("--")) {
                    return Err("home option needs a directory, not an option");
                }
                home = Some(PathBuf::from(path));
            }
            Some("--port") if port.is_none() => {
                let value = args.next().ok_or("--port needs a number")?;
                let value = value.to_str().ok_or("port is not UTF-8")?;
                if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
                    return Err("port must be 0 to 65535");
                }
                port = Some(
                    value
                        .parse::<u16>()
                        .map_err(|_| "port must be 0 to 65535")?,
                );
            }
            Some("--install") => {
                let path = args.next().ok_or("--install needs a folder")?;
                if path.to_str().is_some_and(|s| s.starts_with("--")) {
                    return Err("--install needs a folder, not an option");
                }
                folders.push(PathBuf::from(path));
            }
            Some("--fake-claude") if fake_claude.is_none() => {
                let path = args.next().ok_or("--fake-claude needs a program")?;
                if path.to_str().is_some_and(|s| s.starts_with("--")) {
                    return Err("--fake-claude needs a program, not an option");
                }
                fake_claude = Some(PathBuf::from(path));
            }
            Some("--followed-keys") if followed_keys.is_none() => {
                let path = args.next().ok_or("--followed-keys needs a file")?;
                if path.to_str().is_some_and(|s| s.starts_with("--")) {
                    return Err("--followed-keys needs a file, not an option");
                }
                followed_keys = Some(PathBuf::from(path));
            }
            Some("--followed-read") if followed_read.is_none() => {
                let path = args.next().ok_or("--followed-read needs a file")?;
                if path.to_str().is_some_and(|s| s.starts_with("--")) {
                    return Err("--followed-read needs a file, not an option");
                }
                followed_read = Some(PathBuf::from(path));
            }
            Some("--env-fixture") if env_fixture.is_none() => {
                let path = args.next().ok_or("--env-fixture needs a file")?;
                if path.to_str().is_some_and(|s| s.starts_with("--")) {
                    return Err("--env-fixture needs a file, not an option");
                }
                env_fixture = Some(PathBuf::from(path));
            }
            Some("--caller-scope-fixture") if caller_scope_fixture.is_none() => {
                let path = args.next().ok_or("--caller-scope-fixture needs a file")?;
                if path.to_str().is_some_and(|s| s.starts_with("--")) {
                    return Err("--caller-scope-fixture needs a file, not an option");
                }
                caller_scope_fixture = Some(PathBuf::from(path));
            }
            Some(
                option @ ("--fake-profile-manager-answer"
                | "--fake-profile-access-answer"
                | "--fake-profile-change-answer"
                | "--fake-skill-store-answer"
                | "--fake-skill-remove-answer"),
            ) => {
                let answer = args
                    .next()
                    .ok_or("fake profile answer needs allow or deny")?;
                let answer = match answer.to_str() {
                    Some("allow") => watane_host::ConsentAnswer::Granted,
                    Some("deny") => watane_host::ConsentAnswer::Refused,
                    _ => return Err("fake profile answer needs allow or deny"),
                };
                let kind = match option {
                    "--fake-profile-manager-answer" => "profile-manager",
                    "--fake-profile-access-answer" => "profile-access",
                    "--fake-skill-store-answer" => "skill-store",
                    "--fake-skill-remove-answer" => "skill-remove",
                    _ => "profile-change",
                };
                fake_access.push((kind, answer));
            }
            #[cfg(all(unix, watane_dev_profile, debug_assertions))]
            Some(option @ ("--scripted-openai" | "--openai-script")) => {
                scripted_openai.parse(option, args.next())?;
            }
            _ => return Err(USAGE),
        }
    }
    if matches!(mode, Mode::Home { .. }) && !folders.is_empty() {
        return Err("--install requires --preview");
    }
    if matches!(mode, Mode::Home { .. }) && fake_claude.is_some() {
        return Err("--fake-claude requires --preview");
    }
    if matches!(mode, Mode::Home { .. }) && followed_keys.is_some() {
        return Err("--followed-keys requires --preview");
    }
    if matches!(mode, Mode::Home { .. }) && env_fixture.is_some() {
        return Err("--env-fixture requires --preview");
    }
    if matches!(mode, Mode::Home { .. }) && caller_scope_fixture.is_some() {
        return Err("--caller-scope-fixture requires --preview");
    }
    if matches!(mode, Mode::Home { .. }) && followed_read.is_some() {
        return Err("--followed-read requires --preview");
    }
    if matches!(mode, Mode::Home { .. }) && !fake_access.is_empty() {
        return Err("fake profile answers require --preview");
    }
    #[cfg(all(unix, watane_dev_profile, debug_assertions))]
    scripted_openai.validate(&mode)?;
    Ok(Some(Args {
        home,
        mode: mode.clone(),
        port: port.unwrap_or(if matches!(mode, Mode::Preview) {
            0
        } else {
            DEFAULT_PORT
        }),
        folders,
        fake_claude,
        followed_keys,
        followed_read,
        env_fixture,
        caller_scope_fixture,
        fake_access,
        #[cfg(all(unix, watane_dev_profile, debug_assertions))]
        scripted_openai,
    }))
}

#[tokio::main]
async fn main() {
    let args = match arguments() {
        Ok(Some(args)) => args,
        Ok(None) => {
            println!("watane {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        Err(message) => {
            println!(
                "{}",
                serde_json::json!({"watane":1,"error":{"code":"usage","message":message}})
            );
            std::process::exit(2);
        }
    };
    if let Err(e) = run(args).await {
        println!(
            "{}",
            serde_json::json!({"watane":1,"error":{"code":e.code(),"message":e.to_string()}})
        );
        std::process::exit(1);
    }
}

async fn run(args: Args) -> Result<(), watane_host::HostError> {
    #[cfg(unix)]
    let (mut term, mut interrupt) = {
        use tokio::signal::unix::{SignalKind, signal};
        (
            signal(SignalKind::terminate())?,
            signal(SignalKind::interrupt())?,
        )
    };
    #[cfg(windows)]
    let (mut term, mut interrupt) = (
        tokio::signal::windows::ctrl_break()?,
        tokio::signal::windows::ctrl_c()?,
    );
    let home = match args.home {
        Some(home) => home,
        None => default_home()?,
    };
    let host = Host::open(&home, args.mode, watane_host::Limits::default())?;
    for (kind, answer) in args.fake_access {
        host.set_fake_agent_access(kind, answer);
    }
    if let Some(program) = &args.fake_claude {
        host.set_fake_claude(program)?;
    }
    if let Some(path) = &args.followed_keys {
        host.set_followed_keys_fixture(path)?;
    }
    if let Some(path) = &args.followed_read {
        host.set_followed_read_fixture(path)?;
    }
    if let Some(path) = &args.env_fixture {
        host.set_env_fixture(path)?;
    }
    if let Some(path) = &args.caller_scope_fixture {
        host.set_caller_scope_fixture(path)?;
    }
    #[cfg(all(unix, watane_dev_profile, debug_assertions))]
    let scripted_openai = args.scripted_openai.start(&host)?;
    let served = host.serve(args.port, axum::Router::new()).await?;
    // Initial folders share the API's catalog transaction.
    if !args.folders.is_empty() {
        host.install_folders(&args.folders, served.port)?;
    }
    let mut ready = served.ready();
    if host.is_preview() {
        let preview = watane_host::ToolsetName::parse("preview")?;
        let token = host.issue_token(&preview, &watane_host::Handle::parse("preview")?)?;
        ready.mcp = Some(served.mcp_url(&preview));
        ready.token = Some(token.as_str().into());
    }
    #[cfg(all(unix, watane_dev_profile, debug_assertions))]
    if let Some(child) = &scripted_openai {
        ready.judge_origin.clone_from(&child.judge_origin);
    }
    println!("{}", serde_json::to_string(&ready)?);
    std::io::stdout().flush()?;
    tokio::select! { _ = term.recv() => (), _ = interrupt.recv() => () }
    served.shutdown().await;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "tests may panic")]
mod tests {
    use super::*;
    use watane_host::ConsentAnswer::{Granted, Refused};

    #[test]
    fn s486_caller_scope_fixture_argument_is_preview_only() {
        let args = parse(vec![
            "--preview".into(),
            "h".into(),
            "--caller-scope-fixture".into(),
            "fixture.json".into(),
        ])
        .unwrap()
        .unwrap();
        assert_eq!(
            args.caller_scope_fixture,
            Some(PathBuf::from("fixture.json"))
        );
        assert!(
            parse(vec![
                "--home".into(),
                "h".into(),
                "--caller-scope-fixture".into(),
                "fixture.json".into()
            ])
            .is_err()
        );
        assert!(
            parse(vec![
                "--preview".into(),
                "h".into(),
                "--caller-scope-fixture".into()
            ])
            .is_err()
        );
    }

    fn parse_args(
        args: &[&str],
    ) -> Result<Vec<(&'static str, watane_host::ConsentAnswer)>, String> {
        parse(args.iter().map(Into::into).collect())
            .map(|a| a.unwrap().fake_access)
            .map_err(str::to_owned)
    }

    #[test]
    fn ac12_each_fake_profile_answer_parses_allow_and_deny() {
        for (option, kind) in [
            ("--fake-profile-manager-answer", "profile-manager"),
            ("--fake-profile-access-answer", "profile-access"),
            ("--fake-profile-change-answer", "profile-change"),
        ] {
            assert_eq!(
                parse_args(&["--preview", "h", option, "allow"]),
                Ok(vec![(kind, Granted)])
            );
            assert_eq!(
                parse_args(&["--preview", "h", option, "deny"]),
                Ok(vec![(kind, Refused)])
            );
            // Given twice: both are kept, in order.
            assert_eq!(
                parse_args(&["--preview", "h", option, "allow", option, "deny"]),
                Ok(vec![(kind, Granted), (kind, Refused)])
            );
            // A bad or missing value.
            let usage = "fake profile answer needs allow or deny";
            assert_eq!(
                parse_args(&["--preview", "h", option, "maybe"]),
                Err(usage.into())
            );
            assert_eq!(
                parse_args(&["--preview", "h", option, "ALLOW"]),
                Err(usage.into())
            );
            assert_eq!(parse_args(&["--preview", "h", option]), Err(usage.into()));
            // Only a preview takes it.
            assert_eq!(
                parse_args(&["--home", "h", option, "allow"]),
                Err("fake profile answers require --preview".into())
            );
            assert_eq!(
                parse_args(&[option, "allow"]),
                Err("fake profile answers require --preview".into())
            );
        }
    }

    #[test]
    fn s580_each_fake_skill_answer_parses_allow_and_deny() {
        for (option, kind) in [
            ("--fake-skill-store-answer", "skill-store"),
            ("--fake-skill-remove-answer", "skill-remove"),
        ] {
            assert_eq!(
                parse_args(&["--preview", "h", option, "allow"]),
                Ok(vec![(kind, Granted)])
            );
            assert_eq!(
                parse_args(&["--preview", "h", option, "deny"]),
                Ok(vec![(kind, Refused)])
            );
            assert!(parse_args(&["--home", "h", option, "allow"]).is_err());
        }
    }

    #[test]
    fn ac12_the_three_answers_together_keep_their_kinds() {
        assert_eq!(
            parse_args(&[
                "--preview",
                "h",
                "--fake-profile-change-answer",
                "deny",
                "--fake-profile-manager-answer",
                "allow",
                "--fake-profile-access-answer",
                "deny",
            ]),
            Ok(vec![
                ("profile-change", Refused),
                ("profile-manager", Granted),
                ("profile-access", Refused),
            ])
        );
    }
}
