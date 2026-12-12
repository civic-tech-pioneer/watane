//! One-shot keyless exact release fetch for makers (TECHNICAL 5.7.1).
use std::env;
use std::path::PathBuf;
use std::process::ExitCode;
use watane_dist::{Dist, DistError, EntryId, ExactFreshness, Link, Options, PackageId, ReleaseRef};

/// The options of the real helper; `opt_in` is whether `WATANE_FETCH_TEST_LOOPBACK` is set.
/// A shipped build always uses the defaults, which refuse a loopback or private base. The
/// cargo feature `test-loopback`, which no release build enables, adds the one opt-in, for a
/// test that serves a fixture release from `127.0.0.1`.
#[cfg(not(feature = "test-loopback"))]
fn options(_opt_in: bool) -> Options {
    Options::default()
}
#[cfg(feature = "test-loopback")]
fn options(opt_in: bool) -> Options {
    Options {
        listed_local: opt_in,
        ..Options::default()
    }
}

fn argument(args: &mut impl Iterator<Item = String>, name: &str) -> Result<String, String> {
    args.next().ok_or_else(|| format!("missing {name}"))
}

fn run() -> Result<(), (u8, String)> {
    let mut args = env::args().skip(1);
    let mut cache = None;
    let mut reference = None;
    let mut link = None;
    let mut entry = None;
    let mut package = None;
    let mut offline = false;
    let mut require_live = false;
    while let Some(flag) = args.next() {
        let value = match flag.as_str() {
            "--help" => {
                if args.next().is_some() {
                    return Err((2, "--help takes no arguments".into()));
                }
                println!(
                    "usage: watane-fetch --cache <directory> --reference <release> --link <channel-link> --entry <id> --package <id> [--offline|--require-live]"
                );
                return Ok(());
            }
            "--version"
                if cache.is_none()
                    && reference.is_none()
                    && link.is_none()
                    && entry.is_none()
                    && package.is_none()
                    && !offline
                    && !require_live =>
            {
                if args.next().is_some() {
                    return Err((2, "--version takes no arguments".into()));
                }
                println!("watane-fetch {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--offline" => {
                offline = true;
                continue;
            }
            "--require-live" => {
                require_live = true;
                continue;
            }
            "--cache" | "--reference" | "--link" | "--entry" | "--package" => {
                argument(&mut args, &flag).map_err(|e| (2, e))?
            }
            _ => return Err((2, format!("unknown argument: {flag}"))),
        };
        let slot = match flag.as_str() {
            "--cache" => &mut cache,
            "--reference" => &mut reference,
            "--link" => &mut link,
            "--entry" => &mut entry,
            _ => &mut package,
        };
        if slot.replace(value).is_some() {
            return Err((2, format!("duplicate {flag}")));
        }
    }
    let required =
        |value: Option<String>, name| value.ok_or_else(|| (2, format!("missing {name}")));
    let cache = PathBuf::from(required(cache, "--cache")?);
    let reference: ReleaseRef = required(reference, "--reference")?
        .parse()
        .map_err(|e| (2, format!("bad reference: {e}")))?;
    let link: Link = required(link, "--link")?
        .parse()
        .map_err(|e| (2, format!("bad link: {e}")))?;
    let entry: EntryId = required(entry, "--entry")?
        .parse()
        .map_err(|e| (2, format!("bad entry: {e}")))?;
    let package: PackageId = required(package, "--package")?
        .parse()
        .map_err(|e| (2, format!("bad package: {e}")))?;
    if offline && require_live {
        return Err((2, "--offline and --require-live conflict".into()));
    }
    let dist = Dist::open_keyless(
        &cache,
        options(env::var_os("WATANE_FETCH_TEST_LOOPBACK").is_some()),
    )
    .map_err(failure)?;
    let result = if require_live {
        dist.fetch_exact_live(&reference, &link, entry, &package)
    } else {
        dist.fetch_exact(&reference, &link, entry, &package, offline)
    }
    .map_err(failure)?;
    let freshness = match result.freshness {
        ExactFreshness::Current => "current",
        ExactFreshness::Cached => "cached",
        ExactFreshness::Offline => "offline",
    };
    let path = cache.join("dist/packages").join(package.to_string());
    let provider_hints: Vec<String> = result
        .provider_hints
        .iter()
        .map(ToString::to_string)
        .collect();
    let output = serde_json::json!({
        "reference": reference.to_string(), "entry": entry.to_string(),
        "package": package.to_string(), "path": path,
        "head": result.head, "freshness": freshness, "provider_hints": provider_hints,
    });
    println!("{output}");
    Ok(())
}
fn failure(error: DistError) -> (u8, String) {
    let code = if matches!(error, DistError::Locked { .. }) {
        4
    } else {
        3
    };
    (code, error.to_string())
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err((code, message)) => {
            eprintln!("watane-fetch: {message}");
            ExitCode::from(code)
        }
    }
}

#[cfg(all(test, not(feature = "test-loopback")))]
mod tests {
    use super::*;
    /// A build without the feature has no opt-in: asking for it changes nothing.
    #[test]
    fn a_build_without_the_feature_refuses_loopback_whatever_is_asked() {
        assert!(!options(true).listed_local);
    }
}
