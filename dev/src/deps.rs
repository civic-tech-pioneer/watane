//! The providers of a mod: `add <mod folder>`, `.watane-dev.json`, and local
//! and released providers in order (TECHNICAL 3, 9.2, 9.5).

use crate::outcome::{Code, Problem};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use watane_pkg::{Deps, Mod};

#[derive(Serialize, Debug)]
pub struct AddReport {
    pub slug: String,
    pub version: String,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wit_dir: Option<String>,
    pub imports: Vec<String>,
    pub subscriptions: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<&'static str>,
}

#[derive(Default, Deserialize, Serialize)]
pub(crate) struct Local {
    #[serde(default)]
    pub local_providers: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub release_providers: BTreeMap<String, crate::build_on::ReleaseProvider>,
    /// The files `deps sync` wrote into the project view: relative path -> SHA-256 hex (10.3.1).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub generated_view: BTreeMap<String, String>,
}
pub(crate) fn read_config(dir: &Path) -> Result<Local, Problem> {
    let file = dir.join(".watane-dev.json");
    match fs::read(&file) {
        Ok(bytes) => serde_json::from_slice::<Local>(&bytes)
            .map_err(|e| Problem::internal(e).at(file.to_string_lossy(), None, None)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Local::default()),
        Err(e) => Err(Problem::internal(e).at(file.to_string_lossy(), None, None)),
    }
}
pub fn read_local(dir: &Path) -> Result<BTreeMap<String, String>, Problem> {
    read_config(dir).map(|c| c.local_providers)
}
pub(crate) fn write_config(dir: &Path, config: &Local) -> Result<(), Problem> {
    let text = serde_json::to_string_pretty(config).map_err(Problem::internal)?;
    crate::pins::write_atomic(
        &dir.join(".watane-dev.json"),
        format!("{text}\n").as_bytes(),
    )
}
fn missing(slug: &str, user: &Path) -> Problem {
    Problem::new(
        Code::ModProviderMissing,
        format!("the local provider {slug} has no known folder"),
    )
    .fix(format!(
        "Run: watane-dev add <folder of {slug}> --dir {}",
        crate::cli::quote(user)
    ))
}
pub(crate) fn label(dir: &Path) -> String {
    Mod::read(dir)
        .map(|m| m.slug().to_string())
        .unwrap_or_else(|_| {
            dir.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        })
}
fn cycle(paths: &[PathBuf], dir: &Path) -> Problem {
    let names = paths
        .iter()
        .map(|p| label(p))
        .chain(std::iter::once(label(dir)))
        .collect::<Vec<_>>();
    Problem::new(
        Code::ModDependencyCycle,
        format!("{} is a cycle", names.join(" -> ")),
    )
}
/// The package id of `folder` when it is `<cache>/stages/<h16>.providers/<id>`, the only place
/// a managed preparation unpacks a verified pin into (TECHNICAL 10.3.1).
pub(crate) fn stage_provider(cache: &Path, folder: &Path) -> Option<String> {
    let rest = folder.strip_prefix(cache.join("stages")).ok()?;
    match rest.components().collect::<Vec<_>>().as_slice() {
        [Component::Normal(stage), Component::Normal(id)]
            if stage.to_string_lossy().ends_with(".providers") =>
        {
            Some(id.to_string_lossy().into_owned())
        }
        _ => None,
    }
}
fn visit(
    dir: &Path,
    stack: &mut Vec<PathBuf>,
    seen: &mut BTreeSet<PathBuf>,
    order: &mut Vec<PathBuf>,
    inherited: &BTreeMap<String, crate::build_on::ReleaseProvider>,
) -> Result<(), Problem> {
    if seen.contains(dir) {
        return Ok(());
    }
    stack.push(dir.to_path_buf());
    let deps = Deps::read(dir).map_err(|e| crate::check::mod_problems(e).remove(0))?;
    let config = read_config(dir)?;
    let mut records = inherited.clone();
    records.extend(config.release_providers);
    for (slug, publisher) in deps.iter() {
        let provider = if let Some(publisher) = publisher {
            let release = crate::build_on::provider_release(dir, slug, publisher)?;
            let missing = || {
                Problem::new(
                    Code::ModReleaseProviderMissing,
                    format!("the provider {release} is not in the cache of watane-dev"),
                )
                .fix(format!(
                    "Start the watane app, then run: watane-dev add --release {release}"
                ))
            };
            let record = records
                .get(slug.as_str())
                .filter(|r| r.release == release)
                .ok_or_else(missing)?;
            let cache = crate::env::Env::from_process()?.cache;
            let folder = match &record.folder {
                // Only a stage's own unpacked copy of this package (10.3.1), never any folder.
                Some(folder)
                    if stage_provider(&cache, folder) == Some(record.package.to_string()) =>
                {
                    folder.clone()
                }
                Some(_) => return Err(missing()),
                None => cache.join("providers").join(record.package.to_string()),
            };
            let m = Mod::read(&folder).map_err(|_| missing())?;
            if m.slug() != slug || *m.version() != release.version {
                return Err(missing());
            }
            folder
        } else {
            let path = config
                .local_providers
                .get(&slug.to_string())
                .ok_or_else(|| missing(slug.as_str(), dir))?;
            let provider = dir
                .join(path)
                .canonicalize()
                .map_err(|_| missing(slug.as_str(), dir))?;
            if !provider.join("mod.toml").is_file() {
                return Err(missing(slug.as_str(), dir));
            }
            provider
        };
        if let Some(start) = stack.iter().position(|p| p == &provider) {
            let folder = if dir.join("wit/deps").join(slug.as_str()).exists() {
                format!(" and wit/deps/{slug}/")
            } else {
                String::new()
            };
            return Err(cycle(&stack[start..], &provider).fix(format!(
                "Remove mods:{slug} from deps.json{folder} in {}",
                dir.display()
            )));
        }
        visit(&provider, stack, seen, order, &records)?;
    }
    stack.pop();
    seen.insert(dir.to_path_buf());
    order.push(dir.to_path_buf());
    Ok(())
}
pub fn local_order(dir: &Path) -> Result<Vec<PathBuf>, Problem> {
    let dir = dir.canonicalize().map_err(Problem::internal)?;
    let mut order = Vec::new();
    visit(
        &dir,
        &mut Vec::new(),
        &mut BTreeSet::new(),
        &mut order,
        &BTreeMap::new(),
    )?;
    Ok(order)
}
fn relative(dir: &Path, provider: &Path) -> String {
    let base = dir.components().collect::<Vec<_>>();
    let target = provider.components().collect::<Vec<_>>();
    let shared = base.iter().zip(&target).take_while(|(a, b)| a == b).count();
    let mut path = PathBuf::new();
    for _ in shared..base.len() {
        path.push("..");
    }
    for part in &target[shared..] {
        path.push(part);
    }
    path.to_string_lossy()
        .replace(std::path::MAIN_SEPARATOR, "/")
}
pub fn add_local(dir: &Path, provider: &Path) -> Result<AddReport, Vec<Problem>> {
    if !dir.join("mod.toml").is_file() {
        return Err(vec![Problem::new(Code::UsageNotAMod, format!("{} is not a mod folder: it has no mod.toml", dir.display()))
            .fix("Run the command in a mod folder, or pass --dir <folder>. Create a mod with: watane-dev new <slug>")]);
    }
    let dir = dir.canonicalize().map_err(|e| vec![Problem::internal(e)])?;
    let given = provider;
    let usage = |found: Option<&Path>| {
        let mut message = format!("{} is not a mod folder", given.display());
        if let Some(found) = found.filter(|found| *found != given) {
            message = format!("{message} ({} has no mod.toml)", found.display());
        }
        let e = Problem::new(Code::UsageProvider, message);
        vec![if given.is_relative() {
            e.fix("A relative provider folder is read from the current folder, not from --dir. Run add in the provider's folder or pass its absolute path")
        } else {
            e
        }]
    };
    let provider = provider.canonicalize().map_err(|_| usage(None))?;
    if provider == dir {
        return Err(vec![
            Problem::new(Code::ModSelfDependency, "a mod cannot depend on itself")
                .fix("Pass the folder of another mod to add"),
        ]);
    }
    if fs::symlink_metadata(provider.join("mod.toml"))
        .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
    {
        return Err(usage(Some(&provider)));
    }
    // Include the consumer on the active path before traversing the proposed edge.
    visit(
        &provider,
        &mut vec![dir.clone()],
        &mut BTreeSet::new(),
        &mut Vec::new(),
        &BTreeMap::new(),
    )
    .map_err(|e| {
        let e = if e.code == Code::ModDependencyCycle {
            e.fix(format!(
                "Do not add {}: it already depends on this mod",
                label(&provider)
            ))
        } else {
            e
        };
        vec![e]
    })?;
    let path = relative(&dir, &provider);
    let m = Mod::read(&provider).map_err(|e| {
        // pkg's files are relative to the provider: say whose folder that is.
        crate::check::mod_problems(e)
            .into_iter()
            .map(|p| match p.fix.as_deref() {
                Some(fix) => {
                    let fix = format!("{fix} (in the provider folder {path})");
                    p.fix(fix)
                }
                None => p,
            })
            .collect::<Vec<_>>()
    })?;
    let mut local = read_local(&dir).map_err(|e| vec![e])?;
    local.insert(m.slug().to_string(), path.clone());
    let mut config = read_config(&dir).map_err(|e| vec![e])?;
    config.local_providers = local;
    config.release_providers.remove(m.slug().as_str());
    let mut text = serde_json::to_string_pretty(&config).map_err(|e| vec![Problem::internal(e)])?;
    text.push('\n');
    let sidecar = watane_pkg::add_provider(&dir, &m, None).map_err(crate::check::mod_problems)?;
    fs::write(dir.join(".watane-dev.json"), text).map_err(|e| vec![Problem::internal(e)])?;
    let imports = if sidecar {
        Vec::new()
    } else {
        m.world()
            .exports
            .iter()
            .map(|i| format!("import {i};"))
            .collect()
    };
    let subscriptions = if sidecar {
        Vec::new()
    } else {
        m.world()
            .events
            .iter()
            .map(|i| format!("export {i};"))
            .collect()
    };
    Ok(AddReport {
        slug: m.slug().to_string(),
        version: m.version().to_string(),
        path,
        wit_dir: (!sidecar).then(|| format!("wit/deps/{}", m.slug())),
        imports,
        subscriptions,
        note: sidecar.then_some("This 0.1.0 provider can run beside the 0.2.0 mod in preview, but its interfaces cannot be imported into the mod"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ac1_self_dependency_fix() {
        let t = tempfile::tempdir().unwrap();
        let a = t.path().join("a");
        crate::template::new_mod(&a, "a").unwrap();
        let errors = add_local(&a, &a).err().unwrap();
        assert_eq!(errors[0].code, Code::ModSelfDependency);
        assert_eq!(
            errors[0].fix.as_deref(),
            Some("Pass the folder of another mod to add")
        );
    }

    #[test]
    fn ac1_unreadable_provider_names_its_problem() {
        let t = tempfile::tempdir().unwrap();
        let (a, b) = (t.path().join("a"), t.path().join("b"));
        crate::template::new_mod(&a, "a").unwrap();
        crate::template::new_mod(&b, "b").unwrap();
        let wit = fs::read_dir(b.join("wit"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| p.extension().is_some_and(|x| x == "wit"))
            .unwrap();
        fs::write(&wit, "this is { not wit").unwrap();
        let errors = add_local(&a, &b).err().unwrap();
        // Exit 1: the first error is of class Mod; the WIT problem names its file and line.
        assert_eq!(
            errors[0].code.class(),
            crate::outcome::Class::Mod,
            "{errors:?}"
        );
        assert!(
            errors[0]
                .file
                .as_deref()
                .is_some_and(|f| f.starts_with("wit/"))
                && errors[0].line.is_some(),
            "{errors:?}"
        );
        assert!(
            errors.iter().all(|e| e.code != Code::UsageProvider),
            "{errors:?}"
        );
        // The problem's fields, not its whole text: the WIT parser's message
        // quotes the file's absolute path, which macOS (/private/var) and
        // Windows (\\?\C:) spell otherwise than the temp dir.
        assert_eq!(
            errors
                .iter()
                .map(|e| (
                    e.code,
                    e.file.as_deref(),
                    e.line,
                    e.column,
                    e.fix.as_deref()
                ))
                .collect::<Vec<_>>(),
            vec![(
                Code::ModInvalid,
                Some("wit/world.wit"),
                Some(1),
                Some(1),
                Some(
                    "Correct wit/world.wit according to the reported rule (in the provider folder ../b)"
                ),
            )],
            "{errors:?}"
        );
        assert!(
            errors[0]
                .message
                .contains("expected `world`, `interface` or `use`, found an identifier"),
            "{errors:?}"
        );
    }

    #[test]
    fn regress_s23_add_missing_dir_is_not_a_mod() {
        // `add . --dir ../typo` from the provider folder: a missing --dir has no mod.toml,
        // as with check; it must not be an internal error without the path.
        let t = tempfile::tempdir().unwrap();
        let a = t.path().join("a");
        crate::template::new_mod(&a, "a").unwrap();
        let errors = add_local(&t.path().join("typo"), &a).err().unwrap();
        assert_eq!(errors[0].code, Code::UsageNotAMod);
        assert!(errors[0].message.contains("typo"), "{}", errors[0].message);
    }

    #[test]
    fn ac2_cycle_fixes_name_the_edge() {
        let t = tempfile::tempdir().unwrap();
        for slug in ["a", "b", "c"] {
            crate::template::new_mod(&t.path().join(slug), slug).unwrap();
        }
        let a = t.path().join("a");
        let b = t.path().join("b");
        let c = t.path().join("c");
        for (dir, slug, path) in [(&a, "b", "../b"), (&b, "c", "../c")] {
            fs::write(dir.join("deps.json"), format!(r#"{{"mods:{slug}":null}}"#)).unwrap();
            fs::write(
                dir.join(".watane-dev.json"),
                format!(r#"{{"local_providers":{{"{slug}":"{path}"}}}}"#),
            )
            .unwrap();
        }
        let errors = add_local(&c, &a).err().unwrap();
        assert_eq!(errors[0].code, Code::ModDependencyCycle);
        let add_fix = errors[0].fix.clone();
        fs::write(c.join("deps.json"), r#"{"mods:a":null}"#).unwrap();
        fs::write(
            c.join(".watane-dev.json"),
            r#"{"local_providers":{"a":"../a"}}"#,
        )
        .unwrap();
        let error = local_order(&a).unwrap_err();
        assert_eq!(error.code, Code::ModDependencyCycle);
        assert_eq!(
            error.fix.as_deref(),
            Some(
                format!(
                    "Remove mods:a from deps.json in {}",
                    c.canonicalize().unwrap().display()
                )
                .as_str()
            )
        );
        fs::create_dir_all(c.join("wit/deps/a")).unwrap();
        assert_eq!(
            local_order(&a).unwrap_err().fix.as_deref(),
            Some(
                format!(
                    "Remove mods:a from deps.json and wit/deps/a/ in {}",
                    c.canonicalize().unwrap().display()
                )
                .as_str()
            )
        );
        assert_eq!(
            add_fix.as_deref(),
            Some("Do not add a: it already depends on this mod")
        );
    }

    #[test]
    fn ac3_missing_provider_text_and_fix() {
        let error = missing("a", Path::new("/w/b"));
        assert_eq!(error.code, Code::ModProviderMissing);
        assert_eq!(error.message, "the local provider a has no known folder");
        assert_eq!(
            error.fix.as_deref(),
            Some("Run: watane-dev add <folder of a> --dir /w/b")
        );
        assert_eq!(error.file, None);
        assert_eq!(error.line, None);
    }
    #[test]
    fn ac3_local_order_and_missing_folders() {
        let t = tempfile::tempdir().unwrap();
        for slug in ["a", "b", "c"] {
            let dir = t.path().join(slug);
            crate::template::new_mod(&dir, slug).unwrap();
        }
        let a = t.path().join("a");
        let b = t.path().join("b");
        let c = t.path().join("c");
        add_local(&b, &a).unwrap();
        let world = fs::read_to_string(b.join("wit/world.wit")).unwrap();
        fs::write(
            b.join("wit/world.wit"),
            world.replace("world b {", "world b {\n    import mods:a/api@0.1.0;"),
        )
        .unwrap();
        add_local(&c, &b).unwrap();
        let world = fs::read_to_string(c.join("wit/world.wit")).unwrap();
        fs::write(
            c.join("wit/world.wit"),
            world.replace("world c {", "world c {\n    import mods:b/api@0.1.0;"),
        )
        .unwrap();
        assert_eq!(
            local_order(&c).unwrap(),
            vec![
                a.canonicalize().unwrap(),
                b.canonicalize().unwrap(),
                c.canonicalize().unwrap()
            ]
        );
        for missing_entry in [true, false] {
            if missing_entry {
                fs::remove_file(b.join(".watane-dev.json")).unwrap();
            } else {
                fs::write(
                    b.join(".watane-dev.json"),
                    r#"{"local_providers":{"a":"../gone"}}"#,
                )
                .unwrap();
            }
            let e = local_order(&c).unwrap_err();
            assert_eq!(e.code.as_str(), "mod.provider_missing");
            assert_eq!(e.message, "the local provider a has no known folder");
            assert_eq!(
                e.fix.as_deref(),
                Some(
                    format!(
                        "Run: watane-dev add <folder of a> --dir {}",
                        crate::cli::quote(&b.canonicalize().unwrap())
                    )
                    .as_str()
                )
            );
        }
    }
    #[test]
    fn a_release_folder_is_only_a_stage_copy_of_its_package() {
        let t = tempfile::tempdir().unwrap();
        let key = "yryonyebyryonyebyryonyebyryonyebyryonyebyryonyebyryo";
        let (a, b) = (t.path().join("a"), t.path().join("b"));
        crate::template::new_mod(&a, "a").unwrap();
        crate::template::new_mod(&b, "b").unwrap();
        add_local(&b, &a).unwrap();
        fs::write(b.join("deps.json"), format!(r#"{{"mods:a":"{key}"}}"#)).unwrap();
        let cache = t.path().join("cache");
        let id = watane_pkg::PackageId::of(b"a").to_string();
        let unpacked = cache.join("stages/0123456789abcdef.providers");
        fs::create_dir_all(&unpacked).unwrap();
        crate::template::new_mod(&unpacked.join(&id), "a").unwrap();
        let other = watane_pkg::PackageId::of(b"other").to_string();
        crate::template::new_mod(&unpacked.join(&other), "a").unwrap();
        let cache = cache.canonicalize().unwrap();
        let unpacked = cache.join("stages/0123456789abcdef.providers");
        let order = |folder: &Path| {
            let record = serde_json::json!({"release_providers": {"a": {
                "release": format!("{key}/a@0.1.0"), "package": id, "link": null, "folder": folder,
            }}});
            fs::write(b.join(".watane-dev.json"), record.to_string()).unwrap();
            crate::env::with_vars(&[("WATANE_DEV_CACHE", Some(cache.as_os_str()))], || {
                local_order(&b)
            })
        };
        assert_eq!(order(&unpacked.join(&id)).unwrap()[0], unpacked.join(&id));
        for folder in [
            a.canonicalize().unwrap(),
            unpacked.join(&other),
            unpacked.join(&id).join("../../../../a"),
            cache.join("stages/0123456789abcdef/").join(&id),
            cache.join("stages/0123456789abcdef.providers/x").join(&id),
        ] {
            let e = order(&folder).unwrap_err();
            assert_eq!(e.code, Code::ModReleaseProviderMissing, "{folder:?}");
        }
    }
}
