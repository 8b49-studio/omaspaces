// The downstream has its own profile root and never falls back to a system browser.
mod agent;
mod client;
mod controller;
#[path = "../src/page.rs"]
mod page;
mod pipe;
pub mod task_tab;
static WINDOW_START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
mod checkpoints;
mod chooser;
mod extension_plan;
mod history;
mod inventory;
mod reinstall;
mod session;
mod transfer;
use std::{env, fs, io, os::unix::process::CommandExt, path::PathBuf, process::Command};

fn color<'a>(input: &'a str, name: &str) -> Option<&'a str> {
    input.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        if key.trim() != name {
            return None;
        }
        let value = value
            .trim()
            .trim_start_matches(['"', '\''])
            .strip_prefix('#')?
            .get(..6)?;
        value
            .bytes()
            .all(|c| c.is_ascii_hexdigit())
            .then_some(value)
    })
}

fn palette(input: &str) -> Option<String> {
    let get = |name| color(input, name);
    let bg = get("background")?;
    let fg = get("foreground")?;
    Some(
        [
            bg,
            fg,
            get("darker_background").unwrap_or(bg),
            get("lighter_background").unwrap_or(bg),
            get("accent").unwrap_or(fg),
        ]
        .concat(),
    )
}

fn start_page(source: &str) -> String {
    let colors = [
        ("background", "111c18"),
        ("lighter_background", "23372b"),
        ("foreground", "c1c497"),
        ("accent", "509475"),
        ("bright_cyan", "8cd3cb"),
        ("bright_foreground", "f7e8b2"),
    ]
    .map(|(key, default)| format!("#{}", color(source, key).unwrap_or(default)));
    let script = include_str!("../src/engine/start.js")
        .replace("PALETTE", &serde_json::json!(colors).to_string())
        .replace(
            "SEARCH_ENGINE",
            r#"["DuckDuckGo","https://duckduckgo.com/?q="]"#,
        );
    let html = include_str!("../src/engine/start.html");
    let icon = include_str!("omaspaces-chromium.svg").replace('#', "%23");
    format!(
        r#"<!doctype html><html lang="en"><meta charset="utf-8"><title>OmaSpaces</title>
<link rel="icon" href='data:image/svg+xml,{icon}'><body>{html}<script>{script}</script></body></html>"#
    )
}

fn selection_html(theme: &str, rows: serde_json::Value, plan: Option<serde_json::Value>) -> String {
    let colors = [
        ("background", "111c18"),
        ("foreground", "f7e8b2"),
        ("accent", "8cd3cb"),
        ("lighter_background", "23372b"),
        ("bright_foreground", "f7e8b2"),
        ("selection", "32473b"),
    ]
    .map(|(key, default)| format!("#{}", color(theme, key).unwrap_or(default)));
    let migration = if plan.is_some() {
        concat!(
            include_str!("extension-picker.mjs"),
            "\n",
            include_str!("migration.mjs")
        )
    } else {
        ""
    };
    let data = serde_json::json!({"colors":colors, "rows":rows, "plan":plan});
    include_str!("tab-selection.html")
        .replace("__COMPONENT__", include_str!("tab-picker.mjs"))
        .replace("__MIGRATION__", migration)
        .replace("__DATA__", &data.to_string().replace('<', r"\u003c"))
}

