//! The command line: clap types and one function per command, each giving an
//! `Outcome` (TECHNICAL 2).

use crate::allowlist::{self, Allowlist};
use crate::builder::{self, BuildCtx};
use crate::env::Env;
use crate::outcome::{Outcome, Problem};
use crate::{check, contract, deps, preview, template, toolchain, unit};
use clap::{Parser, Subcommand};
use std::path::{Path, PathBuf};
#[derive(Parser, Debug)]
#[command(version, about = "Make and preview watane mods")]
pub struct Cli {
    #[arg(long, global = true, help = "Print one JSON result object")]
    pub json: bool,
    #[arg(
        long,
        global = true,
        help = "Use this mod folder (new: the destination folder)"
    )]
    pub dir: Option<PathBuf>,
    #[command(subcommand)]
    pub command: Command,
}
#[derive(Subcommand, Debug)]
pub enum Command {
    /// Create a mod from the counter template
    New {
        /// Lowercase mod slug, such as reading-list
        #[arg(required_unless_present = "from")]
        slug: Option<String>,
        #[arg(long, help = "Create from the source of a published mod link")]
        from: Option<String>,
        #[arg(long, requires = "from", help = "Home of the running watane app")]
        home: Option<PathBuf>,
    },
    /// Check the mod layout, WIT and builder constraints
    Check,
    /// Report the toolchain, allowlist and host environment
    Doctor,
    /// Check, build and run sandboxed unit and contract tests
    Test {
        #[arg(long, help = "Home of the running watane app")]
        home: Option<PathBuf>,
    },
    /// Add a local provider and report its WIT imports
    Add {
        /// Folder of the provider mod
        #[arg(required_unless_present = "release", conflicts_with = "release")]
        provider: Option<PathBuf>,
        #[arg(long, help = "Published provider link or ReleaseRef")]
        release: Option<String>,
        #[arg(long, requires = "release", help = "Home of the running watane app")]
        home: Option<PathBuf>,
    },
    /// Test local mods and ask the person to install them in their app
    Install {
        #[arg(long, help = "Home of the running watane app")]
        home: Option<PathBuf>,
        #[arg(long, help = "Seconds to wait for the person to answer [default: 600]")]
        wait: Option<u64>,
    },
    /// Test and package the mod, then ask the person to sign a release in their app
    Publish {
        #[arg(
            long,
            help = "Push the site and consented source with your own git and gh"
        )]
        push: bool,
        #[arg(long, requires = "push", allow_hyphen_values = true, value_parser = github_account, help = "GitHub account or organisation for the repositories dev creates [default: the gh login]")]
        owner: Option<String>,
        #[arg(long, help = "Exclude the source from the package")]
        no_source: bool,
        #[arg(long, help = "Home of the running watane app")]
        home: Option<PathBuf>,
        #[arg(long, help = "Seconds to wait for the person to answer [default: 600]")]
        wait: Option<u64>,
    },
    /// Dispatch or resume an unattended release on the enrolled controller
    Release {
        #[arg(long, help = "Resume the same protected release request")]
        resume: Option<String>,
        #[arg(
            long,
            conflicts_with = "resume",
            help = "Prepare a checked package for the keyless controller job"
        )]
        package_output: Option<PathBuf>,
        #[arg(
            long,
            requires = "package_output",
            help = "Exclude source from the staged package"
        )]
        no_source: bool,
    },
    /// Find published mods in the person's chosen indexes
    // Shadow the inherited global argument so search can hide it without
    // restructuring every mod command. It is accepted and ignored for search.
    #[command(arg(clap::Arg::new("dir").long("dir").value_parser(clap::value_parser!(PathBuf)).help("Ignored by search").hide(true)))]
    Search {
        /// Words to search for (joined with one space; empty searches all mods)
        text: Vec<String>,
        #[arg(long, help = "Publisher key to filter by (52 characters)")]
        publisher: Option<String>,
        #[arg(long, help = "Interface name to filter by, optionally with a version")]
        interface: Option<String>,
        #[arg(long, help = "Home of the running watane app")]
        home: Option<PathBuf>,
    },
    /// Fetch and verify the pinned inputs of a project with a watane.lock
    Deps {
        #[command(subcommand)]
        action: DepsAction,
    },
    /// Test the mod and serve it in a preview
    Serve {
        #[arg(long, help = "Stops the preview and deletes its data")]
        stop: bool,
        #[arg(
            long,
            conflicts_with = "stop",
            help = "Script for the preview's OpenAI responses"
        )]
        script: Option<PathBuf>,
        #[arg(
            long,
            conflicts_with = "stop",
            help = "JSON fixture for followed channel keys"
        )]
        followed_keys_fixture: Option<PathBuf>,
        #[arg(
            long,
            conflicts_with = "stop",
            help = "JSON fixture for followed public files"
        )]
        followed_read_fixture: Option<PathBuf>,
        #[arg(
            long,
            conflicts_with = "stop",
            help = "JSON object of preview environment variables; without a file, the preview has no variables"
        )]
        env_fixture: Option<PathBuf>,
        #[arg(
            long,
            conflicts_with = "stop",
            help = "JSON preview fixture mapping providers to named callers and approved scopes"
        )]
        caller_scope_fixture: Option<PathBuf>,
        #[arg(long, value_parser = ["allow", "deny"], help = "Fake the profile manager consent in a preview")]
        profile_manager_answer: Option<String>,
        #[arg(long, value_parser = ["allow", "deny"], help = "Fake profile access consent in a preview")]
        profile_access_answer: Option<String>,
        #[arg(long, value_parser = ["allow", "deny"], help = "Fake profile change consent in a preview")]
        profile_change_answer: Option<String>,
        #[arg(long, value_parser = ["allow", "deny"], help = "Fake skill store consent in a preview")]
        skill_store_answer: Option<String>,
        #[arg(long, value_parser = ["allow", "deny"], help = "Fake skill remove consent in a preview")]
        skill_remove_answer: Option<String>,
        #[arg(long, help = "Home of the running watane app")]
        home: Option<PathBuf>,
    },
}
#[derive(Subcommand, Debug)]
pub enum DepsAction {
    /// Fetch every locked provider and write the generated project view
    Sync {
        #[arg(long, help = "Use only the verified cache: no request")]
        offline: bool,
    },
    /// Move the platform pin of watane.lock to this watane-dev
    Update {
        #[arg(
            long,
            value_parser = version_text,
            help = "The version of this watane-dev, without v"
        )]
        watane: String,
        #[arg(long, help = "Accepted: the platform pin never reads the network")]
        offline: bool,
    },
}
fn version_text(text: &str) -> Result<String, String> {
    if !text.is_empty()
        && text.len() <= 64
        && text
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".+-".contains(&c))
    {
        Ok(text.into())
    } else {
        Err(format!(
            "{text:?} is not a version: use letters, digits, `.`, `+` and `-`"
        ))
    }
}
fn github_account(account: &str) -> Result<String, String> {
    if (1..=39).contains(&account.len())
        && account
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        && !account.starts_with('-')
        && !account.ends_with('-')
        && !account.contains("--")
    {
        Ok(account.into())
    } else {
        Err(format!(
            "{account:?} is not a valid GitHub account: use 1..=39 ASCII letters or digits with single inner hyphens"
        ))
    }
}

/// The stage of a managed project for a command that builds, or `None` (legacy or no build).
fn managed_stage(
    command: &Command,
    name: &str,
    dir: &Path,
) -> Result<Option<(PathBuf, Option<crate::pins::Staged>)>, Problem> {
    match command {
        Command::Check | Command::Test { .. } | Command::Install { .. } => {}
        Command::Serve { stop: false, .. } => {}
        Command::Publish { push, .. } => {
            if *push && dir.join("watane.lock").is_file() {
                return Err(Problem::new(
                    crate::outcome::Code::UsageArgs,
                    "publish --push is not available for a project with a watane.lock yet",
                )
                .fix(format!(
                    "Run: watane-dev publish --json --dir {}",
                    quote(dir)
                )));
            }
        }
        Command::Serve { stop: true, .. } => {
            // The preview of a managed project is keyed by its stage path.
            if dir.join("mod.toml").is_file() && dir.join("watane.lock").is_file() {
                let env = Env::from_process()?;
                return Ok(Some((crate::pins::stage_path(&env, dir), None)));
            }
            return Ok(None);
        }
        _ => return Ok(None),
    }
    let retry = format!("{name} --json --dir {}", quote(dir));
    Ok(crate::pins::managed(dir, &retry)?.map(|staged| (staged.path.clone(), Some(staged))))
}

/// The problems and the outcome of a staged run name the maker's folder, not the stage.
fn remap(outcome: &mut Outcome, stage: &Path, maker: &Path) {
    let from = stage.to_string_lossy().into_owned();
    let to = maker.to_string_lossy().into_owned();
    let text = |s: &mut String| *s = s.replace(&from, &to);
    if outcome.dir.as_deref() == Some(stage) {
        outcome.dir = Some(maker.to_path_buf());
    }
    for problem in outcome.errors.iter_mut().chain(outcome.warnings.iter_mut()) {
        text(&mut problem.message);
        if let Some(fix) = &mut problem.fix {
            text(fix);
        }
        if let Some(file) = &mut problem.file {
            if Path::new(file.as_str()).is_relative() {
                *file = maker.join(&*file).to_string_lossy().into_owned();
            } else {
                text(file);
            }
        }
    }
    if let Some(next) = &mut outcome.next {
        text(next);
    }
}

fn deps_command(
    dir: &Path,
    next: String,
    run: impl FnOnce() -> Result<serde_json::Value, Problem>,
) -> Outcome {
    let mut outcome = Outcome::new("deps", Some(dir.to_path_buf()));
    if !dir.join("mod.toml").is_file() {
        let problem = Problem::new(
            crate::outcome::Code::UsageNotAMod,
            format!("{} is not a mod folder: it has no mod.toml", dir.display()),
        )
        .fix("Run the command in a mod folder, or pass --dir <folder>. Create a mod with: watane-dev new <slug>");
        outcome.next = problem.fix.clone();
        return outcome.fail(vec![problem]);
    }
    match run() {
        Ok(result) => {
            outcome.result = Some(result);
            outcome.next = Some(next);
            outcome
        }
        Err(problem) => {
            outcome.next = problem.fix.clone();
            outcome.fail(vec![problem])
        }
    }
}

/// What `main` does with its process (2.5), with the process given.
///
/// Parses `args` (the program name first), runs the command with `vars` over
/// the process's environment and `cwd` as the current folder (None: the
/// process's), writes the result to `out` and returns the exit status.
pub fn main_with(
    args: &[std::ffi::OsString],
    vars: &[(&str, Option<&std::ffi::OsStr>)],
    cwd: Option<&Path>,
    out: &mut dyn std::io::Write,
) -> u8 {
    use crate::outcome::Code;
    // A closed stdout (`| head -1`) ends the output, not the program with a panic.
    let mut emit = |text: &str| {
        let _ = out.write_all(text.as_bytes()).and_then(|()| out.flush());
    };
    let json = args.iter().any(|s| s == "--json");
    let outcome = match Cli::try_parse_from(args) {
        Ok(cli) => crate::env::with_vars(vars, || {
            run_in(
                cli,
                cwd.map_or_else(std::env::current_dir, |cwd| Ok(cwd.to_path_buf())),
            )
        }),
        Err(e)
            if matches!(
                e.kind(),
                clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
            ) =>
        {
            emit(&e.to_string());
            return 0;
        }
        Err(e) => {
            let command = args
                .iter()
                .filter_map(|s| s.to_str())
                .find_map(|s| match s {
                    "new" => Some("new"),
                    "check" => Some("check"),
                    "serve" => Some("serve"),
                    "doctor" => Some("doctor"),
                    "test" => Some("test"),
                    "add" => Some("add"),
                    "install" => Some("install"),
                    "publish" => Some("publish"),
                    "search" => Some("search"),
                    "deps" => Some("deps"),
                    "help" => Some("help"),
                    _ => None,
                })
                .unwrap_or("watane-dev");
            let message = if matches!(
                e.kind(),
                clap::error::ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
                    | clap::error::ErrorKind::MissingSubcommand
            ) {
                "no command given: watane-dev needs one of new, check, test, serve, doctor, add, install, publish, search".to_string()
            } else {
                let text = e.to_string();
                let body: Vec<&str> = text
                    .lines()
                    .take_while(|line| !line.trim().is_empty())
                    .map(str::trim)
                    .collect();
                let joined = body.join(" ");
                joined
                    .strip_prefix("error: ")
                    .unwrap_or(&joined)
                    .to_string()
            };
            let mut outcome = Outcome::new(command, None).fail(vec![
                Problem::new(Code::UsageArgs, message).fix("watane-dev --help"),
            ]);
            outcome.next = Some("watane-dev --help".into());
            outcome
        }
    };
    if json {
        emit(&format!("{}\n", outcome.to_json()));
    } else {
        emit(&outcome.to_text());
    }
    outcome.exit_code()
}

pub fn run(cli: Cli) -> Outcome {
    run_in(cli, std::env::current_dir())
}
const DOCTOR_RERUN: &str = "watane-dev doctor --json";

fn run_in(cli: Cli, cwd: std::io::Result<PathBuf>) -> Outcome {
    let dir_given = cli.dir.is_some();
    let template = matches!(cli.command, Command::New { from: None, .. });
    let rerun = fallback_rerun(&cli, cwd.as_ref().ok().map(PathBuf::as_path));
    let mut outcome = end_in_rerun(run_command(cli, cwd), &rerun);
    if let Some(dir) = &outcome.dir {
        if template
            && let Some(error) = outcome.errors.first_mut()
            && error.code == crate::outcome::Code::UsageArgs
            && let Some(fix) = &mut error.fix
        {
            *fix = if dir_given {
                format!("{fix}, then run: {rerun}")
            } else {
                format!("{fix}, then run: {rerun} --dir {}", quote(dir))
            };
            outcome.next = Some(fix.clone());
        }
        // Env failures share the same fallback. The command has now resolved its mod folder.
        if dir_given && outcome.next.as_deref() == Some(DOCTOR_RERUN) {
            outcome.next = Some(format!("{DOCTOR_RERUN} --dir {}", quote(dir)));
        }
    }
    outcome
}

/// The command as it was given, as a rerun (`--dir` and `--home` only as given).
fn fallback_rerun(cli: &Cli, cwd: Option<&Path>) -> String {
    let word = |value: &str| quote(Path::new(value));
    let path = |path: &Path| match cwd {
        Some(cwd) => quote(&resolved_path(&cwd.join(path)).unwrap_or_else(|_| path.to_path_buf())),
        None => quote(path),
    };
    let dir = cli
        .dir
        .as_deref()
        .map_or_else(String::new, |dir| format!(" --dir {}", path(dir)));
    let home_of = |home: &Option<PathBuf>| {
        home.as_deref()
            .map_or_else(String::new, |home| format!(" --home {}", path(home)))
    };
    match &cli.command {
        Command::New { slug, from, home } => format!(
            "watane-dev new{}{} --json{dir}{}",
            slug.as_deref()
                .map_or_else(String::new, |s| format!(" {}", word(s))),
            from.as_deref()
                .map_or_else(String::new, |f| format!(" --from {}", word(f))),
            home_of(home)
        ),
        Command::Deps {
            action: DepsAction::Sync { offline },
        } => format!(
            "watane-dev deps sync{} --json{dir}",
            if *offline { " --offline" } else { "" }
        ),
        Command::Deps {
            action: DepsAction::Update { watane, offline },
        } => format!(
            "watane-dev deps update --watane {watane}{} --json{dir}",
            if *offline { " --offline" } else { "" }
        ),
        Command::Check => format!("watane-dev check --json{dir}"),
        Command::Release {
            resume,
            package_output,
            no_source,
        } => format!(
            "watane-dev release --json{dir}{}{}{}",
            resume
                .as_ref()
                .map_or_else(String::new, |id| format!(" --resume {}", word(id))),
            package_output
                .as_ref()
                .map_or_else(String::new, |path| format!(
                    " --package-output {}",
                    quote(path)
                )),
            if *no_source { " --no-source" } else { "" }
        ),
        Command::Doctor => format!("{DOCTOR_RERUN}{dir}"),
        Command::Test { home } => format!("watane-dev test --json{dir}{}", home_of(home)),
        Command::Serve {
            stop,
            home,
            script,
            followed_keys_fixture,
            followed_read_fixture,
            env_fixture,
            caller_scope_fixture,
            profile_manager_answer,
            profile_access_answer,
            profile_change_answer,
            skill_store_answer,
            skill_remove_answer,
        } => format!(
            "watane-dev serve{} --json{dir}{}{}",
            if *stop { " --stop" } else { "" },
            home_of(home),
            script
                .as_deref()
                .map_or_else(String::new, |script| serve_script_arg(cwd, script))
                + &followed_keys_fixture
                    .as_deref()
                    .map_or_else(String::new, |file| format!(
                        " --followed-keys-fixture {}",
                        path(file)
                    ))
                + &followed_read_fixture
                    .as_deref()
                    .map_or_else(String::new, |file| format!(
                        " --followed-read-fixture {}",
                        path(file)
                    ))
                + &env_fixture
                    .as_deref()
                    .map_or_else(String::new, |file| format!(" --env-fixture {}", path(file)))
                + &caller_scope_fixture
                    .as_deref()
                    .map_or_else(String::new, |file| format!(
                        " --caller-scope-fixture {}",
                        path(file)
                    ))
                + &profile_answer_args([
                    profile_manager_answer,
                    profile_access_answer,
                    profile_change_answer
                ])
                + &skill_answer_args([skill_store_answer, skill_remove_answer])
        ),
        Command::Add {
            provider,
            release,
            home,
        } => format!(
            "watane-dev add{}{} --json{dir}{}",
            provider
                .as_deref()
                .map_or_else(String::new, |p| format!(" {}", quote(p))),
            release
                .as_deref()
                .map_or_else(String::new, |r| format!(" --release {}", word(r))),
            home_of(home)
        ),
        Command::Install { home, wait } => format!(
            "watane-dev install --json{dir}{}{}",
            home_of(home),
            wait.map_or_else(String::new, |w| format!(" --wait {w}"))
        ),
        Command::Publish {
            push,
            owner,
            no_source,
            home,
            wait,
        } => format!(
            "watane-dev publish --json{dir}{}{}{}{}{}",
            home_of(home),
            if *push { " --push" } else { "" },
            owner
                .as_deref()
                .filter(|_| *push)
                .map_or_else(String::new, |o| format!(" --owner {o}")),
            if *no_source { " --no-source" } else { "" },
            wait.map_or_else(String::new, |w| format!(" --wait {w}"))
        ),
        Command::Search {
            text,
            publisher,
            interface,
            home,
        } => search_command(
            text,
            publisher.as_deref(),
            interface.as_deref(),
            &home_of(home),
        ),
    }
}

