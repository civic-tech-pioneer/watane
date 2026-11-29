//! S182 adversarial: a tool's error text shown by `show_err` keeps no C1 control character
//! (U+0080..U+009F, here CSI and OSC as UTF-8), which `char::is_control` counts and some
//! terminals act on (install/TECHNICAL 3.5, 3.8).

use crate::support::unit::case;
use crate::support::*;

/// U+009B (CSI) `2J`, then U+009D (OSC) `0;owned` U+009C (ST), each as its UTF-8 bytes.
const C1: &str = "bad\\302\\2332J\\302\\2350;owned\\302\\234text";

#[test]
fn adv_s182_c1_controls_survive_show_err() {
    let fx = Fx::new();
    let fake = format!("{{ printf '{C1}\\n' >&2; return 2; }}");
    let units = fx.units(
        "check_home; set_entries",
        &[],
        &[
            ("cp", &format!("cp() {fake}\nrun_tool cp a b")),
            (
                "curl",
                &format!(
                    "curl() {fake}\nTMP=$ROOT/c; mkdir \"$TMP\"; TC_DOWNLOADING=0; download http://h/x \"$TMP/o\" plain"
                ),
            ),
        ],
    );
    for name in ["cp", "curl"] {
        let u = case(&units, name);
        assert_ne!(u.code, 0, "{name}: {u:?}");
        assert!(u.err.contains("bad"), "{name}: {u:?}");
        assert!(
            !u.err
                .chars()
                .any(|c| c.is_control() && c != '\n' && c != '\t'),
            "{name}: a C1 control reached the terminal: {:?}",
            u.err
        );
    }
}
