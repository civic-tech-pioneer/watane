//! Saving and importing a signed configuration through the real windows (TECHNICAL 9.4.1, 11; S71, S72).

#![cfg(feature = "driver")]
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::support;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use support::driver::App;
use support::journey::*;
use support::publish::*;
use watane_dist::{Dist, Link, ReleaseRef};
use watane_host::watane_pkg::Grant;

const ENV: &[(&str, &str)] = &[("WATANE_DRIVER_LISTED_LOCAL", "1")];
const PASSPHRASE: &str = "twelve words long enough";

/// Carol's channel on a loopback site: `ratings`, `stats` (which calls her `ratings`) and
/// `reading-list`, all at 0.1.0.
struct Carol {
    dist: Dist,
    _site: Site,
    _home: tempfile::TempDir,
    stats: Link,
    reading: Published,
}
type Published = watane_dist::Published;

fn pack_fixture(name: &str, provider: Option<&str>) -> Vec<u8> {
    let temp = tempfile::tempdir().unwrap();
    copy_dir(&fixture(name), temp.path());
    if let Some(key) = provider {
        std::fs::write(
            temp.path().join("deps.json"),
            json!({"mods:ratings":key}).to_string(),
        )
        .unwrap();
    }
    watane_host::watane_pkg::pack(temp.path(), false)
        .unwrap()
        .as_bytes()
        .to_vec()
}
impl Carol {
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let dist = dist(home.path());
        dist.set_name("Carol").unwrap();
        let site = Site::serve(dist.site_dir());
        dist.set_site_url(&site.base).unwrap();
        let key = dist.identity().unwrap().to_string();
        dist.publish(pack_fixture("ratings", None)).unwrap();
        let stats = dist.publish(pack_fixture("stats", Some(&key))).unwrap();
        let reading = dist.publish(update_package("0.1.0", false)).unwrap();
        Self {
            stats: stats.link.unwrap(),
            reading,
            dist,
            _site: site,
            _home: home,
        }
    }
    fn reading_link(&self) -> Link {
        self.reading.link.clone().unwrap()
    }
    /// A newer reading-list that asks for a network grant, so an update is an offer.
    fn publish_newer_reading_list(&self) -> ReleaseRef {
        self.dist
            .publish(update_package("0.2.0", true))
            .unwrap()
            .info
            .reference
    }
}

