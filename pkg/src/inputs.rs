//! `materialize_inputs` (TECHNICAL 4.8.1): a staging folder and the verified selected providers
//! become a complete mod folder, or a refusal before the first write.

use crate::add::{
    Files, below, directory, files, is_mod_package, listed_files, listing, write_slot,
};
use crate::folder::{invalid, io};
use crate::open::{self, Kind};
use crate::{Deps, Mod, ModError, PublisherKey, Rule, Slug};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

const HOST_SLOT: &str = "watane-host";

fn conflict(slot: &str) -> ModError {
    invalid(
        Rule::Provider,
        &format!("wit/deps/{slot}"),
        "provider dependency differs",
    )
}
// Two different byte sets for one slot are refused; equal ones are one.
fn claim(slots: &mut BTreeMap<String, Files>, slot: &str, files: Files) -> Result<(), ModError> {
    match slots.get(slot) {
        Some(held) if *held != files => Err(conflict(slot)),
        Some(_) => Ok(()),
        None => {
            slots.insert(slot.into(), files);
            Ok(())
        }
    }
}
// The first dependency cycle among the selected providers, as `a -> b -> a`.
fn cycle(edges: &BTreeMap<String, Vec<String>>) -> Option<String> {
    fn visit(
        node: &str,
        edges: &BTreeMap<String, Vec<String>>,
        path: &mut Vec<String>,
        done: &mut BTreeSet<String>,
    ) -> Option<String> {
        if let Some(at) = path.iter().position(|n| n == node) {
            let mut ring = path[at..].to_vec();
            ring.push(node.into());
            return Some(ring.join(" -> "));
        }
        if !done.insert(node.into()) {
            return None;
        }
        path.push(node.into());
        for next in edges.get(node).into_iter().flatten() {
            if let Some(found) = visit(next, edges, path, done) {
                return Some(found);
            }
        }
        path.pop();
        None
    }
    let mut done = BTreeSet::new();
    edges
        .keys()
        .find_map(|n| visit(n, edges, &mut Vec::new(), &mut done))
}

/// Write the WIT of every selected provider, the host WIT and `deps.json` into `stage` (4.8.1).
pub fn materialize_inputs(
    stage: &Path,
    direct: &[(&Mod, PublisherKey)],
    closure: &[&Mod],
    host_wit: &str,
) -> Result<(), ModError> {
    if closure.len() > 32 {
        return Err(invalid(Rule::Limit, "wit/deps", "at most 32 packages"));
    }
    let host = Files::from([("host.wit".to_string(), host_wit.as_bytes().to_vec())]);
    let mut selected: BTreeMap<String, Files> = BTreeMap::new();
    for m in closure {
        claim(&mut selected, m.slug().as_str(), files(m.dir(), "wit")?)?;
    }
    let mut deps = Deps::default();
    for (m, key) in direct {
        if !selected.contains_key(m.slug().as_str()) {
            return Err(invalid(
                Rule::Provider,
                "deps.json",
                format!("`{}` is missing from the selected providers", m.slug()),
            ));
        }
        deps.set(m.slug().clone(), Some(key.clone()));
    }
    let mut edges: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for m in closure {
        let named = m.deps().iter().map(|(s, _): (&Slug, _)| s.to_string());
        edges
            .entry(m.slug().to_string())
            .or_default()
            .extend(named.filter(|n| selected.contains_key(n)));
    }
    if let Some(ring) = cycle(&edges) {
        return Err(invalid(
            Rule::Provider,
            "deps.json",
            format!("dependency cycle among the selected providers: {ring}"),
        ));
    }
    let mut slots = selected.clone();
    claim(&mut slots, HOST_SLOT, host.clone())?;
    for m in closure {
        let root = m.dir();
        let Some(handle) = directory(root, "wit/deps")? else {
            continue;
        };
        for open::Entry { name, stat, .. } in
            open::entries(&handle).map_err(|e| listing(root, "wit/deps", e))?
        {
            let name = name.to_string_lossy().into_owned();
            let relative = format!("wit/deps/{name}");
            if stat.kind == Kind::Link {
                return Err(invalid(Rule::Path, &relative, "symbolic link"));
            }
            if stat.kind != Kind::Dir {
                continue;
            }
            let snapshot = listed_files(root, &relative)?;
            if name == HOST_SLOT {
                if snapshot != host {
                    return Err(conflict(&name));
                }
            } else if is_mod_package(&name, &snapshot) {
                match selected.get(&name) {
                    None => {
                        return Err(invalid(
                            Rule::Provider,
                            &relative,
                            format!("`{name}` is missing from the selected providers"),
                        ));
                    }
                    Some(chosen) if *chosen != snapshot => return Err(conflict(&name)),
                    Some(_) => {}
                }
            } else {
                claim(&mut slots, &name, snapshot)?;
            }
        }
    }
    directory(stage, "wit")?;
    directory(stage, "wit/deps")?;
    let mut missing = Vec::new();
    for (slot, wanted) in &slots {
        let relative = format!("wit/deps/{slot}");
        if directory(stage, &relative)?.is_none() {
            missing.push((slot, wanted));
        } else if files(stage, &relative)? != *wanted {
            return Err(conflict(slot));
        }
    }
    let top = open::dir(stage, "").map_err(|(_, e)| io(stage, e))?;
    let wit = below(stage, &top, "wit", true)?.expect("created");
    let handle = below(stage, &wit, "wit/deps", true)?.expect("created");
    for (slot, wanted) in missing {
        write_slot(stage, &handle, slot, wanted)?;
    }
    deps.write(stage)
}