fn main() -> io::Result<()> {
    let home = PathBuf::from(env::var_os("HOME").ok_or(io::ErrorKind::NotFound)?);
    let state = env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/state"));
    let config = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));
    let name = env::var("OMASPACES_PROFILE").unwrap_or_else(|_| "personal".into());
    if name.is_empty()
        || name.len() > 32
        || !name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
    {
        return Err(io::Error::other("invalid profile name"));
    }
    let mut args = env::args().skip(1);
    let operation = args.next();
    if operation.as_deref() == Some("task") {
        return client::run(&name, args.collect());
    }
    let mut cmd = Command::new(env::current_exe()?.with_file_name("chrome"));
    cmd.env("CHROME_DESKTOP", "omaspaces-chromium.desktop")
        .arg("--ozone-platform=wayland")
        .arg("--class=omaspaces-chromium")
        .arg("--no-default-browser-check")
        .arg(format!(
            "--user-data-dir={}",
            config.join("omaspaces-chromium").join(&name).display()
        ));
    let source =
        fs::read_to_string(state.join("omarchy/current/theme/colors.toml")).unwrap_or_default();
    if let Some(colors) = palette(&source) {
        cmd.arg(format!("--omaspaces-palette={colors}"));
    }
    match operation.as_deref() {
        Some(op @ ("import-bookmarks" | "export-bookmarks")) => {
            let path = PathBuf::from(args.next().ok_or(io::ErrorKind::InvalidInput)?);
            if args.next().is_some() {
                return Err(io::Error::other("expected a single bookmark file"));
            }
            return transfer::run(&config.join("omaspaces-chromium").join(&name), op, &path);
        }
        Some("export-history") => {
            let profile = PathBuf::from(args.next().ok_or(io::ErrorKind::InvalidInput)?);
            let output = PathBuf::from(args.next().ok_or(io::ErrorKind::InvalidInput)?);
            if args.next().is_some() {
                return Err(io::Error::other("expected export-history DIR OUTPUT"));
            }
            return history::export(&profile, &output);
        }
        Some("start-page") => {
            if args.next().is_some() {
                return Err(io::Error::other("expected start-page"));
            }
            print!("{}", start_page(&source));
            return Ok(());
        }
        Some("start") => {
            let folder = state.join("omaspaces-chromium").join(&name);
            fs::create_dir_all(&folder)?;
            let page = folder.join("start.html");
            let html = start_page(&source);
            if fs::read_to_string(&page).as_deref().ok() != Some(&html) {
                fs::write(&page, html)?;
            }
            cmd.arg(page);
        }
        Some(mode @ ("agent" | "nodejs")) => {
            if args.next().is_some() {
                return Err(io::Error::other(
                    "expected agent or nodejs without arguments",
                ));
            }
            return controller::run(
                mode,
                &name,
                &config.join("omaspaces-chromium").join(&name),
                cmd,
            );
        }
        Some("tasks") => {
            if args.next().is_some() {
                return Err(io::Error::other("expected tasks"));
            }
            let (_, rows) = checkpoints::read(&config.join("omaspaces-chromium").join(&name))
                .map_err(io::Error::other)?;
            let mut tasks: Vec<_> = rows
                .into_iter()
                .map(|(label, row)| serde_json::json!({"label":label,"human":row["human"]}))
                .collect();
            let (_, spaces) = checkpoints::spaces(&config.join("omaspaces-chromium").join(&name))
                .map_err(io::Error::other)?;
            tasks.extend(spaces.into_iter().map(|space|{
                serde_json::json!({"label":space.name,"human":space.manual.is_some(),"pages":space.pages.keys().collect::<Vec<_>>()})
            }));
            println!("{}", serde_json::Value::Array(tasks));
            return Ok(());
        }
        Some("profiles") => {
            if args.next().is_some() {
                return Err(io::Error::other("expected profiles"));
            }
            println!("{}", inventory::profiles(&config)?);
            return Ok(());
        }
        Some("inspect-dev") => {
            let dir = env::current_dir()?.join(args.next().ok_or(io::ErrorKind::InvalidInput)?);
            let previous = args.next();
            if args.next().is_some() {
                return Err(io::Error::other("expected inspect-dev DIR [PREVIOUS_ID]"));
            }
            println!("{}", inventory::preview(&dir, previous.as_deref())?);
            return Ok(());
        }
        Some(mode @ ("inspect-extension-data" | "plan-migration")) => {
            let from = PathBuf::from(args.next().ok_or(io::ErrorKind::InvalidInput)?);
            let to = PathBuf::from(args.next().ok_or(io::ErrorKind::InvalidInput)?);
            let rest: Vec<_> = args.collect();
            let export = match rest.as_slice() {
                [] => None,
                [flag, file] if mode == "plan-migration" && flag == "--urls" => Some(file),
                _ => {
                    return Err(io::Error::other(
                        "expected SOURCE DEST or plan-migration SOURCE DEST --urls FILE",
                    ));
                }
            };
            if mode == "inspect-extension-data" {
                println!("{}", extension_plan::inspect(&from, &to)?);
                return Ok(());
            }
            let mut session = session::status(&from)?;
            let tabs = if let Some(file) = export {
                session = serde_json::json!({"status":"export"});
                session::Source::Urls(file.as_ref()).inspect()?
            } else if session["status"] == "supported" {
                session::Source::Profile(&from)
                    .inspect()
                    .unwrap_or_else(|_| {
                        session["status"] = "invalid".into();
                        Vec::new()
                    })
            } else {
                Vec::new()
            };
            let plan = serde_json::json!({
                "from":from.display().to_string(), "to":to.display().to_string(),
                "bookmarks":transfer::count(&from.join("Bookmarks")).ok(),
                "accountBookmarks":transfer::count(&from.join("AccountBookmarks")).ok(),
                "history":history::preview(&from).ok().and_then(|v| v["urls"].as_u64()),
                "extensions":inventory::reinstall_options(&from, &to)?, "session":session
            });
            print!("{}", selection_html(&source, tabs.into(), Some(plan)));
            return Ok(());
        }
        Some(
            mode @ ("session-status" | "inspect-tabs" | "pick-tabs" | "inspect-urls" | "pick-urls"),
        ) => {
            let path = PathBuf::from(args.next().ok_or(io::ErrorKind::InvalidInput)?);
            if args.next().is_some() {
                return Err(io::Error::other("expected a single source path"));
            }
            if mode == "session-status" {
                println!("{}", session::status(&path)?);
                return Ok(());
            }
            let input = if matches!(mode, "inspect-urls" | "pick-urls") {
                session::Source::Urls(&path)
            } else {
                session::Source::Profile(&path)
            };
            let rows = serde_json::Value::Array(input.inspect()?);
            if matches!(mode, "pick-tabs" | "pick-urls") {
                print!("{}", selection_html(&source, rows, None));
            } else {
                println!("{rows}");
            }
            return Ok(());
        }
        Some("inspect-profile") => {
            let path = PathBuf::from(args.next().ok_or(io::ErrorKind::InvalidInput)?);
            if args.next().is_some() {
                return Err(io::Error::other("expected one profile directory"));
            }
            println!("{}", inventory::inspect(&path)?);
            return Ok(());
        }
        Some(op @ ("restore-extensions" | "choose-extensions")) => {
            let interactive = op == "choose-extensions";
            let theme = source;
            if env::var("OMASPACES_PROFILE").is_err() {
                return Err(io::Error::other(
                    "set OMASPACES_PROFILE to the destination name",
                ));
            }
            let source = PathBuf::from(args.next().ok_or(io::ErrorKind::InvalidInput)?);
            let file = if interactive {
                None
            } else {
                Some(PathBuf::from(
                    args.next().ok_or(io::ErrorKind::InvalidInput)?,
                ))
            };
            let mode = args.next().unwrap_or_else(|| "--status".into());
            if interactive && !matches!(mode.as_str(), "--store" | "--prompt") {
                return Err(io::Error::other(
                    "expected choose-extensions SOURCE --store|--prompt",
                ));
            }
            if args.next().is_some()
                || !matches!(mode.as_str(), "--status" | "--store" | "--prompt")
            {
                return Err(io::Error::other(
                    "expected restore-extensions SOURCE FILE [--status|--store|--prompt]",
                ));
            }
            let destination = config
                .join("omaspaces-chromium")
                .join(&name)
                .join("Default");
            let rows = if let Some(file) = file {
                reinstall::inspect(&source, &destination, &file)?
            } else {
                let plan = serde_json::json!({
                    "from":source.display().to_string(), "to":name,
                    "session":{"status":"missing"}, "restore":&mode[2..],
                    "extensions":inventory::reinstall_options(&source,&destination)?
                });
                let html = selection_html(&theme, serde_json::json!([]), Some(plan));
                let ids = chooser::choose(&cmd, html)?;
                if ids.is_empty() {
                    return Ok(());
                }
                reinstall::check(
                    &source,
                    &destination,
                    &serde_json::json!({"version":1,"extensions":ids}),
                )?
            };
            let pending: Vec<_> = rows
                .as_array()
                .unwrap()
                .iter()
                .filter(|row| row["status"] == "pending")
                .filter_map(|row| row["id"].as_str())
                .collect();
            println!("{}", serde_json::json!({"profile":name, "extensions":rows}));
            if mode == "--status" || pending.is_empty() {
                return Ok(());
            }
            cmd.arg("--profile-directory=Default");
            if mode == "--store" {
                for id in pending
                    .iter()
                    .take(if interactive { pending.len() } else { 1 })
                {
                    cmd.arg(format!("https://chromewebstore.google.com/detail/{id}"));
                }
            } else {
                cmd.arg(format!(
                    "--omaspaces-install-extensions={}",
                    pending.join(",")
                ))
                .arg("chrome://extensions/");
            }
        }
        Some("store") => {
            let id = args.next().unwrap_or_default();
            if !inventory::store_id(&id) {
                return Err(io::Error::other("expected a store extension ID"));
            }
            cmd.arg(format!("https://chromewebstore.google.com/detail/{id}"));
        }
        Some("tabs") => {
            let layout = args.next().unwrap_or_default();
            if !matches!(layout.as_str(), "vertical" | "horizontal" | "compact") {
                return Err(io::Error::other(
                    "expected tabs vertical, tabs horizontal or tabs compact",
                ));
            }
            cmd.arg(format!("--omaspaces-tabs={layout}"));
        }
        Some("settings") => {
            cmd.arg("chrome://settings/people");
        }
        Some("extensions") => {
            cmd.arg("chrome://extensions/");
        }
        Some("dev") => {
            if name == "personal" {
                return Err(io::Error::other(
                    "choose a separate OMASPACES_PROFILE for development",
                ));
            }
            let dir = PathBuf::from(args.next().ok_or(io::ErrorKind::InvalidInput)?);
            let dir = env::current_dir()?.join(dir);
            if !dir.join("manifest.json").is_file() || dir.to_string_lossy().contains(',') {
                return Err(io::Error::other(
                    "expected an unpacked extension directory without a comma",
                ));
            }
            eprintln!(
                "For live updates, enable Developer mode in this test profile, reload the extension and refresh the affected tabs."
            );
            cmd.arg(format!("--load-extension={}", dir.display()))
                .arg("chrome://extensions/");
        }
        Some(url) if url.starts_with("https://") || url.starts_with("http://") => {
            cmd.arg(url);
        }
        None => {}
        _ => {
            return Err(io::Error::other(
                "expected start, start-page, profiles, tasks, task COMMAND, agent, nodejs, inspect-dev DIR [PREVIOUS_ID], inspect-profile DIR, session-status DIR, inspect-tabs DIR, pick-tabs DIR, inspect-urls FILE, pick-urls FILE, plan-migration SOURCE DEST [--urls FILE], inspect-extension-data SOURCE DEST, choose-extensions SOURCE --store|--prompt, restore-extensions SOURCE FILE [--status|--store|--prompt], store ID, settings, extensions, dev DIR, tabs LAYOUT, import-bookmarks FILE, export-bookmarks FILE, export-history DIR OUTPUT or a web URL",
            ));
        }
    }
    if args.next().is_some() {
        return Err(io::Error::other("too many arguments"));
    }
    Err(cmd.exec())
}

#[test]
fn palette_contract() {
    assert_eq!(
        palette("background = '#112233'\nforeground = \"#aabbcc\"\naccent = '#ff2288'").as_deref(),
        Some("112233aabbcc112233112233ff2288")
    );
    assert_eq!(
        palette("background = '#ZZZZZZ'\nforeground = '#aabbcc'"),
        None
    );
}
