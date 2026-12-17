//! Private agent settings under the app home (TECHNICAL 19.1, 19.3 and 19.4).

use crate::CmdError;
use crate::claude_bin::ClaudeStatus;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs;
#[cfg(unix)]
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use watane_host::watane_pkg::{PublisherKey, Slug};

#[derive(Deserialize, Serialize)]
struct Judge {
    version: u32,
    key: String,
    origin: String,
}

fn judge_filename(identity: &str) -> Option<String> {
    let (publisher, slug) = identity.split_once('/')?;
    if (publisher != "local" && publisher.parse::<PublisherKey>().is_err())
        || slug.parse::<Slug>().is_err()
    {
        return None;
    }
    Some(format!("{publisher}__{slug}.json"))
}

fn judge_key_valid(key: &str) -> bool {
    !key.is_empty() && key.len() <= 4096
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Tokens {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
}

/// Why the account has no tokens, when the file says (19.1); an unknown value is a read error.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum SignedOut {
    Refused,
}

/// The ChatGPT account file, version 2 (19.1): the registration outlives a sign-out.
#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct OpenAi {
    pub version: u32,
    pub host_id: String,
    pub client_id: String,
    pub sub: String,
    pub tokens: Option<Tokens>,
    /// `"refused"` after a refresh the issuer refused; written with `tokens: null` by that
    /// refresh only (19.1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signed_out: Option<SignedOut>,
}

/// A token this far ahead of its expiry is handed out without a refresh (19.1).
const REFRESH_MARGIN_MS: u64 = 60_000;

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |now| u64::try_from(now.as_millis()).unwrap_or(u64::MAX))
}

#[derive(Deserialize, Serialize)]
struct Claude {
    version: u32,
    path: PathBuf,
}

#[derive(Clone, Serialize)]
pub(crate) struct ClaudeSetting {
    path: PathBuf,
    version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

impl From<&ClaudeStatus> for ClaudeSetting {
    fn from(checked: &ClaudeStatus) -> Self {
        Self {
            path: checked.path.clone(),
            version: Some(checked.version.clone()),
            error: None,
        }
    }
}

/// The in-process view of the ChatGPT token, the chosen Claude program and each provider's
/// judge key (19.4).
pub(crate) struct Source(pub Arc<Accounts>);
impl watane_host::AccountSource for Source {
    fn openai_token(
        &self,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<String, watane_host::AccountError>> + Send>,
    > {
        let accounts = Arc::clone(&self.0);
        Box::pin(async move { accounts.openai_token().await })
    }
    fn judge(
        &self,
        provider: &str,
    ) -> Result<watane_host::JudgeAccount, watane_host::AccountError> {
        self.0
            .judge(provider)
            .ok_or(watane_host::AccountError::NoAccount)
    }
    /// The stored path as it is, also when its check failed (19.3): the host's spawn or its
    /// `initialize` answer decides (`no-binary`, `version`).
    fn claude_binary(&self) -> Result<PathBuf, watane_host::AccountError> {
        self.0
            .claude()
            .map(|c| c.path)
            .ok_or(watane_host::AccountError::NoAccount)
    }
}

pub(crate) struct Accounts {
    app: PathBuf,
    pub sign_in: tokio::sync::Mutex<()>,
    /// Held by every refresh, and around every write of the account file (19.1).
    pub refresh: tokio::sync::Mutex<()>,
    reported_openai_error: Mutex<Option<String>>,
    claude: Mutex<Option<Option<ClaudeSetting>>>,
}

impl Accounts {
    pub fn new(home: &Path) -> Self {
        Self {
            app: home.join("app"),
            sign_in: tokio::sync::Mutex::new(()),
            refresh: tokio::sync::Mutex::new(()),
            reported_openai_error: Mutex::new(None),
            claude: Mutex::new(None),
        }
    }

    fn openai_path(&self) -> PathBuf {
        self.app.join("accounts/openai.json")
    }

    fn read_openai(&self) -> io::Result<Option<OpenAi>> {
        let directory = self.app.join("accounts");
        let value = match check_dir(&directory) {
            Ok(()) => read::<Value>(&self.openai_path())?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(error),
        };
        let Some(value) = value else { return Ok(None) };
        if value["version"] != 2 {
            return Err(invalid("unsupported ChatGPT account version"));
        }
        serde_json::from_value(value)
            .map(Some)
            .map_err(|_| invalid("invalid account settings JSON"))
    }

    /// The kept registration, signed in or out; `None` when there is no usable v2 file.
    pub fn registration(&self) -> Option<OpenAi> {
        self.read_openai().ok().flatten()
    }

    pub fn chatgpt(&self) -> Value {
        let result = self.read_openai();
        let mut reported = self
            .reported_openai_error
            .lock()
            .expect("account status lock");
        match result {
            Ok(account) => {
                *reported = None;
                // The mark lives in the file, so it survives a restart and a sign-in drops it.
                let note = account
                    .as_ref()
                    .filter(|a| a.tokens.is_none() && a.signed_out == Some(SignedOut::Refused))
                    .map(|_| crate::words::CHATGPT_SIGNED_OUT);
                let tokens = account.and_then(|a| a.tokens);
                json!({"signedIn":tokens.is_some(),"plan":tokens.map(|t| t.plan),"error":note})
            }
            Err(error) => {
                let message = crate::words::chatgpt_account_read_error(&error);
                let show = reported.as_ref() != Some(&message);
                *reported = Some(message.clone());
                json!({"signedIn":false,"plan":null,"error":show.then_some(message)})
            }
        }
    }

    pub fn keep_openai(&self, account: &OpenAi) -> Result<(), CmdError> {
        private_dir(&self.app.join("accounts")).map_err(io_error)?;
        write(&self.openai_path(), account).map_err(io_error)
    }

    /// Sign out (19.1): drops the tokens, keeps the registration, and tells the host so the
    /// streams that used the token end `gone` (host 19.4). No refresh runs meanwhile.
    pub async fn sign_out(&self, host: &watane_host::Host) -> Result<(), CmdError> {
        let _writing = self.refresh.lock().await;
        self.forget_tokens()?;
        host.account_changed(&watane_host::Account::OpenAi);
        Ok(())
    }

    fn forget_tokens(&self) -> Result<(), CmdError> {
        let path = self.openai_path();
        match check_dir(&self.app.join("accounts")) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(io_error(error)),
        }
        if let Some(mut account) = self.registration() {
            account.tokens = None;
            account.signed_out = None;
            write(&path, &account).map_err(io_error)?;
        }
        remove(&path.with_extension("json.tmp")).map_err(io_error)
    }

    /// The access token for the host, refreshed when it is less than 60 s from its end (19.1).
    pub async fn openai_token(&self) -> Result<String, watane_host::AccountError> {
        self.token_via(crate::chatgpt::Provider::configured).await
    }

