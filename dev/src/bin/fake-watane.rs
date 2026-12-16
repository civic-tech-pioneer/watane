//! Deliberately fake consent and installation for local maker-tool tests.
use serde_json::{Value, json};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use tiny_http::{Response, Server};
use watane_host::{InstalledMod, LocalName, Ready, RunInfo};
use watane_pkg::Mod;

const USAGE: &str = "Usage: fake-watane --preview <dir> | --home <dir>
  --preview <dir> [--fake-claude <program>]  Run a fake preview host in <dir>.
  --home <dir>     Run a fake home host with app consent in <dir>.
  -h, --help       Print this help.";

fn installed(folder: &Path, port: u16) -> Result<InstalledMod, Box<dyn std::error::Error>> {
    let m = Mod::read(folder)?;
    let local = LocalName::parse(m.slug().as_str())?;
    Ok(InstalledMod {
        identity: format!("local/{}", m.slug()),
        slug: m.slug().clone(),
        name: m.name().into(),
        summary: m.summary().into(),
        object_methods_without_gone: m.object_methods_without_gone().to_vec(),
        version: m.version().clone(),
        publisher: None,
        package: watane_pkg::pack(folder, false)?.id(),
        release: None,
        origin: m.origin().cloned(),
        enabled: true,
        has_logic: m.logic().is_some(),
        page: m
            .page()
            .map(|_| format!("http://{local}.localhost:{port}/")),
        local,
        grants: vec![],
        optional_grants: vec![],
        request_scopes: Default::default(),
        binds: vec![],
        consents: vec![],
        links: vec![],
        error: None,
        picked_folder: None,
        folder_binding: None,
    })
}
fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() == 1 && (args[0] == "--help" || args[0] == "-h") {
        println!("{USAGE}");
        return Ok(());
    }
    let fake_claude = args.len() == 4 && args[0] == "--preview" && args[2] == "--fake-claude";
    if (args.len() != 2 && !fake_claude) || (args[0] != "--preview" && args[0] != "--home") {
        eprintln!("{USAGE}");
        std::process::exit(2);
    }
    let mode = if args[0] == "--preview" {
        "preview"
    } else {
        "home"
    };
    let home = PathBuf::from(&args[1]);
    fs::create_dir_all(&home)?;
    let home = home.canonicalize()?;
    // What the host was started with, for a test of `serve`.
    fs::write(
        home.join("args.json"),
        serde_json::to_vec(&args.iter().map(|a| a.to_string_lossy()).collect::<Vec<_>>())?,
    )?;
    let server = Server::http("127.0.0.1:0")?;
    let port = server
        .server_addr()
        .to_ip()
        .ok_or("not a TCP server")?
        .port();
    fs::write(
        home.join("run.json"),
        serde_json::to_vec(&RunInfo {
            watane: 1,
            pid: std::process::id(),
            port,
            mode: mode.into(),
        })?,
    )?;
    let ready = Ready {
        watane: 1,
        mode: mode.into(),
        home: home.clone(),
        port,
        api: format!("http://localhost:{port}/api/"),
        mcp: None,
        mods: vec![],
        judge_origin: None,
        token: (mode == "preview").then(|| "wt_fake".into()),
    };
    println!("{}", serde_json::to_string(&ready)?);
    io::stdout().flush()?;
    let mut count = 0;
    let mut parked = Vec::new();
    for mut request in server.incoming_requests() {
        let path = request.url().to_owned();
        let config: Value = fs::read(home.join("fake.json"))
            .ok()
            .map(|bytes| serde_json::from_slice(&bytes))
            .transpose()?
            .unwrap_or(json!({}));
        let mut releases: Vec<Value> = if let Some(entries) = config.get("releases") {
            serde_json::from_value(entries.clone())?
        } else {
            fs::read(home.join("releases.json"))
                .ok()
                .map(|bytes| serde_json::from_slice(&bytes))
                .transpose()?
                .unwrap_or_default()
        };
        if let Some(link) = config.get("link") {
            for release in &mut releases {
                release["link"] = link.clone();
            }
        }
        // Every request, for a test that proves a command sent none.
        log(&home, request.method(), &path)?;
        if request.method() == &tiny_http::Method::Get && path == "/api/releases" {
            let mut answer = json!({"releases":releases});
            if let Some(key) = config.get("key") {
                answer["key"] = key.clone();
            }
            request.respond(Response::from_string(answer.to_string()))?;
            continue;
        }
        if request.method() == &tiny_http::Method::Get && path == "/api/status" {
            request.respond(Response::from_string(
                json!({"watane":1,"mode":mode,"home":home,"port":port,"app":mode=="home"})
                    .to_string(),
            ))?;
            continue;
        }
        if request.method() != &tiny_http::Method::Post
            || !matches!(
                path.as_str(),
                "/api/install" | "/api/publish" | "/api/publish-all" | "/api/search" | "/api/fetch"
            )
        {
            request.respond(Response::from_string("{}").with_status_code(404))?;
            continue;
        }
        let mut body = Vec::new();
        request.as_reader().read_to_end(&mut body)?;
        count += 1;
        fs::create_dir_all(home.join("requests"))?;
        fs::write(
            home.join("requests")
                .join(format!("{count}-{}", path.trim_start_matches("/api/"))),
            &body,
        )?;
        if path == "/api/fetch" {
            let asked: Value = serde_json::from_slice(&body)?;
            let key = asked["link"]
                .as_str()
                .or_else(|| asked["release"].as_str())
                .unwrap_or_default();
            if let Some(entry) = config["fetch"].get(key) {
                let file = entry["package"]
                    .as_str()
                    .unwrap_or("<missing package path>");
                let bytes = match fs::read(file) {
                    Ok(bytes) => bytes,
                    Err(e) => {
                        request.respond(Response::from_string(
                            json!({"error":{"code":"fetch_refused","message":format!("cannot read {file}: {e}")}}).to_string()
                        ).with_status_code(409))?;
                        continue;
                    }
                };
                let id = watane_pkg::PackageId::of(&bytes);
                request.respond(
                    Response::from_data(bytes)
                        .with_header(
                            tiny_http::Header::from_bytes(
                                "Content-Type",
                                "application/octet-stream",
                            )
                            .expect("header names and values are ASCII"),
                        )
                        .with_header(
                            tiny_http::Header::from_bytes(
                                "Watane-Release",
                                entry["release"].as_str().ok_or("missing release")?,
                            )
                            .expect("header names and values are ASCII"),
                        )
                        .with_header(
                            tiny_http::Header::from_bytes("Watane-Package", id.to_string())
                                .expect("header names and values are ASCII"),
                        ),
                )?;
            } else {
                request.respond(
                    Response::from_string(
                        json!({"error":{"code":"fetch_refused","message":"unknown release"}})
                            .to_string(),
                    )
                    .with_status_code(409),
                )?;
            }
            continue;
        }
        if config["answer"] == "never" && matches!(path.as_str(), "/api/install" | "/api/publish") {
            // Hold this request unanswered (open) until the process is killed;
            // later requests are still answered.
            parked.push(request);
            continue;
        }
        if matches!(path.as_str(), "/api/publish" | "/api/publish-all")
            && let Some(header) = request
                .headers()
                .iter()
                .find(|h| h.field.equiv("Watane-Provider-Links"))
        {
            fs::write(
                home.join("requests")
                    .join(format!("{count}-provider-links")),
                header.value.as_str(),
            )?;
        }
        if path == "/api/publish-all" {
            let answer = publish_all(&home, count, &body, &config, &mut releases)?;
            request.respond(Response::from_string(answer.to_string()))?;
            continue;
        }
        let (status, value) = if path == "/api/search" {
            (
                config["search_status"].as_u64().unwrap_or(200) as u16,
                config
                    .get("search")
                    .cloned()
                    .unwrap_or_else(|| json!({"indexes":0,"results":[]})),
            )
        } else if config["answer"] == "decline" {
            (
                403,
                json!({"error":{"code":"refused","message":"declined"}}),
            )
        } else if path == "/api/publish" {
            match publish_one(
                &home,
                &format!("publish-{count}"),
                body,
                &config,
                &mut releases,
            ) {
                Ok(answer) => (200, answer),
                Err(error) => (400, error),
            }
        } else {
            let result = (|| -> Result<Vec<InstalledMod>, Box<dyn std::error::Error>> {
                let value: Value = serde_json::from_slice(&body)?;
                let folders: Vec<PathBuf> = serde_json::from_value(value["folders"].clone())?;
                folders
                    .iter()
                    .map(|folder| installed(folder, port))
                    .collect()
            })();
            match result {
                Ok(mods) => (200, json!({"installed":mods})),
                Err(e) => (
                    400,
                    json!({"error":{"code":"invalid","message":e.to_string()}}),
                ),
            }
        };
        request.respond(Response::from_string(value.to_string()).with_status_code(status))?;
    }
    Ok(())
}

