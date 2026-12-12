//! Following and refreshing channels through the real window (TECHNICAL 11, S14, S15, S16).

#![cfg(feature = "driver")]
#![allow(clippy::unwrap_used, reason = "tests may panic")]

use crate::support;
use serde_json::{Value, json};
use support::driver::App;
use support::journey::*;
use support::publish::*;

fn commands(app: &App, name: &str) -> usize {
    app.log()["commands"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["cmd"] == name)
        .count()
}
fn row(app: &App, key: &str) -> String {
    app.eval(
        "main",
        &format!(
            "document.querySelector('#channels [data-channel={}]')?.textContent ?? ''",
            json!(key)
        ),
    )
    .as_str()
    .unwrap()
    .to_owned()
}
/// Alice's published channel, served from a loopback site.
fn alice() -> (tempfile::TempDir, watane_dist::Dist, Site) {
    let home = tempfile::tempdir().unwrap();
    let alice = dist(home.path());
    alice.set_name("Alice").unwrap();
    let site = Site::serve(alice.site_dir());
    alice.set_site_url(&site.base).unwrap();
    alice.publish(update_package("0.1.0", false)).unwrap();
    (home, alice, site)
}

#[test]
// APP-F-34 (part): checks that entering a channel link in Find follows its channel (the row, the stored record); not the install of a link that names a release.
// APP-F-37 (part): checks that the follow button is disabled with `aria-busy="true"` and `Following…` until the read settles and is then restored; not the error words, the row states or the Updates card.
#[ignore = "slow: S457 real macOS app and WebKit startup"]
fn s14_entering_a_channel_link_follows_it_while_the_button_waits_app_f_34_app_f_37() {
    let (_alice_home, alice, site) = alice();
    let link = alice.own_link(None).unwrap();
    let home = support::app_home();
    let app = App::start(home.path(), &[("WATANE_DRIVER_LISTED_LOCAL", "1")]);
    until(&app, "main", "document.body.dataset.ready === 'true'");
    let key = alice.identity().unwrap().to_string();
    assert_eq!(row(&app, &key), "");
    let held = site.hold();
    app.eval(
        "main",
        &format!(
            "document.querySelector('#follow-link').value = {}; document.querySelector('#follow-channel').click(); null",
            json!(link.to_string())
        ),
    );
    until(
        &app,
        "main",
        "document.querySelector('#follow-channel').getAttribute('aria-busy') === 'true' && document.querySelector('#follow-channel').disabled && document.querySelector('#follow-channel').textContent === 'Following…'",
    );
    site.wait_held(held);
    site.release();
    until(
        &app,
        "main",
        "!document.querySelector('#follow-channel').hasAttribute('aria-busy') && !document.querySelector('#follow-channel').disabled && document.querySelector('#follow-channel').textContent !== 'Following…'",
    );
    until(
        &app,
        "main",
        &format!(
            "!!document.querySelector('#channels [data-channel={}]')",
            json!(key)
        ),
    );
    let follows: Value =
        serde_json::from_slice(&std::fs::read(home.path().join("dist/follows.json")).unwrap())
            .unwrap();
    assert_eq!(follows["channels"][&key]["followed"], true);
    assert!(app.quit().success());
}

#[test]
// APP-F-37 (part): checks that a followed channel's row reads `Read <ago>` and, once its site is gone, `Couldn't read: Could not connect to the publisher's site` with no base URL; not a compromised row, the Updates card or the index errors.
#[ignore = "slow: S457 real macOS app and WebKit startup"]
fn s15_a_channel_row_shows_when_it_was_read_and_why_it_could_not_be_app_f_37() {
    let (_alice_home, alice, site) = alice();
    let link = alice.own_link(None).unwrap();
    let base = site.base.clone();
    let home = support::app_home();
    dist(home.path()).follow(&link).unwrap();
    let app = App::start(home.path(), &[("WATANE_DRIVER_LISTED_LOCAL", "1")]);
    let key = alice.identity().unwrap().to_string();
    let fingerprint = alice.fingerprint().unwrap();
    until(
        &app,
        "main",
        &format!(
            "document.querySelector('#channels [data-channel={}]')?.textContent.startsWith('Alice ({fingerprint}) · Read ')",
            json!(key)
        ),
    );
    drop(site);
    app.eval(
        "main",
        "document.querySelector('#refresh-channels').click(); null",
    );
    let wanted =
        format!("Alice ({fingerprint}) · Couldn't read: Could not connect to the publisher's site");
    until(
        &app,
        "main",
        &format!(
            "document.querySelector('#channels [data-channel={}]')?.textContent.startsWith({})",
            json!(key),
            json!(wanted)
        ),
    );
    let shown = row(&app, &key);
    assert!(
        !shown.contains(&base) && !shown.contains("ECONN"),
        "{shown}"
    );
    assert!(app.quit().success());
}

#[test]
// APP-F-36 (part): checks that a followed channel is read at the start with no command, that a refresh on request reads it again, and that the source holds a 600 s timer that refreshes; not that the timer fires every 10 minutes.
// F-INST-15 (part): checks a followed channel is read when the app starts
// without a refresh command; not that a newer release is offered after import.
#[ignore = "slow: S457 real macOS app and WebKit startup"]
fn s16_followed_channels_are_read_at_start_and_on_request_app_f_36() {
    let publisher_home = tempfile::tempdir().unwrap();
    let publisher = dist(publisher_home.path());
    publisher.set_name("Alice").unwrap();
    let site = Site::serve(publisher.site_dir());
    publisher.set_site_url(&site.base).unwrap();
    publisher.publish(update_package("0.1.0", false)).unwrap();
    let link = publisher.own_link(None).unwrap();
    let home = support::app_home();
    dist(home.path()).follow(&link).unwrap();
    let before = site.requests();
    let app = App::start(home.path(), &[]);
    let end = std::time::Instant::now() + TIMEOUT;
    while site.requests() == before {
        assert!(
            std::time::Instant::now() < end,
            "the start read no followed channel"
        );
        std::thread::yield_now();
    }
    assert_eq!(commands(&app, "channels_refresh"), 0);
    until(&app, "main", "document.body.dataset.ready === 'true'");
    let settled = site.requests();
    let rows = invoke(&app, "channels_refresh", json!({}));
    assert_eq!(rows[0]["status"], "ok", "{rows}");
    assert!(site.requests() > settled);
    let lib: String = include_str!("../../src/lib.rs")
        .split_whitespace()
        .collect();
    assert!(
        lib.contains("tokio::time::interval(std::time::Duration::from_secs(600))")
            && lib.contains("core.refresh()"),
        "the 10 minute refresh timer is gone"
    );
    assert!(app.quit().success());
}
