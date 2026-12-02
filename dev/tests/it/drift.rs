//! The template's house style keeps its contrast floors in both themes (TECHNICAL 4.2; spec F-LOOK-2).
use std::collections::HashMap;

const CSS: &str = include_str!("../../template/ui/drift.css");

/// The `--name: #rrggbb` declarations of one `{ ... }` block that starts after `from`.
fn tokens(from: &str) -> HashMap<String, [f64; 3]> {
    let start = CSS.find(from).expect("block marker") + from.len();
    let body = &CSS[start..start + CSS[start..].find('}').expect("block end")];
    body.split(';')
        .filter_map(|decl| {
            let (name, value) = decl.split_once(':')?;
            let hex = value.trim().strip_prefix('#')?;
            let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok().map(f64::from);
            Some((
                name.trim().trim_start_matches("--").to_string(),
                [channel(0)?, channel(2)?, channel(4)?],
            ))
        })
        .collect()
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

#[test]
fn f_look_2_contrast_floors_hold_in_light_and_dark() {
    let pairs: &[(&str, &str, f64)] = &[
        ("ink", "bg", 4.5),
        ("ink", "surface", 4.5),
        ("ink", "surface-2", 4.5),
        ("muted", "bg", 4.5),
        ("muted", "surface", 4.5),
        ("muted", "surface-2", 4.5),
        ("accent", "surface", 4.5),
        ("accent", "bg", 4.5),
        ("accent-ink", "accent", 4.5),
        ("hl-ink", "hl", 4.5),
        ("ok", "surface", 4.5),
        ("warn", "surface", 4.5),
        ("danger", "surface", 4.5),
        ("line-strong", "surface", 3.0),
        ("line-strong", "surface-2", 3.0),
        ("accent-2", "surface", 3.0),
    ];
    for (theme, marker) in [
        ("light", ":root {"),
        ("dark", "@media (prefers-color-scheme: dark) {\n  :root {"),
    ] {
        let t = tokens(marker);
        for (fg, bg, min) in pairs {
            let r = ratio(t[*fg], t[*bg]);
            assert!(
                r >= *min,
                "{theme}: --{fg} on --{bg} is {r:.2}, needs {min}"
            );
        }
        // Text on a glass card (72% surface) over the brightest aurora colour.
        for aur in ["aur-1", "aur-2", "aur-3"] {
            let glass: Vec<f64> = (0..3)
                .map(|i| 0.72 * t["surface"][i] + 0.28 * t[aur][i])
                .collect();
            let r = ratio(t["muted"], [glass[0], glass[1], glass[2]]);
            assert!(r >= 4.5, "{theme}: --muted on glass over --{aur} is {r:.2}");
        }
    }
}

#[test]
fn f_look_1_every_font_the_sheet_names_ships_in_the_template() {
    let mut urls = 0;
    for part in CSS.split("url(\"").skip(1) {
        let name = &part[..part.find('"').expect("closing quote")];
        let path = format!("{}/template/ui/{name}", env!("CARGO_MANIFEST_DIR"));
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        assert_eq!(&bytes[..4], b"wOF2", "{name} is not woff2");
        urls += 1;
    }
    assert_eq!(urls, 3, "Geist, Space Mono regular and bold");
}
