use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

const DRIFT: &str = include_str!("../../../dev/template/ui/drift.css");
const DARK: &str = "@media (prefers-color-scheme: dark) {\n  :root {";

/// The `--name: value` declarations of the `{ ... }` block that follows `marker`, spaces folded.
pub fn declarations(css: &str, marker: &str) -> BTreeMap<String, String> {
    let start = css.find(marker).expect("block marker") + marker.len();
    let body = &css[start..start + css[start..].find('}').expect("block end")];
    body.split(';')
        .filter_map(|decl| {
            let (name, value) = decl.split_once(':')?;
            let name = name.trim();
            name.starts_with("--").then(|| {
                (
                    name.to_owned(),
                    value.split_whitespace().collect::<Vec<_>>().join(" "),
                )
            })
        })
        .collect()
}

/// The app's two token blocks, light then dark.
pub fn app_tokens(css: &str) -> (BTreeMap<String, String>, BTreeMap<String, String>) {
    (declarations(css, ":root {"), declarations(css, DARK))
}

/// (name, light, dark) of the tokens the app adds to Drift (app TECHNICAL 5.3.1).
pub const APP_TOKENS: [(&str, &str, &str); 3] = [
    ("--accent-weak", "#E8EBFD", "#232A55"),
    ("--warn-bg", "#FFF0DF", "#35260F"),
    ("--danger-bg", "#FDEBEA", "#3B1B1D"),
];

fn strip_comments(css: &str) -> String {
    let mut plain = String::new();
    let mut rest = css;
    while let Some(i) = rest.find("/*") {
        plain.push_str(&rest[..i]);
        rest = &rest[i + rest[i..].find("*/").expect("comment end") + 2..];
    }
    plain.push_str(rest);
    plain
}

/// The rules of a sheet as (selector, body), comments dropped, `@media` blocks flattened.
fn rules(css: &str) -> Vec<(String, String)> {
    let (mut out, mut head, mut body, mut depth) = (Vec::new(), String::new(), String::new(), 0);
    for c in strip_comments(css).chars() {
        match c {
            '{' if depth == 0 && head.trim_start().starts_with('@') => head.clear(),
            '{' => {
                depth += 1;
                if depth > 1 {
                    body.push(c);
                }
            }
            '}' if depth == 0 => {} // closes a flattened @media block
            '}' => {
                depth -= 1;
                if depth == 0 {
                    out.push((head.trim().to_owned(), body.trim().to_owned()));
                    head.clear();
                    body.clear();
                } else {
                    body.push(c);
                }
            }
            _ if depth == 0 => head.push(c),
            _ => body.push(c),
        }
    }
    out
}

#[test]
// APP-F-76 (part): checks that the style sheet declares Drift's light tokens on `:root` and its dark tokens inside `@media (prefers-color-scheme: dark)`; not a window.
fn ac5_tokens_themes_monograms_and_local_styles_app_f_76() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let css = fs::read_to_string(root.join("ui/style.css")).unwrap();
    let (light, dark) = app_tokens(&css);
    for (theme, app, drift) in [
        ("light", &light, declarations(DRIFT, ":root {")),
        ("dark", &dark, declarations(DRIFT, DARK)),
    ] {
        assert!(drift.len() > 12, "{theme}: drift.css tokens read");
        for (token, value) in &drift {
            assert_eq!(app.get(token), Some(value), "{theme}: {token}");
        }
    }
    for (token, day, night) in APP_TOKENS {
        assert_eq!(light.get(token).map(String::as_str), Some(day), "{token}");
        assert_eq!(dark.get(token).map(String::as_str), Some(night), "{token}");
    }
    for (i, colour) in [
        "#475569", "#3355D6", "#0F766E", "#7C3AED", "#C2410C", "#B45309", "#0E7490", "#9F1239",
    ]
    .iter()
    .enumerate()
    {
        assert!(css.contains(&format!(".mono-{i} {{ background: {colour}; }}")));
    }
    for required in [
        "Geist, system-ui",
        "prefers-reduced-motion: reduce",
        ".btn.primary",
        ".btn.quiet",
        ":focus-visible",
    ] {
        assert!(css.contains(required), "{required}");
    }
    for entry in fs::read_dir(root.join("ui")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "html") {
            let html = fs::read_to_string(&path).unwrap().to_lowercase();
            assert!(
                !html
                    .chars()
                    .filter(|c| !c.is_ascii_whitespace())
                    .collect::<String>()
                    .contains("style="),
                "{}",
                path.display()
            );
        }
    }
}

