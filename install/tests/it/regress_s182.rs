//! S182 regressions: no terminal control sequence from a tool's error text or from SHA256SUMS
//! reaches stderr (install/TECHNICAL 3.5, 3.8).

use crate::support::unit::case;
use crate::support::*;
use std::fs;

const EVIL: &str = "bad\\033]0;owned\\007\\033[2Jtext";

fn assert_clean(err: &str) {
    assert!(!err.contains('\x1b') && !err.contains('\x07'), "{err:?}");
}

/// 3.8: a failing `tar` (unpack), `cp` and `mv` (swap) show their text without control bytes.
#[test]
fn ac1_tool_error_text_has_control_characters_removed() {
    let fx = Fx::new();
    let d = fx.root.path().join("x");
    fs::create_dir(&d).expect("dir");
    fs::write(d.join("a.tar.gz"), build_archive("0.1.0", &["serde-1.0.0"])).expect("archive");
    let fake = format!("{{ printf '{EVIL}\\n' >&2; return 2; }}");
    let units = fx.units(
        "check_home; set_entries",
        &[],
        &[
            (
                "tar",
                &format!(
                    "tar() {fake}\nTMP=$ROOT/x; ARCHIVE=a.tar.gz; RELEASE=0.1.0; extract_archive"
                ),
            ),
            ("cp", &format!("cp() {fake}\nrun_tool cp a b")),
            ("mv", &format!("mv() {fake}\nrun_tool mv a b")),
        ],
    );
    for name in ["tar", "cp", "mv"] {
        let u = case(&units, name);
        assert_ne!(u.code, 0, "{name}: {u:?}");
        assert_clean(&u.err);
        assert!(
            u.err.contains("bad") && u.err.contains("text"),
            "{name}: {u:?}"
        );
    }
    assert_eq!(case(&units, "tar").code, 5);
    assert_eq!(case(&units, "cp").code, 2);
    assert_eq!(case(&units, "mv").code, 2);
}

fn sums_case(fx: &Fx, name: &str, line: &str) -> (String, String) {
    let d = fx.root.path().join(name);
    fs::create_dir(&d).expect("dir");
    fs::write(d.join("a.tar.gz"), b"archive").expect("archive");
    fs::write(d.join("SHA256SUMS"), line).expect("sums");
    (
        name.to_string(),
        format!("TMP=$ROOT/{name}; ARCHIVE=a.tar.gz; RELEASE=0.1.0; verify_archive"),
    )
}

/// 3.5: a first field that is not 64 lowercase hex characters is its own refusal, never echoed.
#[test]
fn ac2_a_checksum_field_that_is_not_64_hex_is_refused_unechoed() {
    let fx = Fx::new();
    let hex = "a".repeat(63);
    let lines = [
        ("esc", format!("\x1b[2J{hex}  a.tar.gz\n")),
        ("short", format!("{hex}  a.tar.gz\n")),
        ("upper", format!("{}  a.tar.gz\n", "A".repeat(64))),
        ("long", format!("{}  a.tar.gz\n", "a".repeat(65))),
    ];
    let cases: Vec<(String, String)> = lines.iter().map(|(n, l)| sums_case(&fx, n, l)).collect();
    let refs: Vec<(&str, &str)> = cases
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    let units = fx.units("check_home; set_entries", &[], &refs);
    for (name, _) in &lines {
        let u = case(&units, name);
        assert_eq!(u.code, 4, "{name}: {u:?}");
        assert_clean(&u.err);
        assert_eq!(
            u.err,
            "watane install: SHA256SUMS has an invalid checksum for a.tar.gz\nNothing was installed.\n",
            "{name}"
        );
    }
}

/// 3.5: a valid 64-hex field that does not match keeps the mismatch lines.
#[test]
fn ac2_a_valid_but_wrong_hex_field_still_prints_the_mismatch() {
    let fx = Fx::new();
    let zeros = "0".repeat(64);
    let (n, b) = sums_case(&fx, "wrong", &format!("{zeros}  a.tar.gz\n"));
    let units = fx.units("check_home; set_entries", &[], &[(&n, &b)]);
    let u = case(&units, "wrong");
    assert_eq!(u.code, 4, "{u:?}");
    let l: Vec<&str> = u.err.lines().collect();
    assert_eq!(l[0], "watane install: checksum mismatch for a.tar.gz");
    assert_eq!(l[1], format!("expected {zeros}"));
    assert!(l[2].starts_with("got "), "{u:?}");
}

/// 3.5, 3.8: a failing curl shows its reason without the ESC byte, and exits 3.
#[test]
fn ac3_curl_failure_reason_has_no_escape_byte() {
    let fx = Fx::new();
    let units = fx.units(
        "check_home; set_entries",
        &[],
        &[(
            "curl",
            &format!(
                "curl() {{ printf '{EVIL}\\n' >&2; return 22; }}\nTMP=$ROOT/c; mkdir \"$TMP\"; TC_DOWNLOADING=0; download http://h/x \"$TMP/o\" plain"
            ),
        )],
    );
    let u = case(&units, "curl");
    assert_eq!(u.code, 3, "{u:?}");
    assert_clean(&u.err);
    assert!(u.err.contains("bad") && u.err.contains("text"), "{u:?}");
}

/// 3.8: a raw 8-bit 0x9B byte in a tool's stderr becomes `?` and a tab is kept; the shown text
/// is written to a file and read as bytes, not through a lossy string.
#[test]
fn ac2_raw_c1_byte_is_replaced_in_show_err() {
    let fx = Fx::new();
    let fake = "{ printf 'bad\\233[2J\\ttext\\n' >&2; return 2; }";
    let units = fx.units(
        "check_home; set_entries",
        &[],
        &[(
            "cp",
            &format!("cp() {fake}\nrun_tool cp a b 2>\"$ROOT/shown\""),
        )],
    );
    let u = crate::support::unit::case(&units, "cp");
    assert_ne!(u.code, 0, "{u:?}");
    let shown = fs::read(fx.root.path().join("shown")).expect("shown text");
    assert_eq!(
        shown,
        b"bad?[2J\ttext\n",
        "{:?}",
        String::from_utf8_lossy(&shown)
    );
}
