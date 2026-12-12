//! Identity, backup and signature consent through the real window (TECHNICAL 11, S12, S13).

#![cfg(feature = "driver")]
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::support;
use serde_json::{Value, json};
use support::driver::App;
use support::journey::*;
use support::publish::*;

fn status(app: &App) -> Value {
    invoke(app, "status", json!({}))
}
fn text(app: &App, selector: &str) -> String {
    app.eval(
        "main",
        &format!("document.querySelector({}).textContent", json!(selector)),
    )
    .as_str()
    .unwrap()
    .to_owned()
}
fn type_in(app: &App, selector: &str, value: &str) {
    app.eval(
        "main",
        &format!(
            "document.querySelector({}).value = {}; null",
            json!(selector),
            json!(value)
        ),
    );
}
fn click(app: &App, selector: &str) {
    app.eval(
        "main",
        &format!("document.querySelector({}).click(); null", json!(selector)),
    );
}
fn commands(app: &App, name: &str) -> usize {
    app.log()["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["cmd"] == name)
        .count()
}

#[test]
// APP-F-28 (part): checks that a new home has an identity with a fingerprint at its first start, that the own channel counts as confirmed and that the same identity is there after a restart; not that the app made no network contact.
#[ignore = "slow: S457 real macOS app and WebKit startup"]
fn s12_first_start_makes_an_identity_that_stays_app_f_28() {
    let home = tempfile::tempdir().unwrap();
    let app = App::start(home.path(), &[]);
    let first = status(&app);
    let fingerprint = first["identity"]["fingerprint"].as_str().unwrap();
    assert_eq!(fingerprint.len(), 10, "{first}");
    assert_eq!(first["identity"]["ownConfirmed"], true);
    assert_eq!(first["identity"]["name"], Value::Null);
    assert!(app.quit().success());
    let again = App::start(home.path(), &[]);
    assert_eq!(status(&again)["identity"]["fingerprint"], fingerprint);
    assert!(again.quit().success());
}

#[test]
// APP-F-29
#[ignore = "slow: S457 real macOS app and WebKit startup"]
fn s12_settings_set_the_profile_name_after_consent_and_show_site_and_link_app_f_29() {
    let home = tempfile::tempdir().unwrap();
    let app = App::start(home.path(), &[]);
    let fingerprint = status(&app)["identity"]["fingerprint"]
        .as_str()
        .unwrap()
        .to_owned();
    area(&app, "#settings");
    assert_eq!(
        text(&app, "#identity-info"),
        format!("No profile name ({fingerprint})")
    );
    type_in(&app, "#profile-name", "Alice");
    click(&app, "#set-name");
    consent(&app);
    // The name is not set before the participant approves.
    assert_eq!(status(&app)["identity"]["name"], Value::Null);
    approve(&app);
    until(
        &app,
        "main",
        &format!(
            "document.querySelector('#identity-info').textContent === {}",
            json!(format!("Alice ({fingerprint})"))
        ),
    );
    assert_eq!(status(&app)["identity"]["name"], "Alice");
    let site = Site::serve(home.path().join("dist/site"));
    type_in(&app, "#site-url", &site.base);
    click(&app, "#set-site");
    let dir = home.path().join("dist/site");
    until(
        &app,
        "main",
        &format!(
            "document.querySelector('#site-dir').textContent === {}",
            json!(format!("Site folder: {} · {}", dir.display(), site.base))
        ),
    );
    until(
        &app,
        "main",
        "document.querySelector('#own-link').textContent.startsWith('watane:')",
    );
    let link = text(&app, "#own-link");
    assert!(link.contains(&site.base), "{link}");
    assert_eq!(status(&app)["site"]["link"], link);
    assert!(app.quit().success());
}

#[test]
// APP-F-30
#[ignore = "slow: S457 real macOS app and WebKit startup"]
fn s12_backup_asks_twice_refuses_a_short_or_unequal_passphrase_and_writes_the_chosen_file_app_f_30()
{
    let home = tempfile::tempdir().unwrap();
    let app = App::start(home.path(), &[]);
    area(&app, "#settings");
    let file = home.path().join("chosen.backup");
    app.pick(std::slice::from_ref(&file));
    for (first, second) in [
        ("short", "short"),
        ("eleven char", "eleven char"),
        ("twelve words long enough", "twelve words long enouGH"),
    ] {
        type_in(&app, "#passphrase", first);
        type_in(&app, "#passphrase-repeat", second);
        click(&app, "#identity-backup");
        until(
            &app,
            "main",
            "document.querySelector('#error').textContent === 'Use matching passphrases of at least 12 characters'",
        );
        assert!(!file.exists());
    }
    assert_eq!(commands(&app, "identity_backup"), 0);
    // The command itself refuses a short passphrase too.
    app.eval("main", "window.__short = null; window.__TAURI_INTERNALS__.invoke('identity_backup', {passphrase:'short'}).then(() => window.__short = 'ok', e => window.__short = e); null");
    until(&app, "main", "window.__short !== null");
    assert_eq!(
        app.eval("main", "window.__short.message"),
        "passphrase needs at least 12 characters"
    );
    assert!(!file.exists());
    type_in(&app, "#passphrase", "twelve words long enough");
    type_in(&app, "#passphrase-repeat", "twelve words long enough");
    click(&app, "#identity-backup");
    let end = std::time::Instant::now() + TIMEOUT;
    while std::fs::metadata(&file).map_or(true, |m| m.len() == 0) {
        assert!(std::time::Instant::now() < end, "no backup file");
        std::thread::yield_now();
    }
    assert!(!std::fs::read(&file).unwrap().is_empty());
    assert_eq!(commands(&app, "identity_backup"), 2);
    assert!(app.quit().success());
}

#[test]
// APP-F-31 (part): checks that after a restore the same fingerprint shows and Settings asks for the link to the own channel or the statement that the identity never published, which is hidden for a home whose own channel is confirmed; not the refusal of a restore over a home that signed (see ac7_journey_j3_identity_publish_install_and_tamper_app_f_28_app_f_29_app_f_31_app_f_32_app_f_34_app_f_35_app_f_37).
#[ignore = "slow: S457 real macOS app and WebKit startup"]
fn s12_restore_asks_for_the_link_or_the_statement_app_f_31() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let old = App::start(first.path(), &[]);
    let fingerprint = status(&old)["identity"]["fingerprint"].clone();
    let backup = first.path().join("identity.backup");
    old.pick(std::slice::from_ref(&backup));
    invoke(
        &old,
        "identity_backup",
        json!({"passphrase":"twelve words long enough"}),
    );
    area(&old, "#settings");
    assert_eq!(
        old.eval("main", "document.querySelector('#confirm-own').hidden"),
        true
    );
    let new = App::start(second.path(), &[]);
    area(&new, "#settings");
    new.pick(std::slice::from_ref(&backup));
    type_in(&new, "#passphrase", "twelve words long enough");
    click(&new, "#identity-restore");
    until(
        &new,
        "main",
        "!document.querySelector('#confirm-own').hidden",
    );
    assert_eq!(status(&new)["identity"]["fingerprint"], fingerprint);
    assert_eq!(status(&new)["identity"]["ownConfirmed"], false);
    for selector in ["#own-channel", "#never-published", "#confirm-identity"] {
        assert_eq!(
            new.eval(
                "main",
                &format!("!!document.querySelector('#confirm-own {selector}')")
            ),
            true,
            "{selector}"
        );
    }
    // Neither answer given: nothing is confirmed.
    click(&new, "#confirm-identity");
    until(
        &new,
        "main",
        "document.querySelector('#error').textContent === 'Enter your channel link or state that this identity never published'",
    );
    assert_eq!(status(&new)["identity"]["ownConfirmed"], false);
    click(&new, "#never-published");
    click(&new, "#confirm-identity");
    until(
        &new,
        "main",
        "document.querySelector('#confirm-own').hidden",
    );
    assert_eq!(status(&new)["identity"]["ownConfirmed"], true);
    assert!(new.quit().success());
    assert!(old.quit().success());
}