#[test]
fn ac2_fonts_are_bundled_copies_and_the_sheet_loads_nothing_else() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let template = root.join("../dev/template/ui");
    let css = fs::read_to_string(root.join("ui/style.css")).unwrap();
    for file in [
        "Geist.woff2",
        "SpaceMono-Regular.woff2",
        "SpaceMono-Bold.woff2",
        "Geist-OFL.txt",
        "SpaceMono-OFL.txt",
    ] {
        let ours = fs::read(root.join("ui/fonts").join(file)).unwrap();
        let theirs = fs::read(template.join("fonts").join(file)).unwrap();
        assert!(ours == theirs, "{file} differs from the template's copy");
    }
    let faces = |sheet: &str| -> Vec<String> {
        sheet
            .lines()
            .filter(|l| l.starts_with("@font-face"))
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(faces(&css).len(), 3);
    assert_eq!(faces(&css), faces(DRIFT));
    assert!(
        css.starts_with("@font-face") && css.contains("}\n/* Drift"),
        "font-face rules, then the header comment"
    );
    let plain = strip_comments(&css);
    let mut urls = 0;
    for part in plain.split("url(").skip(1) {
        let name = part
            .split(')')
            .next()
            .unwrap()
            .trim()
            .trim_matches(['\'', '"']);
        assert!(!name.contains(':') && !name.starts_with("//"), "{name}");
        let bytes = fs::read(root.join("ui").join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        if name.ends_with(".woff2") {
            assert_eq!(&bytes[..4], b"wOF2", "{name}");
        }
        urls += 1;
    }
    assert_eq!(urls, 3);
    for forbidden in ["https:", "http:", "//", "@import"] {
        assert!(!plain.contains(forbidden), "{forbidden}");
    }
}

#[test]
fn ac3_motion_transparency_focus_and_target_floors() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let css = fs::read_to_string(root.join("ui/style.css")).unwrap();
    assert!(css.contains("@media (forced-colors: active)"));
    let after = |marker: &str| {
        css.split(marker)
            .nth(1)
            .unwrap_or_else(|| panic!("{marker}"))
    };
    let reduced = after("@media (prefers-reduced-transparency: reduce)");
    let reduced = &reduced[..reduced.find("\n}").unwrap()];
    assert!(reduced.contains("backdrop-filter: none"));
    assert!(reduced.contains("background: var(--surface)"));
    let motion = after("@media (prefers-reduced-motion: reduce)");
    assert!(motion.contains("body::before { animation: none; }"));
    assert!(motion.contains("animation: none !important"));
    let all = rules(&css);
    assert!(
        all.iter().any(|(sel, body)| sel == ":focus-visible"
            && body.contains("outline: 2px solid var(--accent)"))
    );
    let controls = [
        "button",
        ".btn",
        ".tab",
        ".pill",
        ".chip",
        "input",
        "select",
        ".sw",
        "summary",
        ".drop-index",
    ];
    let mut checked = 0;
    for (sel, body) in &all {
        if sel.contains("::") || !controls.iter().any(|c| sel.contains(c)) {
            continue;
        }
        for decl in body.split(';') {
            let decl = decl.trim();
            let value = decl
                .strip_prefix("min-height:")
                .or_else(|| decl.strip_prefix("height:"));
            if let Some(px) = value.and_then(|v| v.trim().strip_suffix("px")) {
                let px: f64 = px.parse().unwrap();
                assert!(px >= 32.0, "{sel}: {decl}");
                checked += 1;
            }
        }
    }
    assert!(checked >= 8, "control heights found: {checked}");
}