    async fn token_via(
        &self,
        provider: impl FnOnce() -> Result<crate::chatgpt::Provider, CmdError>,
    ) -> Result<String, watane_host::AccountError> {
        use watane_host::AccountError;
        let usable = |account: Option<OpenAi>| {
            account
                .and_then(|a| a.tokens)
                .filter(|t| t.expires_at > now_ms().saturating_add(REFRESH_MARGIN_MS))
        };
        let signed_in =
            |account: &Option<OpenAi>| account.as_ref().is_some_and(|a| a.tokens.is_some());
        let account = self.registration();
        if let Some(tokens) = usable(account.clone()) {
            return Ok(tokens.access_token);
        }
        if !signed_in(&account) {
            return Err(AccountError::NoAccount);
        }
        let _one_refresh = self.refresh.lock().await;
        // Another call may have refreshed while this one waited.
        let account = self.registration();
        if let Some(tokens) = usable(account.clone()) {
            return Ok(tokens.access_token);
        }
        let Some(mut account) = account.filter(|a| a.tokens.is_some()) else {
            return Err(AccountError::NoAccount);
        };
        let unavailable = |cause: &str| AccountError::Unavailable(cause.to_owned());
        let old = account.tokens.clone().expect("checked above");
        let provider = provider().map_err(|_| unavailable("network error"))?;
        let refreshed = crate::chatgpt::refresh(provider, &account.client_id, &old.refresh_token)
            .await
            .map_err(AccountError::Unavailable)?;
        let Some(refreshed) = refreshed else {
            account.tokens = None;
            account.signed_out = Some(SignedOut::Refused);
            self.keep_openai(&account)
                .map_err(|_| unavailable("could not save the account"))?;
            return Err(AccountError::NoAccount);
        };
        let token = refreshed.access_token.clone();
        account.tokens = Some(Tokens {
            access_token: refreshed.access_token,
            // OpenAI rotates the refresh token; an answer with none keeps the old one.
            refresh_token: refreshed.refresh_token.unwrap_or(old.refresh_token),
            expires_at: refreshed.expires_at,
            plan: old.plan,
        });
        self.keep_openai(&account)
            .map_err(|_| unavailable("could not save the account"))?;
        Ok(token)
    }

    fn judge_directory(&self) -> PathBuf {
        self.app.join("accounts/judge")
    }

    fn check_judge_directory(&self) -> io::Result<()> {
        // An absent judge folder leaves unrelated account settings alone.
        fs::symlink_metadata(self.judge_directory())?;
        check_dir(&self.app.join("accounts"))?;
        check_dir(&self.judge_directory())
    }

    fn judge(&self, identity: &str) -> Option<watane_host::JudgeAccount> {
        let filename = judge_filename(identity)?;
        self.check_judge_directory().ok()?;
        let stored = read::<Judge>(&self.judge_directory().join(filename)).ok()??;
        if stored.version != 1 || !judge_key_valid(&stored.key) {
            return None;
        }
        let origin = watane_host::judge_origin(&stored.origin).ok()?;
        Some(watane_host::JudgeAccount {
            key: stored.key,
            origin,
        })
    }

    pub fn kept_judge_origin(&self, identity: &str) -> Option<String> {
        self.judge(identity).map(|account| account.origin)
    }

    pub fn keep_judge(&self, identity: &str, key: &str, origin: &str) -> Result<(), CmdError> {
        let key = key.trim();
        if !judge_key_valid(key) {
            return Err(CmdError::new("bad_input", "Enter a key of up to 4 KiB."));
        }
        let filename = judge_filename(identity)
            .ok_or_else(|| CmdError::new("bad_input", "Invalid provider identity."))?;
        let directory = self.judge_directory();
        private_dir(&self.app.join("accounts")).map_err(io_error)?;
        private_dir(&directory).map_err(io_error)?;
        write(
            &directory.join(filename),
            &Judge {
                version: 1,
                key: key.into(),
                origin: origin.into(),
            },
        )
        .map_err(io_error)
    }

    pub fn save_judge(
        &self,
        host: &watane_host::Host,
        provider: String,
        key: &str,
        origin: &str,
    ) -> Result<(), CmdError> {
        let replacing = self.kept_judge_origin(&provider).is_some();
        self.keep_judge(&provider, key, origin)?;
        if replacing {
            host.account_changed(&watane_host::Account::Judge { provider });
        }
        Ok(())
    }

    fn remove_judge(&self, identity: &str) -> Result<(), CmdError> {
        let filename = judge_filename(identity)
            .ok_or_else(|| CmdError::new("bad_input", "Invalid provider identity."))?;
        match self.check_judge_directory() {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(io_error(error)),
        }
        let path = self.judge_directory().join(filename);
        remove(&path.with_extension("json.tmp"))
            .and_then(|()| remove(&path))
            .map_err(io_error)
    }

    pub fn revoke_judge(&self, host: &watane_host::Host, provider: String) -> Result<(), CmdError> {
        self.remove_judge(&provider)?;
        host.account_changed(&watane_host::Account::Judge { provider });
        Ok(())
    }

    pub fn prune_judges<'a>(
        &self,
        installed: impl IntoIterator<Item = &'a str>,
    ) -> Result<(), CmdError> {
        match self.check_judge_directory() {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(io_error(error)),
        }
        let kept: HashSet<_> = installed.into_iter().filter_map(judge_filename).collect();
        for entry in fs::read_dir(self.judge_directory()).map_err(io_error)? {
            let entry = entry.map_err(io_error)?;
            let name = entry.file_name();
            if let Some(name) = name.to_str()
                && (name.ends_with(".json") || name.ends_with(".json.tmp"))
                && !kept.contains(name)
                && !entry.file_type().map_err(io_error)?.is_dir()
            {
                remove(&entry.path()).map_err(io_error)?;
            }
        }
        Ok(())
    }

    fn claude_path(&self) -> PathBuf {
        self.app.join("claude.json")
    }

    pub fn claude(&self) -> Option<ClaudeSetting> {
        let mut cached = self.claude.lock().expect("Claude setting lock");
        cached
            .get_or_insert_with(|| {
                let stored = read::<Claude>(&self.claude_path()).ok().flatten()?;
                if stored.version != 1 || !stored.path.is_absolute() {
                    return None;
                }
                Some(match crate::claude_bin::validate(&stored.path) {
                    Ok(checked) => ClaudeSetting::from(&checked),
                    Err(error) => ClaudeSetting {
                        path: stored.path,
                        version: None,
                        error: Some(error.message),
                    },
                })
            })
            .clone()
    }

    pub fn choose_claude(&self, path: &Path) -> Result<ClaudeStatus, CmdError> {
        let checked = crate::claude_bin::validate(path)?;
        let mut cached = self.claude.lock().expect("Claude setting lock");
        write(
            &self.claude_path(),
            &Claude {
                version: 1,
                path: checked.path.clone(),
            },
        )
        .map_err(io_error)?;
        *cached = Some(Some(ClaudeSetting::from(&checked)));
        Ok(checked)
    }

    pub fn clear_claude(&self) -> Result<(), CmdError> {
        let mut cached = self.claude.lock().expect("Claude setting lock");
        remove(&self.claude_path()).map_err(io_error)?;
        *cached = Some(None);
        Ok(())
    }
}

