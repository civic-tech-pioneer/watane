//! The result of every command: `Outcome`, `Problem` and the error codes with
//! their classes, as one JSON object or as text (TECHNICAL 2.1-2.3). Every error
//! has a code, a file and line where known, and a fix.

use serde::Serialize;
use std::path::PathBuf;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(into = "&'static str")]
pub enum Code {
    NewPrebuiltRenamed,
    NewForkUnavailable,
    NewForkDiffers,
    PublishForkUnavailable,
    UsageNoSource,
    ModReleaseProviderMissing,
    DepsLockInvalid,
    EnvDepsPlatform,
    EnvDepsCacheLocked,
    DepsUnavailable,
    DepsVerificationRefused,
    PublishProviderUnlisted,
    ReleaseTarget,
    ReleaseDenied,
    ReleaseIncomplete,
    UsageArgs,
    UsageNotAMod,
    UsageSlug,
    UsageExists,
    UsageProvider,
    PublishVersionExists,
    PublishProviderVersion,
    ModSelfDependency,
    ModDependencyCycle,
    ModProviderMissing,
    EnvWataneMissing,
    EnvPreviewStart,
    EnvHostNotRunning,
    ModInvalid,
    ModSymlink,
    HostDeclined,
    HostRefused,
    HostFailed,
    HostNoAnswer,
    EnvToolchain,
    EnvNoWasmTarget,
    EnvAllowlist,
    ModCargoKey,
    ModDependency,
    ModLogicFile,
    ModNoContractTests,
    TestUnit,
    TestUnitLimit,
    TestContractFile,
    TestContract,
    TestStateAwaitWrite,
    TestUncovered,
    ModProviderPreviewOnly,
    BuildResolve,
    BuildCompile,
    BuildReadsOutside,
    BuildImports,
    PreviewPrevious,
    PreviewFakeClaudeMissing,
    PreviewScriptedOpenaiMissing,
    PreviewFollowedKeysFixture,
    PreviewFollowedReadFixture,
    PreviewEnvFixture,
    PreviewCallerScopeFixture,
    PreviewJudgeGrantMissing,
    EnvGitMissing,
    EnvGhMissing,
    EnvGhAuth,
    EnvGitIdentity,
    PublishOriginDiffers,
    PublishRepositoryExists,
    PublishPushFailed,
    Internal,
}
impl Code {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NewForkUnavailable => "new.fork_unavailable",
            Self::NewForkDiffers => "new.fork_differs",
            Self::PublishForkUnavailable => "publish.fork_unavailable",
            Self::NewPrebuiltRenamed => "new.prebuilt_renamed",
            Self::UsageNoSource => "usage.no_source",
            Self::ModReleaseProviderMissing => "mod.release_provider_missing",
            Self::DepsLockInvalid => "deps.lock_invalid",
            Self::EnvDepsPlatform => "env.deps_platform",
            Self::EnvDepsCacheLocked => "env.deps_cache_locked",
            Self::DepsUnavailable => "deps.unavailable",
            Self::DepsVerificationRefused => "deps.verification_refused",
            Self::PublishProviderUnlisted => "publish.provider_unlisted",
            Self::ReleaseTarget => "release.target",
            Self::ReleaseDenied => "release.denied",
            Self::ReleaseIncomplete => "release.incomplete",
            Self::UsageArgs => "usage.args",
            Self::UsageNotAMod => "usage.not_a_mod",
            Self::UsageSlug => "usage.slug",
            Self::UsageExists => "usage.exists",
            Self::UsageProvider => "usage.provider",
            Self::PublishVersionExists => "publish.version_exists",
            Self::PublishProviderVersion => "publish.provider_version",
            Self::ModSelfDependency => "mod.self_dependency",
            Self::ModDependencyCycle => "mod.dependency_cycle",
            Self::ModProviderMissing => "mod.provider_missing",
            Self::EnvWataneMissing => "env.watane_missing",
            Self::EnvPreviewStart => "env.preview_start",
            Self::EnvHostNotRunning => "env.host_not_running",
            Self::ModInvalid => "mod.invalid",
            Self::ModSymlink => "mod.symlink",
            Self::HostDeclined => "host.declined",
            Self::HostRefused => "host.refused",
            Self::HostFailed => "host.failed",
            Self::HostNoAnswer => "host.no_answer",
            Self::EnvToolchain => "env.toolchain",
            Self::EnvNoWasmTarget => "env.no_wasm_target",
            Self::EnvAllowlist => "env.allowlist",
            Self::ModCargoKey => "mod.cargo_key",
            Self::ModDependency => "mod.dependency",
            Self::ModLogicFile => "mod.logic_file",
            Self::ModNoContractTests => "mod.no_contract_tests",
            Self::TestUnit => "test.unit",
            Self::TestUnitLimit => "test.unit_limit",
            Self::TestContractFile => "test.contract_file",
            Self::TestContract => "test.contract",
            Self::TestStateAwaitWrite => "test.state_await_write",
            Self::TestUncovered => "test.uncovered",
            Self::ModProviderPreviewOnly => "mod.provider_preview_only",
            Self::BuildResolve => "build.resolve",
            Self::BuildCompile => "build.compile",
            Self::BuildReadsOutside => "build.reads_outside",
            Self::BuildImports => "build.imports",
            Self::PreviewPrevious => "preview.previous",
            Self::PreviewFakeClaudeMissing => "preview.fake_claude_missing",
            Self::PreviewScriptedOpenaiMissing => "preview.scripted_openai_missing",
            Self::PreviewFollowedKeysFixture => "preview.followed_keys_fixture",
            Self::PreviewFollowedReadFixture => "preview.followed_read_fixture",
            Self::PreviewEnvFixture => "preview.env_fixture",
            Self::PreviewCallerScopeFixture => "preview.caller_scope_fixture",
            Self::PreviewJudgeGrantMissing => "preview.judge_grant_missing",
            Self::EnvGitMissing => "env.git_missing",
            Self::EnvGhMissing => "env.gh_missing",
            Self::EnvGhAuth => "env.gh_auth",
            Self::EnvGitIdentity => "env.git_identity",
            Self::PublishOriginDiffers => "publish.origin_differs",
            Self::PublishRepositoryExists => "publish.repository_exists",
            Self::PublishPushFailed => "publish.push_failed",
            Self::Internal => "internal",
        }
    }
    pub fn class(self) -> Class {
        match self {
            Self::NewPrebuiltRenamed
            | Self::PreviewPrevious
            | Self::PreviewFakeClaudeMissing
            | Self::PreviewScriptedOpenaiMissing
            | Self::PreviewJudgeGrantMissing
            | Self::PublishProviderUnlisted
            | Self::NewForkUnavailable
            | Self::NewForkDiffers
            | Self::PublishForkUnavailable
            | Self::TestUncovered
            | Self::TestStateAwaitWrite
            | Self::ModProviderPreviewOnly => Class::Warning,
            Self::UsageNoSource
            | Self::UsageArgs
            | Self::UsageNotAMod
            | Self::UsageSlug
            | Self::UsageExists
            | Self::UsageProvider
            | Self::PreviewFollowedKeysFixture
            | Self::PreviewFollowedReadFixture
            | Self::PreviewEnvFixture
            | Self::PreviewCallerScopeFixture => Class::Usage,
            Self::EnvWataneMissing
            | Self::EnvHostNotRunning
            | Self::EnvPreviewStart
            | Self::EnvToolchain
            | Self::EnvNoWasmTarget
            | Self::EnvAllowlist
            | Self::EnvDepsPlatform
            | Self::EnvDepsCacheLocked
            | Self::DepsUnavailable => Class::Env,
            Self::ModReleaseProviderMissing
            | Self::ReleaseTarget
            | Self::DepsLockInvalid
            | Self::PublishVersionExists
            | Self::PublishProviderVersion
            | Self::ModInvalid
            | Self::ModSelfDependency
            | Self::ModDependencyCycle
            | Self::ModProviderMissing
            | Self::ModSymlink
            | Self::ModCargoKey
            | Self::ModDependency
            | Self::ModLogicFile
            | Self::ModNoContractTests
            | Self::TestUnit
            | Self::TestUnitLimit
            | Self::TestContractFile
            | Self::TestContract
            | Self::BuildResolve
            | Self::BuildCompile
            | Self::BuildReadsOutside
            | Self::BuildImports => Class::Mod,
            Self::DepsVerificationRefused
            | Self::ReleaseDenied
            | Self::ReleaseIncomplete
            | Self::HostDeclined
            | Self::HostRefused
            | Self::HostFailed
            | Self::HostNoAnswer => Class::Refused,
            Self::EnvGitMissing | Self::EnvGhMissing | Self::EnvGhAuth | Self::EnvGitIdentity => {
                Class::Env
            }
            Self::PublishOriginDiffers | Self::PublishRepositoryExists => Class::Mod,
            Self::PublishPushFailed => Class::Refused,
            Self::Internal => Class::Internal,
        }
    }
}
impl From<Code> for &'static str {
    fn from(code: Code) -> Self {
        code.as_str()
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Class {
    Warning = 0,
    Mod = 1,
    Usage = 2,
    Env = 3,
    Refused = 4,
    Internal = 5,
}
#[derive(Debug, Clone, Serialize)]
pub struct Problem {
    pub code: Code,
    pub message: String,
    pub file: Option<String>,
    pub line: Option<u32>,
    pub column: Option<u32>,
    pub fix: Option<String>,
}
impl Problem {
    pub fn new(code: Code, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            file: None,
            line: None,
            column: None,
            fix: None,
        }
    }
    pub fn at(mut self, file: impl Into<String>, line: Option<u32>, column: Option<u32>) -> Self {
        self.file = Some(file.into());
        self.line = line;
        self.column = column;
        self
    }
    pub fn fix(mut self, fix: impl Into<String>) -> Self {
        self.fix = Some(fix.into());
        self
    }
    pub fn internal(error: impl ToString) -> Self {
        Self::new(Code::Internal, error.to_string()).fix("Check the paths and permissions")
    }
}
#[derive(Debug, Serialize)]
pub struct Outcome {
    pub schema: u32,
    pub command: &'static str,
    pub ok: bool,
    pub dir: Option<PathBuf>,
    pub result: Option<serde_json::Value>,
    pub errors: Vec<Problem>,
    pub warnings: Vec<Problem>,
    pub next: Option<String>,
}
impl Outcome {
    pub fn new(command: &'static str, dir: Option<PathBuf>) -> Self {
        Self {
            schema: 1,
            command,
            ok: true,
            dir,
            result: None,
            errors: vec![],
            warnings: vec![],
            next: None,
        }
    }
    pub fn fail(mut self, errors: Vec<Problem>) -> Self {
        self.ok = false;
        self.errors = errors;
        self
    }
    pub fn exit_code(&self) -> u8 {
        self.errors.first().map_or(0, |e| e.code.class() as u8)
    }
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("outcome serializes")
    }
    pub fn to_text(&self) -> String {
        let mut text = String::new();
        for (kind, items) in [("error", &self.errors), ("warning", &self.warnings)] {
            for e in items {
                text.push_str(&format!(
                    "{kind}[{}]: {}\n",
                    e.code.as_str(),
                    safe_text(&e.message)
                ));
                if let Some(f) = &e.file {
                    text.push_str(&format!("  --> {}", safe_text(f)));
                    if let Some(l) = e.line {
                        text.push_str(&format!(":{l}"));
                        if let Some(c) = e.column {
                            text.push_str(&format!(":{c}"));
                        }
                    }
                    text.push('\n');
                }
                if let Some(f) = &e.fix {
                    text.push_str(&format!("  fix: {}\n", safe_text(&text_rerun(f))));
                }
            }
        }
        text.push_str(&format!(
            "{}: {}\n",
            self.command,
            if self.ok { "ok" } else { "failed" }
        ));
        if let Some(serde_json::Value::Object(fields)) = &self.result {
            for (k, v) in fields {
                if self.command == "publish" && k == "link" && v.is_null() {
                    text.push_str("link: none yet\n");
                } else if !(self.command == "add"
                    && k == "path"
                    && v.is_null()
                    && fields
                        .get("release")
                        .is_some_and(|release| !release.is_null()))
                {
                    text_fields(k, v, &mut text);
                }
            }
        }
        if let Some(next) = &self.next {
            text.push_str(&format!("next: {}\n", safe_text(&text_rerun(next))));
        }
        text
    }
}