#[test]
fn ac4_the_consent_look_is_reserved() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let css = fs::read_to_string(root.join("ui/style.css")).unwrap();
    let all = rules(&css);
    let consent: Vec<_> = all
        .iter()
        .filter(|(s, _)| s.contains(".consent-view"))
        .collect();
    assert!(consent.len() >= 4);
    let mut double = false;
    for (sel, body) in &all {
        let ours = sel.contains(".consent-view");
        if body.contains("double") {
            assert!(ours, "a double ring outside the consent view: {sel}");
            double = true;
        }
        if ours {
            assert!(!body.contains("backdrop-filter: blur"), "{sel}");
            assert!(
                !(body.contains("color-mix(") && body.contains("transparent")),
                "{sel}"
            );
        }
    }
    assert!(double);
    assert!(
        consent
            .iter()
            .any(|(s, b)| s.contains("body::before") && b.contains("display: none")),
        "no aurora in the consent view"
    );
    assert!(
        consent
            .iter()
            .any(|(s, b)| s.contains(".mark") && b.contains("var(--f-mono)"))
    );
    assert!(
        consent
            .iter()
            .any(|(_, b)| b.contains("5px double var(--ink)"))
    );
    let html = fs::read_to_string(root.join("ui/consent.html")).unwrap();
    assert!(html.contains("class=\"consent-view\""));
    for entry in fs::read_dir(root.join("ui")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let ext = path.extension().map(|e| e.to_string_lossy().into_owned());
        if matches!(ext.as_deref(), Some("html" | "js")) && name != "consent.html" {
            assert!(
                !fs::read_to_string(&path).unwrap().contains("consent-view"),
                "{name}"
            );
        }
    }
    assert!(!DRIFT.contains("consent-view"));
    assert!(
        rules(DRIFT)
            .iter()
            .all(|(_, body)| !body.contains("double"))
    );
}

/// S275 (F-LOOK-3): under reduced transparency the drop target must be solid. The solid rule sits
/// inside the `@media (prefers-reduced-transparency: reduce)` block, but the base `#drop-target`
/// rule (85% `--bg`) comes later in the sheet with the same specificity, so it wins and the
/// Library shows through.
#[test]
fn regress_s275_drop_target_solid_under_reduced_transparency() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let css = strip_comments(&fs::read_to_string(root.join("ui/style.css")).unwrap());
    let block = css
        .find("@media (prefers-reduced-transparency: reduce)")
        .expect("reduced-transparency block");
    let solid = block
        + css[block..]
            .find("#drop-target { background: var(--bg); }")
            .expect("solid drop target under reduced transparency");
    let mut at = 0;
    while let Some(i) = css[at..].find("#drop-target {") {
        let pos = at + i;
        let body = &css[pos..pos + css[pos..].find('}').unwrap()];
        if pos != solid && body.contains("background:") {
            assert!(
                pos < solid,
                "a later #drop-target background overrides the reduced-transparency one: {body}"
            );
        }
        at = pos + 1;
    }
}

/// S275 (F-LOOK-2): every control is at least 32 px high. The details panel's
/// `Technical details` disclosure (`.technical summary`) renders 20 px high; only
/// `#settings summary` has a 32 px floor.
#[test]
fn regress_s275_technical_details_summary_is_a_32px_target() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let css = fs::read_to_string(root.join("ui/style.css")).unwrap();
    let sized = rules(&css).iter().any(|(sel, body)| {
        sel.split(',').any(|s| {
            matches!(
                s.trim(),
                "summary" | ".technical summary" | "details > summary"
            )
        }) && body.split(';').any(|d| {
            d.trim()
                .strip_prefix("min-height:")
                .and_then(|v| v.trim().strip_suffix("px"))
                .and_then(|v| v.parse::<f64>().ok())
                .is_some_and(|px| px >= 32.0)
        })
    });
    assert!(
        sized,
        "no 32 px floor for the details panel's `Technical details` summary"
    );
}

/// S275 (F-LOOK-2): a label that wraps or precedes a checkbox or radio is a 32 px flex row.
#[test]
fn ac3_checkbox_and_radio_labels_are_32px_rows() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let css = fs::read_to_string(root.join("ui/style.css")).unwrap();
    let (_, body) = rules(&css)
        .into_iter()
        .find(|(sel, _)| {
            sel.starts_with("label:not(:has(p)):is(")
                && sel.contains("[type=checkbox]")
                && sel.contains("[type=radio]")
                && sel.contains(":has(+")
        })
        .expect("a rule for labels holding or preceding a checkbox or radio, never one that holds a `p` (the consent pick view stacks block content)");
    let decls: Vec<String> = body
        .split(';')
        .map(|d| d.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    for want in ["display: flex", "align-items: center", "min-height: 32px"] {
        assert!(decls.iter().any(|d| d == want), "missing {want}: {body}");
    }
}

