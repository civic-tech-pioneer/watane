//! The files of a new mod, embedded in the binary, and `new` (TECHNICAL 4).

use crate::outcome::{Code, Problem};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use watane_pkg::Slug;
const FILES: &[(&str, &str)] = &[
    (".gitignore", include_str!("../template/.gitignore")),
    ("AGENTS.md", include_str!("../template/AGENTS.md")),
    ("CLAUDE.md", include_str!("../template/CLAUDE.md")),
    (
        "logic/Cargo.toml",
        include_str!("../template/logic/Cargo.toml.tmpl"),
    ),
    (
        "logic/src/lib.rs",
        include_str!("../template/logic/src/lib.rs"),
    ),
    ("mod.toml", include_str!("../template/mod.toml")),
    (
        "tests/counter.json",
        include_str!("../template/tests/counter.json"),
    ),
    ("ui/app.js", include_str!("../template/ui/app.js")),
    ("ui/drift.css", include_str!("../template/ui/drift.css")),
    (
        "ui/fonts/Geist-OFL.txt",
        include_str!("../template/ui/fonts/Geist-OFL.txt"),
    ),
    (
        "ui/fonts/SpaceMono-OFL.txt",
        include_str!("../template/ui/fonts/SpaceMono-OFL.txt"),
    ),
    ("ui/index.html", include_str!("../template/ui/index.html")),
    (
        "wit/deps/watane-host/host.wit",
        include_str!("../../host/wit/v0.2.0/host.wit"),
    ),
    ("wit/world.wit", include_str!("../template/wit/world.wit")),
];
/// The house style's fonts, copied byte for byte (TECHNICAL 4.2).
const FONTS: &[(&str, &[u8])] = &[
    (
        "ui/fonts/Geist.woff2",
        include_bytes!("../template/ui/fonts/Geist.woff2"),
    ),
    (
        "ui/fonts/SpaceMono-Bold.woff2",
        include_bytes!("../template/ui/fonts/SpaceMono-Bold.woff2"),
    ),
    (
        "ui/fonts/SpaceMono-Regular.woff2",
        include_bytes!("../template/ui/fonts/SpaceMono-Regular.woff2"),
    ),
];
pub fn render(text: &str, slug: &Slug) -> String {
    let title = slug.to_string().replace('-', " ");
    let title = format!("{}{}", title[..1].to_uppercase(), &title[1..]);
    text.replace("{{slug}}", slug.as_str())
        .replace("{{crate}}", &slug.to_string().replace('-', "_"))
        .replace("{{title}}", &title)
        .replace(
            "{{crates}}",
            &crate::allowlist::Allowlist::embedded().crate_lines(),
        )
}
#[derive(Serialize, Debug)]
pub struct NewReport {
    pub slug: String,
    pub dir: PathBuf,
    pub files: Vec<String>,
}

pub(crate) fn cannot_create(dir: &Path, error: std::io::Error) -> Problem {
    if error.kind() == std::io::ErrorKind::NotFound
        && let Some(parent) = dir.parent().filter(|p| !p.as_os_str().is_empty())
    {
        return Problem::new(
            Code::UsageArgs,
            format!(
                "cannot create {}: its parent {} does not exist",
                dir.display(),
                parent.display()
            ),
        )
        .at(dir.display().to_string(), None, None)
        .fix("Create the parent folder");
    }
    Problem::new(
        Code::Internal,
        format!("cannot create {}: {error}", dir.display()),
    )
    .at(dir.display().to_string(), None, None)
    .fix("Check the paths and permissions")
}