// Keep each value on its own text-mode line, including names supplied by a mod.
fn safe_text(value: &str) -> String {
    let mut text = String::with_capacity(value.len());
    for ch in value.chars() {
        if ch.is_control() || matches!(ch, '\u{2028}' | '\u{2029}') {
            text.extend(ch.escape_default());
        } else {
            text.push(ch);
        }
    }
    text
}

// Text-mode reruns omit only the CLI flag. A quoted path can contain " --json"
// as literal filename text, which must survive unchanged (TECHNICAL 2.3).
fn text_rerun(value: &str) -> String {
    let mut result = String::with_capacity(value.len());
    let mut index = 0;
    let mut command = false;
    let mut quote = None;
    while index < value.len() {
        let remaining = &value[index..];
        let previous = value[..index].chars().next_back();
        if quote.is_none()
            && remaining.starts_with("watane-dev ")
            && previous.is_none_or(|ch| !ch.is_alphanumeric() && ch != '_' && ch != '-')
        {
            command = true;
        }
        if command && quote.is_none() && remaining.starts_with(" --json") {
            let after = &remaining[7..];
            if after.is_empty() || after.starts_with(char::is_whitespace) {
                index += 7;
                continue;
            }
        }
        let ch = remaining
            .chars()
            .next()
            .expect("the index is in the string");
        if ch == '\\' && quote != Some('\'') {
            result.push(ch);
            index += ch.len_utf8();
            if let Some(next) = value[index..].chars().next() {
                result.push(next);
                index += next.len_utf8();
            }
            continue;
        }
        let apostrophe_in_word = ch == '\''
            && quote.is_none()
            && previous.is_some_and(char::is_alphanumeric)
            && remaining[ch.len_utf8()..]
                .chars()
                .next()
                .is_some_and(char::is_alphanumeric);
        if (ch == '\'' || ch == '"') && !apostrophe_in_word {
            if quote == Some(ch) {
                quote = None;
            } else if quote.is_none() {
                quote = Some(ch);
            }
        }
        result.push(ch);
        index += ch.len_utf8();
    }
    result
}