fn epoch_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}
fn start(home: &Path) -> App {
    let app = App::start(home, ENV);
    until(&app, "main", "document.body.dataset.ready === 'true'");
    app
}
fn consent_text(app: &App) -> String {
    app.eval("consent", "document.body.textContent")
        .as_str()
        .unwrap()
        .to_owned()
}
fn uncheck(app: &App, mod_name: &str) {
    app.eval(
        "consent",
        &format!(
            "const s=[...document.querySelectorAll('section')].find(s=>s.querySelector('h2').textContent==={}); const i=s.querySelector('input[type=checkbox]'); i.checked=false; i.dispatchEvent(new Event('change')); null",
            json!(mod_name)
        ),
    );
}
fn install(app: &App, link: &Link, withhold: Option<&str>) {
    begin(app, "install_link", json!({"link":link.to_string()}));
    consent(app);
    if let Some(name) = withhold {
        uncheck(app, name);
    }
    approve(app);
    let result = finish(app);
    assert!(result.get("error").is_none(), "{result}");
}
fn mods(app: &App) -> Vec<Value> {
    invoke(app, "mods_list", json!({}))
        .as_array()
        .unwrap()
        .clone()
}
fn module(app: &App, slug: &str) -> Value {
    mods(app)
        .into_iter()
        .find(|m| m["slug"] == slug)
        .unwrap_or_else(|| panic!("{slug} is not installed"))
}
fn consent_gets(app: &App) -> usize {
    app.log()["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["cmd"] == "consent_get")
        .count()
}
/// The file's bytes are never touched by an offer, an update or an install.
fn files(home: &Path) -> Vec<PathBuf> {
    let mut found: Vec<_> = std::fs::read_dir(home.join("configurations"))
        .map(|d| d.map(|e| e.unwrap().path()).collect())
        .unwrap_or_default();
    found.sort();
    found
}
fn backup(app: &App, to: &Path) {
    app.pick(&[to.to_path_buf()]);
    invoke(app, "identity_backup", json!({"passphrase":PASSPHRASE}));
}
fn restore(app: &App, from: &Path) {
    app.pick(&[from.to_path_buf()]);
    invoke(app, "identity_restore", json!({"passphrase":PASSPHRASE}));
}
fn import(app: &App, path: &Path) {
    begin(app, "configuration_import", json!({"path":path}));
}

#[test]
// F-CONF-1, F-CONF-2 (part): an approved Env grant is present in the signed
// configuration and remains approved after an exact new-home import.
// APP-F-89 (part): checks the person-level save and import path for Env;
// not the other grant kinds or a continuing-home difference.
fn s456_env_grant_survives_signed_save_and_new_home_import() {
    let publisher_home = tempfile::tempdir().unwrap();
    let publisher = dist(publisher_home.path());
    publisher.set_name("Carol").unwrap();
    let _site = Site::serve(publisher.site_dir());
    publisher.set_site_url(&_site.base).unwrap();
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../host/tests/fixtures/mods/env-shelf");
    let package = watane_host::watane_pkg::pack(&fixture, false).unwrap();
    let link = publisher
        .publish(package.as_bytes().to_vec())
        .unwrap()
        .link
        .unwrap();

    let a_home = tempfile::tempdir().unwrap();
    let a = start(a_home.path());
    begin(&a, "install_link", json!({"link":link.to_string()}));
    consent(&a);
    // The window recorded by `consent` can still be changing documents.
    // Probe the expected request and its Env line in one eval so a transient
    // empty WebKit result cannot be mistaken for the current consent.
    until(
        &a,
        "consent",
        "document.querySelector('h1')?.textContent === 'Install shelf' && document.body.textContent.includes('WATANE_VAULT_')",
    );
    assert_eq!(
        a.eval("consent", "[...document.querySelectorAll('section label')].find(l => l.textContent.includes('WATANE_VAULT_')).querySelector('input').checked"),
        json!(false),
    );
    a.eval("consent", "[...document.querySelectorAll('section label')].find(l => l.textContent.includes('WATANE_VAULT_')).querySelector('input').click(); null");
    approve(&a);
    assert!(finish(&a).get("error").is_none());
    let env_grant = |app: &App| {
        module(app, "shelf")["grants"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["kind"] == "env" && g["key"] == "env WATANE_VAULT_")
            .cloned()
            .unwrap()
    };
    assert_eq!(env_grant(&a)["granted"], true);

    begin(&a, "configuration_save", json!({}));
    consent(&a);
    // `consent()` may observe the previous install window while its Destroyed
    // event clears the driver's page marker. Require this save request before
    // answering; `until` treats a closing window's empty eval as not ready.
    until(
        &a,
        "consent",
        "document.querySelector('h1')?.textContent === 'Save your configuration?' && document.body.textContent.includes('WATANE_VAULT_') && document.body.textContent.includes('Allowed:')",
    );
    approve(&a);
    let saved = finish(&a);
    let file = PathBuf::from(saved["ok"]["path"].as_str().unwrap());
    let bytes = std::fs::read(&file).unwrap();
    let backup_file = a_home.path().join("alice.backup");
    backup(&a, &backup_file);
    assert!(a.quit().success());
    let verified = dist(a_home.path()).verify_configuration(&bytes).unwrap();
    assert_eq!(verified.body.entries.len(), 1);
    assert!(
        verified.body.entries[0]
            .approved
            .iter()
            .any(|grant| { matches!(grant, Grant::Env { prefix } if prefix == "WATANE_VAULT_") })
    );

    let b_home = tempfile::tempdir().unwrap();
    let b = start(b_home.path());
    restore(&b, &backup_file);
    import(&b, &file);
    let imported = finish(&b);
    assert!(imported.get("error").is_none(), "{imported}");
    assert_eq!(consent_gets(&b), 0);
    assert_eq!(env_grant(&b)["granted"], true);
    assert!(b.quit().success());
}

#[test]
// F-CONF-1 (part): checks the participant saves the installed published mods,
// grants and bindings through one app consent and gets a signed file; not local mods.
// F-CONF-2 (part): checks an exact signed import into a new home with the restored
// identity installs its pins and grants without another question; not bad files.
// F-CONF-3 (part): checks a continuing home asks for consent after a grant
// difference, and refusal changes nothing; not invalid signatures.
// F-CONF-4 (part): checks a new home installs the saved release rather than a
// newer channel release; not a missing or withdrawn pin.
// F-INST-15 (part): checks a refresh offers the newer followed release
// without changing the saved file; not the automatic read at startup.
// APP-F-89 (part): checks that saving shows one consent request with the identity, id, creation time, every entry with its grants and bindings and dist's digest, that Deny writes nothing and returns null, that Approve writes one private file whose bytes dist verifies, that the same file imported into the home that saved it, after a grant was withdrawn, opens whole-plan consent naming the difference and Deny changes nothing, that a new home holding the restored identity installs the exact pinned releases with only the signed grants and no install question and follows each pinned channel, and that the startup refresh then offers a newer release while the file stays byte-identical; not the other files' rejections.
#[ignore = "slow: S457 real macOS app and WebKit startup"]
fn s71_s72_save_import_continuing_and_new_home_ac1_ac3_ac4_ac7() {
    let carol = Carol::new();
    let a_home = tempfile::tempdir().unwrap();
    let a = start(a_home.path());
    install(&a, &carol.stats, Some("Ratings"));
    install(&a, &carol.reading_link(), None);
    assert_eq!(module(&a, "ratings")["grants"][0]["granted"], false);

    // AC1: Deny writes nothing.
    begin(&a, "configuration_save", json!({}));
    consent(&a);
    deny(&a);
    assert_eq!(finish(&a), json!({"ok":null}));
    assert!(files(a_home.path()).is_empty());

    // AC1: Approve, from the button.
    a.eval(
        "main",
        "document.querySelector('#configuration-save').click(); null",
    );
    consent(&a);
    until(&a, "consent", "document.body.dataset.ready === 'true'");
    let text = consent_text(&a);
    let saving_ms = epoch_ms();
    let fingerprint = invoke(&a, "status", json!({}))["identity"]["fingerprint"]
        .as_str()
        .unwrap()
        .to_owned();
    for value in [
        "Save your configuration?",
        &fingerprint,
        "Configuration id:",
        "Created:",
        "Ratings",
        "Stats",
        "Reading list",
        "Withheld:",
        "Allowed:",
        "stats needs",
        "BLAKE3: ",
    ] {
        assert!(text.contains(value), "{value} in {text}");
    }
    // The connection names the provider's own release, not another installed mod.
    assert_eq!(
        a.eval(
            "consent",
            "(l => l.length > 0 && l.every(p => p.textContent.includes('/ratings@0.1.0 by')))([...document.querySelectorAll('p')].filter(p => p.textContent.startsWith('stats needs')))"
        ),
        json!(true)
    );
    let digest = text.split("BLAKE3: ").nth(1).unwrap();
    assert!(
        digest[..64].bytes().all(|b| b.is_ascii_hexdigit()),
        "{text}"
    );
    approve(&a);
    until(
        &a,
        "main",
        "document.querySelector('#configuration-note').textContent.startsWith('Saved to')",
    );
    let saved = files(a_home.path());
    assert_eq!(saved.len(), 1, "{saved:?}");
    let file = saved[0].clone();
    assert!(file.starts_with(a_home.path().join("configurations")));
    #[cfg(unix)]
    assert_eq!(
        std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&file).unwrap().permissions())
            & 0o777,
        0o600
    );
    let bytes = std::fs::read(&file).unwrap();

    // AC4: the home that saved it, after a grant was withdrawn, still asks about the whole plan.
    let stats = module(&a, "stats");
    let call = stats["grants"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["kind"] == "call")
        .unwrap()["key"]
        .clone();
    invoke(&a, "grant_withdraw", json!({"local":"stats","key":call}));
    import(&a, &file);
    consent(&a);
    let text = consent_text(&a);
    for value in [
        "Import a saved configuration (3 mods)",
        "signature verified",
        "the file allowed",
        "it is withdrawn here",
        "Stats",
    ] {
        assert!(text.contains(value), "{value} in {text}");
    }
    deny(&a);
    let declined = finish(&a);
    assert!(declined["ok"]["declined"].is_string(), "{declined}");
    let stats = module(&a, "stats");
    assert_eq!(
        stats["grants"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["kind"] == "call")
            .unwrap()["granted"],
        false
    );
    let before_ids: Vec<_> = mods(&a).iter().map(|m| m["release"].clone()).collect();
    let backup_file = a_home.path().join("alice.backup");
    backup(&a, &backup_file);
    assert!(a.quit().success());
    assert_eq!(std::fs::read(&file).unwrap(), bytes);
    // Dist accepts exactly these bytes.
    let own = dist(a_home.path());
    let verified = own.verify_configuration(&bytes).unwrap();
    assert_eq!(verified.body.entries.len(), 3);
    // The creation time is the save's own clock time.
    assert!(
        (saving_ms.saturating_sub(60_000)..=epoch_ms()).contains(&verified.body.created_ms),
        "{}",
        verified.body.created_ms
    );
    assert_eq!(verified.file, bytes);
    drop(own);

    // A newer release exists on the channel before the new home imports.
    let newer = carol.publish_newer_reading_list();

    // AC3: a new home that restored the identity installs the pinned releases and asks nothing.
    let b_home = tempfile::tempdir().unwrap();
    let b = start(b_home.path());
    restore(&b, &backup_file);
    b.pick(std::slice::from_ref(&file));
    b.eval(
        "main",
        "document.querySelector('#configuration-import').click(); null",
    );
    until(
        &b,
        "main",
        "document.querySelector('#configuration-note').textContent.startsWith('Installed 3 mods')",
    );
    assert_eq!(consent_gets(&b), 0, "no consent window opened");
    let note = b.eval(
        "main",
        "document.querySelector('#configuration-note').textContent",
    );
    let note = note.as_str().unwrap_or_default();
    // S405-fix1 AC1: the creation time in the consent's own words, and every pinned release.
    let created = b.eval(
        "main",
        &format!("new Date({}).toISOString()", verified.body.created_ms),
    );
    let created = format!("created {}:", created.as_str().unwrap());
    assert!(note.contains(&created), "{created} in {note}");
    let installed = mods(&b);
    assert_eq!(installed.len(), 3, "{installed:?}");
    for m in &installed {
        let line = format!(
            "{} {} by ",
            m["name"].as_str().unwrap(),
            m["version"].as_str().unwrap()
        );
        assert!(note.contains(&line), "{line} in {note}");
    }
    let installed: Vec<_> = installed.iter().map(|m| m["release"].clone()).collect();
    for release in &before_ids {
        assert!(installed.contains(release), "{release} in {installed:?}");
    }
    let reading = module(&b, "reading-list");
    assert_eq!(reading["version"], "0.1.0");
    assert_ne!(reading["release"], json!(newer.to_string()));
    assert_eq!(module(&b, "ratings")["grants"][0]["granted"], false);
    let stats = module(&b, "stats");
    assert!(
        stats["grants"]
            .as_array()
            .unwrap()
            .iter()
            .all(|g| g["granted"] == true)
    );
    let followed = invoke(&b, "channels_list", json!({}));
    let carol_key = carol.dist.identity().unwrap().to_string();
    assert!(
        followed
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["channel"] == json!(carol_key)),
        "{followed}"
    );

    // AC7: the startup refresh offers the newer release; no file changes.
    invoke(&b, "channels_refresh", json!({}));
    let deadline = std::time::Instant::now() + TIMEOUT;
    loop {
        if module(&b, "reading-list")["offer"] == json!(newer.to_string()) {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "no update offer");
        invoke(&b, "channels_refresh", json!({}));
    }
    assert_eq!(module(&b, "reading-list")["version"], "0.1.0");
    assert_eq!(std::fs::read(&file).unwrap(), bytes);
    assert_eq!(files(a_home.path()).len(), 1);
    assert!(files(b_home.path()).is_empty());
    assert!(b.quit().success());
}

