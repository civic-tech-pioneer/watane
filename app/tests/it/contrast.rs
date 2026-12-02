//! The app's tokens keep Drift's contrast floors in both themes (app TECHNICAL 5.3.1; spec F-LOOK-2).
use std::collections::BTreeMap;

use super::static_style::{app_tokens, declarations};

const CSS: &str = include_str!("../../ui/style.css");

fn rgb(hex: &str) -> [f64; 3] {
    let hex = hex
        .strip_prefix('#')
        .unwrap_or_else(|| panic!("not a hex colour: {hex}"));
    let channel = |i: usize| f64::from(u8::from_str_radix(&hex[i..i + 2], 16).expect("hex digits"));
    [channel(0), channel(2), channel(4)]
}

fn luminance(c: [f64; 3]) -> f64 {
    let lin = |v: f64| {
        let v = v / 255.0;
        if v <= 0.03928 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
}

fn ratio(a: [f64; 3], b: [f64; 3]) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

fn themes() -> [(&'static str, BTreeMap<String, String>); 2] {
    let (light, dark) = app_tokens(CSS);
    [("light", light), ("dark", dark)]
}

#[test]
fn ac6_text_and_control_floors_hold_on_the_app_tokens_in_both_themes() {
    let pairs: &[(&str, &str, f64)] = &[
        ("ink", "bg", 4.5),
        ("ink", "surface", 4.5),
        ("ink", "surface-2", 4.5),
        ("muted", "bg", 4.5),
        ("muted", "surface", 4.5),
        ("muted", "surface-2", 4.5),
        ("accent", "bg", 4.5),
        ("accent", "surface", 4.5),
        ("accent", "surface-2", 4.5),
        ("ok", "bg", 4.5),
        ("ok", "surface", 4.5),
        ("ok", "surface-2", 4.5),
        ("warn", "bg", 4.5),
        ("warn", "surface", 4.5),
        ("warn", "surface-2", 4.5),
        ("danger", "bg", 4.5),
        ("danger", "surface", 4.5),
        ("danger", "surface-2", 4.5),
        ("accent-ink", "accent", 4.5),
        ("hl-ink", "hl", 4.5),
        // The tints the app adds: the text that sits on each.
        ("accent", "accent-weak", 4.5),
        ("warn", "warn-bg", 4.5),
        ("danger", "danger-bg", 4.5),
        ("muted", "accent-weak", 4.5),
        ("ink", "warn-bg", 4.5),
        // Control edges and focus.
        ("line-strong", "surface", 3.0),
        ("line-strong", "surface-2", 3.0),
        ("accent", "bg", 3.0),
        ("accent", "surface", 3.0),
    ];
    for (theme, t) in themes() {
        for (fg, bg, min) in pairs {
            let r = ratio(rgb(&t[&format!("--{fg}")]), rgb(&t[&format!("--{bg}")]));
            assert!(
                r >= *min,
                "{theme}: --{fg} on --{bg} is {r:.2}, needs {min}"
            );
        }
    }
}

#[test]
fn ac6_muted_text_on_glass_over_each_aurora_colour() {
    for (theme, t) in themes() {
        let surface = rgb(&t["--surface"]);
        for aurora in ["--aur-1", "--aur-2", "--aur-3"] {
            let under = rgb(&t[aurora]);
            let glass: Vec<f64> = (0..3)
                .map(|i| 0.72 * surface[i] + 0.28 * under[i])
                .collect();
            let r = ratio(rgb(&t["--muted"]), [glass[0], glass[1], glass[2]]);
            assert!(
                r >= 4.5,
                "{theme}: --muted on glass over {aurora} is {r:.2}"
            );
        }
    }
}

#[test]
fn ac6_white_on_each_monogram_colour_keeps_the_floor() {
    for i in 0..8 {
        let marker = format!(".mono-{i} {{ background: ");
        let at = CSS.find(&marker).unwrap() + marker.len();
        let colour = &CSS[at..at + 7];
        let r = ratio([255.0; 3], rgb(colour));
        assert!(r >= 4.5, "white on {colour} (.mono-{i}) is {r:.2}");
    }
    // Both theme blocks parse (the helper is shared with static_style).
    assert!(declarations(CSS, ":root {").contains_key("--bg"));
}