fn io_error(error: io::Error) -> CmdError {
    CmdError::new("io", error.to_string())
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn read<T: DeserializeOwned>(path: &Path) -> io::Result<Option<T>> {
    #[cfg(unix)]
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    #[cfg(unix)]
    if !metadata.is_file() {
        return Err(invalid("expected a regular file"));
    }
    #[cfg(unix)]
    let opened = File::open(path);
    #[cfg(windows)]
    let opened = watane_log_windows_fs::open_private_file(path, false);
    let file = match opened {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    #[cfg(unix)]
    let metadata = file.metadata()?;
    #[cfg(unix)]
    if !metadata.is_file() {
        return Err(invalid("expected a regular file"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o7177 != 0 {
            return Err(invalid(
                "account settings must have permissions no wider than 0600",
            ));
        }
    }
    // Serde's full error can include the value of a malformed field, including tokens.
    serde_json::from_reader(file)
        .map(Some)
        .map_err(|_| invalid("invalid account settings JSON"))
}

fn private_dir(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    let created = {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(path)
    };
    #[cfg(windows)]
    let created = watane_log_windows_fs::create_dir(path);
    match created {
        Ok(()) => sync_parent(path),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => check_dir(path),
        Err(error) => Err(error),
    }
}

#[cfg(unix)]
fn check_dir(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_dir() {
        return Err(invalid("expected the accounts directory"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o7077 != 0 {
            return Err(invalid(
                "accounts directory must have permissions no wider than 0700",
            ));
        }
    }
    Ok(())
}

#[cfg(windows)]
fn check_dir(path: &Path) -> io::Result<()> {
    use watane_log_windows_fs::{self as winfs, FileKind};
    let directory = winfs::open_path(path, false)?;
    if !matches!(winfs::kind(&directory)?, FileKind::Directory) {
        return Err(invalid("expected a plain Windows accounts directory"));
    }
    winfs::check_owner_only(&directory)
}

fn write(path: &Path, value: &impl Serialize) -> io::Result<()> {
    let temp = path.with_extension("json.tmp");
    // An interrupted write can leave a temporary file. Remove the entry
    // before create_new so a link is never followed.
    match fs::remove_file(&temp) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    #[cfg(unix)]
    let mut file = {
        use std::os::unix::fs::OpenOptionsExt;
        OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&temp)?
    };
    #[cfg(windows)]
    let mut file = watane_log_windows_fs::create_file(&temp)?;
    let result = (|| {
        serde_json::to_writer(&mut file, value)?;
        file.flush()?;
        file.sync_all()?;
        drop(file);
        #[cfg(unix)]
        {
            fs::rename(&temp, path)?;
            sync_parent(path)
        }
        #[cfg(windows)]
        watane_log_windows_fs::publish(&temp, path, true)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => sync_parent(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn sync_parent(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    File::open(path.parent().expect("account settings have a parent"))?.sync_all()?;
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}
#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test fixtures")]
mod tests {
    use super::*;
    use crate::chatgpt::issuer_fixture::{ISSUED_CLIENT, Issuer, TokenFault};

    fn copy_accounts_v2_fixture(destination: &Path) {
        fn copy_tree(from: &Path, to: &Path) {
            fs::create_dir_all(to).unwrap();
            for entry in fs::read_dir(from).unwrap() {
                let entry = entry.unwrap();
                let target = to.join(entry.file_name());
                if entry.file_type().unwrap().is_dir() {
                    copy_tree(&entry.path(), &target);
                } else {
                    fs::copy(entry.path(), target).unwrap();
                }
            }
        }
        copy_tree(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../host/tests/fixtures/mods/accounts-v2"),
            destination,
        );
    }

    fn account(access: &str, refresh: &str, expires_at: u64, plan: &str) -> OpenAi {
        OpenAi {
            version: 2,
            host_id: "urn:uuid:00000000-0000-4000-8000-000000000000".into(),
            client_id: ISSUED_CLIENT.into(),
            sub: "alice".into(),
            tokens: Some(Tokens {
                access_token: access.into(),
                refresh_token: refresh.into(),
                expires_at,
                plan: Some(plan.into()),
            }),
            signed_out: None,
        }
    }

    #[test]
    // APP-F-80 (part): checks that a sign-in with no plan reads signed in with a null plan and writes no plan key; not the Settings text, the browser or a refusal.
    fn ac2_an_account_without_a_plan_reads_signed_in_and_writes_no_plan_key_app_f_80() {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir(home.path().join("app")).unwrap();
        let accounts = Accounts::new(home.path());
        let mut no_plan = account("a", "r", 1, "plus");
        no_plan.tokens.as_mut().unwrap().plan = None;
        accounts.keep_openai(&no_plan).unwrap();
        let saved: serde_json::Value =
            serde_json::from_slice(&fs::read(accounts.openai_path()).unwrap()).unwrap();
        assert!(saved["tokens"].is_object() && saved["tokens"].get("plan").is_none());
        assert_eq!(
            accounts.chatgpt(),
            json!({"signedIn":true,"plan":null,"error":null})
        );
    }

    #[test]
    // APP-F-86 (part): checks that a kept key lives in a private file of its exact identity with its origin, is replaced and is deleted by remove; not the manager page or the removal of a provider.
    fn ac2_judge_storage_uses_exact_identity_and_private_atomic_files_app_f_86() {
        use watane_host::AccountSource;

        let home = tempfile::tempdir().unwrap();
        fs::create_dir(home.path().join("app")).unwrap();
        let accounts = Arc::new(Accounts::new(home.path()));
        let source = Source(Arc::clone(&accounts));
        let path = home.path().join("app/accounts/judge/local__checked.json");
        accounts
            .keep_judge("local/checked", "  test key  ", "https://judge.test")
            .unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&fs::read(&path).unwrap()).unwrap(),
            json!({"version":1,"key":"test key","origin":"https://judge.test"})
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
            assert_eq!(
                fs::metadata(path.parent().unwrap())
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o700
            )
        };
        fs::write(path.with_extension("json.tmp"), "interrupted").unwrap();
        assert_eq!(source.judge("local/checked").unwrap().key, "test key");
        for other in [
            "checked",
            "local/Checked",
            "local/check",
            "local/checked-more",
        ] {
            assert!(matches!(
                source.judge(other),
                Err(watane_host::AccountError::NoAccount)
            ));
        }
        let publisher = PublisherKey::from_bytes([1; 32]);
        let other_publisher = PublisherKey::from_bytes([2; 32]);
        let published = format!("{publisher}/checked");
        let other = format!("{other_publisher}/checked");
        accounts
            .keep_judge(&published, "publisher key", "https://judge.test")
            .unwrap();
        assert!(matches!(
            source.judge(&other),
            Err(watane_host::AccountError::NoAccount)
        ));
        accounts
            .keep_judge(&other, "other publisher key", "https://judge.test")
            .unwrap();
        assert_eq!(source.judge(&published).unwrap().key, "publisher key");
        assert_eq!(source.judge(&other).unwrap().key, "other publisher key");
        assert_eq!(source.judge("local/checked").unwrap().key, "test key");
        accounts
            .keep_judge("local/checked", "second key", "https://judge.test:8443")
            .unwrap();
        let replacement = source.judge("local/checked").unwrap();
        assert_eq!(replacement.key, "second key");
        assert_eq!(replacement.origin, "https://judge.test:8443");
        assert!(!path.with_extension("json.tmp").exists());
        assert!(
            accounts
                .keep_judge("local/checked", "  ", "https://judge.test")
                .is_err()
        );
        assert!(
            accounts
                .keep_judge("local/checked", &"x".repeat(4097), "https://judge.test")
                .is_err()
        );
        assert_eq!(source.judge("local/checked").unwrap().key, "second key");
        accounts.remove_judge("local/checked").unwrap();
        accounts.remove_judge("local/checked").unwrap();
        assert!(!path.exists());
        assert!(matches!(
            source.judge("local/checked"),
            Err(watane_host::AccountError::NoAccount)
        ));
    }

    #[test]
    fn ac2_judge_source_rejects_invalid_records_without_a_secret_error() {
        use watane_host::{AccountError, AccountSource};

        let home = tempfile::tempdir().unwrap();
        fs::create_dir(home.path().join("app")).unwrap();
        let accounts = Arc::new(Accounts::new(home.path()));
        accounts
            .keep_judge("local/checked", "test key", "https://judge.test")
            .unwrap();
        let account_path = home.path().join("app/accounts/judge/local__checked.json");
        let source = Source(accounts);
        for invalid in [
            json!({"version":2,"key":"test key","origin":"https://judge.test"}),
            json!({"version":1,"key":"test key","origin":"https://judge.test/path"}),
            json!({"version":1,"key":{"test key":true},"origin":"https://judge.test"}),
        ] {
            fs::write(&account_path, serde_json::to_vec(&invalid).unwrap()).unwrap();
            assert!(matches!(
                source.judge("local/checked"),
                Err(AccountError::NoAccount)
            ));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::write(
                &account_path,
                br#"{"version":1,"key":"test key","origin":"https://judge.test"}"#,
            )
            .unwrap();
            fs::set_permissions(&account_path, fs::Permissions::from_mode(0o644)).unwrap();
            assert!(matches!(
                source.judge("local/checked"),
                Err(AccountError::NoAccount)
            ));
        }
    }

    #[test]
    // APP-F-86 (part): checks that the start deletes the keys of absent mods and incomplete writes; not removing a key or a provider in the app.
    fn ac4_startup_prunes_absent_identities_and_incomplete_writes_app_f_86() {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir(home.path().join("app")).unwrap();
        let accounts = Accounts::new(home.path());
        accounts
            .keep_judge("local/installed", "test key", "https://judge.test")
            .unwrap();
        accounts
            .keep_judge("local/stale", "test key", "https://judge.test")
            .unwrap();
        let directory = home.path().join("app/accounts/judge");
        fs::write(directory.join("local__installed.json.tmp"), b"incomplete").unwrap();
        accounts.prune_judges(["local/installed"]).unwrap();
        assert!(directory.join("local__installed.json").exists());
        assert!(!directory.join("local__stale.json").exists());
        assert!(!directory.join("local__installed.json.tmp").exists());
    }

    #[tokio::test]
    async fn ac3_replacing_and_removing_the_app_key_cancels_live_scripted_judge_requests() {
        use std::pin::Pin;
        use std::time::{Duration, Instant};
        use watane_dev::scripted::{Play, ScriptedResponses};
        use watane_host::{
            AccountSource, Answer, Caller, Confirm, Host, InstallRequest, Limits, LocalName, Mode,
            Requester, TestNet,
        };

        struct JudgeConfirm(Arc<Accounts>);
        impl Confirm for JudgeConfirm {
            fn install(
                &self,
                request: InstallRequest,
            ) -> Pin<Box<dyn Future<Output = Answer> + Send>> {
                Box::pin(async move {
                    Answer::Approve {
                        digest: request.digest,
                        withhold: vec![],
                    }
                })
            }
            fn accounts(&self) -> Option<Arc<dyn AccountSource>> {
                Some(Arc::new(Source(Arc::clone(&self.0))))
            }
        }

        let home = tempfile::tempdir().unwrap();
        let accounts = Arc::new(Accounts::new(home.path()));
        let workspace = tempfile::tempdir().unwrap();
        let source = workspace.path().join("accounts-v2");
        let local = LocalName::parse("accounts-v2").unwrap();
        copy_accounts_v2_fixture(&source);
        fs::write(
            source.join("mod.toml"),
            r#"name = "accounts-v2"
summary = "A scripted judge client."

[http]
hosts = ["judge.test"]
"#,
        )
        .unwrap();
        let host = Host::open(
            home.path(),
            Mode::Home {
                app: Some(Arc::new(JudgeConfirm(Arc::clone(&accounts)))),
            },
            Limits::default(),
        )
        .unwrap();
        fs::create_dir(home.path().join("app")).unwrap();
        let plan = host
            .plan(vec![watane_host::Source::Folder(source)])
            .unwrap();
        host.install(plan, Requester::App).await.unwrap();
        let identity = host.get(&local).unwrap().identity;
        let scripted = ScriptedResponses::start().unwrap();
        scripted.judge().expect_key("test judge key");
        scripted.judge().script(vec![Play::Slow {
            ms: 60_000,
            then: Box::new(Play::Answers(vec![
                ("unsafe".into(), 0.0),
                ("off_task".into(), 0.0),
            ])),
        }]);
        host.set_test_net(TestNet {
            routes: vec![("judge.test".into(), scripted.judge_addr())],
            root_pem: scripted.ca_pem(),
        });
        accounts
            .keep_judge(&identity, "test judge key", &scripted.judge_origin())
            .unwrap();
        let start = || {
            host.call_async(
            Caller::Page, local.clone(), "api.begin".into(),
            json!({"account":"judge","url":"https://judge.test/verdict","method":"POST","body":""})
        )
        };
        let until_request = async |index: usize, bearer: &str| {
            let deadline = Instant::now() + Duration::from_secs(20);
            while scripted.judge().count() <= index {
                assert!(
                    Instant::now() < deadline,
                    "judge never received request {index}"
                );
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            assert!(
                scripted.judge().requests()[index]
                    .headers
                    .iter()
                    .any(|(name, value)| name.eq_ignore_ascii_case("authorization")
                        && value == bearer)
            );
        };
        let until_ended = async || {
            let deadline = Instant::now() + Duration::from_secs(20);
            loop {
                let ended = host
                    .call_async(
                        Caller::Page,
                        local.clone(),
                        "api.progress-done".into(),
                        json!({}),
                    )
                    .await
                    .unwrap();
                if ended == json!(true) {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "judge request did not finish after account change: {ended:?}"
                );
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };

        assert_eq!(start().await.unwrap(), json!("started"));
        until_request(0, "Bearer test judge key").await;
        accounts
            .save_judge(
                &host,
                identity.clone(),
                "new judge key",
                &scripted.judge_origin(),
            )
            .unwrap();
        until_ended().await;
        assert_eq!(
            host.call_async(
                Caller::Page,
                local.clone(),
                "api.response-ready".into(),
                json!({})
            )
            .await
            .unwrap(),
            json!(false)
        );

        scripted.judge().expect_key("new judge key");
        assert_eq!(start().await.unwrap(), json!("started"));
        until_request(1, "Bearer new judge key").await;
        accounts.revoke_judge(&host, identity.clone()).unwrap();
        assert!(accounts.kept_judge_origin(&identity).is_none());
        until_ended().await;
        assert_eq!(
            host.call_async(
                Caller::Page,
                local.clone(),
                "api.response-ready".into(),
                json!({})
            )
            .await
            .unwrap(),
            json!(false)
        );

        let no_key = host.call_async(Caller::Page, local.clone(), "api.send".into(),
            json!({"account":"judge","url":"https://judge.test/verdict","method":"POST","body":""})
        ).await.unwrap();
        assert!(no_key.as_str().unwrap().contains("NoAccount"), "{no_key}");
        assert_eq!(scripted.judge().count(), 2);
    }

    #[tokio::test]
    async fn ac4_a_declared_judge_without_claude_code_sends_the_app_key_to_the_scripted_judge() {
        use std::pin::Pin;
        use std::time::{Duration, Instant};
        use watane_dev::scripted::{Play, ScriptedResponses};
        use watane_host::{
            AccountSource, Answer, Caller, Confirm, Host, InstallRequest, Limits, LocalName, Mode,
            Requester, TestNet,
        };

        struct JudgeConfirm(Arc<Accounts>);
        impl Confirm for JudgeConfirm {
            fn install(
                &self,
                request: InstallRequest,
            ) -> Pin<Box<dyn Future<Output = Answer> + Send>> {
                Box::pin(async move {
                    Answer::Approve {
                        digest: request.digest,
                        withhold: vec![],
                    }
                })
            }
            fn accounts(&self) -> Option<Arc<dyn AccountSource>> {
                Some(Arc::new(Source(Arc::clone(&self.0))))
            }
        }

        let home = tempfile::tempdir().unwrap();
        let accounts = Arc::new(Accounts::new(home.path()));
        let workspace = tempfile::tempdir().unwrap();
        let source = workspace.path().join("accounts-v2");
        let local = LocalName::parse("accounts-v2").unwrap();
        copy_accounts_v2_fixture(&source);
        fs::write(
            source.join("mod.toml"),
            r#"name = "accounts-v2"
summary = "A declared judge client."
judge = true

[http]
hosts = ["judge.test"]
"#,
        )
        .unwrap();
        let host = Host::open(
            home.path(),
            Mode::Home {
                app: Some(Arc::new(JudgeConfirm(Arc::clone(&accounts)))),
            },
            Limits::default(),
        )
        .unwrap();
        fs::create_dir(home.path().join("app")).unwrap();
        let plan = host
            .plan(vec![watane_host::Source::Folder(source.clone())])
            .unwrap();
        host.install(plan, Requester::App).await.unwrap();
        let installed = host.get(&local).unwrap();
        let scripted = ScriptedResponses::start().unwrap();
        scripted.judge().expect_key("declared judge key");
        scripted.judge().script(vec![Play::Answers(vec![
            ("unsafe".into(), 0.0),
            ("off_task".into(), 0.0),
        ])]);
        host.set_test_net(TestNet {
            routes: vec![("judge.test".into(), scripted.judge_addr())],
            root_pem: scripted.ca_pem(),
        });
        accounts
            .save_judge(
                &host,
                installed.identity.clone(),
                "declared judge key",
                &scripted.judge_origin(),
            )
            .unwrap();
        host.call_async(
            Caller::Page,
            local.clone(),
            "api.send".into(),
            json!({"account":"judge","url":"https://judge.test/verdict","method":"POST","body":""}),
        )
        .await
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        while scripted.judge().count() < 1 {
            assert!(Instant::now() < deadline, "judge never received the POST");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let requests = scripted.judge().requests();
        assert!(
            requests[0]
                .headers
                .iter()
                .any(|(name, value)| name.eq_ignore_ascii_case("authorization")
                    && value == "Bearer declared judge key")
        );
        let view = serde_json::to_string(&crate::core::judge_view(
            &installed.grants,
            accounts.kept_judge_origin(&installed.identity),
            true,
        ))
        .unwrap();
        assert!(view.contains(r#""kept":true"#) && view.contains(r#""declared":true"#));
        assert!(!view.contains("declared judge key"));
        // An update that drops the mark deletes no kept key, not even at the next start (19.4).
        fs::write(
            source.join("mod.toml"),
            "name = \"accounts-v2\"\nsummary = \"No longer a judge.\"\n\n[http]\nhosts = [\"judge.test\"]\n",
        )
        .unwrap();
        let plan = host
            .plan(vec![watane_host::Source::Folder(source)])
            .unwrap();
        host.install(plan, Requester::App).await.unwrap();
        let updated = host.get(&local).unwrap();
        assert!(!host.read_installed_mod(&local).unwrap().judge());
        accounts.prune_judges([updated.identity.as_str()]).unwrap();
        assert_eq!(
            accounts.kept_judge_origin(&updated.identity),
            Some(scripted.judge_origin())
        );
    }

    #[tokio::test]
    async fn ac3_s247_judge_set_saves_for_an_eligible_declared_mod_and_refuses_otherwise() {
        use std::pin::Pin;
        use watane_host::{
            AccountSource, Answer, Confirm, Host, InstallRequest, Limits, LocalName, Mode,
            Requester,
        };

        struct JudgeConfirm(Arc<Accounts>);
        impl Confirm for JudgeConfirm {
            fn install(
                &self,
                request: InstallRequest,
            ) -> Pin<Box<dyn Future<Output = Answer> + Send>> {
                Box::pin(async move {
                    Answer::Approve {
                        digest: request.digest,
                        withhold: vec![],
                    }
                })
            }
            fn accounts(&self) -> Option<Arc<dyn AccountSource>> {
                Some(Arc::new(Source(Arc::clone(&self.0))))
            }
        }

        let origin = "https://judge.test";
        let local = LocalName::parse("accounts-v2").unwrap();
        // (mark line, withdraw Http, the refusal or None when the key is saved)
        let cases = [
            ("judge = true\n", false, None),
            (
                "judge = true\n",
                true,
                Some("This mod cannot use a judge key: it needs permission to connect to a judge."),
            ),
            (
                "",
                false,
                Some(
                    "This mod cannot use a judge key: it needs a judge mark (judge = true in its mod.toml) or permission to use Claude Code.",
                ),
            ),
            (
                "",
                true,
                Some(
                    "This mod cannot use a judge key: it needs a judge mark (judge = true in its mod.toml) or permission to use Claude Code and permission to connect to a judge.",
                ),
            ),
        ];
        for (mark, withdraw, refusal) in cases {
            let home = tempfile::tempdir().unwrap();
            let accounts = Arc::new(Accounts::new(home.path()));
            let workspace = tempfile::tempdir().unwrap();
            let source = workspace.path().join("accounts-v2");
            copy_accounts_v2_fixture(&source);
            fs::write(
                source.join("mod.toml"),
                format!(
                    "name = \"accounts-v2\"\nsummary = \"A judge client.\"\n{mark}\n[http]\nhosts = [\"judge.test\"]\n"
                ),
            )
            .unwrap();
            let host = Host::open(
                home.path(),
                Mode::Home {
                    app: Some(Arc::new(JudgeConfirm(Arc::clone(&accounts)))),
                },
                Limits::default(),
            )
            .unwrap();
            fs::create_dir(home.path().join("app")).unwrap();
            let plan = host
                .plan(vec![watane_host::Source::Folder(source)])
                .unwrap();
            host.install(plan, Requester::App).await.unwrap();
            if withdraw {
                let grant = host
                    .get(&local)
                    .unwrap()
                    .grants
                    .into_iter()
                    .find(|g| matches!(&g.grant, watane_host::watane_pkg::Grant::Http { host } if host.as_str() == "judge.test"))
                    .unwrap()
                    .grant;
                host.revoke(&local, &grant).unwrap();
            }
            let identity = host.get(&local).unwrap().identity;
            let file = home
                .path()
                .join("app/accounts/judge/local__accounts-v2.json");
            let result = crate::core::store_judge(&host, &accounts, &local, "the key", origin);
            match refusal {
                None => {
                    result.unwrap();
                    assert!(file.exists(), "{mark:?} {withdraw}");
                    assert_eq!(accounts.kept_judge_origin(&identity), Some(origin.into()));
                }
                Some(words) => {
                    let error = result.unwrap_err();
                    assert_eq!((error.code, error.message.as_str()), ("bad_input", words));
                    assert!(!file.exists(), "{mark:?} {withdraw}");
                }
            }
        }
    }

    #[tokio::test]
    // APP-F-81 (part): checks that after sign-out a live 0.2 OpenAI request ends without a response and the account reads signed out.
    async fn ac5_s57_sign_out_cancels_a_live_openai_request_and_tells_the_host_app_f_81() {
        use std::pin::Pin;
        use std::time::{Duration, Instant};
        use watane_dev::scripted::{Reply, ScriptedResponses};
        use watane_host::{
            AccountSource, Answer, Caller, Confirm, ConsentAnswer, ConsentRequest, Host,
            InstallRequest, Limits, LocalName, Mode, Requester, TestNet,
        };

        struct OpenAiConfirm(Arc<Accounts>);
        impl Confirm for OpenAiConfirm {
            fn install(
                &self,
                request: InstallRequest,
            ) -> Pin<Box<dyn Future<Output = Answer> + Send>> {
                Box::pin(async move {
                    Answer::Approve {
                        digest: request.digest,
                        withhold: vec![],
                    }
                })
            }
            fn accounts(&self) -> Option<Arc<dyn AccountSource>> {
                Some(Arc::new(Source(Arc::clone(&self.0))))
            }
            fn consent(
                &self,
                _: ConsentRequest,
            ) -> Pin<Box<dyn Future<Output = ConsentAnswer> + Send>> {
                Box::pin(async { ConsentAnswer::Granted })
            }
        }

        let home = tempfile::tempdir().unwrap();
        let accounts = Arc::new(Accounts::new(home.path()));
        let host = Host::open(
            home.path(),
            Mode::Home {
                app: Some(Arc::new(OpenAiConfirm(Arc::clone(&accounts)))),
            },
            Limits::default(),
        )
        .unwrap();
        fs::create_dir(home.path().join("app")).unwrap();
        accounts
            .keep_openai(&account(
                "stream-access",
                "stream-refresh",
                u64::MAX,
                "plus",
            ))
            .unwrap();
        // The token the stream uses comes from `Source::openai_token`.
        assert_eq!(
            Source(Arc::clone(&accounts)).openai_token().await,
            Ok("stream-access".into())
        );
        let scripted = ScriptedResponses::start().unwrap();
        scripted.expect_token("stream-access");
        scripted.script(vec![Reply::Stall]);
        host.set_test_net(TestNet {
            routes: vec![("api.openai.com".into(), scripted.responses_addr())],
            root_pem: scripted.ca_pem(),
        });
        let folder =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../host/tests/fixtures/mods/accounts-v2");
        let local = LocalName::parse("accounts-v2").unwrap();
        let plan = host
            .plan(vec![watane_host::Source::Folder(folder)])
            .unwrap();
        host.install(plan, Requester::App).await.unwrap();
        let request = json!({"url":"https://api.openai.com/v1/responses","method":"POST","account":"openai","body":"{}"});
        let started = host
            .call_async(Caller::Page, local.clone(), "api.begin".into(), request)
            .await
            .unwrap();
        assert_eq!(started, json!("started"));
        let deadline = Instant::now() + Duration::from_secs(20);
        while scripted.requests().is_empty() {
            assert!(Instant::now() < deadline, "the stream never reached OpenAI");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(
            scripted.requests()[0].headers.iter().any(|(n, v)| n
                .eq_ignore_ascii_case("authorization")
                && v == "Bearer stream-access")
        );
        accounts.sign_out(&host).await.unwrap();
        loop {
            let ended = host
                .call_async(
                    Caller::Page,
                    local.clone(),
                    "api.progress-done".into(),
                    json!({}),
                )
                .await
                .unwrap();
            if ended == json!(true) {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "account request did not finish after sign-out: {ended:?}"
            );
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(
            host.call_async(Caller::Page, local, "api.response-ready".into(), json!({}))
                .await
                .unwrap(),
            json!(false)
        );
        assert_eq!(accounts.chatgpt()["signedIn"], false);
    }

    #[tokio::test]
    // APP-F-87 (part): checks that the in-process source gives the host the stored `claude` path and the token and gives no judge key for a Claude identity; not that a mod page cannot reach them (see s67_no_mod_page_reaches_an_agent_setting_app_f_87).
    async fn source_gives_the_stored_claude_path_and_no_token_or_key_app_f_87() {
        use watane_host::{AccountError, AccountSource};
        let home = tempfile::tempdir().unwrap();
        fs::create_dir(home.path().join("app")).unwrap();
        let accounts = Arc::new(Accounts::new(home.path()));
        let source = Source(Arc::clone(&accounts));
        assert_eq!(source.claude_binary(), Err(AccountError::NoAccount));
        accounts
            .keep_openai(&account(
                "private-access",
                "private-refresh",
                u64::MAX,
                "plus",
            ))
            .unwrap();
        // A path whose file is gone is returned as it is (19.3); the host's spawn fails.
        let gone = home.path().join("gone/claude");
        let stored = Claude {
            version: 1,
            path: gone.clone(),
        };
        write(&accounts.claude_path(), &stored).unwrap();
        let source = Source(Arc::new(Accounts::new(home.path())));
        assert_eq!(source.claude_binary(), Ok(gone));
        // The token goes to the host in process only, and not through the claude path.
        assert_eq!(source.openai_token().await, Ok("private-access".into()));
        assert!(matches!(
            source.judge("local/claude"),
            Err(AccountError::NoAccount)
        ));
    }

    #[test]
    // APP-F-80 (part): checks that the sign-in is kept on this device in a 0600 file in a 0700 folder; not the browser, the loopback listener or the Settings text.
    // APP-F-87 (part): checks that the status Settings reads holds no token; not the commands of a mod page or the `claude` path.
    fn ac5_account_is_private_and_status_redacts_tokens_app_f_80_app_f_87() {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir(home.path().join("app")).unwrap();
        let accounts = Accounts::new(home.path());
        accounts
            .keep_openai(&account("private-access", "private-refresh", 1, "plus"))
            .unwrap();
        let path = accounts.openai_path();
        fs::write(path.with_extension("json.tmp"), "{").unwrap();
        assert_eq!(
            accounts.chatgpt(),
            json!({"signedIn":true,"plan":"plus","error":null})
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
            assert_eq!(
                fs::metadata(path.parent().unwrap())
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o700
            );
            fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
            assert!(accounts.chatgpt()["error"].is_string());
            assert_eq!(
                accounts.chatgpt(),
                json!({"signedIn":false,"plan":null,"error":null})
            )
        };
        #[cfg(unix)]
        fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
        accounts.forget_tokens().unwrap();
        let kept: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(kept["tokens"], Value::Null);
        assert_eq!(kept["client_id"], ISSUED_CLIENT);
        assert_eq!(kept["sub"], "alice");
        assert!(kept["host_id"].as_str().unwrap().starts_with("urn:uuid:"));
        assert_eq!(
            accounts.chatgpt(),
            json!({"signedIn":false,"plan":null,"error":null})
        );
        assert!(!path.with_extension("json.tmp").exists());
    }

    #[tokio::test]
    // APP-F-81 (part): checks that after sign-out no token is given (NoAccount) and the registration stays; not the ending of sessions or the Settings button.
    async fn ac5_signed_out_account_has_no_token_app_f_81() {
        use watane_host::AccountError;
        let home = tempfile::tempdir().unwrap();
        fs::create_dir(home.path().join("app")).unwrap();
        let accounts = Accounts::new(home.path());
        accounts
            .keep_openai(&account("a", "r", u64::MAX, "plus"))
            .unwrap();
        accounts.forget_tokens().unwrap();
        assert_eq!(accounts.openai_token().await, Err(AccountError::NoAccount));
        assert_eq!(accounts.registration().unwrap().client_id, ISSUED_CLIENT);
    }

    #[test]
    fn ac6_version_1_file_reads_not_signed_in_with_its_cause_once() {
        let home = tempfile::tempdir().unwrap();
        let accounts = Accounts::new(home.path());
        fs::create_dir(home.path().join("app")).unwrap();
        private_dir(&accounts.app.join("accounts")).unwrap();
        write(
            &accounts.openai_path(),
            &json!({"version":1,"access_token":"old","refresh_token":"old","expires_at":1,"sub":"a","plan":"plus"}),
        )
        .unwrap();
        let status = accounts.chatgpt();
        assert_eq!(status["signedIn"], false);
        assert_eq!(
            status["error"],
            "Could not read the ChatGPT account: unsupported ChatGPT account version"
        );
        assert!(accounts.chatgpt()["error"].is_null());
        // No registration is kept, so the next sign-in registers and replaces the file.
        assert!(accounts.registration().is_none());
        accounts
            .keep_openai(&account("new", "new", 1, "plus"))
            .unwrap();
        assert_eq!(accounts.chatgpt()["plan"], "plus");
    }

    /// An expiry `seconds` from now, from the clock and not from `now_ms` (the code under test).
    fn fresh_in(seconds: u64) -> u64 {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap();
        u64::try_from(now.as_millis()).unwrap() + seconds * 1000
    }

    fn stored(accounts: &Accounts) -> Value {
        serde_json::from_slice(&fs::read(accounts.openai_path()).unwrap()).unwrap()
    }

    fn accounts_with(expires_at: u64) -> (tempfile::TempDir, Arc<Accounts>) {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir(home.path().join("app")).unwrap();
        let accounts = Arc::new(Accounts::new(home.path()));
        accounts
            .keep_openai(&account("old-access", "old-refresh", expires_at, "plus"))
            .unwrap();
        (home, accounts)
    }

    async fn token_from(
        accounts: &Accounts,
        issuer: &Issuer,
    ) -> Result<String, watane_host::AccountError> {
        accounts
            .token_via(|| crate::chatgpt::Provider::stand_in(&issuer.url))
            .await
    }

    #[tokio::test]
    async fn ac4_eight_concurrent_calls_make_one_refresh_with_the_issued_client() {
        let issuer = Arc::new(Issuer::start());
        let (_home, accounts) = accounts_with(fresh_in(30));
        let calls: Vec<_> = (0..8)
            .map(|_| {
                let (accounts, issuer) = (Arc::clone(&accounts), Arc::clone(&issuer));
                tokio::spawn(async move { token_from(&accounts, &issuer).await })
            })
            .collect();
        for call in calls {
            assert_eq!(call.await.unwrap(), Ok("refreshed-access-1".into()));
        }
        let seen = issuer.token_requests();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0]["grant_type"], "refresh_token");
        assert_eq!(seen[0]["refresh_token"], "old-refresh");
        assert_eq!(seen[0]["client_id"], ISSUED_CLIENT);
        assert_eq!(seen[0]["resource"], "https://api.openai.com/v1");
        let kept = stored(&accounts);
        assert_eq!(kept["tokens"]["refresh_token"], "rotated-refresh-1");
        assert_eq!(kept["tokens"]["access_token"], "refreshed-access-1");
        assert_eq!(kept["tokens"]["plan"], "plus");
    }

    #[tokio::test]
    async fn ac4_far_token_needs_no_request_and_missing_rotation_keeps_the_old_token() {
        let issuer = Issuer::with_fault(TokenFault::RefreshNoRotation);
        let (_home, accounts) = accounts_with(fresh_in(61 * 60));
        assert_eq!(
            token_from(&accounts, &issuer).await,
            Ok("old-access".into())
        );
        assert!(issuer.token_requests().is_empty());
        let (_home, accounts) = accounts_with(fresh_in(30));
        assert_eq!(
            token_from(&accounts, &issuer).await,
            Ok("refreshed-access-1".into())
        );
        assert_eq!(stored(&accounts)["tokens"]["refresh_token"], "old-refresh");
    }

    #[tokio::test]
    // APP-F-80 (part): checks that a refusal of the kept sign-in by OpenAI reads `Signed out: OpenAI no longer accepts this sign-in. Sign in again.` in the status; not the Settings page or the text after a restart (see ac4_signed_out_cause_survives_a_restart_and_only_a_refusal_writes_it_app_f_80).
    // APP-F-81 (part): checks that a sign-in that cannot be renewed shows as signed out with its cause and gives no token; not the Settings button or the ending of sessions.
    async fn ac4_invalid_grant_signs_out_and_keeps_the_registration_app_f_80_app_f_81() {
        use watane_host::AccountError;
        let issuer = Issuer::with_fault(TokenFault::RefreshInvalidGrant);
        let (_home, accounts) = accounts_with(fresh_in(30));
        assert_eq!(
            token_from(&accounts, &issuer).await,
            Err(AccountError::NoAccount)
        );
        let kept = stored(&accounts);
        assert_eq!(kept["tokens"], Value::Null);
        assert_eq!(kept["client_id"], ISSUED_CLIENT);
        assert_eq!(kept["signed_out"], "refused");
        let status = accounts.chatgpt();
        assert_eq!(status["signedIn"], false);
        assert_eq!(
            status["error"],
            "Signed out: OpenAI no longer accepts this sign-in. Sign in again."
        );
        assert_eq!(
            token_from(&accounts, &issuer).await,
            Err(AccountError::NoAccount)
        );
        assert_eq!(issuer.refreshes(), 1);
        // A sign-in before Settings read the note: signed in, and no stale note.
        accounts
            .keep_openai(&account("old-access", "old-refresh", fresh_in(30), "plus"))
            .unwrap();
        token_from(&accounts, &issuer).await.unwrap_err();
        accounts
            .keep_openai(&account("new", "new", u64::MAX, "plus"))
            .unwrap();
        assert_eq!(
            accounts.chatgpt(),
            json!({"signedIn":true,"plan":"plus","error":null})
        );
    }

    #[tokio::test]
    // APP-F-80 (part): checks that the signed-out cause reads the same after a restart and that only a refusal writes it; not the Settings page, the browser or the sign-in flow.
    async fn ac4_signed_out_cause_survives_a_restart_and_only_a_refusal_writes_it_app_f_80() {
        let signed_out = "Signed out: OpenAI no longer accepts this sign-in. Sign in again.";
        let issuer = Issuer::with_fault(TokenFault::RefreshInvalidGrant);
        let (home, accounts) = accounts_with(fresh_in(30));
        token_from(&accounts, &issuer).await.unwrap_err();
        let restarted = Accounts::new(home.path());
        assert_eq!(restarted.chatgpt()["error"], signed_out);
        assert_eq!(restarted.chatgpt()["error"], signed_out);
        // A manual sign-out writes no mark; a file without it reads as before.
        let (_home, plain) = accounts_with(fresh_in(3600));
        plain.forget_tokens().unwrap();
        assert!(stored(&plain).get("signed_out").is_none());
        assert_eq!(plain.chatgpt()["error"], Value::Null);
        // A manual sign-out over a refused one, and a new sign-in, drop it.
        restarted.forget_tokens().unwrap();
        assert!(stored(&restarted).get("signed_out").is_none());
        assert_eq!(restarted.chatgpt()["error"], Value::Null);
        // A successful sign-in writes none.
        let fresh = account("a", "r", fresh_in(3600), "plus");
        restarted.keep_openai(&fresh).unwrap();
        assert!(stored(&restarted).get("signed_out").is_none());
    }

    #[test]
    fn ac4_an_unknown_signed_out_value_is_a_read_error() {
        let (_home, accounts) = accounts_with(fresh_in(3600));
        let mut file = stored(&accounts);
        file["tokens"] = Value::Null;
        file["signed_out"] = json!("somehow");
        write(&accounts.openai_path(), &file).unwrap();
        assert_eq!(accounts.chatgpt()["signedIn"], false);
        assert!(accounts.read_openai().is_err());
    }

    #[tokio::test]
    async fn ac4_unreachable_issuer_is_unavailable_with_a_fixed_text_and_the_file_unchanged() {
        use watane_host::AccountError;
        let gone = Issuer::start().url.clone();
        let (_home, accounts) = accounts_with(fresh_in(30));
        let before = fs::read(accounts.openai_path()).unwrap();
        let error = accounts
            .token_via(|| crate::chatgpt::Provider::stand_in(&gone))
            .await
            .unwrap_err();
        assert_eq!(error, AccountError::Unavailable("network error".into()));
        assert_eq!(fs::read(accounts.openai_path()).unwrap(), before);
    }

    #[test]
    fn ac5_malformed_or_unknown_account_is_reported_once_without_its_contents() {
        let home = tempfile::tempdir().unwrap();
        let accounts = Accounts::new(home.path());
        fs::create_dir(home.path().join("app")).unwrap();
        private_dir(&accounts.app.join("accounts")).unwrap();
        let path = accounts.openai_path();
        write(
            &path,
            &json!({"version":2,"host_id":"h","client_id":"c","sub":"s","tokens":{"access_token":{"secret":"never-display"}}}),
        )
        .unwrap();
        let status = accounts.chatgpt();
        assert_eq!(status["signedIn"], false);
        assert_eq!(
            status["error"],
            "Could not read the ChatGPT account: invalid account settings JSON"
        );
        assert!(accounts.chatgpt()["error"].is_null());
        write(
            &path,
            &json!({"version":1,"access_token":"secret","refresh_token":"secret","expires_at":1,"sub":"alice","plan":"plus"}),
        )
        .unwrap();
        let status = accounts.chatgpt();
        assert_eq!(status["signedIn"], false);
        assert_eq!(
            status["error"],
            "Could not read the ChatGPT account: unsupported ChatGPT account version"
        );
        assert!(accounts.chatgpt()["error"].is_null());
    }

    #[cfg(unix)]
    #[test]
    fn ac5_absent_or_wide_folder_and_unknown_claude_version() {
        use std::os::unix::fs::PermissionsExt;
        let home = tempfile::tempdir().unwrap();
        let accounts = Accounts::new(home.path());
        fs::create_dir(&accounts.app).unwrap();
        let dir = accounts.app.join("accounts");
        let signed_out = json!({"signedIn":false,"plan":null,"error":null});

        assert_eq!(accounts.chatgpt(), signed_out);
        accounts.forget_tokens().unwrap();
        private_dir(&dir).unwrap();
        assert_eq!(accounts.chatgpt(), signed_out);
        accounts.forget_tokens().unwrap();

        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(accounts.chatgpt()["error"].is_string());
        assert_eq!(accounts.forget_tokens().unwrap_err().code, "io");

        write(
            &accounts.claude_path(),
            &Claude {
                version: 2,
                path: home.path().join("claude"),
            },
        )
        .unwrap();
        assert!(accounts.claude().is_none());
    }

    #[cfg(unix)]
    #[test]
    fn ac5_replaces_account_without_following_a_temporary_symlink() {
        use std::os::unix::fs::symlink;
        let home = tempfile::tempdir().unwrap();
        let accounts = Accounts::new(home.path());
        fs::create_dir(&accounts.app).unwrap();
        let mut account = account("first-access", "first-refresh", 1, "plus");
        accounts.keep_openai(&account).unwrap();
        assert_eq!(accounts.chatgpt()["plan"], "plus");

        let outside = home.path().join("outside");
        fs::write(&outside, "leave this alone").unwrap();
        let tmp = accounts.openai_path().with_extension("json.tmp");
        symlink(&outside, &tmp).unwrap();

        account.tokens.as_mut().unwrap().plan = Some("pro".into());
        accounts.keep_openai(&account).unwrap();
        assert_eq!(accounts.chatgpt()["plan"], "pro");
        assert_eq!(fs::read_to_string(outside).unwrap(), "leave this alone");
        assert!(!tmp.is_symlink());
        assert!(!tmp.exists());
    }

    #[test]
    // APP-F-85 (part): checks that a chosen program that is gone keeps its path with `is not a program you can run.` and that clearing removes the choice; not the minimum version or the picker in Settings.
    fn ac3_missing_saved_program_keeps_its_path_and_can_be_cleared_app_f_85() {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir(home.path().join("app")).unwrap();
        let accounts = Accounts::new(home.path());
        let missing = home.path().join("removed-claude");
        write(
            &accounts.claude_path(),
            &Claude {
                version: 1,
                path: missing.clone(),
            },
        )
        .unwrap();
        let status = serde_json::to_value(accounts.claude()).unwrap();
        assert_eq!(status["path"], json!(missing));
        assert!(status["version"].is_null());
        assert_eq!(
            status["error"],
            format!("{} is not a program you can run.", missing.display())
        );
        accounts.clear_claude().unwrap();
        assert!(accounts.claude().is_none());
        assert!(!accounts.claude_path().exists());
    }
}