#[test]
// APP-F-33
#[ignore = "slow: S457 real macOS app and WebKit startup"]
fn s13_signature_consent_shows_kind_signer_and_details_with_names_first_app_f_33() {
    let home = tempfile::tempdir().unwrap();
    let app = App::start(home.path(), &[]);
    let lines = |app: &App| -> Vec<String> {
        serde_json::from_value(app.eval(
            "consent",
            "[...document.querySelectorAll('main p')].map(p => p.textContent)",
        ))
        .unwrap()
    };
    let title = |app: &App| app.eval("consent", "document.querySelector('h1').textContent");
    // A profile: the kind, the signer and the name.
    begin(&app, "identity_set_name", json!({"name":"Alice"}));
    consent(&app);
    assert_eq!(title(&app), "Sign your profile");
    let profile = lines(&app);
    assert_eq!(profile[0], "you", "{profile:?}");
    assert!(profile.contains(&"Name: Alice".to_owned()), "{profile:?}");
    approve(&app);
    assert_eq!(finish(&app), json!({"ok":null}));
    // A release: the mod, the version and the reference after ` — `, the package and the source.
    let package = watane_host::watane_pkg::pack(&fixture("reading-list"), false).unwrap();
    let pending = publish(&app, package.as_bytes().to_vec());
    consent(&app);
    assert_eq!(title(&app), "Sign a release");
    let release = lines(&app);
    assert_eq!(release[0], "you", "{release:?}");
    assert!(
        release.contains(&format!("Package: {}", package.id())),
        "{release:?}"
    );
    assert!(
        release.contains(&"Source included: no".to_owned()),
        "{release:?}"
    );
    let reading = release
        .iter()
        .find(|l| l.starts_with("Release: reading-list 0.1.0 — "))
        .unwrap_or_else(|| panic!("{release:?}"))
        .clone();
    approve(&app);
    let (status, published) = pending.join().unwrap();
    assert_eq!(status, 200, "{published}");
    let reference = published["release"].as_str().unwrap();
    assert_eq!(
        reading,
        format!("Release: reading-list 0.1.0 — {reference}")
    );
    // A withdrawal: the release and the reason.
    begin(
        &app,
        "release_withdraw",
        json!({"release":reference,"reason":"breaks lists"}),
    );
    consent(&app);
    assert_eq!(title(&app), "Sign a withdrawal");
    let withdrawal = lines(&app);
    assert!(
        withdrawal.contains(&format!("Release: reading-list 0.1.0 — {reference}")),
        "{withdrawal:?}"
    );
    assert!(
        withdrawal.contains(&"Reason: breaks lists".to_owned()),
        "{withdrawal:?}"
    );
    approve(&app);
    assert_eq!(finish(&app), json!({"ok":null}));
    assert!(app.quit().success());
}
