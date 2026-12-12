//! Keyless controller preflight before an immutable reservation is written.
use serde::Deserialize;
use std::io::Read;
use std::path::Path;
use watane_dist::{
    Dist, Entry, EntryId, Grant, Link, Options, Package, PackageId, Release, ReleaseRef,
    WriterState, check_site_prefix, live_listings_for_signing,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pin {
    reference: String,
    link: String,
    entry: String,
    package: String,
}

fn inspect(
    package_path: &Path,
    state_path: &Path,
    history_path: &Path,
    pins_path: &Path,
) -> Result<serde_json::Value, String> {
    let state: WriterState =
        serde_json::from_slice(&std::fs::read(state_path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    state.validate().map_err(|e| e.to_string())?;
    let history_hex: Vec<String> =
        serde_json::from_slice(&std::fs::read(history_path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let history: Vec<Entry> = history_hex
        .iter()
        .map(|text| {
            let bytes = hex::decode(text)?;
            Entry::decode(&bytes).map_err(|e| e.to_string())
        })
        .collect::<Result<_, _>>()?;
    check_site_prefix(&state, &history).map_err(|e| e.to_string())?;
    let meta = std::fs::symlink_metadata(package_path).map_err(|e| e.to_string())?;
    if !meta.is_file()
        || meta.file_type().is_symlink()
        || meta.len() > watane_pkg::MAX_PACKAGE_BYTES
    {
        return Err("package is not a bounded regular file".into());
    }
    let mut bytes = Vec::new();
    std::fs::File::open(package_path)
        .map_err(|e| e.to_string())?
        .take(watane_pkg::MAX_PACKAGE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    let package = Package::from_bytes(bytes).map_err(|e| e.to_string())?;
    let temp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let mod_folder = package
        .unpack(&temp.path().join("mod"))
        .map_err(|e| e.to_string())?;
    let release = Release::new(&mod_folder, &package).map_err(|e| e.to_string())?;
    for entry in history.iter().filter(|e| e.kind() == "release") {
        let old = Release::decode(entry.body()).map_err(|e| e.to_string())?;
        if old.slug == release.slug && old.version == release.version {
            return Err("version already released".into());
        }
    }
    let pins: Vec<Pin> =
        serde_json::from_slice(&std::fs::read(pins_path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let wanted: std::collections::BTreeSet<_> = release
        .grants
        .iter()
        .filter_map(|grant| match grant {
            Grant::Call { provider, .. } | Grant::Subscribe { provider, .. } => provider
                .publisher
                .as_ref()
                .map(|key| (key.clone(), provider.slug.clone())),
            _ => None,
        })
        .collect();
    if wanted.len() != pins.len() {
        return Err("provider pin count differs".into());
    }
    let foreign = pins.iter().any(|pin| {
        pin.reference
            .parse::<ReleaseRef>()
            .is_ok_and(|r| r.publisher.to_string() != state.channel)
    });
    let own_listings = if foreign {
        live_listings_for_signing(&history).map_err(|e| e.to_string())?
    } else {
        vec![]
    };
    let home = tempfile::tempdir().map_err(|e| e.to_string())?;
    let dist = Dist::open_keyless(home.path(), Options::default()).map_err(|e| e.to_string())?;
    let mut seen = std::collections::BTreeSet::new();
    for pin in &pins {
        let reference: ReleaseRef = pin
            .reference
            .parse()
            .map_err(|_| "invalid provider reference")?;
        let link: Link = pin
            .link
            .parse()
            .map_err(|e| format!("invalid provider link: {e}"))?;
        let entry: EntryId = pin.entry.parse().map_err(|_| "invalid provider entry")?;
        let digest: PackageId = pin
            .package
            .parse()
            .map_err(|_| "invalid provider package")?;
        let identity = (reference.publisher.clone(), reference.slug.clone());
        if !wanted.contains(&identity)
            || !seen.insert(identity)
            || (reference.publisher.to_string() != state.channel && !own_listings.contains(&link))
        {
            return Err("provider has no matching live own listing".into());
        }
        dist.fetch_exact_live(&reference, &link, entry, &digest)
            .map_err(|e| e.to_string())?;
    }
    let reference = format!("{}/{}@{}", state.channel, release.slug, release.version);
    let key = state.channel.parse().map_err(|_| "invalid own channel")?;
    let link = Link::new(key, &state.site, Some(&release.slug)).map_err(|e| e.to_string())?;
    Ok(
        serde_json::json!({"package_digest": package.id().to_string(), "body_hex": hex::encode(&release.encode()), "reference": reference, "link":link.to_string(), "source": release.source}),
    )
}
mod hex {
    pub fn encode(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }
    pub fn decode(text: &str) -> Result<Vec<u8>, String> {
        if !text.len().is_multiple_of(2) {
            return Err("odd hex length".into());
        }
        text.as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| {
                let s = std::str::from_utf8(p).map_err(|e| e.to_string())?;
                let b = u8::from_str_radix(s, 16).map_err(|e| e.to_string())?;
                if format!("{b:02x}") != s {
                    return Err("non-canonical hex".into());
                }
                Ok(b)
            })
            .collect()
    }
}
fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    if args.len() == 3 && args[1] == "--package-id" {
        let report = std::fs::read(&args[2])
            .map_err(|e| e.to_string())
            .and_then(|bytes| {
                Package::from_bytes(bytes)
                    .map(|p| p.id().to_string())
                    .map_err(|e| e.to_string())
            });
        match report {
            Ok(id) => {
                println!("{id}");
                return;
            }
            Err(error) => {
                eprintln!("watane-release-inspect: {error}");
                std::process::exit(1);
            }
        }
    }
    if args.len() == 8 && args[1] == "--artifact-name" {
        let run_id = args[2].to_string_lossy();
        let attempt = args[3].to_string_lossy();
        let source = args[4].to_string_lossy();
        let commit = args[5].to_string_lossy();
        let mod_path = args[6].to_string_lossy();
        let report = std::fs::read(&args[7]).map_err(|e| e.to_string()).and_then(|bytes| Package::from_bytes(bytes).map_err(|e| e.to_string()))
            .map(|package| {
                let digest = package.id().to_string();
                let binding = format!("{source}\0{commit}\0{mod_path}\0{digest}");
                serde_json::json!({"package_digest":digest,"artifact_name":format!("watane-release-{run_id}-{attempt}-{}",blake3::hash(binding.as_bytes()).to_hex())})
            });
        match report {
            Ok(report) => {
                println!("{report}");
                return;
            }
            Err(error) => {
                eprintln!("watane-release-inspect: {error}");
                std::process::exit(1);
            }
        }
    }
    if args.len() == 3 && args[1] == "--entry" {
        let report = std::fs::read(&args[2]).map_err(|e| e.to_string())
            .and_then(|bytes| Entry::decode(&bytes).map(|entry| serde_json::json!({"id":entry.id().to_string(), "seq":entry.seq(), "kind":entry.kind(), "author":entry.author().to_string(), "prev":entry.prev().map(|id| id.to_string()), "time":entry.time(), "body_hex":hex::encode(entry.body())})).map_err(|e| e.to_string()));
        match report {
            Ok(report) => {
                println!("{report}");
                return;
            }
            Err(error) => {
                eprintln!("watane-release-inspect: {error}");
                std::process::exit(1);
            }
        }
    }
    if args.len() != 5 {
        eprintln!("usage: watane-release-inspect PACKAGE STATE.json HISTORY.json PROVIDERS.json");
        std::process::exit(2);
    }
    match inspect(
        Path::new(&args[1]),
        Path::new(&args[2]),
        Path::new(&args[3]),
        Path::new(&args[4]),
    ) {
        Ok(report) => println!("{report}"),
        Err(error) => {
            eprintln!("watane-release-inspect: {error}");
            std::process::exit(1);
        }
    }
}
