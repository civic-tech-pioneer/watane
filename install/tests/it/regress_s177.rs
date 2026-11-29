//! S177 acceptance regressions: a TERM in the swap prints the shell's `Terminated` line, and a
//! broken unpack tool loses its own error text at the listing step (install/TECHNICAL 3.8, 3.9).

use crate::support::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;

/// TECHNICAL 3.8: a TERM to the whole run while the swap's `mv` runs prints no shell line such as
/// `Terminated`; only a rustup step may show it (the accepted limit), and the swap is not one.
#[test]
#[ignore = "slow: a signal sent to a whole run at one point of its work; only a whole run shows what the shell prints"]
fn regress_s177_term_during_the_swap_prints_no_shell_terminated_line() {
    let fx = Fx::new();
    fx.state_write("mv_fault", "sleep\n*watane-dev.new.*\n");
    let child = spawn(&mut fx.cmd(&["--no-toolchain"]));
    fx.wait_state("mv_sleeping");
    signal_group(child.id(), "TERM");
    let out = finish(child);
    assert_eq!(out.code, 143, "{out:?}");
    assert!(!out.stderr.contains("Terminated"), "{out:?}");
}

/// TECHNICAL 3.8: the same at the staging copy of the app (`cp` in the swap's first step).
#[test]
#[ignore = "slow: a signal sent to a whole run at one point of its work; only a whole run shows what the shell prints"]
fn regress_s177_term_during_staging_prints_no_shell_terminated_line() {
    let fx = Fx::new();
    let p = fx.fakes.join("cp");
    fs::write(
        &p,
        "#!/bin/sh\nfor a; do case $a in *watane.app.new.*) echo up > \"$FAKE_STATE/cp_sleeping\"; exec \"$FAKE_REAL/sleep\" 600 ;; esac; done\nexec \"$FAKE_REAL/cp\" \"$@\"\n",
    )
    .expect("fake cp");
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).expect("chmod");
    let child = spawn(&mut fx.cmd(&["--no-toolchain"]));
    fx.wait_state("cp_sleeping");
    signal_group(child.id(), "TERM");
    let out = finish(child);
    assert_eq!(out.code, 143, "{out:?}");
    assert!(!out.stderr.contains("Terminated"), "{out:?}");
}

/// TECHNICAL 3.8, 3.9 (S177 outcome 2): a broken unpack tool (here `tar`, or the `gzip` it runs,
/// failing on every call) shows its own error text and still exits 5. `extract_archive` lists the
/// archive first with `tar -tzf ... 2>/dev/null`, so the tool's text is lost and the person is told
/// only that the archive "is not a watane archive".
#[test]
fn regress_s177_broken_tar_at_the_listing_shows_its_error() {
    let fx = Fx::new();
    let d = fx.root.path().join("listing");
    fs::create_dir(&d).expect("dir");
    fs::write(d.join("a.tar.gz"), build_archive("0.1.0", &["serde-1.0.0"])).expect("archive");
    let units = fx.units(
        "check_home; set_entries",
        &[],
        &[(
            "listing",
            "tar() { echo 'gzip: cannot exec: broken tool' >&2; return 2; }\nTMP=$ROOT/listing; ARCHIVE=a.tar.gz; RELEASE=0.1.0; extract_archive",
        )],
    );
    let u = &units[0];
    assert_eq!(u.code, 5, "{u:?}");
    assert!(u.err.contains("gzip: cannot exec: broken tool"), "{u:?}");
}