fn text_value(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Null => "missing".into(),
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Array(items) if items.is_empty() => "none".into(),
        serde_json::Value::Array(items) => {
            items.iter().map(text_value).collect::<Vec<_>>().join(", ")
        }
        serde_json::Value::Object(fields) => fields
            .iter()
            .map(|(k, v)| format!("{k}: {}", text_value(v)))
            .collect::<Vec<_>>()
            .join(", "),
        other => other.to_string(),
    }
}
fn text_fields(key: &str, value: &serde_json::Value, text: &mut String) {
    if let serde_json::Value::Object(fields) = value {
        for (field, value) in fields {
            text_fields(&format!("{key}.{field}"), value, text);
        }
    } else if let serde_json::Value::Array(items) = value
        && items.iter().any(serde_json::Value::is_object)
    {
        for (index, item) in items.iter().enumerate() {
            text_fields(&format!("{key}.{index}"), item, text);
        }
    } else {
        text.push_str(&format!(
            "{}: {}\n",
            safe_text(key),
            safe_text(&text_value(value))
        ));
    }
}

#[cfg(test)]
mod tests {
    /// Whether `test` (check, build, unit, contract) may return the code as an error.
    /// No wildcard: a new code must be placed here to compile.
    fn test_pipeline_error(code: Code) -> Option<bool> {
        match code {
            Code::UsageNotAMod
            | Code::UsageArgs
            | Code::ModInvalid
            | Code::ModSymlink
            | Code::ModCargoKey
            | Code::ModDependency
            | Code::ModLogicFile
            | Code::ModNoContractTests
            | Code::ModSelfDependency
            | Code::ModDependencyCycle
            | Code::ModProviderMissing
            | Code::ModReleaseProviderMissing
            | Code::EnvWataneMissing
            | Code::EnvToolchain
            | Code::EnvNoWasmTarget
            | Code::EnvAllowlist
            | Code::TestUnit
            | Code::TestUnitLimit
            | Code::TestContractFile
            | Code::TestContract
            | Code::BuildResolve
            | Code::BuildCompile
            | Code::BuildReadsOutside
            | Code::BuildImports
            | Code::Internal => Some(true),
            Code::TestUncovered | Code::TestStateAwaitWrite => Some(false),
            Code::ModProviderPreviewOnly
            | Code::NewPrebuiltRenamed
            | Code::NewForkUnavailable
            | Code::NewForkDiffers
            | Code::PublishForkUnavailable
            | Code::UsageNoSource
            | Code::PublishProviderUnlisted
            | Code::UsageSlug
            | Code::UsageExists
            | Code::UsageProvider
            | Code::PublishVersionExists
            | Code::PublishProviderVersion
            | Code::EnvPreviewStart
            | Code::EnvHostNotRunning
            | Code::HostDeclined
            | Code::HostRefused
            | Code::HostFailed
            | Code::HostNoAnswer
            | Code::PreviewPrevious
            | Code::PreviewFakeClaudeMissing
            | Code::PreviewScriptedOpenaiMissing
            | Code::PreviewFollowedKeysFixture
            | Code::PreviewFollowedReadFixture
            | Code::PreviewEnvFixture
            | Code::PreviewCallerScopeFixture
            | Code::PreviewJudgeGrantMissing
            | Code::EnvGitMissing
            | Code::EnvGhMissing
            | Code::EnvGhAuth
            | Code::EnvGitIdentity
            | Code::PublishOriginDiffers
            | Code::PublishRepositoryExists
            | Code::PublishPushFailed
            | Code::DepsLockInvalid
            | Code::EnvDepsPlatform
            | Code::EnvDepsCacheLocked
            | Code::DepsUnavailable
            | Code::DepsVerificationRefused => None,
            Code::ReleaseTarget | Code::ReleaseDenied | Code::ReleaseIncomplete => None,
        }
    }
    /// Every code, listed once: the match the macro makes from the same list has no wildcard,
    /// so a code left out of `ALL_CODES` does not compile (#426 P1.2).
    macro_rules! all_codes {
        ($($code:ident),* $(,)?) => {
            const ALL_CODES: &[Code] = &[$(Code::$code),*];
            fn listed(code: Code) {
                match code {
                    $(Code::$code)|* => {}
                }
            }
        };
    }
    all_codes!(
        NewPrebuiltRenamed,
        NewForkUnavailable,
        NewForkDiffers,
        PublishForkUnavailable,
        UsageNoSource,
        ModReleaseProviderMissing,
        DepsLockInvalid,
        EnvDepsPlatform,
        EnvDepsCacheLocked,
        DepsUnavailable,
        DepsVerificationRefused,
        PublishProviderUnlisted,
        ReleaseTarget,
        ReleaseDenied,
        ReleaseIncomplete,
        UsageArgs,
        UsageNotAMod,
        UsageSlug,
        UsageExists,
        UsageProvider,
        PublishVersionExists,
        PublishProviderVersion,
        ModSelfDependency,
        ModDependencyCycle,
        ModProviderMissing,
        EnvWataneMissing,
        EnvPreviewStart,
        EnvHostNotRunning,
        ModInvalid,
        ModSymlink,
        HostDeclined,
        HostRefused,
        HostFailed,
        HostNoAnswer,
        EnvToolchain,
        EnvNoWasmTarget,
        EnvAllowlist,
        ModCargoKey,
        ModDependency,
        ModLogicFile,
        ModNoContractTests,
        TestUnit,
        TestUnitLimit,
        TestContractFile,
        TestContract,
        TestUncovered,
        TestStateAwaitWrite,
        ModProviderPreviewOnly,
        BuildResolve,
        BuildCompile,
        BuildReadsOutside,
        BuildImports,
        PreviewPrevious,
        PreviewFakeClaudeMissing,
        PreviewScriptedOpenaiMissing,
        PreviewFollowedKeysFixture,
        PreviewFollowedReadFixture,
        PreviewEnvFixture,
        PreviewCallerScopeFixture,
        PreviewJudgeGrantMissing,
        EnvGitMissing,
        EnvGhMissing,
        EnvGhAuth,
        EnvGitIdentity,
        PublishOriginDiffers,
        PublishRepositoryExists,
        PublishPushFailed,
        Internal,
    );
    #[test]
    fn ac1_test_pipeline_error_codes_are_never_warning_class() {
        let mut errors = 0;
        for &code in ALL_CODES {
            listed(code);
            match test_pipeline_error(code) {
                Some(true) => {
                    errors += 1;
                    assert_ne!(code.class(), Class::Warning, "{}", code.as_str());
                }
                Some(false) => assert_eq!(code.class(), Class::Warning),
                None => {}
            }
        }
        assert!(errors > 0);
    }
    use super::*;