/// Fixes that end in the command's rerun where the code that made them does not
/// know it (`build.compile`, `build.resolve`, `build.reads_outside`, `internal`): `<fix>, then run: <rerun>`.
/// A fix that is already a command (a local provider's own `test --dir` rerun) stays as it is.
fn end_in_rerun(mut outcome: Outcome, rerun: &str) -> Outcome {
    use crate::outcome::Code;
    for error in &mut outcome.errors {
        if !matches!(
            error.code,
            Code::Internal | Code::BuildCompile | Code::BuildResolve | Code::BuildReadsOutside
        ) {
            continue;
        }
        let Some(old) = error
            .fix
            .clone()
            .filter(|fix| !fix.contains(", then run:") && !fix.starts_with("watane-dev "))
        else {
            continue;
        };
        let new = format!("{old}, then run: {rerun}");
        if outcome.next.as_ref() == Some(&old) {
            outcome.next = Some(new.clone());
        }
        error.fix = Some(new);
    }
    outcome
}

fn run_command(cli: Cli, cwd: std::io::Result<PathBuf>) -> Outcome {
    let name = match cli.command {
        Command::New { .. } => "new",
        Command::Check => "check",
        Command::Doctor => "doctor",
        Command::Test { .. } => "test",
        Command::Add { .. } => "add",
        Command::Serve { .. } => "serve",
        Command::Install { .. } => "install",
        Command::Publish { .. } => "publish",
        Command::Release { .. } => "release",
        Command::Search { .. } => "search",
        Command::Deps { .. } => "deps",
    };
    let cwd = match cwd {
        Ok(p) => p,
        Err(e) => return Outcome::new(name, None).fail(vec![Problem::internal(e)]),
    };
    if let Command::Search {
        text,
        publisher,
        interface,
        home,
    } = cli.command
    {
        return search(&text, publisher.as_deref(), interface.as_deref(), home);
    }
    if let Command::New {
        slug,
        from: Some(target),
        home,
    } = &cli.command
    {
        return derive(
            cli.dir.as_deref(),
            slug.as_deref(),
            target,
            home.clone(),
            &cwd,
        );
    }
    let dir_given = cli.dir.is_some();
    let home_given = match &cli.command {
        Command::Test { home }
        | Command::Serve { home, .. }
        | Command::Install { home, .. }
        | Command::Publish { home, .. } => home.clone(),
        _ => None,
    };
    let dir = cli.dir.unwrap_or_else(|| match &cli.command {
        Command::New { slug, .. } => cwd.join(slug.as_deref().expect("clap requires a slug")),
        _ => cwd.clone(),
    });
    let dir = if dir.is_absolute() {
        dir
    } else {
        cwd.join(dir)
    };
    let dir = match resolved_path(&dir) {
        Ok(dir) => dir,
        Err(e) if matches!(&cli.command, Command::New { .. }) => {
            let problem = template::cannot_create(&dir, e);
            return Outcome::new(name, Some(dir)).fail(vec![problem]);
        }
        Err(e) => return Outcome::new(name, Some(dir)).fail(vec![Problem::internal(e)]),
    };
    if let Command::Release {
        resume,
        package_output,
        no_source,
    } = &cli.command
    {
        return match package_output {
            Some(output) => prepare_release_package(&dir, output, *no_source),
            None => crate::release::release(&dir, resume.as_deref()),
        };
    }
    // ` --dir <mod>` and ` --home <home>` for the reruns of test and serve, only as given.
    let mut args = rerun_args(dir_given, &dir, home_given);
    if let Command::Serve {
        script: Some(script),
        ..
    } = &cli.command
    {
        args.push_str(&serve_script_arg(Some(&cwd), script));
    }
    if let Command::Serve {
        followed_keys_fixture: Some(file),
        ..
    } = &cli.command
    {
        args.push_str(&format!(
            " --followed-keys-fixture {}",
            quote(&cwd.join(file))
        ));
    }
    if let Command::Serve {
        followed_read_fixture: Some(file),
        ..
    } = &cli.command
    {
        args.push_str(&format!(
            " --followed-read-fixture {}",
            quote(&cwd.join(file))
        ));
    }
    if let Command::Serve {
        env_fixture: Some(file),
        ..
    } = &cli.command
    {
        args.push_str(&format!(" --env-fixture {}", quote(&cwd.join(file))));
    }
    if let Command::Serve {
        caller_scope_fixture: Some(file),
        ..
    } = &cli.command
    {
        args.push_str(&format!(
            " --caller-scope-fixture {}",
            quote(&cwd.join(file))
        ));
    }
    if let Command::Serve {
        profile_manager_answer,
        profile_access_answer,
        profile_change_answer,
        skill_store_answer,
        skill_remove_answer,
        ..
    } = &cli.command
    {
        args.push_str(&profile_answer_args([
            profile_manager_answer,
            profile_access_answer,
            profile_change_answer,
        ]));
        args.push_str(&skill_answer_args([
            skill_store_answer,
            skill_remove_answer,
        ]));
    }
    if let Command::Deps { action } = &cli.command {
        return match action {
            DepsAction::Sync { offline } => {
                // The setup block of a platform failure ends with this command as given.
                let retry = format!(
                    "deps sync{}{} --dir {}",
                    if *offline { " --offline" } else { "" },
                    if cli.json { " --json" } else { "" },
                    quote(&dir)
                );
                let next = format!("watane-dev test --json --dir {}", quote(&dir));
                deps_command(&dir, next, || crate::pins::sync(&dir, *offline, &retry))
            }
            DepsAction::Update { watane, offline } => {
                let retry = format!(
                    "deps update --watane {watane}{}{} --dir {}",
                    if *offline { " --offline" } else { "" },
                    if cli.json { " --json" } else { "" },
                    quote(&dir)
                );
                // A fresh machine has an empty provider cache: sync before the test.
                let next = format!(
                    "Run: watane-dev deps sync --dir {d} --json, then run: watane-dev test --json --dir {d}",
                    d = quote(&dir)
                );
                deps_command(&dir, next, || {
                    crate::pins::update_watane(&dir, watane, &retry)
                })
            }
        };
    }
    // A project with a watane.lock builds from a stage of verified inputs (TECHNICAL 10.3.1).
    let maker = dir.clone();
    let staged = match managed_stage(&cli.command, name, &dir) {
        Ok(staged) => staged,
        Err(problem) => {
            let mut outcome = Outcome::new(name, Some(dir.clone()));
            outcome.next = problem.fix.clone();
            return outcome.fail(vec![problem]);
        }
    };
    let dir = staged.as_ref().map_or(dir, |(path, _)| path.clone());
    let mut outcome = run_in_dir(cli.command, cli.json, cwd, dir, dir_given, args, name);
    if let Some((path, _)) = &staged {
        remap(&mut outcome, path, &maker);
    }
    outcome
}

fn prepare_release_package(dir: &Path, output: &Path, no_source: bool) -> Outcome {
    let mut outcome = Outcome::new("release", Some(dir.to_path_buf()));
    let staged = match managed_stage(&Command::Test { home: None }, "test", dir) {
        Ok(stage) => stage,
        Err(problem) => return outcome.fail(vec![problem]),
    };
    let prepared = staged.as_ref().map_or(dir, |(path, _)| path.as_path());
    let tested = test_with(prepared, &format!(" --dir {}", quote(dir)));
    if !tested.ok {
        return outcome.fail(tested.errors);
    }
    let package = match watane_pkg::pack(prepared, !no_source) {
        Ok(package) => package,
        Err(error) => {
            return outcome.fail(vec![Problem::new(
                crate::outcome::Code::ModInvalid,
                error.to_string(),
            )]);
        }
    };
    let write = (|| -> std::io::Result<()> {
        use std::io::Write;
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(output)?;
        file.write_all(package.as_bytes())?;
        file.sync_all()
    })();
    if let Err(error) = write {
        return outcome.fail(vec![Problem::internal(error)]);
    }
    outcome.result =
        Some(serde_json::json!({"package":package.id(), "path":output, "bytes":package.len()}));
    outcome
}

fn run_in_dir(
    command: Command,
    json: bool,
    cwd: PathBuf,
    dir: PathBuf,
    dir_given: bool,
    args: String,
    name: &'static str,
) -> Outcome {
    let mut outcome = Outcome::new(name, Some(dir.clone()));
    let result = match command {
        Command::Deps { .. } => unreachable!("deps sync returned earlier"),
        Command::Search { .. } => unreachable!("search needs no mod folder"),
        Command::Doctor => return crate::doctor::doctor_with_args(&dir, &args),
        Command::Install { home, wait } => return install(&dir, home, wait, &args),
        Command::Publish { no_source, push, owner, home, wait } => return publish(&dir, no_source, push, owner.as_deref(), home, wait, &args),
        Command::Release { .. } => unreachable!("release returned before staging"),
        Command::New { slug, .. } => template::new_mod(&dir, slug.as_deref().expect("clap requires a slug"))
            .map_err(|e| vec![e])
            .and_then(|report| serde_json::to_value(report).map_err(|e| vec![Problem::internal(e)]))
            .inspect(|_| {
                // The new folder is not the current one: serve must be told where it is.
                let args = if dir_given { args.clone() } else { rerun_args(true, &dir, None) };
                outcome.next = Some(format!("Edit wit/world.wit, logic/src/lib.rs and ui/, then run: watane-dev serve --json{args}"));
            }),
        Command::Check => dir
            .canonicalize()
            .or_else(|e| match e.kind() {
                // A missing folder has no mod.toml: check reports usage.not_a_mod.
                std::io::ErrorKind::NotFound => Ok(dir.clone()),
                _ => Err(vec![Problem::internal(e)]),
            })
            .and_then(|dir| {
                outcome.dir = Some(dir.clone());
                check::check(&dir).and_then(|(_, report)| {
                    serde_json::to_value(report).map_err(|e| vec![Problem::internal(e)])
                })
            }),
        Command::Test { .. } => {
            let mut tested = test_with(&dir, &args);
            if tested.ok {
                let links = (|| {
                    let root = dir.canonicalize().map_err(Problem::internal)?;
                    // Contract fakes may stand in for imports with no local
                    // provider. Only an added local folder can be linked here.
                    if deps::read_local(&root)?.is_empty() {
                        return Ok(());
                    }
                    let order = deps::local_order(&root)?;
                    // A present logic.wasm can predate an edit to the provider.
                    match test_local_providers(&root, &order, false) {
                        Ok(warnings) => tested.warnings.extend(warnings),
                        Err(failed) => {
                            let mut failed = *failed;
                            tested.warnings.append(&mut failed.warnings);
                            return Err(failed.errors.into_iter().next().unwrap_or_else(||
                                Problem::new(crate::outcome::Code::HostRefused, "local provider did not build")
                            ));
                        }
                    }
                    check_local_links(&root, &order, Some(&format!("watane-dev test --json{args}")))
                })();
                if let Err(problem) = links {
                    tested.next = problem.fix.clone();
                    tested = tested.fail(vec![problem]);
                }
            }
            end_prose_in_rerun(&mut tested.errors, &mut tested.next, &format!("watane-dev test --json{args}"));
            return tested;
        }
        Command::Add { release: Some(target), home, .. } => {
            let result = (|| {
                let given = home.is_some();
                let rerun = |home: &str| format!("watane-dev add --release {} --json --dir {}{home}", quote(Path::new(&target)), quote(&dir));
                let home = app_home(home, &rerun)?;
                let shown = home_arg(given, &home);
                let client = crate::api::Client::for_app(&home, &rerun(&shown)).map_err(|e| {
                    if e.code == crate::outcome::Code::EnvHostNotRunning {
                        outcome.next = Some(rerun(&shown));
                    }
                    vec![e]
                })?;
                let env = Env::from_process().map_err(|e|vec![e])?;
                crate::build_on::add_release(&dir, &target, &client, &env, &shown)
            })();
            // A failed fetch has no lines to copy: its fix is the next step.
            return match result {
                Ok(v) => {
                    outcome.next = Some(format!("Copy the lines that the mod needs from result.imports and result.subscriptions into the world in wit/world.wit (result.subscriptions holds `export` lines: they are how the mod answers the provider's events and collects; each line is a grant that the participant approves; contract tests use a fake of it, see AGENTS.md), then run: watane-dev test --json --dir {}", quote(&dir)));
                    outcome.result = Some(v);
                    outcome
                }
                Err(e) => {
                    if outcome.next.is_none() {
                        outcome.next = e.first().and_then(|p| p.fix.clone());
                    }
                    outcome.fail(e)
                }
            };
        }
        Command::Add { provider, .. } => deps::add_local(&dir, provider.as_deref().expect("clap requires a provider"))
            .and_then(|report| serde_json::to_value(report).map_err(|e| vec![Problem::internal(e)]))
            .inspect(|report| {
                outcome.dir = dir.canonicalize().ok();
                if report.get("wit_dir").is_none() {
                    outcome.warnings.push(Problem::new(
                        crate::outcome::Code::ModProviderPreviewOnly,
                        "This 0.1.0 provider can run beside the 0.2.0 mod in preview, but its interfaces cannot be imported into the mod",
                    ));
                }
                outcome.next = Some(if report.get("wit_dir").is_none() {
                    format!("This local 0.1.0 provider is previewed beside the mod and cannot be called from it; run: watane-dev test --json --dir {}", quote(outcome.dir.as_deref().unwrap_or(&dir)))
                } else {
                    format!("Copy the lines that the mod needs from result.imports and result.subscriptions into the world in wit/world.wit (result.subscriptions holds `export` lines: they are how the mod answers the provider's events and collects; each line is a grant that the participant approves), then run: watane-dev test --json --dir {}", quote(outcome.dir.as_deref().unwrap_or(&dir)))
                });
            }),
        Command::Serve { stop, script, followed_keys_fixture, followed_read_fixture, env_fixture, caller_scope_fixture, profile_manager_answer, profile_access_answer, profile_change_answer, skill_store_answer, skill_remove_answer, .. } => dir
            .canonicalize()
            .or_else(|e| match e.kind() {
                // A missing folder has no mod.toml: check reports usage.not_a_mod.
                std::io::ErrorKind::NotFound => Ok(dir.clone()),
                _ => Err(vec![Problem::internal(e)]),
            })
            .and_then(|dir| {
                outcome.dir = Some(dir.clone());
                preview::require_available().map_err(|e| vec![e])?;
                let env = Env::from_process().map_err(|e| vec![e])?;
                if stop {
                    preview::stop(&dir, &env)
                } else {
                    let script = script.map(|path| cwd.join(path));
                    let script = preview::read_script(&dir, script.as_deref())
                        .map_err(|error| vec![error])?;
                    let mut tested = test_local_with_rerun(&dir, Some(&format!("watane-dev serve --json{args}")));
                    if !tested.ok {
                        outcome.warnings.append(&mut tested.warnings);
                        outcome.next = if tested.dir.as_deref() == Some(dir.as_path()) {
                            let next = failed_test_next(&tested.errors, "serve", &args);
                            for error in &mut tested.errors {
                                error.fix = rewritten_fix(error, "serve", &args);
                            }
                            let mut next = Some(next);
                            end_prose_in_rerun(&mut tested.errors, &mut next, &format!("watane-dev serve --json{args}"));
                            next
                        } else {
                            tested.next
                        };
                        if let Some(warning) = preview::previous_warning(&dir, &env, &args) {
                            outcome.warnings.push(warning);
                        }
                        return Err(tested.errors);
                    }
                    outcome.warnings.append(&mut tested.warnings);
                    // Step 2 (9.3): a missing fake is a warning; serve goes on.
                    if let Err(warning) = preview::find_fake_claude() {
                        outcome.warnings.push(warning);
                    }
                    preview::serve_with_caller_fixture(&dir, &env, &format!("watane-dev serve --json{args}"), script, (followed_keys_fixture.as_deref().map(|file| cwd.join(file)), followed_read_fixture.as_deref().map(|file| cwd.join(file)), env_fixture.as_deref().map(|file| cwd.join(file)), caller_scope_fixture.as_deref().map(|file| cwd.join(file))), [profile_manager_answer, profile_access_answer, profile_change_answer, skill_store_answer, skill_remove_answer], &mut outcome.warnings)
                }
            }),
    };
    match result {
        Ok(v) => {
            if name == "serve" {
                outcome.next = serve_next(&v, json, &args);
            }
            outcome.result = Some(v);
            if name == "new" {
                outcome.dir = std::fs::canonicalize(&dir).ok();
            }
            outcome
        }
        Err(mut e) => {
            if let Some(problem) = e
                .first()
                .filter(|p| p.code.class() == crate::outcome::Class::Env)
            {
                outcome.next = if name == "serve"
                    && problem.code == crate::outcome::Code::EnvPreviewStart
                    && problem.file.is_some()
                {
                    problem
                        .fix
                        .as_ref()
                        .map(|fix| format!("{fix}, then run: watane-dev serve --json{args}"))
                } else {
                    Some(DOCTOR_RERUN.into())
                };
            } else if name == "check"
                && e.first()
                    .is_some_and(|p| p.code.class() == crate::outcome::Class::Mod)
            {
                let rerun = format!("watane-dev check --json{args}");
                outcome.next = Some(format!("Fix the errors, then run: {rerun}"));
                if !json {
                    end_prose_in_rerun(&mut e, &mut outcome.next, &rerun);
                }
            }
            if outcome.next.is_none() {
                outcome.next = e.first().and_then(|problem| problem.fix.clone());
            }
            outcome.fail(e)
        }
    }
}