/// The fake's own release key: `key` of fake.json, else the one the single publish route uses.
fn own_key(config: &Value) -> String {
    config["key"]
        .as_str()
        .map_or_else(|| "y".repeat(52), str::to_owned)
}

/// Signs nothing: records the release and the site files, and answers as app 8.1 does.
fn publish_one(
    home: &Path,
    scratch: &str,
    body: Vec<u8>,
    config: &Value,
    releases: &mut Vec<Value>,
) -> Result<Value, Value> {
    let unpacked = home.join(scratch);
    let site_package = body.clone();
    let invalid = |e: String| json!({"error":{"code":"invalid_package","message":e}});
    let m = watane_pkg::Package::from_bytes(body)
        .and_then(|package| package.unpack(&unpacked))
        .map_err(|e| invalid(e.to_string()));
    let _ = fs::remove_dir_all(&unpacked);
    let m = m?;
    let seq = releases
        .iter()
        .filter_map(|r| r["seq"].as_u64())
        .max()
        .unwrap_or(0)
        + 1;
    let release = format!("{}/{}@{}", own_key(config), m.slug(), m.version());
    let link = config
        .get("link")
        .cloned()
        .unwrap_or_else(|| json!(format!("https://fake.invalid/#{}", m.slug())));
    releases.push(
        json!({"slug":m.slug(), "version":m.version(), "release":release, "seq":seq, "link":link}),
    );
    let package =
        watane_pkg::Package::from_bytes(site_package).map_err(|e| invalid(e.to_string()))?;
    let write = || -> std::io::Result<()> {
        fs::write(home.join("releases.json"), serde_json::to_vec(&releases)?)?;
        fs::create_dir_all(home.join("site/packages"))?;
        fs::write(
            home.join("site/packages").join(package.id().to_string()),
            package.as_bytes(),
        )?;
        fs::write(home.join("site/head"), format!("{release}\n"))
    };
    write().map_err(|e| invalid(e.to_string()))?;
    Ok(
        json!({"release":release, "seq":seq, "site":home.join("site"), "link":link, "providers":config.get("providers").cloned().unwrap_or_else(|| json!([]))}),
    )
}