pub fn new_mod(dir: &Path, slug: &str) -> Result<NewReport, Problem> {
    let slug=Slug::from_str(slug).map_err(|e|Problem::new(Code::UsageSlug,format!("{slug:?} is not a valid slug: {e}")).fix("Use lowercase words of letters and digits joined by \"-\", each starting with a letter, at most 40 bytes, not a WIT keyword. Example: reading-list"))?;
    if let Err(e) = fs::create_dir(dir) {
        return Err(if e.kind() == std::io::ErrorKind::AlreadyExists {
            Problem::new(Code::UsageExists, format!("{} exists", dir.display()))
                .fix("Choose another slug, or pass --dir <new folder>")
        } else {
            cannot_create(dir, e)
        });
    }
    let write = || -> Result<(), std::io::Error> {
        for (name, text) in FILES {
            let path = dir.join(name);
            fs::create_dir_all(path.parent().expect("template paths have a parent"))?;
            fs::write(path, render(text, &slug))?;
        }
        for (name, bytes) in FONTS {
            fs::write(dir.join(name), bytes)?;
        }
        Ok(())
    };
    if let Err(e) = write() {
        let _ = fs::remove_dir_all(dir);
        return Err(Problem::internal(e));
    }
    Ok(NewReport {
        slug: slug.to_string(),
        dir: dir.canonicalize().map_err(Problem::internal)?,
        files: {
            let mut files: Vec<String> = FILES
                .iter()
                .map(|(name, _)| *name)
                .chain(FONTS.iter().map(|(name, _)| *name))
                .map(str::to_string)
                .collect();
            files.sort();
            files
        },
    })
}
/// Install dev-owned instructions alongside a release's data.
pub fn write_guides(dir: &Path, slug: &Slug) -> Result<(), Problem> {
    for (name, text) in &FILES[..3] {
        fs::write(dir.join(name), render(text, slug)).map_err(Problem::internal)?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn regress_s419_guide_explains_identity_sign_fake() {
        let guide = render(
            include_str!("../template/AGENTS.md"),
            &"signer".parse().unwrap(),
        );
        for marker in [
            "watane:host/identity-sign",
            "own-public-key",
            "`own-public-key` and `sign`",
            "no-identity",
            "fake-key",
        ] {
            assert!(guide.contains(marker), "generated guide missing {marker}");
        }
    }
    #[test]
    fn s155_new_names_the_missing_parent_and_destination() {
        let root = tempfile::tempdir().unwrap();
        let parent = root.path().join("missing parent");
        let dir = parent.join("new-mod");
        let problem = new_mod(&dir, "different-slug").unwrap_err();
        assert_eq!(problem.code, Code::UsageArgs);
        assert_eq!(
            problem.message,
            format!(
                "cannot create {}: its parent {} does not exist",
                dir.display(),
                parent.display()
            )
        );
        assert_eq!(problem.file.as_deref(), dir.to_str());
        assert_eq!(problem.fix.as_deref(), Some("Create the parent folder"));
    }

    #[test]
    fn ac1_ac2_s23_guide_explains_live_page_refresh() {
        let guide = include_str!("../template/AGENTS.md");
        let page = guide
            .split("## The page\n")
            .nth(1)
            .unwrap()
            .split("\n## ")
            .next()
            .unwrap();
        for marker in [
            "watane.on(handler)",
            "opens the event stream",
            "{type: 'changed'}",
            "stream opens",
            "after a call that changed data",
            "mod's own events",
            "watane.on((message) => { if (message.type === 'changed') read(); });",
        ] {
            assert!(page.contains(marker), "page guide missing {marker}");
        }
    }

    #[test]
    fn ac3_s23_page_guide_stays_short() {
        let guide = include_str!("../template/AGENTS.md");
        let page = guide
            .split("## The page\n")
            .nth(1)
            .unwrap()
            .split("\n## ")
            .next()
            .unwrap();
        // Before S23 this section has seven lines, excluding its heading and blanks.
        assert!(page.trim().lines().count() <= 7 + 8);
    }

    #[test]
    fn ac1_guide_recovers_allowlist_in_sandbox() {
        let guide = render(
            include_str!("../template/AGENTS.md"),
            &"reading-list".parse().unwrap(),
        );
        let order = guide
            .split("## Order of work\n")
            .nth(1)
            .unwrap()
            .split("\n## ")
            .next()
            .unwrap();
        for marker in [
            "env.allowlist",
            "fix` as given",
            "no variable to export",
            "without write access to the watane checkout",
            "sandbox",
        ] {
            assert!(order.contains(marker), "missing {marker}");
        }
    }

    #[test]
    fn ac2_guide_checks_page_calls_without_browser() {
        let guide = render(
            include_str!("../template/AGENTS.md"),
            &"reading-list".parse().unwrap(),
        );
        for marker in [
            "result.pages[i].url",
            "curl -s -X POST '<page url>call'",
            "-H 'Origin: <page url without the trailing />'",
            "-H 'Content-Type: application/json'",
            r#"-d '{"fn":"<iface>.<fn>","args":{...}}'"#,
            r#"{"value": ...}"#,
            r#"{"error": {...}}"#,
            "headless browser",
            "open `/events`",
            "page's look is for the person",
        ] {
            assert!(guide.contains(marker), "missing {marker}");
        }
    }

    /// S17 acceptance: Claude omitted `args` in the guide's curl call for a function
    /// without arguments (the page section says "omit args or pass null") and the
    /// preview answered `bad_request: missing field `args``. The curl section must
    /// show that `/call` needs `args`, null for none.
    #[test]
    fn regress_s17_guide_curl_call_needs_args() {
        let guide = render(
            include_str!("../template/AGENTS.md"),
            &"reading-list".parse().unwrap(),
        );
        let curl = guide
            .split("## Try the page without a browser\n")
            .nth(1)
            .unwrap()
            .split("\n## ")
            .next()
            .unwrap();
        assert!(curl.contains(r#""args":null"#), "curl section: {curl}");
    }

    #[test]
    fn ac3_ac5_guide_configures_preview_mcp_for_each_harness() {
        let guide = render(
            include_str!("../template/AGENTS.md"),
            &"reading-list".parse().unwrap(),
        );
        for marker in [
            "result.mcp.url",
            "result.mcp.token",
            "Authorization: Bearer <token>",
            "token changes",
            "serve --stop",
            "restart",
            "update the config",
            "claude mcp remove reading-list",
            "when a session starts",
            "claude mcp add --transport http reading-list <mcp url> --header \"Authorization: Bearer <token>\"",
            "claude -p",
            "--allowedTools \"mcp__reading-list\"",
            "interactive",
            "asks the person once",
            "$CODEX_HOME/config.toml",
            "~/.codex/config.toml",
            "[mcp_servers.reading_list]",
            "url = \"<mcp url>\"",
            "http_headers = { Authorization = \"Bearer <token>\" }",
            "default_tools_approval_mode = \"approve\"",
            "codex exec",
            "requires approval",
            "person adds",
            "own approval setting",
            "HTTP (streamable) MCP",
            "allows the server's tools",
            "curl -s -X POST",
        ] {
            assert!(guide.contains(marker), "missing {marker}");
        }
        assert!(!guide.contains("{{slug}}"));
    }

    #[test]
    fn ac4_guide_stays_short_with_distinct_sections_and_slug_placeholders() {
        let guide = include_str!("../template/AGENTS.md");
        // TECHNICAL 4.1: at most 150 lines.
        assert!(guide.lines().count() <= 150);
        assert!(guide.contains("commit `wit/deps/watane-host/host.wit`"));
        assert!(guide.contains("`check` and `serve` rewrite it to the host's copy"));
        // S427-fix7: the release-managed paragraph (10.3.1).
        for text in [
            "in a project without `watane.lock` commit",
            "committed `watane.lock`",
            "`watane-dev deps sync` (online once, then `--offline`)",
            "are git-ignored: do not commit or edit them",
        ] {
            assert!(guide.contains(text), "missing {text}");
        }
        let sections: Vec<_> = guide
            .lines()
            .filter(|line| line.starts_with("## "))
            .collect();
        let unique: std::collections::BTreeSet<_> = sections.iter().collect();
        assert_eq!(sections.len(), unique.len());
        assert!(guide.contains("claude mcp add --transport http {{slug}} "));
        assert!(guide.contains("--allowedTools \"mcp__{{slug}}\""));
        assert!(guide.contains("[mcp_servers.{{crate}}]"));
    }

    #[test]
    fn ac3_guide_documents_fakes_and_delivery() {
        let guide = include_str!("../template/AGENTS.md");
        assert!(!guide.contains("arrive with links"));
        assert!(guide.contains("mods:<slug>/<iface>"));
        assert!(guide.contains("no fake"));
        let examples: Vec<serde_json::Value> = guide
            .split("```json\n")
            .skip(1)
            .map(|block| serde_json::from_str(block.split("```").next().unwrap()).unwrap())
            .collect();
        assert!(
            examples
                .iter()
                .any(|v| v["fakes"]["mods:reading-list/books"]["all"]
                    == serde_json::json!(["Dune"])
                    && v["steps"][0]["deliver"] == "events.added"
                    && v["steps"][0]["args"] == serde_json::json!({"title": "Emma"}))
        );
    }

    #[test]
    fn regress_s446_f1_5_guide_names_available_async_fakes() {
        let guide = include_str!("../template/AGENTS.md");
        assert!(guide.contains("future payloads are `list<u8>`"));
        assert!(guide.contains("stream payloads are `u8` or `list<u8>`"));
        assert!(guide.contains("`wasi:http/client` fakes wait for the A4 host import"));
        assert!(!guide.contains("a missing `send` fake fails"));
    }

    #[test]
    fn render_all_placeholders() {
        let slug = "a-b-c".parse().unwrap();
        assert_eq!(
            render("{{slug}} {{crate}} {{title}}", &slug),
            "a-b-c a_b_c A b c"
        );
        for (_, text) in FILES {
            assert!(!render(text, &slug).contains("{{"));
        }
    }

    #[test]
    fn ac4_guide_teaches_a_manager_to_fake_and_check_manage() {
        let guide = include_str!("../template/AGENTS.md");
        for marker in [
            "imports `watane:host/manage`",
            "key `watane:host/manage`",
            r#""manages": [{"fn": "disable", "args": {"local": "weather"}}]"#,
            "reads are not listed",
            "grant that the participant approves",
            "requests return the ids `r1`, `r2`, ... in call order",
            r#"{"type":"catalog"}"#,
            "`watane:host/caller`",
        ] {
            assert!(guide.contains(marker), "missing {marker}");
        }
    }
}