#[test]
#[ignore = "slow: three homes; only it proves that a foreign identity, a flipped signature and a reserved local entry get no reused consent, and that a withdrawn pin installs the rest only after consent"]
// F-CONF-3 (part): checks a foreign signature and flipped file cannot reuse
// consent, with named errors and normal whole-plan consent where it can decode.
// F-CONF-5 (part): checks a reserved local entry is rejected by version 1;
// not saving or importing local mods, which a later build must implement.
// APP-F-89 (part): checks that a file signed by another identity, one with a flipped signature byte and one with a reserved local entry each give no reused consent: the first two show the named error and the whole plan in the consent window and install nothing on Deny, the third gives only the named error; and that a pin withdrawn on its channel is shown as a disabled difference with its cause while the rest installs after normal consent; not the replacement pick.
fn s71_foreign_flipped_local_and_withdrawn_pins_get_no_reused_consent_ac5_ac6() {
    let carol = Carol::new();
    let a_home = tempfile::tempdir().unwrap();
    let a = start(a_home.path());
    install(&a, &carol.stats, None);
    install(&a, &carol.reading_link(), None);
    begin(&a, "configuration_save", json!({}));
    consent(&a);
    approve(&a);
    let saved = finish(&a);
    let file = PathBuf::from(saved["ok"]["path"].as_str().unwrap());
    let bytes = std::fs::read(&file).unwrap();
    let backup_file = a_home.path().join("alice.backup");
    backup(&a, &backup_file);
    assert!(a.quit().success());

    // Another identity: the foreign-identity error, a restore prompt, a whole plan.
    let c_home = tempfile::tempdir().unwrap();
    let c = start(c_home.path());
    import(&c, &file);
    consent(&c);
    let text = consent_text(&c);
    for value in [
        "another identity",
        "restore the identity that signed it",
        "It is not trusted",
        "Stats",
        "Reading list",
        "Ratings",
    ] {
        assert!(text.contains(value), "{value} in {text}");
    }
    deny(&c);
    assert!(finish(&c)["ok"]["declined"].is_string());
    assert!(mods(&c).is_empty());
    assert!(c.quit().success());

    // The restored identity: one flipped signature byte, then a reserved local entry.
    let d_home = tempfile::tempdir().unwrap();
    let d = start(d_home.path());
    restore(&d, &backup_file);
    let mut flipped = bytes.clone();
    *flipped.last_mut().unwrap() ^= 1;
    let flipped_file = d_home.path().join("flipped.watane-config");
    std::fs::write(&flipped_file, flipped).unwrap();
    import(&d, &flipped_file);
    consent(&d);
    let text = consent_text(&d);
    assert!(text.contains("bad signature"), "{text}");
    assert!(text.contains("It is not trusted"), "{text}");
    deny(&d);
    assert!(finish(&d)["ok"]["declined"].is_string());
    assert!(mods(&d).is_empty());

    // Kind 1 is reserved: v1 refuses the whole file and shows no plan.
    let mut body = vec![0x85, 0x01, 0x58, 0x20];
    // The signer's key sits after the file's own two headers and the body's version.
    body.extend(&bytes[8..40]);
    body.push(0x50);
    body.extend([0; 16]);
    body.push(0x01);
    body.extend([0x81, 0x82, 0x01, 0x61, 0x78]);
    let mut local = vec![0x82, 0x58, body.len() as u8];
    local.extend(&body);
    local.extend([0x58, 0x40]);
    local.extend([0; 64]);
    let local_file = d_home.path().join("local.watane-config");
    std::fs::write(&local_file, local).unwrap();
    import(&d, &local_file);
    let refused = finish(&d);
    assert_eq!(refused["error"]["code"], "configuration", "{refused}");
    assert!(
        refused["error"]["message"]
            .as_str()
            .unwrap()
            .contains("kind 1"),
        "{refused}"
    );
    assert!(mods(&d).is_empty());

    // AC6: a pin withdrawn on its channel is a disabled difference; the rest goes through consent.
    carol
        .dist
        .withdraw(&carol.reading.info.reference, "retired")
        .unwrap();
    import(&d, &file);
    consent(&d);
    let text = consent_text(&d);
    for value in [
        "Not available:",
        "withdrawn by its publisher: retired",
        "Import a saved configuration (2 mods)",
    ] {
        assert!(text.contains(value), "{value} in {text}");
    }
    approve(&d);
    let done = finish(&d);
    assert!(
        done["ok"]["installed"].as_array().unwrap().len() == 2,
        "{done}"
    );
    assert!(
        done["ok"]["differences"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d.as_str().unwrap().contains("withdrawn by its publisher"))
    );
    assert!(mods(&d).iter().all(|m| m["slug"] != "reading-list"));
    assert!(d.quit().success());
}

