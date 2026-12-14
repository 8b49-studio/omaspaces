// The downstream has its own profile root and never falls back to a system browser.
mod checkpoints;
mod history;
mod inventory;
mod transfer;
use std::{env, fs, io, os::unix::process::CommandExt, path::PathBuf, process::Command};

fn palette(input: &str) -> Option<String> {
    let get = |name| {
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
    };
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
    let mut cmd = Command::new(env::current_exe()?.with_file_name("chrome"));
    cmd.env("CHROME_DESKTOP", "omaspaces-chromium.desktop")
        .arg("--ozone-platform=wayland")
        .arg("--class=omaspaces-chromium")
        .arg("--no-default-browser-check")
        .arg(format!(
            "--user-data-dir={}",
            config.join("omaspaces-chromium").join(&name).display()
        ));
    if let Ok(source) = fs::read_to_string(state.join("omarchy/current/theme/colors.toml"))
        && let Some(colors) = palette(&source)
    {
        cmd.arg(format!("--omaspaces-palette={colors}"));
    }
    match args.next().as_deref() {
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
        Some("tasks") => {
            if args.next().is_some() {
                return Err(io::Error::other("expected tasks"));
            }
            let (_, rows) = checkpoints::read(&config.join("omaspaces-chromium").join(&name))
                .map_err(io::Error::other)?;
            let tasks: Vec<_> = rows
                .into_iter()
                .map(|(label, row)| serde_json::json!({"label":label,"human":row["human"]}))
                .collect();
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
        Some("inspect-profile") => {
            let path = PathBuf::from(args.next().ok_or(io::ErrorKind::InvalidInput)?);
            if args.next().is_some() {
                return Err(io::Error::other("expected one profile directory"));
            }
            println!("{}", inventory::inspect(&path)?);
            return Ok(());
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
                "expected profiles, tasks, inspect-dev DIR [PREVIOUS_ID], inspect-profile DIR, store ID, settings, extensions, dev DIR, tabs LAYOUT, import-bookmarks FILE, export-bookmarks FILE, export-history DIR OUTPUT or a web URL",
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