fn profile_answer_args(answers: [&Option<String>; 3]) -> String {
    ["manager", "access", "change"]
        .into_iter()
        .zip(answers)
        .filter_map(|(kind, answer)| {
            answer
                .as_deref()
                .map(|answer| format!(" --profile-{kind}-answer {answer}"))
        })
        .collect()
}

fn skill_answer_args(answers: [&Option<String>; 2]) -> String {
    ["store", "remove"]
        .into_iter()
        .zip(answers)
        .filter_map(|(kind, answer)| {
            answer
                .as_ref()
                .map(|value| format!(" --skill-{kind}-answer {value}"))
        })
        .collect()
}

fn serve_script_arg(cwd: Option<&Path>, script: &Path) -> String {
    let path = cwd.map(|cwd| {
        let absolute = cwd.join(script);
        resolved_path(&absolute).unwrap_or(absolute)
    });
    format!(" --script {}", quote(path.as_deref().unwrap_or(script)))
}

fn is_cached_provider(dir: &Path) -> bool {
    Env::from_process().is_ok_and(|env| {
        dir.starts_with(env.cache.join("providers"))
            || deps::stage_provider(&env.cache, dir).is_some()
    })
}

fn derive(
    destination: Option<&Path>,
    slug: Option<&str>,
    target: &str,
    home: Option<PathBuf>,
    cwd: &Path,
) -> Outcome {
    let mut outcome = Outcome::new("new", None);
    let result = (|| {
        if let Some(slug) = slug {
            slug.parse::<watane_pkg::Slug>().map_err(|e|vec![Problem::new(crate::outcome::Code::UsageSlug,format!("{slug:?} is not a valid slug: {e}")).fix("Use lowercase words of letters and digits joined by \"-\", each starting with a letter, at most 40 bytes, not a WIT keyword. Example: reading-list")])?;
        }
        let explicit_dir = destination.is_some();
        let destination = destination
            .map(Path::to_path_buf)
            .or_else(|| slug.map(|s| cwd.join(s)));
        let destination = destination
            .map(|p| resolved_path(&cwd.join(p)))
            .transpose()
            .map_err(|e| vec![Problem::internal(e)])?;
        outcome.dir = destination.clone();
        if let Some(dir) = &destination
            && dir.symlink_metadata().is_ok()
        {
            return Err(vec![crate::build_on::exists(dir)]);
        }
        let given = home.is_some();
        let rerun = |home: &str| {
            let dir = destination
                .as_deref()
                .map_or_else(String::new, |dir| format!(" --dir {}", quote(dir)));
            let slug = slug.map_or_else(String::new, |slug| format!(" {slug}"));
            format!(
                "watane-dev new{slug} --from {} --json{dir}{home}",
                quote(Path::new(target))
            )
        };
        let home = app_home(home, &rerun)?;
        let shown = home_arg(given, &home);
        let client = crate::api::Client::for_app(&home, &rerun(&shown)).map_err(|e| {
            if e.code == crate::outcome::Code::EnvHostNotRunning {
                outcome.next = Some(rerun(&shown));
            }
            vec![e]
        })?;
        let env = Env::from_process().map_err(|e| vec![e])?;
        let cwd = resolved_path(cwd).map_err(|e| vec![Problem::internal(e)])?;
        crate::build_on::new_from_in(
            destination.as_deref().filter(|_| explicit_dir),
            slug,
            target,
            &client,
            &env,
            &shown,
            &cwd,
        )
    })();
    match result {
        Ok((value, warnings)) => {
            outcome.warnings.extend(warnings);
            let from = value["from_slug"].as_str().expect("from slug");
            let slug = value["slug"].as_str().expect("slug");
            outcome.dir = value["dir"].as_str().map(PathBuf::from);
            let prebuilt = value["files"].as_array().is_some_and(|files| {
                files.contains(&serde_json::json!("logic.wasm"))
                    && !files.contains(&serde_json::json!("logic/Cargo.toml"))
            });
            if prebuilt && from != slug {
                outcome.warnings.push(Problem::new(
                    crate::outcome::Code::NewPrebuiltRenamed,
                    format!("logic.wasm was built for {from}, not {slug}: it will fail the contract tests until the mod has logic source"),
                ).fix(format!("Write the logic source under logic/ (logic/Cargo.toml and logic/src) for {slug}, or run new --from again with the slug {from}")));
            }

            let mentions = value["mentions"].as_array().is_some_and(|v| !v.is_empty());
            let replace = replace_text(from, slug);
            let step = match (prebuilt, from != slug, mentions) {
                (false, _, true) => format!("{replace}, then run"),
                (false, _, false) => {
                    "Edit wit/world.wit, logic/src/lib.rs and ui/, then run".into()
                }
                (true, false, _) => "Edit wit/world.wit and ui/ (logic.wasm is prebuilt and keeps its exports), then run".into(),
                (true, true, true) => format!("{replace}, write the logic source under logic/ (logic/Cargo.toml and logic/src) for {slug}, then run"),
                (true, true, false) => format!("Write the logic source under logic/ (logic/Cargo.toml and logic/src) for {slug}, then run"),
            };
            let dir = outcome.dir.clone().unwrap_or_default();
            outcome.next = Some(format!(
                "{step}: watane-dev test --json --dir {}",
                quote(&dir)
            ));
            outcome.result = Some(value);
            outcome
        }
        Err(errors) => {
            if outcome.next.is_none() {
                outcome.next = errors.first().and_then(|e| e.fix.clone());
            }
            outcome.fail(errors)
        }
    }
}

/// The rename step; the snake form is named only when it differs from the slug.
fn replace_text(from: &str, slug: &str) -> String {
    let (from_, slug_) = (from.replace('-', "_"), slug.replace('-', "_"));
    let snake = if from_ == from && slug_ == slug {
        String::new()
    } else {
        format!(" (and {from_} with {slug_})")
    };
    format!("Replace {from} with {slug}{snake} at each result.mentions entry")
}

fn serve_next(result: &serde_json::Value, json: bool, args: &str) -> Option<String> {
    if result["stopped"] == true {
        return Some(format!(
            "The preview and its data are gone. To start a new one, run: watane-dev serve --json{args}"
        ));
    }
    let page = result["pages"].as_array()?.last()?["url"]
        .as_str()
        .map(|url| format!("Give the person this page: {url}"));
    if result["reused"] == false {
        let prefix = if json { "result." } else { "" };
        let setup = format!(
            "The MCP url and token are new. Set or update your agent's MCP config with {prefix}mcp.url and {prefix}mcp.token (see AGENTS.md, \"MCP tools for your agent\")."
        );
        Some(match page {
            Some(page) => format!("{setup} {page}"),
            None => setup,
        })
    } else {
        page
    }
}

fn test_local(dir: &Path) -> Outcome {
    test_local_with_rerun(dir, None)
}

fn test_local_with_rerun(dir: &Path, rerun: Option<&str>) -> Outcome {
    let order = match deps::local_order(dir) {
        Ok(order) => order,
        Err(e) => return Outcome::new("test", Some(dir.to_path_buf())).fail(vec![e]),
    };
    let mut warnings = match test_local_providers(dir, &order, true) {
        Ok(warnings) => warnings,
        Err(tested) => return *tested,
    };
    let mut tested = test(dir);
    warnings.append(&mut tested.warnings);
    if !tested.ok {
        tested.warnings = warnings;
        return tested;
    }
    let mut outcome = Outcome::new("test", Some(dir.to_path_buf()));
    outcome.warnings = warnings;
    if let Err(problem) = check_local_links(dir, &order, rerun) {
        outcome.next = problem.fix.clone();
        return outcome.fail(vec![problem]);
    }
    outcome
}

fn test_local_providers(
    dir: &Path,
    order: &[PathBuf],
    include_prebuilt: bool,
) -> Result<Vec<Problem>, Box<Outcome>> {
    let mut warnings = Vec::new();
    for provider in order.iter().filter(|provider| {
        *provider != dir
            && !is_cached_provider(provider)
            && (include_prebuilt
                || provider.join("logic/Cargo.toml").is_file()
                || !provider.join("logic.wasm").is_file())
    }) {
        let mut tested = test(provider);
        // Warnings of every mod tested so far stay, the failed one's too (#426 F1.1).
        for mut warning in std::mem::take(&mut tested.warnings) {
            warning.message = format!("{}: {}", deps::label(provider), warning.message);
            warnings.push(warning);
        }
        if !tested.ok {
            tested.warnings = warnings;
            let slug = deps::label(provider);
            let path = quote(provider);
            let next = format!("watane-dev test --json --dir {path}");
            tested.next = Some(next.clone());
            for problem in &mut tested.errors {
                problem.message = format!("{slug}: {}", problem.message);
                problem.fix = Some(next.clone());
                let file = problem
                    .file
                    .as_deref()
                    .map_or(provider.clone(), |f| provider.join(f));
                problem.file = Some(file.to_string_lossy().into_owned());
            }
            return Err(Box::new(tested));
        }
    }
    Ok(warnings)
}

fn check_local_links(dir: &Path, order: &[PathBuf], rerun: Option<&str>) -> Result<(), Problem> {
    if order.len() > 1 {
        static NEXT_HOME: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        struct LinkHome(std::path::PathBuf);
        impl Drop for LinkHome {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let home = LinkHome(std::env::temp_dir().join(format!(
                "watane-dev-link-{}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_err(Problem::internal)?
                    .as_nanos(),
                NEXT_HOME.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            )));
        std::fs::create_dir(&home.0).map_err(Problem::internal)?;
        let host = watane_host::Host::open(
            &home.0,
            watane_host::Mode::Preview,
            watane_host::Limits::default(),
        )
        .map_err(Problem::internal)?;
        host.plan(
            order
                .iter()
                .cloned()
                .map(watane_host::Source::Folder)
                .collect(),
        )
        .map_err(|error| local_link_problem(error, dir, order, rerun))?;
    }
    Ok(())
}

fn local_link_problem(
    error: watane_host::HostError,
    dir: &Path,
    order: &[PathBuf],
    rerun: Option<&str>,
) -> Problem {
    let message = error.to_string();
    let mismatch = matches!(&error, watane_host::HostError::Refused(text) if text.starts_with("subscription "))
        || matches!(&error, watane_host::HostError::NoFunction(text) if text.starts_with("linked async caller "));
    let locals = local_folders(order);
    let folder = |local: &str| {
        locals
            .iter()
            .find(|(name, _)| name == local)
            .map(|(_, path)| *path)
    };
    let duplicate = matches!(&error, watane_host::HostError::PlanConflict { .. })
        || matches!(&error, watane_host::HostError::InvalidMod { reason, .. } if reason == "twice in one plan");
    if duplicate {
        let mut by_slug: std::collections::BTreeMap<String, Vec<&Path>> =
            std::collections::BTreeMap::new();
        for path in order {
            by_slug.entry(deps::label(path)).or_default().push(path);
        }
        if let Some((slug, paths)) = by_slug.into_iter().find(|(_, paths)| paths.len() > 1) {
            let folders = paths
                .iter()
                .map(|path| quote(path))
                .collect::<Vec<_>>()
                .join(", ");
            let rerun = rerun
                .map(str::to_owned)
                .unwrap_or_else(|| format!("watane-dev test --json --dir {}", quote(dir)));
            return Problem::new(crate::outcome::Code::ModInvalid,
                format!("local provider {slug} has more than one folder ({folders}): {message}"))
                .fix(format!("Keep one local provider for {slug} from these folders: {folders}; remove the other from the local dependency graph, then run: {rerun}"));
        }
    }
    if let watane_host::HostError::AmbiguousProvider { consumer, .. } = &error {
        let consumer = folder(consumer.as_ref()).unwrap_or(dir);
        return Problem::new(crate::outcome::Code::ModInvalid, message)
                            .fix(format!("Pick one local provider for {}, then update its dependency in {} and run: watane-dev test --json --dir {}", deps::label(consumer), quote(consumer), quote(consumer)));
    }
    if mismatch {
        let (consumer_name, provider_name) = link_names(&message);
        let consumer = consumer_name.and_then(folder).unwrap_or(dir);
        let provider = provider_name.and_then(folder);
        let rerun = if consumer == dir {
            rerun
                .map(str::to_owned)
                .unwrap_or_else(|| format!("watane-dev test --json --dir {}", quote(consumer)))
        } else {
            format!("watane-dev test --json --dir {}", quote(consumer))
        };
        let add = provider.map_or_else(
            || {
                order
                    .iter()
                    .filter(|path| *path != consumer)
                    .map(|path| format!("watane-dev add {} --dir {}", quote(path), quote(consumer)))
                    .collect::<Vec<_>>()
                    .join("; ")
            },
            |path| format!("watane-dev add {} --dir {}", quote(path), quote(consumer)),
        );
        if message.contains("caller import ") && message.contains(" is not an interface") {
            let provider_test = provider.map_or_else(
                || "watane-dev test --json --dir <provider folder>".to_owned(),
                |path| format!("watane-dev test --json --dir {}", quote(path)),
            );
            return Problem::new(
                crate::outcome::Code::ModInvalid,
                format!("the local provider declares an outlet but never calls it: {message}"),
            )
            .fix(format!(
                "Call the outlet from the provider's code, then run: {provider_test}"
            ));
        }
        if message.contains("subscription has no matching outlet function") {
            let provider_test = provider.map_or_else(
                || "watane-dev test --json --dir <provider folder>".to_owned(),
                |path| format!("watane-dev test --json --dir {}", quote(path)),
            );
            return Problem::new(crate::outcome::Code::ModInvalid,
                format!("the local provider and subscriber disagree on an outlet function: {message}"))
                .fix(format!("If the provider declares the outlet function, call it in the provider's code and run: {provider_test}; if the outlet function was removed or renamed in the provider's WIT, re-add with: {add}; then update your code to the provider's interface; then run: {rerun}"));
        }
        Problem::new(
                            crate::outcome::Code::ModInvalid,
                            format!("subscriber {} does not match local provider: {message}", deps::label(consumer)),
                        ).fix(format!(
                            "Re-add the local provider with: {add}; then update your code to the provider's interface; then run: {rerun}",
                        ))
    } else {
        Problem::internal(error)
    }
}

/// Mirror the host's local-name allocation for folders in the same plan order.
fn local_folders(order: &[PathBuf]) -> Vec<(String, &Path)> {
    let mut names = std::collections::BTreeSet::new();
    order
        .iter()
        .map(|path| {
            let label = deps::label(path);
            let base = label.get(..21).unwrap_or(&label).trim_end_matches('-');
            let mut local = base.to_owned();
            for n in 2.. {
                if !names.contains(&local) {
                    break;
                }
                let suffix = format!("-{n}");
                let shortened = base
                    .get(..(24 - suffix.len()).min(base.len()))
                    .unwrap_or(base)
                    .trim_end_matches('-');
                local = format!("{shortened}{suffix}");
            }
            names.insert(local.clone());
            (local, path.as_path())
        })
        .collect()
}

fn link_names(message: &str) -> (Option<&str>, Option<&str>) {
    if let Some(rest) = message.strip_prefix("subscription ") {
        let consumer = rest
            .split_once(" of ")
            .and_then(|(_, tail)| tail.split_once(" differs from ").map(|(name, _)| name));
        let provider = rest
            .split_once(" outlet of ")
            .and_then(|(_, tail)| tail.split_once(':').map(|(name, _)| name));
        (consumer, provider)
    } else if let Some(rest) = message.strip_prefix("linked async caller ") {
        (
            rest.split_once(" has ").map(|(name, _)| name),
            rest.rsplit_once(" from ").map(|(_, name)| name),
        )
    } else {
        (None, None)
    }
}

/// ` --dir <mod>` (when the command was given `--dir`) and ` --home <home>`
/// (when given `--home`), which end every `test` and `serve` rerun.
fn rerun_args(dir_given: bool, dir: &Path, home: Option<PathBuf>) -> String {
    let dir = if dir_given {
        format!(" --dir {}", quote(dir))
    } else {
        String::new()
    };
    let home = home.map_or_else(String::new, |home| {
        let home = resolved_path(&home).unwrap_or(home);
        home_arg(true, &home)
    });
    format!("{dir}{home}")
}

/// The fix of a failing test error, rerun with `command` instead of `test`,
/// and with the `args` of the command line (`rerun_args`).
fn rewritten_fix(error: &Problem, command: &str, args: &str) -> Option<String> {
    use crate::outcome::Code;
    let fix = error.fix.as_ref()?;
    Some(match error.code {
        Code::TestUnit | Code::TestUnitLimit | Code::TestContract => {
            fix.strip_suffix("watane-dev test --json").map_or_else(
                || fix.clone(),
                |prefix| format!("{prefix}watane-dev {command} --json{args}"),
            )
        }
        // The fix names the app's release add: it goes to this mod and this home.
        Code::ModReleaseProviderMissing => format!("{fix}{args}"),
        _ => fix.clone(),
    })
}

/// A failed `test`, `serve`, `install` or `publish` whose fix is prose (a check error
/// before any build) ends in the command's own `rerun`, as its build failures do.
fn end_prose_in_rerun(errors: &mut [Problem], next: &mut Option<String>, rerun: &str) {
    if errors
        .first()
        .is_some_and(|e| e.code.class() == crate::outcome::Class::Env)
    {
        return;
    }
    for error in errors {
        let Some(old) = error.fix.clone().filter(|fix| !fix.contains("then run:")) else {
            continue;
        };
        let new = format!("{old}, then run: {rerun}");
        if next.as_ref() == Some(&old) {
            *next = Some(new.clone());
        }
        error.fix = Some(new);
    }
}

/// A `mod.provider_missing` fix ends in the command's own rerun (TECHNICAL 2.2, 2.4).
fn provider_missing_in_rerun(mut error: Problem, rerun: &str) -> Problem {
    if error.code == crate::outcome::Code::ModProviderMissing
        && let Some(fix) = error.fix.take()
    {
        error.fix = Some(format!("{fix}, then run: {rerun}"));
    }
    error
}

fn failed_test_next(errors: &[Problem], command: &str, args: &str) -> String {
    errors
        .first()
        .and_then(|error| {
            let fix = rewritten_fix(error, command, args)?;
            // Without the app, `next` is the command alone: the fix names the step, then it.
            match (
                error.code,
                fix.strip_prefix("Start the watane app, then run: "),
            ) {
                (crate::outcome::Code::ModReleaseProviderMissing, Some(rerun)) => {
                    Some(rerun.to_string())
                }
                _ => Some(fix),
            }
        })
        .unwrap_or_else(|| format!("watane-dev {command} --json{args}"))
}

/// Check, build and run unit and contract tests, retaining completed parts on failure.
pub fn test(dir: &Path) -> Outcome {
    test_with(dir, "")
}

fn test_with(dir: &Path, args: &str) -> Outcome {
    let mut outcome = Outcome::new("test", Some(dir.to_path_buf()));
    outcome.next = Some(format!("watane-dev test --json{args}"));
    let mut result =
        serde_json::json!({"check": null, "build": null, "unit": null, "contract": null});
    let mut pipeline = || -> Result<Vec<Problem>, Vec<Problem>> {
        let dir = dir.canonicalize().or_else(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                Ok(dir.to_path_buf())
            } else {
                Err(vec![Problem::internal(e)])
            }
        })?;
        outcome.dir = Some(dir.clone());
        let (m, report) = check::check(&dir)?;
        result["check"] = serde_json::to_value(report).map_err(|e| vec![Problem::internal(e)])?;
        if m.logic().is_none() {
            return Ok(vec![]);
        }
        let mut errors = Vec::new();
        if dir.join("logic/Cargo.toml").is_file() {
            let env = Env::from_process().map_err(|e| vec![e])?;
            let toolchain =
                toolchain::find_for(&env, builder::guest_target(&dir)).map_err(|e| vec![e])?;
            // Unit tests always compile for p2, even when the release guest uses p3.
            toolchain
                .check_named_target("wasm32-wasip2")
                .map_err(|e| vec![e])?;
            let vendor = allowlist::vendor_dir().map_err(|e| vec![e])?;
            let allow = Allowlist::embedded();
            let ctx = BuildCtx {
                env: &env,
                toolchain: &toolchain,
                vendor: &vendor,
                allow: &allow,
            };
            let built = builder::build(&dir, m.slug(), &ctx)?;
            result["build"] =
                serde_json::to_value(built).map_err(|e| vec![Problem::internal(e)])?;
            let report = unit::unit_tests(&dir, m.slug(), &ctx)?;
            errors.extend(report.problems());
            result["unit"] =
                serde_json::to_value(report).map_err(|e| vec![Problem::internal(e)])?;
        }
        let (report, problems) = match contract::contract_tests(&dir, m.slug()) {
            Ok(result) => result,
            Err(problems) => {
                errors.extend(problems);
                return Err(errors);
            }
        };
        errors.extend(problems);
        result["contract"] =
            serde_json::to_value(report).map_err(|e| vec![Problem::internal(e)])?;
        Ok(errors)
    };
    let (warnings, mut errors): (Vec<_>, Vec<_>) = pipeline()
        .unwrap_or_else(|errors| errors)
        .into_iter()
        .partition(|p| p.code.class() == crate::outcome::Class::Warning);
    outcome.warnings.extend(warnings);
    if !result["check"].is_null() {
        outcome.result = Some(result);
    }
    if errors.is_empty() {
        outcome.next = Some(format!("watane-dev serve --json{args}"));
        outcome
    } else {
        if errors
            .first()
            .is_some_and(|p| p.code.class() == crate::outcome::Class::Env)
        {
            outcome.next = Some(DOCTOR_RERUN.into());
        } else {
            outcome.next = Some(failed_test_next(&errors, "test", args));
            for error in &mut errors {
                error.fix = rewritten_fix(error, "test", args);
            }
        }
        outcome.fail(errors)
    }
}