#[test]
#[ignore = "slow: two homes; only it proves that a file whose only pin is withdrawn still opens consent naming the cause, and that cancel changes nothing"]
// APP-F-89 (part), S71 top-level pin: checks that a signed one-pin file whose release was withdrawn on its channel opens whole-plan consent in a new home with that pin as a disabled difference and its cause, no mod to install and no replacement offered, and that Deny leaves the home unchanged; not a provider's replacement pick (replacing a top-level pin is watane#477).
fn s405_r1_only_pin_withdrawn_shows_its_cause_and_cancel_changes_nothing_ac6() {
    let carol = Carol::new();
    let a_home = tempfile::tempdir().unwrap();
    let a = start(a_home.path());
    install(&a, &carol.reading_link(), None);
    begin(&a, "configuration_save", json!({}));
    consent(&a);
    approve(&a);
    let saved = finish(&a);
    let file = PathBuf::from(saved["ok"]["path"].as_str().unwrap());
    let backup_file = a_home.path().join("alice.backup");
    backup(&a, &backup_file);
    assert!(a.quit().success());

    carol
        .dist
        .withdraw(&carol.reading.info.reference, "retired")
        .unwrap();
    let b_home = tempfile::tempdir().unwrap();
    let b = start(b_home.path());
    restore(&b, &backup_file);
    import(&b, &file);
    consent(&b);
    let text = consent_text(&b);
    for value in [
        "signature verified",
        "Not available:",
        "withdrawn by its publisher: retired",
        "Import a saved configuration (0 mods)",
    ] {
        assert!(text.contains(value), "{value} in {text}");
    }
    assert!(!text.contains("Choose a mod for"), "{text}");
    deny(&b);
    let declined = finish(&b);
    assert!(declined["ok"]["declined"].is_string(), "{declined}");
    assert!(
        declined["ok"]["differences"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d
                .as_str()
                .unwrap()
                .contains("withdrawn by its publisher: retired")),
        "{declined}"
    );
    assert!(mods(&b).is_empty());
    assert!(files(b_home.path()).is_empty());
    assert!(b.quit().success());
}