/// S275-fix1: `display: flex` on `.technical summary` drops the summary's list-item marker, so the
/// details panel's `Technical details` no longer shows the triangle that says it opens and whether
/// it is open (`#settings summary` keeps it). A summary that leaves `list-item` must draw its own
/// marker.
#[test]
fn regress_s275_technical_details_summary_keeps_its_disclosure_marker() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let css = fs::read_to_string(root.join("ui/style.css")).unwrap();
    let all = rules(&css);
    let names = |sel: &str, want: &str| sel.split(',').any(|s| s.trim() == want);
    let not_list_item = all.iter().any(|(sel, body)| {
        names(sel, ".technical summary")
            && body.split(';').any(|d| {
                d.trim()
                    .strip_prefix("display:")
                    .is_some_and(|v| v.trim() != "list-item")
            })
    });
    let own_marker = all.iter().any(|(sel, body)| {
        sel.split(',').any(|s| {
            let s = s.trim();
            s.starts_with(".technical summary::") || s.starts_with(".technical summary:")
        }) && body.contains("content:")
    });
    assert!(
        !not_list_item || own_marker,
        "`.technical summary` leaves list-item without drawing a marker: Technical details shows no open/closed triangle"
    );
}

/// The declared value of `prop` in the last rule whose selector list names `sel`.
fn declared(css: &str, sel: &str, prop: &str) -> Option<String> {
    let key = format!("{prop}:");
    rules(css)
        .iter()
        .rev()
        .filter(|(s, _)| s.split(',').any(|s| s.trim() == sel))
        .find_map(|(_, body)| {
            body.split(';').find_map(|d| {
                d.trim()
                    .strip_prefix(key.as_str())
                    .map(|v| v.trim().to_owned())
            })
        })
}

/// S275-fix3 AC1: the `#distribution` wrapper adds no horizontal padding or margin, so `#identity`
/// and `#site` line up with the other cards (each card carries its own 24 px margin).
#[test]
fn ac1_s275_settings_cards_share_one_left_edge() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let css = fs::read_to_string(root.join("ui/style.css")).unwrap();
    let all = rules(&css);
    for (sel, body) in &all {
        let hits_wrapper = sel.split(',').any(|s| {
            let s = s.trim();
            s == "#distribution" || s == "#settings > section"
        });
        if hits_wrapper {
            for d in body.split(';') {
                let d = d.trim();
                assert!(
                    !(d.starts_with("padding") || d.starts_with("margin")),
                    "`{sel}` pads or offsets the #distribution wrapper: {d}"
                );
            }
        }
    }
}

/// S275-fix3 AC2: every settings heading is the h2 size, `#identity h1` included.
#[test]
fn ac2_s275_identity_heading_is_the_h2_size() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let css = fs::read_to_string(root.join("ui/style.css")).unwrap();
    assert_eq!(declared(&css, "h2", "font-size").as_deref(), Some("22px"));
    assert_eq!(
        declared(&css, "#identity h1", "font-size").as_deref(),
        Some("22px")
    );
}

/// S275-fix3 AC3: the drop scrim reaches the viewport edge, the message sits on an opaque card,
/// and the dashed ring is drawn inside the scrim.
#[test]
fn ac3_s275_drop_message_on_a_solid_card_inside_a_full_scrim() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let css = fs::read_to_string(root.join("ui/style.css")).unwrap();
    assert_eq!(
        declared(&css, "#drop-target", "inset").as_deref(),
        Some("0")
    );
    assert_eq!(
        declared(&css, "#drop-target", "border"),
        None,
        "the ring is not the scrim's own border"
    );
    assert!(
        declared(&css, "#drop-target::before", "border").is_some_and(|b| b.contains("dashed")),
        "the dashed ring is drawn by #drop-target::before"
    );
    assert!(
        declared(&css, "#drop-target::before", "inset").is_some_and(|v| v == "10px"),
        "the ring sits 10px in"
    );
    assert_eq!(
        declared(&css, "#drop-target::after", "background").as_deref(),
        Some("var(--surface)"),
        "an opaque card behind the message"
    );
    assert_eq!(
        declared(&css, "#drop-target::after", "z-index").as_deref(),
        Some("-1"),
        "the card paints under the message, not over it"
    );
}