/// The search command as a rerun: words, filters, and `--home` only when given (TECHNICAL 2.4).
fn search_command(
    words: &[String],
    publisher: Option<&str>,
    interface: Option<&str>,
    home: &str,
) -> String {
    let mut next = String::from("watane-dev search --json");
    // A word that starts with `-` would read as a flag: filters first, then `--`.
    let dashed = words.iter().any(|w| w.starts_with('-'));
    let words_text: String = words
        .iter()
        .map(|w| format!(" {}", quote(Path::new(w))))
        .collect();
    if !dashed {
        next.push_str(&words_text);
    }
    for (flag, value) in [("publisher", publisher), ("interface", interface)] {
        if let Some(value) = value {
            // A value that starts with `-` would read as a flag: the `=` form binds it.
            let join = if value.starts_with('-') { '=' } else { ' ' };
            next.push_str(&format!(" --{flag}{join}{}", quote(Path::new(value))));
        }
    }
    next.push_str(home);
    if dashed {
        next.push_str(" --");
        next.push_str(&words_text);
    }
    next
}

fn search(
    words: &[String],
    publisher: Option<&str>,
    interface: Option<&str>,
    home: Option<PathBuf>,
) -> Outcome {
    let mut outcome = Outcome::new("search", None);
    let given = home.is_some();
    let result: Result<serde_json::Value, Vec<Problem>> = (|| {
        let rerun = |home: &str| search_command(words, publisher, interface, home);
        let home = app_home(home, &rerun)?;
        let shown = home_arg(given, &home);
        let rerun = rerun(&shown);
        let client = crate::api::Client::for_app(&home, &rerun).map_err(|e| {
            outcome.next = Some(rerun.clone());
            vec![e]
        })?;
        let answer = client
            .search(&words.join(" "), publisher, interface)
            .map_err(|e| vec![e])?;
        // A quoted argument of two words is two words.
        let split: Vec<&str> = words.iter().flat_map(|w| w.split_whitespace()).collect();
        if answer["results"].as_array().is_some_and(Vec::is_empty) {
            outcome.next = Some(if answer["indexes"] == 0 {
                format!(
                    "Ask the person to add an index in the watane app, then run: {}",
                    rerun
                )
            } else if split.len() >= 2 {
                format!(
                    "Try fewer words: {}",
                    search_command(&[split[0].to_string()], publisher, interface, &shown)
                )
            } else {
                let example = if split == ["notes"] {
                    "reading"
                } else {
                    "notes"
                };
                format!(
                    "Try different words or use --interface, for example: {}",
                    search_command(&[example.to_string()], publisher, interface, &shown)
                )
            });
        }
        Ok(serde_json::json!({"home":home,"indexes":answer["indexes"],"results":answer["results"]}))
    })();
    match result {
        Ok(value) => {
            outcome.result = Some(value);
            outcome
        }
        Err(errors) => {
            if outcome.next.is_none() {
                outcome.next = errors.first().and_then(|e| e.fix.clone());
            }
            outcome.fail(errors)
        }
    }
}

fn install(dir: &Path, home: Option<PathBuf>, wait: Option<u64>, args: &str) -> Outcome {
    let mut outcome = Outcome::new("install", Some(dir.to_path_buf()));
    let result = (|| {
        let shown_dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
        let rerun = |home: &str, wait: Option<u64>| {
            let mut next = format!(
                "watane-dev install --json --dir {}{home}",
                quote(&shown_dir)
            );
            if let Some(wait) = wait {
                next.push_str(&format!(" --wait {wait}"));
            }
            next
        };
        let given = home.is_some();
        let (home, client) = app_client(&mut outcome, home, &rerun, wait)?;
        let dir = dir.canonicalize().map_err(|e| vec![Problem::internal(e)])?;
        outcome.dir = Some(dir.clone());
        let mut tested = test_local(&dir);
        if !tested.ok {
            outcome.warnings.append(&mut tested.warnings);
            // A provider's failure already names its own `test --dir` rerun.
            if tested.dir.as_deref() == Some(dir.as_path()) {
                let rerun = rerun(&home_arg(given, &home), wait);
                end_prose_in_rerun(&mut tested.errors, &mut tested.next, &rerun);
            }
            outcome.next = tested.next;
            return Err(tested.errors);
        }
        outcome.warnings.append(&mut tested.warnings);
        // test_local walked the same order: its mod.provider_missing ended in this rerun.
        let folders: Vec<_> = deps::local_order(&dir)
            .map_err(|e| vec![e])?
            .into_iter()
            .filter(|p| !is_cached_provider(p))
            .collect();
        let installed = client
            .install_wait(&folders, wait.unwrap_or(DEFAULT_WAIT))
            .map_err(|e| vec![e])?;
        let installed: Vec<_> = installed.into_iter().map(|m| {
            let folder_grant_withheld = m.grants.iter().any(|g| g.grant == watane_pkg::Grant::PickedFolder && !g.granted);
            serde_json::json!({
                "slug":m.slug, "local":m.local, "version":m.version, "package":m.package, "page":m.page,
                "folder_grant_withheld": folder_grant_withheld
            })
        }).collect();
        outcome.next = install_next(&installed);
        Ok(serde_json::json!({"home":home, "installed":installed}))
    })();
    match result {
        Ok(value) => {
            outcome.result = Some(value);
            outcome
        }
        Err(errors) => {
            if errors.first().is_some_and(|p| {
                p.code.class() == crate::outcome::Class::Env
                    && p.code != crate::outcome::Code::EnvHostNotRunning
            }) {
                outcome.next = Some(DOCTOR_RERUN.into());
            }
            if outcome.next.is_none() {
                outcome.next = errors
                    .first()
                    .and_then(|e| e.fix.clone())
                    .or_else(|| Some(format!("watane-dev test --json{args}")));
            }
            outcome.fail(errors)
        }
    }
}

/// ` --home <resolved>` for a rerun, only when the command was given `--home`.
fn home_arg(given: bool, home: &Path) -> String {
    if given {
        format!(" --home {}", quote(home))
    } else {
        String::new()
    }
}

/// Quotes a path for a POSIX shell `next` line, in the form a person knows it: without the
/// verbatim prefix (`\\?\C:\`, `\\?\UNC\`) that a canonicalize gives on Windows.
pub(crate) fn quote(path: &Path) -> String {
    let path = person_form(path);
    if !path.is_empty()
        && path
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c))
    {
        path
    } else {
        format!("'{}'", path.replace('\'', "'\"'\"'"))
    }
}

/// The path as a person writes it: Windows' verbatim drive or UNC prefix removed while the
/// rest is a plain Win32 path (under `MAX_PATH`); the path unchanged anywhere else.
fn person_form(path: &Path) -> String {
    let shown = path.display().to_string();
    if !cfg!(windows) {
        return shown;
    }
    let plain = match shown.strip_prefix(r"\\?\") {
        Some(rest) => match rest.strip_prefix(r"UNC\") {
            Some(share) => format!(r"\\{share}"),
            None if rest.as_bytes().get(1) == Some(&b':') => rest.to_owned(),
            None => return shown,
        },
        None => return shown,
    };
    if plain.len() < 260 { plain } else { shown }
}

/// Resolve symlinks in the existing ancestor without creating the missing suffix.
fn resolved_path(path: &Path) -> std::io::Result<PathBuf> {
    #[cfg(windows)]
    {
        use std::path::Component;
        let mut prefix = PathBuf::new();
        for part in path.components() {
            if part == Component::ParentDir && !prefix.as_os_str().is_empty() {
                // Win32 normalizes `..` before opening, even if the component is missing.
                let metadata = prefix.metadata().map_err(|error| {
                    std::io::Error::new(
                        error.kind(),
                        format!("{} does not exist", prefix.display()),
                    )
                })?;
                if !metadata.is_dir() {
                    return Err(std::io::ErrorKind::NotADirectory.into());
                }
            }
            prefix.push(part);
        }
    }
    let absolute = std::path::absolute(path)?;
    let mut ancestor = absolute.as_path();
    let mut suffix = Vec::new();
    loop {
        match ancestor.canonicalize() {
            Ok(mut resolved) => {
                for part in suffix.into_iter().rev() {
                    resolved.push(part);
                }
                return Ok(resolved);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let Some(name) = ancestor.file_name() else {
                    return Err(e);
                };
                suffix.push(name);
                ancestor = ancestor.parent().ok_or(e)?;
            }
            Err(e) => return Err(e),
        }
    }
}

/// The command's rerun for a given ` --home <h>` argument (or none).
type Rerun<'a> = &'a dyn Fn(&str) -> String;

/// The fix of a missing home: pass the folder, then run the rerun with a placeholder.
fn app_home(home: Option<PathBuf>, rerun: Rerun) -> Result<PathBuf, Vec<Problem>> {
    let home = home
        .map(Ok)
        .unwrap_or_else(watane_host::default_home)
        .map_err(|e| vec![Problem::internal(e)])?;
    resolved_path(&home).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            let missing = home.ancestors().find(|p| {
                p.file_name().is_some()
                    && !p.exists()
                    && p.parent()
                        .is_some_and(|p| p.as_os_str().is_empty() || p.exists())
            });
            let detail = e.get_ref().map_or_else(
                || {
                    missing.map_or_else(
                        || e.to_string(),
                        |p| format!("{} does not exist", p.display()),
                    )
                },
                ToString::to_string,
            );
            vec![
                Problem::new(
                    crate::outcome::Code::EnvHostNotRunning,
                    format!(
                        "no watane app runs for the home {} ({detail})",
                        home.display()
                    ),
                )
                .fix(format!(
                    "Pass --home the folder that the watane app uses ({detail}), then run: {}",
                    rerun(" --home <folder>")
                )),
            ]
        } else {
            vec![Problem::internal(e)]
        }
    })
}

/// The command's rerun for a given ` --home <h>` argument and `--wait` (or none).
type AppRerun<'a> = &'a dyn Fn(&str, Option<u64>) -> String;
/// The seconds that `install` and `publish` wait for the person without `--wait`.
const DEFAULT_WAIT: u64 = 600;

/// One rule for a longer wait: double the wait in force (no `--wait` counts as 600).
fn longer_wait(wait: Option<u64>) -> u64 {
    wait.unwrap_or(DEFAULT_WAIT).saturating_mul(2)
}

fn app_client(
    outcome: &mut Outcome,
    home: Option<PathBuf>,
    rerun: AppRerun,
    wait: Option<u64>,
) -> Result<(PathBuf, crate::api::Client), Vec<Problem>> {
    let given = home.is_some();
    let home = app_home(home, &|home: &str| rerun(home, wait))?;
    let shown = home_arg(given, &home);
    let plain = rerun(&shown, wait);
    let longer = rerun(&shown, Some(longer_wait(wait)));
    let client = crate::api::Client::for_app(&home, &plain)
        .map_err(|e| {
            if e.code == crate::outcome::Code::EnvHostNotRunning {
                outcome.next = Some(plain.clone());
            }
            vec![e]
        })?
        .with_longer_wait(&longer);
    Ok((home, client))
}