#[test]
// APP-F-89 (part): checks that saving refuses and names the mod when an installed mod is local, and when a published mod's channel is no longer followed so its pin cannot be made; not a binding to a local provider.
#[ignore = "slow: S457 real macOS app and WebKit startup"]
fn s71_save_names_a_local_mod_or_an_unpinnable_one_ac2() {
    let carol = Carol::new();
    let home = tempfile::tempdir().unwrap();
    let app = start(home.path());
    begin_install(&app, &[fixture("reading-list")]);
    approve(&app);
    installed(&app, "reading-list");
    begin(&app, "configuration_save", json!({}));
    let refused = finish(&app);
    assert_eq!(refused["error"]["code"], "configuration", "{refused}");
    let message = refused["error"]["message"].as_str().unwrap();
    assert!(
        message.contains("Reading list") && message.contains("local mod"),
        "{message}"
    );
    assert!(!app.wait("consent", std::time::Duration::ZERO));
    invoke(
        &app,
        "mod_remove",
        json!({"local":"reading-list","deleteData":true}),
    );
    install(&app, &carol.stats, None);
    let key = carol.dist.identity().unwrap().to_string();
    invoke(&app, "channel_unfollow", json!({"channel":key}));
    begin(&app, "configuration_save", json!({}));
    let refused = finish(&app);
    assert_eq!(refused["error"]["code"], "configuration", "{refused}");
    let message = refused["error"]["message"].as_str().unwrap();
    assert!(message.contains("cannot be saved"), "{message}");
    assert!(
        message.contains("Ratings") || message.contains("Stats"),
        "{message}"
    );
    assert!(files(home.path()).is_empty());
    assert!(app.quit().success());
}
#[test]
// APP-F-89 (part): checks that the new commands are in the main capability only and that no local API route, host manager, page script or agent tool names a saved configuration; not the command bodies.
fn ac8_only_the_main_window_reaches_save_and_import() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let main = std::fs::read_to_string(root.join("capabilities/main.json")).unwrap();
    let consent = std::fs::read_to_string(root.join("capabilities/consent.json")).unwrap();
    for permission in ["allow-configuration-save", "allow-configuration-import"] {
        assert!(main.contains(permission));
        assert!(!consent.contains(permission));
    }
    for source in [
        "src/api.rs",
        "src/main_mod.rs",
        "src/machines.rs",
        "src/accounts.rs",
        "ui/manager.js",
        "ui/machines.js",
        "ui/settings-agents.js",
    ] {
        let text = std::fs::read_to_string(root.join(source)).unwrap();
        assert!(!text.contains("configuration"), "{source}");
    }
    // The one-shot answer is armed in exactly one place, the import command's own function.
    let source = std::fs::read_to_string(root.join("src/configuration.rs")).unwrap();
    assert_eq!(source.matches("= Some(plan.initial_digest").count(), 1);
    let commands = std::fs::read_to_string(root.join("src/commands.rs")).unwrap();
    assert_eq!(commands.matches("configuration_import(").count(), 2);
    // Everything from a file is shown through textContent.
    let page = std::fs::read_to_string(root.join("ui/consent.js")).unwrap();
    assert!(!page.contains("innerHTML"));
}