    #[test]
    fn s190_mod_filename_cannot_forge_text_output() {
        let mut out = Outcome::new("check", None);
        out.errors.push(
            Problem::new(Code::ModInvalid, "bad\nnext: forged")
                .at("mod\r\nnext: forged", None, None)
                .fix("rename\tthis\nnext: forged"),
        );
        out.result = Some(serde_json::json!({"path\nnext": "a\u{0000}b"}));
        out.next = Some("watane-dev check --json --dir 'bad\nnext: forged'".into());
        let text = out.to_text();
        assert_eq!(
            text.lines()
                .filter(|line| line.starts_with("next:"))
                .count(),
            1,
            "{text}"
        );
        assert!(text.contains("bad\\nnext: forged"), "{text}");
        assert!(text.contains("mod\\r\\nnext: forged"), "{text}");
        assert!(text.contains("rename\\tthis"), "{text}");
        assert!(text.contains("path\\nnext: a\\u{0}b"), "{text}");
        assert!(out.to_json().contains("bad\\nnext: forged"));
    }

    #[test]
    fn adv_s190_unicode_line_separator_cannot_forge_next_line() {
        let mut out = Outcome::new("check", None);
        out.errors.push(
            Problem::new(
                Code::ModLogicFile,
                "logic/x\u{2028}next: forged is not allowed",
            )
            .at("logic/x\u{2029}fix: forged", None, None),
        );
        let text = out.to_text();
        let forged: Vec<char> = text
            .chars()
            .filter(|c| {
                matches!(
                    c,
                    '\u{b}' | '\u{c}' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}'
                )
            })
            .collect();
        assert!(
            forged.is_empty(),
            "unescaped line breaks {forged:?} in {text:?}"
        );
    }

    #[test]
    fn s155_text_identifies_a_release_instead_of_reporting_a_missing_local_path() {
        let mut out = Outcome::new("add", None);
        out.result = Some(serde_json::json!({
            "path": null, "release": "example/provider@1.0.0", "other": null
        }));
        assert_eq!(
            out.to_text(),
            "add: ok\nother: missing\nrelease: example/provider@1.0.0\n"
        );
        assert!(out.result.as_ref().unwrap()["path"].is_null());
        out.result = Some(serde_json::json!({"path": "../provider"}));
        assert_eq!(out.to_text(), "add: ok\npath: ../provider\n");
    }

    #[test]
    fn s185_text_reruns_stay_in_text_mode() {
        let mut out = Outcome::new("check", None);
        out.errors.push(
            Problem::new(Code::ModInvalid, "broken")
                .fix("Fix it, then run: watane-dev check --json --dir /mod"),
        );
        out.next = Some("watane-dev check --json --dir /mod".into());
        assert!(
            out.to_text()
                .contains("fix: Fix it, then run: watane-dev check --dir /mod")
        );
        assert!(out.to_text().contains("next: watane-dev check --dir /mod"));
        assert!(!out.to_text().contains("--json"));
    }

    #[test]
    fn adv_s185_text_fix_keeps_json_in_quoted_path() {
        let mut out = Outcome::new("check", None);
        out.errors.push(
            Problem::new(Code::ModInvalid, "broken")
                .fix("Fix it, then run: watane-dev check --json --dir '/tmp/mod --json folder'"),
        );
        assert!(
            out.to_text()
                .contains("fix: Fix it, then run: watane-dev check --dir '/tmp/mod --json folder'"),
            "{}",
            out.to_text()
        );
    }

    #[test]
    fn regress_s185_text_fix_drops_json_after_run_prose() {
        let mut out = Outcome::new("publish", None);
        out.errors.push(Problem::new(Code::ModInvalid, "local provider").fix(
            "Run watane-dev publish --json --dir /p to publish the provider or find its existing release, then replace <release> and run: watane-dev add --release <release> --json --dir /m",
        ));
        out.next = Some("watane-dev publish --json --dir /p".into());
        let text = out.to_text();
        assert!(!text.contains("--json"), "{text}");
    }

    #[test]
    fn adv_s185_quoted_path_naming_a_rerun_keeps_json() {
        let mut out = Outcome::new("check", None);
        out.next = Some("watane-dev check --json --dir '/tmp/x: watane-dev y --json z'".into());
        assert_eq!(
            out.to_text(),
            "check: ok\nnext: watane-dev check --dir '/tmp/x: watane-dev y --json z'\n"
        );
    }

    #[test]
    fn s185_text_rerun_keeps_flag_like_text_and_handles_apostrophe() {
        assert_eq!(
            text_rerun("Run each error's fix, then run: watane-dev doctor --json --dir '/a b'"),
            "Run each error's fix, then run: watane-dev doctor --dir '/a b'"
        );
        assert_eq!(
            text_rerun("watane-dev check --jsonl --json=x --dir /a\\ --json --json"),
            "watane-dev check --jsonl --json=x --dir /a\\ --json"
        );
    }

    #[test]
    fn s190_rerun_recognizes_only_a_command_start() {
        assert_eq!(
            text_rerun("notwatane-dev check --json"),
            "notwatane-dev check --json"
        );
        assert_eq!(
            text_rerun("pre-watane-dev check --json"),
            "pre-watane-dev check --json"
        );
        assert_eq!(text_rerun("watane-dev check --json"), "watane-dev check");
        assert_eq!(
            text_rerun("Run: watane-dev check --json"),
            "Run: watane-dev check"
        );
    }

    #[test]
    fn ac7_fork_warning_codes_do_not_fail_the_command() {
        for (code, text) in [
            (Code::NewForkUnavailable, "new.fork_unavailable"),
            (Code::NewForkDiffers, "new.fork_differs"),
            (Code::PublishForkUnavailable, "publish.fork_unavailable"),
        ] {
            assert_eq!(code.class(), Class::Warning);
            assert_eq!(serde_json::to_value(code).unwrap(), text);
            let mut out = Outcome::new("new", None);
            out.warnings.push(Problem::new(code, "warning"));
            assert_eq!(out.exit_code(), 0);
            assert!(out.ok);
        }
    }
    #[test]
    fn ac1_publish_null_link_is_none_yet_only_in_text() {
        let mut out = Outcome::new("publish", None);
        out.result = Some(serde_json::json!({"link": null, "other": null}));
        assert_eq!(
            out.to_text(),
            "publish: ok\nlink: none yet\nother: missing\n"
        );
        assert!(
            serde_json::from_str::<serde_json::Value>(&out.to_json()).unwrap()["result"]["link"]
                .is_null()
        );
        out.command = "check";
        assert_eq!(out.to_text(), "check: ok\nlink: missing\nother: missing\n");
    }

    #[test]
    fn ac1_empty_text_lists_print_none_and_nonempty_lists_are_unchanged() {
        assert_eq!(text_value(&serde_json::json!([])), "none");
        assert_eq!(text_value(&serde_json::json!(["a", "b"])), "a, b");
        assert_eq!(
            text_value(&serde_json::json!([1, true, null])),
            "1, true, missing"
        );
        let mut out = Outcome::new("check", None);
        out.result = Some(serde_json::json!({"calls": []}));
        assert_eq!(out.to_text(), "check: ok\ncalls: none\n");
    }

    #[test]
    fn ac4_object_lists_use_indexed_dotted_keys() {
        let mut out = Outcome::new("serve", None);
        out.result = Some(serde_json::json!({
            "pages": [{"slug": "x", "url": "http://x.localhost/"}, {"slug": "y", "url": null}],
            "providers": [], "grants": ["storage", "call"]
        }));
        assert_eq!(
            out.to_text(),
            "serve: ok\ngrants: storage, call\npages.0.slug: x\npages.0.url: http://x.localhost/\npages.1.slug: y\npages.1.url: missing\nproviders: none\n"
        );
    }

    #[test]
    fn ac4_text_flattens_objects_and_formats_values() {
        let mut out = Outcome::new("doctor", None);
        out.result = Some(
            serde_json::json!({"allowlist":{"vendor":"/abs/vendor","direct":["serde 1", "wit 2"]}, "toolchain":{"wasm32_wasip2":true}, "watane":null}),
        );
        assert_eq!(
            out.to_text(),
            "doctor: ok\nallowlist.direct: serde 1, wit 2\nallowlist.vendor: /abs/vendor\ntoolchain.wasm32_wasip2: true\nwatane: missing\n"
        );
    }

    #[test]
    fn ac3_previous_preview_is_only_a_warning() {
        let mut outcome = Outcome::new("serve", None);
        outcome.warnings.push(Problem::new(
            Code::PreviewPrevious,
            "the preview at http://localhost:52011/api/ still serves the previous build",
        ));
        assert_eq!(Code::PreviewPrevious.class(), Class::Warning);
        assert!(outcome.ok);
        assert_eq!(outcome.exit_code(), 0);
        assert_eq!(
            serde_json::to_value(&outcome.warnings[0]).unwrap()["code"],
            "preview.previous"
        );
        let outcome = outcome.fail(vec![Problem::new(Code::TestContract, "broken contract")]);
        assert!(!outcome.ok);
        assert_eq!(outcome.exit_code(), 1);
    }
    #[test]
    fn ac3_exit_classes_and_problem_envelope_dev_f_3() {
        // DEV-F-3 (part): checks that `exit_code` gives each class its status and, of several
        // errors, the class of the first; not the status that `main` returns.
        use super::{Class, Code, Outcome, Problem};
        use serde_json::json;
        for (code, class, status, text) in [
            (Code::ModInvalid, Class::Mod, 1, "mod.invalid"),
            (Code::UsageArgs, Class::Usage, 2, "usage.args"),
            (Code::EnvWataneMissing, Class::Env, 3, "env.watane_missing"),
            (Code::HostRefused, Class::Refused, 4, "host.refused"),
            (Code::HostFailed, Class::Refused, 4, "host.failed"),
            (Code::Internal, Class::Internal, 5, "internal"),
        ] {
            assert_eq!(code.class(), class);
            assert_eq!(code, code);
            assert_eq!(serde_json::to_value(code).unwrap(), text);
            let problem = Problem::new(code, "message").at("ui/app.js", Some(12), Some(5));
            let cloned = problem.clone();
            let outcome = Outcome::new("check", None).fail(vec![cloned]);
            let command: &'static str = outcome.command;
            assert_eq!(command, "check");
            assert_eq!(outcome.exit_code(), status);
            assert_eq!(
                serde_json::to_value(problem).unwrap(),
                json!({"code":text,"message":"message","file":"ui/app.js","line":12,"column":5,"fix":null})
            );
        }
        for (first, second, status) in [
            (Code::Internal, Code::ModInvalid, 5),
            (Code::ModInvalid, Code::Internal, 1),
            (Code::UsageArgs, Code::HostRefused, 2),
            (Code::HostRefused, Code::EnvWataneMissing, 4),
        ] {
            let outcome = Outcome::new("check", None).fail(vec![
                Problem::new(first, "first"),
                Problem::new(second, "second"),
            ]);
            assert_eq!(outcome.exit_code(), status);
        }
    }
}