fn publish(
    dir: &Path,
    no_source: bool,
    push: bool,
    requested_owner: Option<&str>,
    home: Option<PathBuf>,
    wait: Option<u64>,
    args: &str,
) -> Outcome {
    use crate::outcome::{Class, Code};
    let timing_started = std::time::Instant::now();
    let mut outcome = Outcome::new("publish", Some(dir.to_path_buf()));
    let home_given = home.is_some();
    let result = (|| {
        let providers = watane_pkg::Deps::read(dir).map_err(check::mod_problems)?;
        let rerun_for = |home: &str, wait: Option<u64>| {
            let mut rerun = format!("watane-dev publish --json --dir {}{home}", quote(dir));
            if push {
                rerun.push_str(" --push");
                if let Some(owner) = requested_owner {
                    rerun.push_str(&format!(" --owner {owner}"));
                }
            }
            if no_source {
                rerun.push_str(" --no-source");
            }
            if let Some(wait) = wait {
                rerun.push_str(&format!(" --wait {wait}"));
            }
            rerun
        };
        // The local providers to publish first, deepest first, then `dir` (TECHNICAL 9.7 step 1).
        let has_local = providers.iter().any(|(_, publisher)| publisher.is_none());
        let order: Vec<PathBuf> = if has_local {
            let given_home = home.as_ref().map_or_else(String::new, |h| {
                home_arg(true, &resolved_path(h).unwrap_or_else(|_| h.clone()))
            });
            deps::local_order(dir)
                .map_err(|e| vec![provider_missing_in_rerun(e, &rerun_for(&given_home, wait))])?
                .into_iter()
                .filter(|p| !is_cached_provider(p))
                .collect()
        } else {
            Vec::new()
        };
        let (home, client) = app_client(&mut outcome, home, &rerun_for, wait)?;
        let rerun = rerun_for(&home_arg(home_given, &home), wait);
        let retry_next = |code| match code {
            Code::HostNoAnswer => Some(format!(
                "Run again with a longer --wait: {}",
                rerun_for(&home_arg(home_given, &home), Some(longer_wait(wait)))
            )),
            Code::PublishVersionExists => Some(format!(
                "Raise the version in wit/world.wit, then run: {rerun}"
            )),
            _ => None,
        };
        let releases = client.releases().map_err(|e| {
            outcome.next = retry_next(e.code).or_else(|| e.fix.clone());
            vec![e]
        })?;
        // Mod owns WIT identity parsing. Invalid mods retain the pipeline's diagnostics.
        if let Ok(m) = watane_pkg::Mod::read(dir)
            && let Some(release) = releases["releases"].as_array().and_then(|entries| {
                entries.iter().find(|r| {
                    r["slug"] == m.slug().as_str() && r["version"] == m.version().to_string()
                })
            })
        {
            outcome.result = Some(serde_json::json!({
                "home": home, "release": release["release"], "link": release["link"]
            }));
            let link = release["link"].as_str().map_or_else(
                || "it has no link yet: set your site's URL in the watane app".into(),
                |link| format!("its link is {link}"),
            );
            outcome.next = Some(match release["link"].as_str() {
                Some(link) if push => format!("Give the person this link to share: {link}"),
                Some(link) => format!(
                    "Put the site folder from the first publish result on your static web host, then give the person this link: {link}"
                ),
                None => format!(
                    "Ask the person to set your site's URL in the watane app, then run: {rerun}"
                ),
            });
            return Err(vec![
                Problem::new(
                    Code::PublishVersionExists,
                    format!(
                        "{} {} is already published as {}; {link}",
                        m.slug(),
                        m.version(),
                        release["release"].as_str().unwrap_or_default()
                    ),
                )
                .at("wit/world.wit", None, None)
                .fix(format!("This version is already published. To publish changes, raise the version in wit/world.wit, then run: {rerun}")),
            ]);
        }
        let own_key = if has_local {
            let key = releases["key"]
                .as_str()
                .and_then(|key| key.parse::<watane_pkg::PublisherKey>().ok());
            Some(key.ok_or_else(|| {
                vec![
                    Problem::new(
                        Code::HostRefused,
                        format!(
                            "[no_identity] the watane app of {} has no identity yet",
                            home.display()
                        ),
                    )
                    .fix(format!(
                        "Ask the person to create or restore their identity in the watane app, then run: {rerun}"
                    )),
                ]
            })?)
        } else {
            None
        };
        let login = if push {
            Some(crate::share::owner(dir, &rerun).map_err(|e| vec![e])?)
        } else {
            None
        };
        let owner = login.as_deref().map(|login| {
            requested_owner
                .filter(|owner| !owner.eq_ignore_ascii_case(login))
                .unwrap_or(login)
        });
        let prepared = if let Some(owner) = &owner
            && !no_source
        {
            let (prepared, warnings) = crate::share::prepare_mod(
                dir,
                owner,
                login.as_deref().expect("an owner implies a login"),
                &rerun,
            )?;
            outcome.warnings.extend(warnings);
            Some(prepared)
        } else {
            None
        };
        let canonical = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
        for user in &order {
            provider_versions(user, &rerun).map_err(|e| vec![e])?;
        }
        let mut tested = if has_local {
            test_local(&canonical)
        } else {
            test(dir)
        };
        let pipeline_done = timing_started.elapsed();
        outcome.dir = tested.dir;
        outcome.warnings.append(&mut tested.warnings);
        if !tested.ok {
            // A provider's failure already names its own `test --dir` rerun.
            if outcome.dir.as_deref() == Some(canonical.as_path()) || !has_local {
                end_prose_in_rerun(&mut tested.errors, &mut tested.next, &rerun);
            }
            outcome.next = tested.next;
            return Err(tested.errors);
        }
        let pack_error = |e: watane_pkg::PackageError| match e {
            watane_pkg::PackageError::Mod(e) => check::mod_problems(e),
            e => vec![
                Problem::new(Code::ModInvalid, e.to_string())
                    .fix(format!("Fix the package contents, then run: {rerun}")),
            ],
        };
        let config = deps::read_config(dir).map_err(|e| vec![e])?;
        let mut sent = Vec::new();
        let mut reused = Vec::new();
        let mut packages = Vec::new();
        let mut links = Vec::new();
        let mut foreign = 0;
        if let Some(key) = &own_key {
            let cache = crate::env::Env::from_process().map_err(|e| vec![e])?.cache;
            let released = releases["releases"].as_array().cloned().unwrap_or_default();
            for folder in &order {
                let m = watane_pkg::Mod::read(folder).map_err(check::mod_problems)?;
                if folder != &canonical
                    && released.iter().any(|r| {
                        r["slug"] == m.slug().as_str() && r["version"] == m.version().to_string()
                    })
                {
                    reused.push(format!("{key}/{}@{}", m.slug(), m.version()));
                    continue;
                }
                let folder_deps = watane_pkg::Deps::read(folder).map_err(check::mod_problems)?;
                foreign += folder_deps
                    .iter()
                    .filter(|(_, p)| p.is_some_and(|p| p != key))
                    .count() as u64;
                let folder_config = deps::read_config(folder).map_err(|e| vec![e])?;
                for (slug, _) in folder_deps.iter() {
                    if let Some(link) = folder_config
                        .release_providers
                        .get(slug.as_str())
                        .and_then(|r| r.link.clone())
                        && !links.contains(&link)
                    {
                        links.push(link);
                    }
                }
                sent.push((m.slug().to_string(), m.version().to_string()));
                packages.push(
                    pack_staged(folder, key, !no_source, &cache.join("publish"))
                        .map_err(&pack_error)?,
                );
            }
            if links.len() > 32 {
                return Err(vec![
                    Problem::new(Code::HostRefused, "more than 32 provider links").fix(format!(
                        "Remove provider links from .watane-dev.json, then run: {rerun}"
                    )),
                ]);
            }
        } else {
            packages.push(watane_pkg::pack(dir, !no_source).map_err(&pack_error)?);
            links = providers
                .iter()
                .filter_map(|(slug, _)| {
                    config
                        .release_providers
                        .get(slug.as_str())
                        .and_then(|r| r.link.clone())
                })
                .collect();
        }
        let package = packages
            .last()
            .expect("the mod itself is always packed")
            .clone();
        let pack_done = timing_started.elapsed();
        let decline_fix = format!("Ask the person to approve in the app, then run: {rerun}");
        let (answer, listed, published_first) = if own_key.is_some() {
            let timeout = std::time::Duration::from_secs(
                wait.unwrap_or(DEFAULT_WAIT)
                    .saturating_mul(packages.len() as u64 + foreign),
            );
            let order_answer = client
                .publish_order(&packages, timeout, &links)
                .map_err(|e| {
                    outcome.next = retry_next(e.code).or_else(|| e.fix.clone());
                    vec![e]
                })?;
            let answers = order_answer["published"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let stopped = &order_answer["stopped"];
            if !stopped.is_null() {
                let index = stopped["index"].as_u64().unwrap_or(0) as usize;
                let slug = sent
                    .get(index)
                    .map(|(slug, _)| slug.clone())
                    .unwrap_or_default();
                let code = stopped["error"]["code"].as_str().unwrap_or("unknown");
                let message = stopped["error"]["message"]
                    .as_str()
                    .unwrap_or("unknown host error");
                let problem = match code {
                    "refused" => Problem::new(
                        Code::HostDeclined,
                        format!("Publishing {slug} was refused: {message}"),
                    )
                    .fix(decline_fix),
                    "version_exists" => Problem::new(Code::PublishVersionExists, message)
                        .at("wit/world.wit", None, None)
                        .fix(format!("This version is already published. To publish changes, raise the version in wit/world.wit, then run: {rerun}")),
                    _ => Problem::new(Code::HostRefused, format!("[{code}] {message}")).fix(format!(
                        "The watane app could not complete this command; ask the person to check the watane app, then run: {rerun}"
                    )),
                };
                outcome.next = retry_next(problem.code).or_else(|| problem.fix.clone());
                outcome.result = Some(serde_json::json!({
                    "home": home,
                    "published": answers.iter().map(|a| a["release"].clone()).collect::<Vec<_>>(),
                    "not_published": sent[index.min(sent.len())..]
                        .iter()
                        .map(|(slug, version)| format!("{slug}@{version}"))
                        .collect::<Vec<_>>(),
                }));
                return Err(vec![problem]);
            }
            if answers.len() != sent.len() {
                return Err(vec![
                    Problem::new(
                        Code::HostRefused,
                        format!(
                            "[bad_answer] the watane app published {} of {} packages and reported no stop",
                            answers.len(),
                            sent.len()
                        ),
                    )
                    .fix(format!(
                        "The watane app answered with a publish order that does not match the request; ask the person to update the watane app, then run: {rerun}"
                    )),
                ]);
            }
            let mut listed = Vec::new();
            let mut first = Vec::new();
            for (i, a) in answers.iter().enumerate() {
                listed.extend(a["providers"].as_array().cloned().unwrap_or_default());
                if i + 1 < answers.len() {
                    first.push(serde_json::json!({
                        "release": a["release"], "package": packages[i].id(),
                        "site": a["site"], "link": a["link"]
                    }));
                }
            }
            (
                answers.last().cloned().unwrap_or_default(),
                listed,
                Some(first),
            )
        } else {
            let timeout = publish_timeout(&providers, &releases, wait.unwrap_or(DEFAULT_WAIT));
            let answer = client
                .publish_with_links(&package, timeout, &links)
                .map_err(|e| {
                    outcome.next = retry_next(e.code).or_else(|| e.fix.clone());
                    vec![e]
                })?;
            let listed = answer
                .get("providers")
                .and_then(|p| p.as_array())
                .cloned()
                .unwrap_or_default();
            (answer, listed, None)
        };
        if let Some(path) = crate::env::var_os("WATANE_DEV_PUBLISH_TIMING") {
            let post_done = timing_started.elapsed();
            let phases = format!(
                "preflight+test={pipeline_done:?}, pack={:?}, fake-host POST+answer={:?}, total={post_done:?}",
                pack_done - pipeline_done,
                post_done - pack_done
            );
            let _ = std::fs::write(path, phases);
        }
        for provider in listed.iter().filter(|p| p["listed"] == false) {
            let name = provider["provider"].as_str().unwrap_or_default();
            let slug = deps::label(dir);
            outcome.warnings.push(Problem::new(Code::PublishProviderUnlisted, format!("{name} is not listed in your channel, so people who install {slug} need a channel or an index that names where it is published"))
                .fix(format!("Ask the person to list {name} in their own index in the watane app")));
        }
        outcome.next = Some(match answer["link"].as_str() {
            None => format!(
                "Ask the person to set your site's URL in the watane app, then run: {rerun}"
            ),
            Some(link) => format!(
                "Put the site folder {} on your static web host, then give the person this link: {link}",
                answer["site"].as_str().unwrap_or_default()
            ),
        });
        let mut value = serde_json::json!({"home": home, "release": answer["release"], "site": answer["site"], "link": answer["link"], "package": package.id(), "source": package.has_source(), "providers": listed});
        if let Some(first) = published_first {
            value["published_first"] = first.into();
            value["reused"] = reused.into();
        }
        if let Some(owner) = owner {
            let (pushed, errors) = crate::share::push(
                dir,
                Path::new(answer["site"].as_str().unwrap_or_default()),
                &package,
                owner,
                answer["release"].as_str().unwrap_or_default(),
                prepared,
            );
            value["push"] = pushed;
            if !errors.is_empty() {
                outcome.next = Some(
                    errors
                        .iter()
                        .filter_map(|e| e.fix.as_deref())
                        .collect::<Vec<_>>()
                        .join(" && "),
                );
                outcome.result = Some(value);
                return Err(errors);
            }
            if let Some(link) = answer["link"].as_str() {
                outcome.next = Some(format!("Give the person this link to share: {link}"));
            } else if let Some(raw) = value["push"]["site"]["raw"].as_str() {
                outcome.next = Some(push_site_next(
                    raw,
                    value["push"]["site"]["pages"].as_str(),
                    &rerun,
                ));
            }
        }
        Ok(value)
    })();
    match result {
        Ok(value) => {
            outcome.result = Some(value);
            outcome
        }
        Err(errors) => {
            if errors.first().is_some_and(|e| {
                e.code.class() == Class::Env
                    && e.code != Code::EnvHostNotRunning
                    && !matches!(
                        e.code,
                        Code::EnvGitMissing
                            | Code::EnvGhMissing
                            | Code::EnvGhAuth
                            | Code::EnvGitIdentity
                    )
            }) {
                outcome.next = Some(DOCTOR_RERUN.into());
            }
            if outcome.next.is_none() {
                outcome.next = errors
                    .first()
                    .and_then(|e| e.fix.clone())
                    .or_else(|| Some(format!("watane-dev test --json{args}")));
            }
            outcome.fail(errors)
        }
    }
}

/// Refuses a user of a local provider whose `wit/deps/<slug>/` holds another version than the
/// provider folder (TECHNICAL 9.7.1 step 2).
fn provider_versions(user: &Path, rerun: &str) -> Result<(), crate::outcome::Problem> {
    use crate::outcome::Code;
    let Ok(deps) = watane_pkg::Deps::read(user) else {
        return Ok(());
    };
    let config = deps::read_config(user)?;
    for (slug, publisher) in deps.iter() {
        let (None, Some(path)) = (publisher, config.local_providers.get(slug.as_str())) else {
            continue;
        };
        let Ok(provider) = user.join(path).canonicalize() else {
            continue;
        };
        // The parsed declaration of the copy (pkg 4.8), never a text line a comment can fake.
        let (Some(wanted), Ok(held)) = (
            watane_pkg::provider_copy_version(user, slug),
            watane_pkg::Mod::read(&provider),
        ) else {
            continue;
        };
        if &wanted != held.version() {
            return Err(Problem::new(
                Code::PublishProviderVersion,
                format!(
                    "{} depends on {slug} {wanted}, and the folder {} holds {slug} {}",
                    deps::label(user),
                    provider.display(),
                    held.version()
                ),
            )
            .fix(format!(
                "Run: watane-dev add {} --dir {}, then run: {rerun}",
                quote(&provider),
                quote(user)
            )));
        }
    }
    Ok(())
}

/// Packs `folder` from a fresh staging copy whose `deps.json` names `key` for each local provider
/// (TECHNICAL 9.7.1 step 3); the maker's folder is not changed.
fn pack_staged(
    folder: &Path,
    key: &watane_pkg::PublisherKey,
    source: bool,
    staging: &Path,
) -> Result<watane_pkg::Package, watane_pkg::PackageError> {
    let io = |path: &Path, source| watane_pkg::PackageError::Io {
        path: path.into(),
        source,
    };
    let original = watane_pkg::pack(folder, source)?;
    if watane_pkg::Deps::read(folder)?
        .iter()
        .all(|(_, p)| p.is_some())
    {
        return Ok(original);
    }
    std::fs::create_dir_all(staging).map_err(|e| io(staging, e))?;
    // A folder of this run alone, removed when dropped (also on error).
    struct Stage(PathBuf);
    impl Drop for Stage {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    static COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let stage = loop {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let count = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = staging.join(format!("stage-{}-{nanos:x}-{count}", std::process::id()));
        match std::fs::create_dir(&path) {
            Ok(()) => break Stage(path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(io(&path, e)),
        }
    };
    // `unpack` makes its folder itself.
    let stage = stage.0.join("pkg");
    let stage = stage.as_path();
    original.unpack(stage)?;
    let mut deps = watane_pkg::Deps::read(stage)?;
    let local: Vec<_> = deps
        .iter()
        .filter(|(_, publisher)| publisher.is_none())
        .map(|(slug, _)| slug.clone())
        .collect();
    for slug in local {
        deps.set(slug, Some(key.clone()));
    }
    deps.write(stage)?;
    watane_pkg::pack(stage, source)
}

/// The success `next` of `publish --push` without a link (TECHNICAL 10.4.1).
fn push_site_next(raw: &str, pages: Option<&str>, rerun: &str) -> String {
    let pages = pages.map_or_else(String::new, |pages| {
        format!(" (or to {pages} if GitHub Pages serves this repository)")
    });
    format!(
        "Ask the person to set the site URL in the watane app to {raw}{pages}, then look up the published release link with: {rerun}"
    )
}

fn publish_timeout(
    providers: &watane_pkg::Deps,
    releases: &serde_json::Value,
    wait: u64,
) -> std::time::Duration {
    let own_key = releases["releases"]
        .as_array()
        .and_then(|r| r.first())
        .and_then(|r| r["release"].as_str())
        .and_then(|r| r.split_once('/'))
        .map(|(key, _)| key);
    let foreign = providers
        .iter()
        .filter(|(_, p)| p.is_some_and(|p| Some(p.to_string()).as_deref() != own_key))
        .count() as u64;
    std::time::Duration::from_secs(wait.saturating_mul(1 + foreign))
}

fn install_next(installed: &[serde_json::Value]) -> Option<String> {
    installed
        .iter()
        .rev()
        .find_map(|m| m["page"].as_str())
        .map(|url| format!("Give the person this page: {url}"))
}

#[cfg(test)]
mod tests {
    #[test]
    #[cfg(unix)]
    fn regress_s319_serve_rerun_keeps_followed_keys_fixture() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().canonicalize().unwrap().join("m");
        template::new_mod(&dir, "m").unwrap();
        std::fs::write(dir.join("mod.toml"), "name = [").unwrap();
        let fixture = root.path().canonicalize().unwrap().join("keys.json");
        std::fs::write(&fixture, "[]").unwrap();
        let outcome = run(Cli {
            json: true,
            dir: Some(dir.clone()),
            command: Command::Serve {
                stop: false,
                home: None,
                script: None,
                followed_keys_fixture: Some(fixture.clone()),
                followed_read_fixture: None,
                env_fixture: None,
                caller_scope_fixture: None,
                profile_manager_answer: None,
                profile_access_answer: None,
                profile_change_answer: None,
                skill_store_answer: None,
                skill_remove_answer: None,
            },
        });
        assert!(!outcome.ok);
        let want = format!("--followed-keys-fixture {}", shell_path(&fixture));
        let next = outcome.next.clone().unwrap();
        assert!(next.contains(&want), "next drops the fixture: {next}");
        let fix = outcome.errors[0].fix.clone().unwrap();
        assert!(fix.contains(&want), "fix drops the fixture: {fix}");
    }
    #[test]
    fn p16_fixture_cannot_be_combined_with_stop() {
        use clap::Parser;
        super::Cli::try_parse_from([
            "watane-dev",
            "serve",
            "--stop",
            "--followed-keys-fixture",
            "keys.json",
        ])
        .unwrap_err();
    }
    #[test]
    fn profile_answer_args_preserve_kind_order() {
        let allow = Some("allow".to_string());
        let deny = Some("deny".to_string());
        assert_eq!(
            super::profile_answer_args([&allow, &None, &deny]),
            " --profile-manager-answer allow --profile-change-answer deny"
        );
    }

    #[test]
    // DEV-F-54 (part): the two skill answer flags parse and remain distinct in reruns.
    fn s580_skill_answer_flags_are_forwarded_independently() {
        let cli = Cli::try_parse_from([
            "watane-dev",
            "serve",
            "--skill-store-answer",
            "allow",
            "--skill-remove-answer",
            "deny",
        ])
        .unwrap();
        let rerun = fallback_rerun(&cli, None);
        assert!(
            rerun.contains(" --skill-store-answer allow --skill-remove-answer deny"),
            "{rerun}"
        );
        assert!(
            Cli::try_parse_from(["watane-dev", "serve", "--skill-store-answer", "maybe"]).is_err()
        );
    }
    #[test]
    fn s198_a_refusal_with_no_follow_up_takes_the_first_fix_as_next() {
        use super::*;
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().canonicalize().unwrap();
        let cli = Cli::try_parse_from(["watane-dev", "add", "nowhere"]).unwrap();
        let outcome = run_command(cli, Ok(dir));
        assert_eq!(outcome.errors[0].code, crate::outcome::Code::UsageNotAMod);
        assert!(outcome.errors[0].fix.is_some());
        assert_eq!(outcome.next, outcome.errors[0].fix);
    }

    fn shell_path(path: impl AsRef<std::path::Path>) -> String {
        let path = path.as_ref().to_string_lossy();
        // A person writes C:\x, not the verbatim \\?\C:\x of a canonicalize.
        let path = path.strip_prefix(r"\\?\").map_or(path.clone(), Into::into);
        if path.contains(['\\', ' ', '\'']) {
            format!("'{}'", path.replace('\'', "'\"'\"'"))
        } else {
            path.into_owned()
        }
    }

    use super::*;
    use serde_json::json;

    #[test]
    fn s93_ac7_push_next_offers_pages_beside_raw() {
        assert_eq!(
            push_site_next(
                "https://raw.githubusercontent.com/o/r/main/",
                Some("https://o.github.io/r/"),
                "watane-dev publish --json --push",
            ),
            "Ask the person to set the site URL in the watane app to https://raw.githubusercontent.com/o/r/main/ (or to https://o.github.io/r/ if GitHub Pages serves this repository), then look up the published release link with: watane-dev publish --json --push"
        );
        assert_eq!(
            push_site_next("https://raw.githubusercontent.com/o/r/main/", None, "x"),
            "Ask the person to set the site URL in the watane app to https://raw.githubusercontent.com/o/r/main/, then look up the published release link with: x"
        );
    }

    #[test]
    fn s93_ac2_fixes_that_lacked_a_rerun_end_in_one() {
        use crate::outcome::Code;
        let mut outcome = Outcome::new("test", None).fail(vec![
            Problem::new(Code::BuildCompile, "bad")
                .fix("Correct the Rust error at the reported location"),
            Problem::internal("disk"),
            Problem::new(Code::BuildReadsOutside, "bad")
                .fix("Remove the include_bytes! that names it"),
            Problem::new(Code::TestUnit, "bad").fix("Fix it, then run: watane-dev test --json"),
        ]);
        outcome.next = outcome.errors[0].fix.clone();
        let outcome = end_in_rerun(outcome, "watane-dev test --json --dir /m");
        let fixes: Vec<_> = outcome
            .errors
            .iter()
            .map(|e| e.fix.as_deref().unwrap())
            .collect();
        assert_eq!(
            fixes,
            [
                "Correct the Rust error at the reported location, then run: watane-dev test --json --dir /m",
                "Check the paths and permissions, then run: watane-dev test --json --dir /m",
                "Remove the include_bytes! that names it, then run: watane-dev test --json --dir /m",
                "Fix it, then run: watane-dev test --json",
            ]
        );
        assert_eq!(outcome.next.as_deref(), Some(fixes[0]));
    }

    #[test]
    fn ac6_resolve_fix_ends_in_the_rerun() {
        use crate::outcome::Code;
        let mut outcome = Outcome::new("test", None)
            .fail(vec![Problem::new(Code::BuildResolve, "no match").fix(
                "Use only the crates and features of the allowlist: serde",
            )]);
        outcome.next = outcome.errors[0].fix.clone();
        let outcome = end_in_rerun(outcome, "watane-dev test --json --dir /m");
        let fix = "Use only the crates and features of the allowlist: serde, then run: watane-dev test --json --dir /m";
        assert_eq!(outcome.errors[0].fix.as_deref(), Some(fix));
        assert_eq!(outcome.next.as_deref(), Some(fix));
    }

    #[test]
    fn s143_r1_a_providers_rerun_fix_stays_one_command() {
        use crate::outcome::Code;
        let rerun = "watane-dev test --json --dir /p";
        let mut outcome = Outcome::new("serve", None).fail(vec![
            Problem::new(Code::BuildResolve, "provider: no match").fix(rerun),
        ]);
        outcome.next = Some(rerun.to_string());
        let outcome = end_in_rerun(outcome, "watane-dev serve --json");
        assert_eq!(outcome.errors[0].fix.as_deref(), Some(rerun));
        assert_eq!(outcome.next.as_deref(), Some(rerun));
    }

    #[cfg(unix)]
    #[test]
    fn s114_serve_reruns_resolve_the_script_path() {
        let temp = tempfile::tempdir().unwrap();
        let cwd = temp.path().canonicalize().unwrap();
        let real = cwd.join("actual script.json");
        std::fs::write(&real, "{}").unwrap();
        std::os::unix::fs::symlink(&real, cwd.join("linked.json")).unwrap();
        let script = Path::new("linked.json");
        let cli = Cli::try_parse_from(["watane-dev", "serve", "--script", "linked.json"]).unwrap();
        let expected = format!(" --script {}", quote(&real));
        assert_eq!(
            fallback_rerun(&cli, Some(&cwd)),
            format!("watane-dev serve --json{expected}")
        );
        assert_eq!(serve_script_arg(Some(&cwd), script), expected);
    }

    #[cfg(unix)] // Uses fixed absolute Unix paths as the command oracle.
    #[test]
    fn s93_ac2_every_command_has_the_rerun_it_was_given_as() {
        let cwd = std::path::Path::new("/w");
        let rerun = |args: &[&str]| {
            let cli =
                Cli::try_parse_from(std::iter::once("watane-dev").chain(args.iter().copied()))
                    .unwrap();
            fallback_rerun(&cli, Some(cwd))
        };
        assert_eq!(
            rerun(&["check", "--dir", "m x"]),
            "watane-dev check --json --dir '/w/m x'"
        );
        assert_eq!(
            rerun(&["test", "--home", "/h"]),
            "watane-dev test --json --home /h"
        );
        assert_eq!(
            rerun(&["serve", "--stop"]),
            "watane-dev serve --stop --json"
        );
        assert_eq!(
            rerun(&[
                "serve",
                "--profile-manager-answer",
                "allow",
                "--profile-change-answer",
                "deny"
            ]),
            "watane-dev serve --json --profile-manager-answer allow --profile-change-answer deny"
        );
        assert_eq!(
            rerun(&["new", "a", "--from", "k/p@1.0.0"]),
            "watane-dev new a --from 'k/p@1.0.0' --json"
        );
        assert_eq!(
            rerun(&["add", "../p", "--dir", "m"]),
            "watane-dev add ../p --json --dir /w/m"
        );
        assert_eq!(
            rerun(&[
                "publish",
                "--push",
                "--owner",
                "bob",
                "--no-source",
                "--wait",
                "5"
            ]),
            "watane-dev publish --json --push --owner bob --no-source --wait 5"
        );
        assert_eq!(
            rerun(&["install", "--wait", "5"]),
            "watane-dev install --json --wait 5"
        );
        assert_eq!(
            rerun(&["search", "--publisher=-x", "w"]),
            "watane-dev search --json w --publisher=-x"
        );
    }

    #[test]
    fn s93_ac2_check_time_failures_of_test_and_serve_end_in_their_rerun() {
        use crate::outcome::Code;
        for (command, args) in [("test", ""), ("serve", " --dir /m --home /h")] {
            let mut errors = vec![
                Problem::new(Code::ModInvalid, "bad")
                    .fix("Correct mod.toml according to the reported rule"),
            ];
            let mut next = errors[0].fix.clone();
            end_prose_in_rerun(
                &mut errors,
                &mut next,
                &format!("watane-dev {command} --json{args}"),
            );
            let fix = format!(
                "Correct mod.toml according to the reported rule, then run: watane-dev {command} --json{args}"
            );
            assert_eq!(errors[0].fix.as_deref(), Some(fix.as_str()));
            assert_eq!(next, Some(fix));
        }
    }

    #[test]
    fn s93_ac2_no_app_next_is_the_rerun_for_add_and_new_from() {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().canonicalize().unwrap();
        let dir = home.join("m");
        template::new_mod(&dir, "m").unwrap();
        let rerun = format!(
            "watane-dev add --release 'k/p@0.1.0' --json --dir {} --home {}",
            shell_path(&dir),
            shell_path(&home)
        );
        let outcome = run(Cli {
            json: true,
            dir: Some(dir.clone()),
            command: Command::Add {
                provider: None,
                release: Some("k/p@0.1.0".into()),
                home: Some(home.clone()),
            },
        });
        assert_eq!(
            outcome.errors[0].fix,
            Some(format!("Start the watane app, then run: {rerun}"))
        );
        assert_eq!(outcome.next, Some(rerun));
        let target = home.join("fresh");
        let rerun = format!(
            "watane-dev new --from 'k/p@0.1.0' --json --dir {} --home {}",
            shell_path(&target),
            shell_path(&home)
        );
        let outcome = run(Cli {
            json: true,
            dir: Some(target),
            command: Command::New {
                slug: None,
                from: Some("k/p@0.1.0".into()),
                home: Some(home),
            },
        });
        assert_eq!(
            outcome.errors[0].fix,
            Some(format!("Start the watane app, then run: {rerun}"))
        );
        assert_eq!(outcome.next, Some(rerun));
    }

    #[test]
    fn ac6_no_app_next_is_the_bare_rerun_for_every_command() {
        let root = tempfile::tempdir().unwrap();
        let home = root.path().canonicalize().unwrap();
        let dir = home.join("m");
        template::new_mod(&dir, "m").unwrap();
        // `add --release` and `new --from`: s93_ac2_no_app_next_is_the_rerun_for_add_and_new_from.
        let (d, h) = (shell_path(&dir), shell_path(&home));
        let cases = [
            (
                Command::Install {
                    home: Some(home.clone()),
                    wait: Some(5),
                },
                format!("watane-dev install --json --dir {d} --home {h} --wait 5"),
            ),
            (
                Command::Publish {
                    push: true,
                    owner: None,
                    no_source: false,
                    home: Some(home.clone()),
                    wait: None,
                },
                format!("watane-dev publish --json --dir {d} --home {h} --push"),
            ),
            (
                Command::Search {
                    text: vec!["w".into()],
                    publisher: None,
                    interface: None,
                    home: Some(home.clone()),
                },
                format!("watane-dev search --json w --home {h}"),
            ),
        ];
        for (command, rerun) in cases {
            let outcome = run(Cli {
                json: true,
                dir: Some(dir.clone()),
                command,
            });
            assert_eq!(
                outcome.errors[0].code,
                crate::outcome::Code::EnvHostNotRunning
            );
            assert_eq!(
                outcome.errors[0].fix,
                Some(format!("Start the watane app, then run: {rerun}"))
            );
            assert_eq!(outcome.next, Some(rerun));
        }
    }

    #[test]
    fn ac6_test_and_serve_failing_at_check_time_give_their_own_rerun() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().canonicalize().unwrap().join("m");
        template::new_mod(&dir, "m").unwrap();
        std::fs::write(dir.join("mod.toml"), "name = [").unwrap();
        let d = shell_path(&dir);
        for (command, rerun) in [
            (
                Command::Test { home: None },
                format!("watane-dev test --json --dir {d}"),
            ),
            (
                Command::Serve {
                    stop: false,
                    home: None,
                    script: None,
                    followed_keys_fixture: None,
                    followed_read_fixture: None,
                    env_fixture: None,
                    caller_scope_fixture: None,
                    profile_manager_answer: None,
                    profile_access_answer: None,
                    profile_change_answer: None,
                    skill_store_answer: None,
                    skill_remove_answer: None,
                },
                format!("watane-dev serve --json --dir {d}"),
            ),
        ] {
            let is_serve = matches!(command, Command::Serve { .. });
            let outcome = run(Cli {
                json: true,
                dir: Some(dir.clone()),
                command,
            });
            assert!(!outcome.ok);
            // On Windows serve refuses before the check (TECHNICAL 9.4).
            if cfg!(windows) && is_serve {
                assert_eq!(
                    outcome.errors[0].code,
                    crate::outcome::Code::EnvPreviewStart,
                    "{:?}",
                    outcome.errors
                );
                continue;
            }
            let fix = outcome.errors[0].fix.clone().unwrap();
            assert!(fix.ends_with(&format!(", then run: {rerun}")), "{fix}");
            assert_eq!(outcome.next, Some(fix), "{outcome:?}");
        }
    }

    #[test]
    fn s161_new_under_a_missing_working_folder_names_the_implicit_destination() {
        let temp = tempfile::tempdir().unwrap();
        let parent = temp.path().canonicalize().unwrap().join("missing parent");
        let dir = parent.join("notes");
        let command = Cli::try_parse_from(["watane-dev", "new", "notes"]).unwrap();
        let outcome = run_in(command, Ok(parent.clone()));

        assert_eq!(outcome.exit_code(), 2);
        assert_eq!(outcome.dir.as_deref(), Some(dir.as_path()));
        assert_eq!(outcome.errors[0].code, crate::outcome::Code::UsageArgs);
        assert_eq!(
            outcome.errors[0].message,
            format!(
                "cannot create {}: its parent {} does not exist",
                dir.display(),
                parent.display()
            )
        );
        assert_eq!(
            outcome.next,
            Some(format!(
                "Create the parent folder, then run: watane-dev new notes --json --dir {}",
                shell_path(&dir)
            ))
        );
    }

    #[test]
    fn s93_ac2_new_next_keeps_the_dir_it_was_given() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().canonicalize().unwrap().join("made");
        let outcome = run(Cli {
            json: true,
            dir: Some(dir.clone()),
            command: Command::New {
                slug: Some("made".into()),
                from: None,
                home: None,
            },
        });
        assert!(outcome.ok, "{:?}", outcome.errors);
        assert_eq!(
            outcome.next,
            Some(format!(
                "Edit wit/world.wit, logic/src/lib.rs and ui/, then run: watane-dev serve --json --dir {}",
                shell_path(dir)
            ))
        );
    }

    #[test]
    fn s93_longer_wait_doubles_the_wait_in_force() {
        assert_eq!(longer_wait(Some(17)), 34);
        assert_eq!(longer_wait(None), 1200);
        assert_eq!(longer_wait(Some(u64::MAX)), u64::MAX);
    }

    #[test]
    fn s93_ac3_search_rerun_parses_a_filter_value_that_starts_with_a_dash() {
        for (publisher, interface) in [("-x", None), ("-x", Some("-v")), ("ok", Some("-v"))] {
            let line = search_command(&["word".to_string()], Some(publisher), interface, "");
            let expected_publisher = format!(
                " --publisher{}{publisher}",
                if publisher.starts_with('-') { "=" } else { " " }
            );
            assert!(line.contains(&expected_publisher), "{line}");
            let argv = line.replace('\'', "");
            let cli = Cli::try_parse_from(argv.split(' ').filter(|a| !a.is_empty()));
            let cli = cli.unwrap_or_else(|e| panic!("{line}: {e}"));
            match cli.command {
                Command::Search {
                    publisher: p,
                    interface: i,
                    text,
                    ..
                } => {
                    assert_eq!(p.as_deref(), Some(publisher));
                    assert_eq!(i.as_deref(), interface);
                    assert_eq!(text, ["word"]);
                }
                _ => panic!("not search"),
            }
        }
        assert_eq!(
            search_command(&[], Some("-x"), None, ""),
            "watane-dev search --json --publisher=-x"
        );
    }

    #[test]
    fn s181_70_dash_filter_value_reruns_parse_back_to_the_same_arguments() {
        let value = "-x";
        for (publisher, interface, expected) in [
            (
                Some(value),
                None,
                "watane-dev search --json --publisher=-x --home /h",
            ),
            (
                None,
                Some(value),
                "watane-dev search --json --interface=-x --home /h",
            ),
            (
                Some("-p"),
                Some("-v"),
                "watane-dev search --json --publisher=-p --interface=-v --home /h",
            ),
        ] {
            let line = search_command(&[], publisher, interface, " --home /h");
            assert_eq!(line, expected);
            let cli = Cli::try_parse_from(line.split(' ')).unwrap();
            match cli.command {
                Command::Search {
                    text,
                    publisher: p,
                    interface: i,
                    home,
                } => {
                    assert!(text.is_empty());
                    assert_eq!(p.as_deref(), publisher);
                    assert_eq!(i.as_deref(), interface);
                    assert_eq!(home, Some(PathBuf::from("/h")));
                }
                _ => panic!("not search"),
            }
        }
    }

    #[test]
    fn ac1_search_rerun_guards_dash_words_with_double_dash() {
        let line = search_command(&["--home=/x".to_string()], None, None, "");
        assert_eq!(line, "watane-dev search --json -- '--home=/x'");
        let argv = line.replace('\'', "");
        let cli = Cli::try_parse_from(argv.split(' ')).unwrap();
        match cli.command {
            Command::Search { text, home, .. } => {
                assert_eq!(text, ["--home=/x"]);
                assert!(home.is_none());
            }
            _ => panic!("not search"),
        }
        let words = ["cats".to_string(), "-x".to_string()];
        let line = search_command(&words, Some("p"), None, " --home /h");
        assert_eq!(
            line,
            "watane-dev search --json --publisher p --home /h -- cats -x"
        );
        let argv = line.replace('\'', "");
        let cli = Cli::try_parse_from(argv.split(' ')).unwrap();
        match cli.command {
            Command::Search {
                text,
                home,
                publisher,
                ..
            } => {
                assert_eq!(text, ["cats", "-x"]);
                assert_eq!(home, Some(PathBuf::from("/h")));
                assert_eq!(publisher.as_deref(), Some("p"));
            }
            _ => panic!("not search"),
        }
        let plain = ["cats".to_string()];
        assert_eq!(
            search_command(&plain, Some("p"), None, " --home /h"),
            "watane-dev search --json cats --publisher p --home /h"
        );
    }

    #[test]
    fn ac5_owner_documentation_and_ac6_cached_timing_contract() {
        let guide = include_str!("../template/AGENTS.md");
        assert!(guide.contains("--owner <org>"));
        let functional = include_str!("../share/FUNCTIONAL.md");
        assert!(functional.contains("--owner <account>"));
        let share = include_str!("../share/TECHNICAL.md");
        let publishing = share.split("### 10.4.1").nth(1).unwrap();
        assert!(publishing.contains("--owner <account>"));
        assert!(publishing.contains("usage.args"));
        let fork = share.split("### 10.4.2").nth(1).unwrap();
        assert!(fork.contains("organization=<owner>"));
        let row = include_str!("../TECHNICAL.md")
            .lines()
            .find(|line| line.starts_with("| DEV-S-16 |"))
            .unwrap();
        assert!(row.contains("second, build-cached run"));
    }

    #[test]
    fn ac1_publish_owner_cli_validation_and_help() {
        use clap::CommandFactory;
        for account in ["a", "Acme-123", &"a".repeat(39)] {
            Cli::try_parse_from(["watane-dev", "publish", "--push", "--owner", account]).unwrap();
        }
        let err = Cli::try_parse_from(["watane-dev", "publish", "--owner", "acme"])
            .err()
            .unwrap();
        assert_eq!(err.exit_code(), 2);
        assert!(err.to_string().contains("--push"));
        for account in ["", "-acme", "acme-", "ac--me", "a_b", "ä", &"a".repeat(40)] {
            let err = Cli::try_parse_from(["watane-dev", "publish", "--push", "--owner", account])
                .err()
                .unwrap();
            assert_eq!(err.exit_code(), 2);
            assert!(err.to_string().contains(account));
        }
        let help = Cli::command()
            .find_subcommand_mut("publish")
            .unwrap()
            .render_help()
            .to_string();
        assert!(help.contains("GitHub account or organisation for the repositories dev creates [default: the gh login]"));
    }

    #[test]
    fn ac6_serve_recovery_preserves_command_text_inside_contract_filename() {
        let error = Problem::new(crate::outcome::Code::TestContract, "mismatch")
            .fix("Fix tests/watane-dev test --json.json step 1 (api.get), then run: watane-dev test --json");
        assert_eq!(
            failed_test_next(&[error], "serve", ""),
            "Fix tests/watane-dev test --json.json step 1 (api.get), then run: watane-dev serve --json"
        );
    }

    #[test]
    fn s541_contract_recovery_keeps_dir_and_step() {
        let error = Problem::new(crate::outcome::Code::TestContract, "step 2 failed")
            .fix("Fix tests/c.json step 2 (api.get), then run: watane-dev test --json");
        assert_eq!(
            failed_test_next(std::slice::from_ref(&error), "test", " --dir /tmp/my-mod"),
            "Fix tests/c.json step 2 (api.get), then run: watane-dev test --json --dir /tmp/my-mod"
        );
        assert_eq!(
            rewritten_fix(&error, "serve", " --dir /tmp/my-mod").as_deref(),
            Some(
                "Fix tests/c.json step 2 (api.get), then run: watane-dev serve --json --dir /tmp/my-mod"
            )
        );
    }

    #[test]
    fn s541_local_names_and_link_tokens_are_exact() {
        let order = ["notes", "notes-sync", "notes"].map(PathBuf::from);
        let locals = local_folders(&order);
        assert_eq!(
            locals
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>(),
            ["notes", "notes-sync", "notes-2"]
        );
        assert_eq!(
            link_names(
                "subscription changes of sub differs from changes outlet of notes-sync: mismatch"
            ),
            (Some("sub"), Some("notes-sync"))
        );
        assert_eq!(
            link_names("linked async caller sub has mismatch from notes"),
            (Some("sub"), Some("notes"))
        );
        let long_path = [PathBuf::from("household-shopping-list")];
        let long = local_folders(&long_path);
        assert_eq!(long[0].0, "household-shopping-li");
        let trimmed_path = [PathBuf::from("abcdefghijklmnopqrst-extra")];
        let trimmed = local_folders(&trimmed_path);
        assert_eq!(trimmed[0].0, "abcdefghijklmnopqrst");
    }

    #[test]
    fn s541_link_fix_names_only_the_matching_provider_and_consumer() {
        let order = ["notes", "notes-sync", "sub"].map(PathBuf::from);
        let error = watane_host::HostError::Refused(
            "subscription changes of sub differs from changes outlet of notes: subscription/outlet function type mismatch".into(),
        );
        let problem = local_link_problem(
            error,
            Path::new("sub"),
            &order,
            Some("watane-dev test --json"),
        );
        let fix = problem.fix.unwrap();
        assert!(fix.contains("watane-dev add notes --dir sub"), "{fix}");
        assert!(!fix.contains("notes-sync"), "{fix}");
        assert!(
            fix.contains("then update your code to the provider's interface"),
            "{fix}"
        );
        assert!(fix.ends_with("then run: watane-dev test --json"), "{fix}");

        let order = ["b", "a", "sub"].map(PathBuf::from);
        let error = watane_host::HostError::Refused(
            "subscription changes of a differs from changes outlet of b: subscription/outlet function type mismatch".into(),
        );
        let problem = local_link_problem(
            error,
            Path::new("sub"),
            &order,
            Some("watane-dev test --json"),
        );
        assert!(problem.message.contains("subscriber a"), "{problem:?}");
        assert!(problem.fix.unwrap().contains("watane-dev add b --dir a"));
    }

    #[test]
    fn regress_s541_never_fired_outlet_gets_provider_fix() {
        let order = ["quiet", "qsub"].map(PathBuf::from);
        let error = watane_host::HostError::Refused(
            "subscription mods:quiet/events@0.1.0 of qsub differs from mods:quiet/events@0.1.0 outlet of quiet: caller import mods:quiet/events@0.1.0 is not an interface".into(),
        );
        let problem = local_link_problem(error, Path::new("qsub"), &order, None);
        let fix = problem.fix.unwrap();
        assert!(!fix.contains("watane-dev add"), "{fix}");
        assert!(fix.contains("provider's code"), "{fix}");
        assert!(fix.contains("--dir quiet"), "{fix}");
    }

    #[test]
    fn regress_s541_same_slug_local_folders_are_not_internal() {
        let order = ["other/notes", "mid", "notes", "amb"].map(PathBuf::from);
        for error in [
            watane_host::HostError::PlanConflict {
                consumer: watane_host::LocalName::parse("notes").unwrap(),
                reason: "local/notes has two different packages in one plan".into(),
            },
            watane_host::HostError::InvalidMod {
                input: "notes".into(),
                reason: "twice in one plan".into(),
            },
        ] {
            let problem = local_link_problem(error, Path::new("amb"), &order, None);
            assert_eq!(
                problem.code,
                crate::outcome::Code::ModInvalid,
                "{problem:?}"
            );
            let fix = problem.fix.unwrap();
            assert!(
                fix.contains("keep one local provider") || fix.contains("Keep one local provider"),
                "{fix}"
            );
            assert!(fix.contains("other/notes"), "{fix}");
            assert!(fix.contains("notes"), "{fix}");
        }
    }

    #[test]
    fn s541_missing_outlet_and_ambiguous_provider_have_maker_fixes() {
        let order = ["provider", "sub"].map(PathBuf::from);
        let error = watane_host::HostError::Refused(
            "subscription changes of sub differs from changes outlet of provider: changes.proposed: subscription has no matching outlet function".into(),
        );
        let problem = local_link_problem(error, Path::new("sub"), &order, None);
        assert_eq!(problem.code, crate::outcome::Code::ModInvalid);
        let fix = problem.fix.unwrap();
        assert!(fix.contains("provider's code"), "{fix}");
        assert!(fix.contains("watane-dev add provider --dir sub"), "{fix}");
        assert!(
            fix.contains("removed or renamed in the provider's WIT"),
            "{fix}"
        );

        let error = watane_host::HostError::Refused(
            "subscription changes of sub differs from changes: subscription has no matching outlet function".into(),
        );
        let problem = local_link_problem(error, Path::new("sub"), &order, None);
        assert!(
            !problem.message.contains("local provider sub"),
            "{problem:?}"
        );

        let error = watane_host::HostError::AmbiguousProvider {
            consumer: watane_host::LocalName::parse("sub").unwrap(),
            provider: watane_pkg::Provider {
                slug: "provider".parse().unwrap(),
                publisher: None,
            },
            candidates: vec![
                watane_host::LocalName::parse("provider").unwrap(),
                watane_host::LocalName::parse("provider-2").unwrap(),
            ],
        };
        let problem = local_link_problem(error, Path::new("sub"), &order, None);
        assert_eq!(problem.code, crate::outcome::Code::ModInvalid);
        assert!(problem.fix.unwrap().contains("Pick one local provider"));
    }

    #[test]
    fn s541_unknown_provider_fallback_lists_only_provider_folders() {
        let order = ["a", "b", "sub"].map(PathBuf::from);
        let error = watane_host::HostError::NoFunction(
            "linked async caller sub has mismatch from zzz".into(),
        );
        let problem = local_link_problem(error, Path::new("sub"), &order, None);
        let fix = problem.fix.unwrap();
        assert!(fix.contains("watane-dev add a --dir sub"), "{fix}");
        assert!(fix.contains("watane-dev add b --dir sub"), "{fix}");
        assert!(!fix.contains("watane-dev add sub "), "{fix}");
    }

    #[test]
    fn ac2_serve_rewrites_the_fix_of_test_errors_only() {
        use crate::outcome::Code;
        for code in [Code::TestUnit, Code::TestUnitLimit, Code::TestContract] {
            let error = Problem::new(code, "x").fix("Fix it, then run: watane-dev test --json");
            assert_eq!(
                rewritten_fix(&error, "serve", "").unwrap(),
                "Fix it, then run: watane-dev serve --json"
            );
        }
        let other =
            Problem::new(Code::ModInvalid, "x").fix("Fix it, then run: watane-dev test --json");
        assert_eq!(
            rewritten_fix(&other, "serve", "").unwrap(),
            "Fix it, then run: watane-dev test --json"
        );
    }

    #[test]
    fn ac6_failed_test_and_serve_name_first_failure_and_fallback() {
        use crate::outcome::Code;
        let unit = crate::unit::parse_libtest(
            "running 1 test\ntest tests::fails ... FAILED\n",
            "",
            "demo",
        )
        .problems();
        let limit =
            crate::unit::parse_libtest("running 1 test\ntest tests::endless ... ", "", "demo");
        // A limit has the same recovery action, regardless of its diagnostic message.
        let mut limit_errors = limit.problems();
        limit_errors[0].code = Code::TestUnitLimit;
        let contract = Problem::new(
            Code::TestContract,
            "tests/counter.json step 2 (api.get): expected 2, got 1",
        )
        .fix("Fix tests/counter.json step 2 (api.get), then run: watane-dev test --json");
        for command in ["test", "serve"] {
            assert_eq!(
                failed_test_next(&unit, command, ""),
                format!("Fix the unit test tests::fails, then run: watane-dev {command} --json")
            );
            assert_eq!(
                failed_test_next(&limit_errors, command, ""),
                format!("Fix the unit test tests::endless, then run: watane-dev {command} --json")
            );
            assert_eq!(
                failed_test_next(std::slice::from_ref(&contract), command, ""),
                format!(
                    "Fix tests/counter.json step 2 (api.get), then run: watane-dev {command} --json"
                )
            );
            assert_eq!(
                failed_test_next(
                    &[Problem::new(Code::ModInvalid, "bad").fix("Correct the mod")],
                    command,
                    ""
                ),
                "Correct the mod"
            );
            assert_eq!(
                failed_test_next(&[Problem::new(Code::BuildCompile, "bad")], command, ""),
                format!("watane-dev {command} --json")
            );
        }
    }

    #[test]
    fn ac6_publish_timeout_allows_each_foreign_provider_listing() {
        let mut providers = watane_pkg::Deps::default();
        let own: watane_pkg::PublisherKey = "y".repeat(52).parse().unwrap();
        let other = watane_pkg::PublisherKey::from_bytes([1; 32]);
        providers.set("ratings".parse().unwrap(), Some(other));
        providers.set("tags".parse().unwrap(), Some(own.clone()));
        assert_eq!(
            publish_timeout(
                &providers,
                &json!({"releases":[{"release":format!("{own}/stats@0.1.0")}]}),
                2
            ),
            std::time::Duration::from_secs(4)
        );
        assert_eq!(
            publish_timeout(&providers, &json!({"releases":[]}), 2),
            std::time::Duration::from_secs(6)
        );
    }

    #[test]
    fn ac3_only_search_hides_global_dir() {
        use clap::CommandFactory;
        let mut cli = Cli::command();
        cli.build();
        for name in [
            "new", "check", "doctor", "test", "add", "install", "publish", "serve", "search",
        ] {
            let help = cli
                .find_subcommand_mut(name)
                .unwrap()
                .render_long_help()
                .to_string();
            assert_eq!(help.contains("--dir"), name != "search", "{name}: {help}");
        }
        // clap's inherited global flag remains accepted and search ignores it.
        let parsed = Cli::try_parse_from(["watane-dev", "search", "--dir", "x", "foo"]).unwrap();
        assert!(matches!(parsed.command, Command::Search { text, .. } if text == ["foo"]));
    }

    #[cfg(unix)] // Uses a POSIX symlink fixture.
    #[test]
    fn ac1_missing_home_resolves_existing_symlink_ancestor() {
        let root = tempfile::tempdir().unwrap();
        let link = root.path().join("alias");
        std::os::unix::fs::symlink(root.path(), &link).unwrap();
        assert_eq!(
            app_home(Some(link.join("new/nested")), &|_| String::new()).unwrap(),
            root.path().canonicalize().unwrap().join("new/nested")
        );
        assert!(!root.path().join("new").exists());
    }

    #[test]
    fn ac2_serve_next_url_is_last_and_mcp_keys_match_mode() {
        let result = json!({"reused": false, "pages": [{"url": "http://demo.localhost:7/"}]});
        for json in [false, true] {
            let next = serve_next(&result, json, "").unwrap();
            let prefix = if json { "result." } else { "" };
            assert_eq!(
                next,
                format!(
                    "The MCP url and token are new. Set or update your agent's MCP config with {prefix}mcp.url and {prefix}mcp.token (see AGENTS.md, \"MCP tools for your agent\"). Give the person this page: http://demo.localhost:7/"
                )
            );
        }
    }

    #[test]
    fn ac2_new_preview_next_includes_page_and_mcp_setup() {
        let next = serve_next(
            &json!({
                "reused": false,
                "pages": [{"url": "http://demo.localhost:7/"}],
                "mcp": {"url": "http://localhost:7/mcp/preview", "token": "wt_new"}
            }),
            true,
            "",
        )
        .unwrap();
        for text in [
            "Give the person this page: http://demo.localhost:7/",
            "MCP url and token are new",
            "Set or update your agent's MCP config",
            "result.mcp.url",
            "result.mcp.token",
            "MCP tools for your agent",
        ] {
            assert!(next.contains(text), "missing {text}: {next}");
        }
    }

    #[test]
    fn ac2_reused_preview_next_keeps_page_instruction() {
        assert_eq!(
            serve_next(
                &json!({
                    "reused": true,
                    "pages": [{"url": "http://demo.localhost:7/"}],
                    "mcp": {"url": "http://localhost:7/mcp/preview", "token": "wt_old"}
                }),
                true,
                ""
            )
            .as_deref(),
            Some("Give the person this page: http://demo.localhost:7/")
        );
    }

    #[test]
    fn ac2_new_preview_without_page_still_gives_mcp_setup() {
        let pageless = |reused| json!({"reused": reused, "pages": [{"slug": "demo", "url": null}], "mcp": {"url": "u", "token": "t"}});
        assert!(
            serve_next(&pageless(false), true, "")
                .unwrap()
                .starts_with("The MCP url and token are new.")
        );
        assert_eq!(serve_next(&pageless(true), true, ""), None);
    }

    #[test]
    fn ac4_failed_check_mod_errors_give_recovery_next() {
        for (file, contents, expected_code) in [
            (
                "wit/world.wit",
                "package mods:demo@0.1.0; world demo { export interface; }",
                crate::outcome::Code::ModInvalid,
            ),
            (
                "logic/build.rs",
                "fn main() {}",
                crate::outcome::Code::ModLogicFile,
            ),
        ] {
            let root = tempfile::tempdir().unwrap();
            let dir = root.path().join("demo");
            template::new_mod(&dir, "demo").unwrap();
            std::fs::write(dir.join(file), contents).unwrap();
            let checked = run(Cli {
                json: true,
                dir: Some(dir.clone()),
                command: Command::Check,
            });
            assert!(!checked.ok);
            assert_eq!(checked.errors[0].code, expected_code);
            assert_eq!(
                checked.next,
                Some(format!(
                    "Fix the errors, then run: watane-dev check --json --dir {}",
                    shell_path(dir.canonicalize().unwrap())
                ))
            );
        }
    }

    #[test]
    fn ac4_install_next_uses_last_available_page() {
        assert_eq!(
            install_next(&[
                json!({"page":"http://a.localhost:7/"}),
                json!({"page":null})
            ])
            .as_deref(),
            Some("Give the person this page: http://a.localhost:7/")
        );
        assert_eq!(install_next(&[json!({"page":null})]), None);
        assert_eq!(install_next(&[]), None);
    }

    #[test]
    fn ac7_install_help_and_default_wait() {
        let cli = Cli::try_parse_from(["watane-dev", "install"]).unwrap();
        assert!(matches!(
            cli.command,
            Command::Install {
                home: None,
                wait: None
            }
        ));
        use clap::CommandFactory;
        let help = Cli::command()
            .find_subcommand_mut("install")
            .unwrap()
            .render_help()
            .to_string();
        assert!(help.contains("--home"));
        assert!(help.contains("--wait"));
    }
    #[test]
    fn ac1_template_explains_publish_push_and_person_login() {
        let guide = include_str!("../template/AGENTS.md");
        for text in [
            "watane-dev publish --push --json",
            "env.gh_auth",
            "ask the person to run `gh auth login`",
            "finish a failed push",
        ] {
            assert!(guide.contains(text), "missing {text}");
        }
    }

    #[test]
    fn ac8_template_explains_home_install() {
        let guide = include_str!("../template/AGENTS.md");
        for text in [
            "watane-dev install --json",
            "approves in the app",
            "env.host_not_running",
            "start the app",
        ] {
            assert!(guide.contains(text), "missing {text}");
        }
    }

    #[test]
    fn ac1_all_commands_and_arguments_have_help() {
        use clap::CommandFactory;
        fn walk(command: &clap::Command) {
            for arg in command.get_arguments() {
                if !matches!(arg.get_id().as_str(), "help" | "version") {
                    assert!(
                        arg.get_help().is_some(),
                        "{}: {}",
                        command.get_name(),
                        arg.get_id()
                    );
                }
            }
            for sub in command.get_subcommands() {
                assert!(sub.get_about().is_some(), "{}", sub.get_name());
                walk(sub);
            }
        }
        walk(&Cli::command());
        assert!(
            Cli::command()
                .find_subcommand_mut("serve")
                .unwrap()
                .render_help()
                .to_string()
                .contains("deletes its data")
        );
        assert_eq!(
            serve_next(&json!({"stopped":true}), true, "").as_deref(),
            Some(
                "The preview and its data are gone. To start a new one, run: watane-dev serve --json"
            )
        );
    }

    #[test]
    fn ac1_provider_failure_sets_next_and_all_fixes() {
        let root = tempfile::tempdir().unwrap();
        let consumer = root.path().join("consumer");
        let provider = root.path().join("provider");
        template::new_mod(&consumer, "consumer").unwrap();
        template::new_mod(&provider, "provider").unwrap();
        deps::add_local(&consumer, &provider).unwrap();
        std::fs::write(provider.join("logic/build.rs"), "fn main() {}").unwrap();
        let tested = test_local(&consumer.canonicalize().unwrap());
        let expected = format!(
            "watane-dev test --json --dir {}",
            shell_path(provider.canonicalize().unwrap())
        );
        assert!(!tested.ok);
        assert_eq!(tested.next.as_deref(), Some(expected.as_str()));
        assert!(
            tested
                .errors
                .iter()
                .all(|p| p.fix.as_deref() == Some(expected.as_str()))
        );
    }

    #[test]
    fn provider_next_quotes_a_path_with_a_space() {
        let root = tempfile::tempdir().unwrap();
        let consumer = root.path().join("consumer");
        let provider = root.path().join("my provider");
        template::new_mod(&consumer, "consumer").unwrap();
        template::new_mod(&provider, "provider").unwrap();
        deps::add_local(&consumer, &provider).unwrap();
        std::fs::write(provider.join("logic/build.rs"), "fn main() {}").unwrap();
        let tested = test_local(&consumer.canonicalize().unwrap());
        let expected = format!(
            "watane-dev test --json --dir {}",
            shell_path(provider.canonicalize().unwrap())
        );
        assert_eq!(tested.next.as_deref(), Some(expected.as_str()));
    }

    /// The `item` and `menu` fixtures in a temporary folder, `item` a local consumer
    /// of `menu`, each with one contract file of one step.
    fn item_on_menu(item_step: &str, menu_step: &str) -> (tempfile::TempDir, PathBuf) {
        fn copy(from: &Path, to: &Path) {
            std::fs::create_dir_all(to).unwrap();
            for entry in std::fs::read_dir(from).unwrap() {
                let entry = entry.unwrap();
                let target = to.join(entry.file_name());
                if entry.file_type().unwrap().is_dir() {
                    copy(&entry.path(), &target);
                } else {
                    std::fs::copy(entry.path(), target).unwrap();
                }
            }
        }
        let root = tempfile::tempdir().unwrap();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let (item, menu) = (root.path().join("item"), root.path().join("menu"));
        copy(&fixtures.join("item"), &item);
        copy(&fixtures.join("menu"), &menu);
        for (dir, step) in [(&item, item_step), (&menu, menu_step)] {
            std::fs::create_dir_all(dir.join("tests")).unwrap();
            let file = format!(r#"{{"steps":[{{{step}}}]}}"#);
            std::fs::write(dir.join("tests/a.json"), file).unwrap();
        }
        deps::add_local(&item, &menu).unwrap();
        let item = item.canonicalize().unwrap();
        (root, item)
    }

    #[test]
    fn provider_uncovered_warning_names_the_provider() {
        let (_root, item) = item_on_menu(r#""deliver":"menu.ask""#, r#""call":"api.ping""#);
        let tested = test_local(&item);
        assert!(tested.ok, "{:?}", tested.errors);
        let messages: Vec<_> = tested.warnings.iter().map(|w| w.message.as_str()).collect();
        // A provider's warning names the provider; a `deliver` covers its function (menu.ask).
        assert_eq!(
            messages,
            [
                "menu: api.items is exported and no contract step calls it",
                "menu: api.click is exported and no contract step calls it",
                "menu.clicked is exported and no contract step calls it",
            ]
        );
    }

    #[test]
    fn provider_warnings_survive_a_failing_consumer() {
        // #426 F1.1: menu passes with uncovered exports; item's one step names no function.
        let (_root, item) = item_on_menu(r#""call":"menu.nope""#, r#""call":"api.ping""#);
        let tested = test_local(&item);
        assert!(!tested.ok, "{:?}", tested.warnings);
        let messages: Vec<_> = tested.warnings.iter().map(|w| w.message.as_str()).collect();
        assert!(
            messages.contains(&"menu: api.items is exported and no contract step calls it"),
            "{messages:?} {:?}",
            tested.errors
        );
    }

    #[test]
    fn ac2_consumer_failure_keeps_local_next() {
        let root = tempfile::tempdir().unwrap();
        let consumer = root.path().join("consumer");
        template::new_mod(&consumer, "consumer").unwrap();
        std::fs::write(consumer.join("logic/build.rs"), "fn main() {}").unwrap();
        let tested = test_local(&consumer.canonicalize().unwrap());
        assert!(!tested.ok);
        assert_eq!(tested.next.as_deref(), Some("Remove logic/build.rs"));
    }

    #[test]
    fn ac2_first_failing_provider_decides_next() {
        let root = tempfile::tempdir().unwrap();
        let consumer = root.path().join("consumer");
        template::new_mod(&consumer, "consumer").unwrap();
        for slug in ["alpha", "beta"] {
            let provider = root.path().join(slug);
            template::new_mod(&provider, slug).unwrap();
            deps::add_local(&consumer, &provider).unwrap();
            std::fs::write(provider.join("logic/build.rs"), "fn main() {}").unwrap();
        }
        let tested = test_local(&consumer.canonicalize().unwrap());
        assert!(!tested.ok);
        assert_eq!(
            tested.next,
            Some(format!(
                "watane-dev test --json --dir {}",
                shell_path(root.path().join("alpha").canonicalize().unwrap())
            ))
        );
        assert!(
            tested
                .errors
                .iter()
                .all(|p| p.message.starts_with("alpha: "))
        );
    }

    #[test]
    fn ac7a_next_uses_consumer_page_after_providers() {
        assert_eq!(
            serve_next(
                &json!({"pages":[
                    {"slug":"a","url":"http://a.localhost:123/"},
                    {"slug":"b","url":"http://b.localhost:123/"}
                ]}),
                true,
                ""
            )
            .as_deref(),
            Some("Give the person this page: http://b.localhost:123/")
        );
        assert_eq!(
            serve_next(
                &json!({"pages":[
                    {"slug":"a","url":"http://a.localhost:123/"},
                    {"slug":"b","url":null}
                ]}),
                true,
                ""
            ),
            None
        );
    }

    #[test]
    fn s86_ac1_test_and_serve_take_home() {
        use clap::CommandFactory;
        Cli::try_parse_from(["watane-dev", "test", "--json", "--home", "/x", "--dir", "m"])
            .unwrap();
        Cli::try_parse_from(["watane-dev", "serve", "--stop", "--home", "/x"]).unwrap();
        for name in ["test", "serve"] {
            let help = Cli::command()
                .find_subcommand_mut(name)
                .unwrap()
                .render_help()
                .to_string();
            assert!(help.contains("--home <HOME>"), "{help}");
            assert!(help.contains("Home of the running watane app"), "{help}");
        }
    }

    #[cfg(unix)] // Uses fixed absolute Unix paths as the command oracle.
    #[test]
    fn s86_ac2_reruns_end_in_dir_and_home_only_as_given() {
        use crate::outcome::Code;
        let dir = Path::new("/w/my mod");
        assert_eq!(rerun_args(false, dir, None), "");
        assert_eq!(rerun_args(true, dir, None), " --dir '/w/my mod'");
        assert_eq!(
            rerun_args(true, dir, Some("/h".into())),
            " --dir '/w/my mod' --home /h"
        );
        let args = " --dir /w/m --home /h";
        let unit =
            Problem::new(Code::TestUnit, "x").fix("Fix it, then run: watane-dev test --json");
        assert_eq!(
            rewritten_fix(&unit, "test", args).unwrap(),
            "Fix it, then run: watane-dev test --json --dir /w/m --home /h"
        );
        assert_eq!(
            rewritten_fix(&unit, "serve", args).unwrap(),
            "Fix it, then run: watane-dev serve --json --dir /w/m --home /h"
        );
        let missing = Problem::new(Code::ModReleaseProviderMissing, "x")
            .fix("Start the watane app, then run: watane-dev add --release k/p@0.1.0");
        assert_eq!(
            rewritten_fix(&missing, "serve", args).unwrap(),
            "Start the watane app, then run: watane-dev add --release k/p@0.1.0 --dir /w/m --home /h"
        );
        assert_eq!(
            failed_test_next(&[], "serve", args),
            "watane-dev serve --json --dir /w/m --home /h"
        );
        assert_eq!(
            serve_next(&json!({"stopped":true}), true, " --dir /w/m").unwrap(),
            "The preview and its data are gone. To start a new one, run: watane-dev serve --json --dir /w/m"
        );
    }

    #[test]
    fn s86_ac3_missing_home_fix_ends_in_the_rerun_with_a_placeholder() {
        let rerun = |home: &str| format!("watane-dev search --json x{home}");
        let missing = PathBuf::from("x/../h");
        let e = app_home(Some(missing), &rerun).unwrap_err();
        assert_eq!(
            e[0].fix.as_deref(),
            Some(
                "Pass --home the folder that the watane app uses (x does not exist), then run: watane-dev search --json x --home <folder>"
            )
        );
    }

    #[test]
    fn s86_ac4_rename_names_the_snake_form_only_when_it_differs() {
        assert_eq!(
            replace_text("counter", "tally"),
            "Replace counter with tally at each result.mentions entry"
        );
        assert_eq!(
            replace_text("reading-list", "ratings"),
            "Replace reading-list with ratings (and reading_list with ratings) at each result.mentions entry"
        );
        assert_eq!(
            replace_text("ratings", "my-ratings"),
            "Replace ratings with my-ratings (and ratings with my_ratings) at each result.mentions entry"
        );
    }

    // Adversary S402: two publishes of one folder at once (two homes, or an agent that retries)
    // share the staging folder `<cache>/publish/<h8>/`, so one may pack the other's deps.json or
    // a half-removed tree: the package sent differs from the tested folder beyond its own key.
    #[test]
    fn adv_s402_concurrent_staging_mixes_packages() {
        fn copy(from: &Path, to: &Path) {
            std::fs::create_dir_all(to).unwrap();
            for entry in std::fs::read_dir(from).unwrap() {
                let entry = entry.unwrap();
                let dest = to.join(entry.file_name());
                if entry.file_type().unwrap().is_dir() {
                    copy(&entry.path(), &dest);
                } else {
                    std::fs::copy(entry.path(), dest).unwrap();
                }
            }
        }
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().canonicalize().unwrap().join("item");
        copy(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/item"),
            &folder,
        );
        std::fs::create_dir_all(folder.join("ui")).unwrap();
        std::fs::write(folder.join("ui/index.html"), "<title>item</title>").unwrap();
        for i in 0..64 {
            std::fs::write(folder.join(format!("ui/f{i}.js")), format!("// {i}")).unwrap();
        }
        std::fs::write(folder.join("deps.json"), r#"{"mods:menu":null}"#).unwrap();
        let tested: std::collections::BTreeSet<String> = watane_pkg::pack(&folder, false)
            .unwrap()
            .paths()
            .map(str::to_string)
            .collect();
        // The other publish (another home, key 9) runs the same steps on the same folder and the
        // same `<cache>/publish/` at once (TECHNICAL 9.7.1 step 3).
        let staging = root.path().join("cache/publish");
        let run = |key: watane_pkg::PublisherKey| {
            let mut bad = Vec::new();
            for _ in 0..100 {
                // Each publish packs its own stage: a refusal here is a collision too.
                let package = match pack_staged(&folder, &key, false, &staging) {
                    Ok(package) => package,
                    Err(e) => {
                        bad.push(format!("the publish to the home of {key} was refused: {e}"));
                        continue;
                    }
                };
                let deps: serde_json::Value =
                    serde_json::from_slice(package.file("deps.json").unwrap_or(b"null"))
                        .unwrap_or(serde_json::Value::Null);
                let files: std::collections::BTreeSet<String> =
                    package.paths().map(str::to_string).collect();
                if deps != json!({"mods:menu": key.to_string()}) || files != tested {
                    bad.push(format!(
                        "sent to the home of {key}: deps.json {deps}, {} of {} files",
                        files.len(),
                        tested.len()
                    ));
                }
            }
            bad
        };
        let bad: Vec<String> = std::thread::scope(|scope| {
            let other = scope.spawn(|| run(watane_pkg::PublisherKey::from_bytes([9; 32])));
            let mut bad = run(watane_pkg::PublisherKey::from_bytes([7; 32]));
            bad.extend(other.join().unwrap());
            bad
        });
        assert!(
            bad.is_empty(),
            "{} mixed packages, e.g. {:?}",
            bad.len(),
            bad.first()
        );
        // Each stage is removed after packing.
        assert_eq!(std::fs::read_dir(&staging).unwrap().count(), 0);
    }
}