#[test]
// APP-F-89 (part): checks that a pinned provider withdrawn on its channel is replaced only by a pick of the participant, and that the rebuilt plan, now with a binding the file does not hold, goes through normal whole-plan consent naming the missing pin; not the one-shot initial answer, which no replacement can use.
#[ignore = "slow: S457 real macOS app and WebKit startup"]
fn s71_a_replacement_sends_the_whole_plan_through_normal_consent_ac6() {
    let carol = Carol::new();
    let frank_home = tempfile::tempdir().unwrap();
    let frank = dist(frank_home.path());
    frank.set_name("Frank").unwrap();
    let frank_site = Site::serve(frank.site_dir());
    frank.set_site_url(&frank_site.base).unwrap();
    frank.publish(pack_fixture("ratings", None)).unwrap();
    let a_home = tempfile::tempdir().unwrap();
    let a = start(a_home.path());
    install(&a, &carol.stats, None);
    begin(&a, "configuration_save", json!({}));
    consent(&a);
    approve(&a);
    let file = PathBuf::from(finish(&a)["ok"]["path"].as_str().unwrap());
    let backup_file = a_home.path().join("alice.backup");
    backup(&a, &backup_file);
    assert!(a.quit().success());
    let ratings = ratings_release(&carol);
    carol.dist.withdraw(&ratings, "retired").unwrap();

    let e_home = tempfile::tempdir().unwrap();
    let e = start(e_home.path());
    restore(&e, &backup_file);
    invoke(
        &e,
        "index_choose",
        json!({"link":frank.own_link(None).unwrap().to_string()}),
    );
    import(&e, &file);
    consent(&e);
    let text = consent_text(&e);
    assert!(text.contains("Choose a mod for"), "{text}");
    e.eval(
        "consent",
        "document.querySelector('input[type=radio]').click(); null",
    );
    approve(&e);
    consent(&e);
    let text = consent_text(&e);
    for value in [
        "Import a saved configuration (2 mods)",
        "Not available:",
        "withdrawn by its publisher: retired",
        "your pick",
        "Frank",
    ] {
        assert!(text.contains(value), "{value} in {text}");
    }
    approve(&e);
    let done = finish(&e);
    assert!(
        done["ok"]["installed"].as_array().unwrap().len() == 2,
        "{done}"
    );
    assert_eq!(module(&e, "ratings")["publisher"]["name"], "Frank");
    assert!(e.quit().success());
}
/// The release of `ratings` on Carol's channel, which the saved file pins.
fn ratings_release(carol: &Carol) -> ReleaseRef {
    let key = carol.dist.identity().unwrap();
    carol
        .dist
        .channel(&key)
        .unwrap()
        .releases
        .into_iter()
        .find(|r| r.reference.slug.to_string() == "ratings")
        .unwrap()
        .reference
}