/// App 8.1.2: the entries are recorded as `requests/<n>-publish-all-<index>`; `decline_at`
/// of fake.json is the index that the person refuses (the order stops there).
fn publish_all(
    home: &Path,
    count: usize,
    body: &[u8],
    config: &Value,
    releases: &mut Vec<Value>,
) -> Result<Value, Box<dyn std::error::Error + Send + Sync>> {
    let mut entries = Vec::new();
    let mut rest = body;
    while !rest.is_empty() {
        let (length, tail) = rest.split_at(8);
        let length = u64::from_be_bytes(length.try_into()?) as usize;
        let (entry, tail) = tail.split_at(length);
        entries.push(entry.to_vec());
        rest = tail;
    }
    let mut published = Vec::new();
    let mut stopped = Value::Null;
    for (index, entry) in entries.into_iter().enumerate() {
        fs::write(
            home.join("requests")
                .join(format!("{count}-publish-all-{index}")),
            &entry,
        )?;
        if config["decline_at"].as_u64() == Some(index as u64) {
            stopped = json!({"index":index,"error":{"code":"refused","message":"declined"}});
            break;
        }
        match publish_one(
            home,
            &format!("publish-{count}-{index}"),
            entry,
            config,
            releases,
        ) {
            Ok(answer) => published.push(answer),
            Err(error) => {
                stopped = json!({"index":index,"error":error["error"]});
                break;
            }
        }
    }
    Ok(json!({"published":published,"stopped":stopped}))
}

fn log(home: &Path, method: &tiny_http::Method, path: &str) -> io::Result<()> {
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(home.join("requests.log"))?;
    writeln!(file, "{method} {path}")
}
