mod profiles;
mod window;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::env;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::{
    fs::{DirBuilderExt, MetadataExt},
    net::UnixStream,
    process::CommandExt,
};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Deserialize)]
struct Entry {
    id: String,
    name: String,
    profile: String,
    ownership: Owner,
    manual: bool,
    revision: String,
    pid: Option<u32>,
    #[serde(default, deserialize_with = "window::read_addresses")]
    addresses: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Owner {
    Agent,
    AgentDelegatedToUser,
    User,
}

#[derive(Serialize, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
enum State {
    Agent,
    Waiting,
    Human,
    Kept,
}

impl Entry {
    // The host's revision starts with the instance UUID. Ownership changes
    // update only the remaining fields, so a label survives a handback.
    fn instance(&self) -> &str {
        self.revision
            .split_once('/')
            .map_or(&self.id, |(uuid, _)| uuid)
    }

    fn state(&self) -> State {
        match self.ownership {
            Owner::Agent => State::Agent,
            Owner::User => State::Kept,
            Owner::AgentDelegatedToUser if self.manual => State::Human,
            Owner::AgentDelegatedToUser => State::Waiting,
        }
    }

    fn visible_in(&self, window: &window::Window) -> bool {
        self.pid
            .is_some_and(|pid| window.visible(pid, self.addresses.as_deref()))
    }

    fn active<'a>(entries: &'a [Self], window: &window::Window) -> Result<&'a Self> {
        let mut matches = entries.iter().filter(|e| e.visible_in(window));
        let entry = matches
            .next()
            .ok_or("Focus a Chrome window from OmaSpaces first")?;
        if matches.next().is_some() {
            return Err("The focused Space is ambiguous".into());
        }
        if entry.state() != State::Human {
            return Err("The focused Space is not under manual control".into());
        }
        Ok(entry)
    }
}

type Labels = BTreeMap<String, String>;

fn display_key(action: &str, pid: u32, id: Option<&str>) -> String {
    match id {
        Some(id) => format!("{action}:{pid}:{id}"),
        None => format!("{action}:{pid}"),
    }
}

fn space_name(
    raw: &str,
    entries: &[Entry],
    labels: &Labels,
    editing: Option<&str>,
) -> Result<String> {
    if raw.len() > 160 || raw.chars().any(char::is_control) {
        return Err("Invalid Space name".into());
    }
    let taken = |name: &str| {
        entries.iter().any(|e| {
            Some(e.id.as_str()) != editing
                && (e.name == name || labels.get(e.instance()).is_some_and(|s| s == name))
        })
    };
    let name = raw.trim();
    if name.is_empty() {
        if editing.is_some() {
            return Err("Invalid Space name".into());
        }
        for n in 1.. {
            let candidate = format!("Space {n}");
            if !taken(&candidate) {
                return Ok(candidate);
            }
        }
    }
    if taken(name) {
        return Err("Space name already in use".into());
    }
    Ok(name.into())
}

struct App {
    root: PathBuf,
    runtime: PathBuf,
    exe: PathBuf,
}

#[derive(PartialEq)]
enum StartPage {
    Blank,
    ChromeSettings,
}

fn default_runtime(exe: &Path, home: &Path) -> PathBuf {
    // Keep packaged executables paired with their host, even with an older user install.
    if exe.ends_with("usr/bin/omaspaces") {
        return exe.ancestors().nth(2).unwrap().join("lib/omaspaces");
    }
    home.join(".local/share/omaspaces")
}

#[test]
fn runtime_follows_the_installation() {
    let home = Path::new("/test-home");
    for prefix in ["/usr", "/staging/usr"] {
        let root = Path::new(prefix);
        assert_eq!(
            default_runtime(&root.join("bin/omaspaces"), home),
            root.join("lib/omaspaces")
        );
    }
    assert_eq!(
        default_runtime(&home.join(".local/bin/omaspaces"), home),
        home.join(".local/share/omaspaces")
    );
}

impl App {
    fn load() -> Result<Self> {
        let home = PathBuf::from(env::var_os("HOME").ok_or("Missing HOME")?);
        let root = env::var_os("OMASPACES_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                env::var_os("XDG_STATE_HOME")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| home.join(".local/state"))
                    .join("omaspaces")
            });
        let exe = env::current_exe()?;
        let runtime = env::var_os("OMASPACES_RUNTIME")
            .map(PathBuf::from)
            .unwrap_or_else(|| default_runtime(&exe, &home));
        if !root.is_absolute() || !runtime.is_absolute() {
            return Err("Use absolute OmaSpaces paths".into());
        }
        fs::DirBuilder::new()
            .mode(0o700)
            .recursive(true)
            .create(&root)?;
        let meta = root.symlink_metadata()?;
        if !meta.is_dir()
            || meta.mode() & 0o077 != 0
            || meta.uid() != fs::metadata("/proc/self")?.uid()
        {
            return Err("OmaSpaces needs a private directory owned by this user (0700)".into());
        }
        // Open for creation only once. Reading the list must not wake subscribers.
        match File::create_new(root.join("desktop.changed")) {
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
        Ok(Self { root, runtime, exe })
    }

    fn chrome(&self) -> Command {
        let mut cmd = Command::new("/usr/bin/node");
        cmd.arg(self.runtime.join("out/index.js"));
        for (k, _) in env::vars_os() {
            if k.as_encoded_bytes().starts_with(b"CAIRN_")
                || k.as_encoded_bytes().starts_with(b"EGO_")
            {
                cmd.env_remove(k);
            }
        }
        cmd.env_remove("CI")
            .env("OMASPACES_CTL", &self.exe)
            .env("OMASPACES_CHROME_GPU", self.graphics_mode())
            .env("CAIRN_SHELL", "chrome")
            .env("CAIRN_LINUX_HEADLESS", "0")
            .env("CAIRN_CHROME_BIN", "/usr/bin/google-chrome-stable")
            .env("CAIRN_CHROME_PROXY", "off")
            .env("CAIRN_PROFILE_ISOLATION", "1")
            .env("CAIRN_MAX_PROFILE_INSTANCES", "8")
            .env("CAIRN_RECOVERY", "0")
            .env("CAIRN_LINUX_STATE_DIR", &self.root)
            .env("CAIRN_PROFILE_DIR", self.root.join("profiles"))
            .env("CAIRN_BROWSER_STATE_DIR", self.root.join("pages"));
        cmd
    }

    fn connect(&self) -> Result<Option<UnixStream>> {
        match UnixStream::connect(self.root.join("host/host.sock")) {
            Ok(s) => {
                s.set_read_timeout(Some(Duration::from_secs(31)))?;
                s.set_write_timeout(Some(Duration::from_secs(3)))?;
                Ok(Some(s))
            }
            Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::ConnectionRefused) => {
                Ok(None)
            }
            Err(e) => Err(e.into()),
        }
    }

    fn startup_lock(&self) -> Result<File> {
        let lock = File::create(self.root.join("start.lock"))?;
        lock.lock()?;
        Ok(lock)
    }

    fn graphics_mode(&self) -> &'static str {
        if self.root.join("disable-gpu").is_file() {
            "off"
        } else {
            "auto"
        }
    }

    fn graphics(&self, mode: Option<&str>) -> Result<Value> {
        let _lock = self.startup_lock()?;
        let socket = self.connect()?;
        if let Some(mode) = mode {
            if socket.is_some() {
                return Err(
                    "Finish your Spaces and stop OmaSpaces before switching graphics".into(),
                );
            }
            let flag = self.root.join("disable-gpu");
            match mode {
                "off" => fs::write(flag, b"")?,
                "auto" if flag.is_file() => fs::remove_file(flag)?,
                "auto" => {}
                _ => return Err("Use omaspaces graphics [auto|off]".into()),
            }
        }
        let spaces = match socket {
            Some(socket) => call(socket, "desktopGraphics", None, json!([]))?,
            None => json!([]),
        };
        Ok(json!({"mode": self.graphics_mode(), "spaces": spaces}))
    }

    fn ensure(&self) -> Result<()> {
        window::preflight()?;
        let _lock = self.startup_lock()?;
        if self.connect()?.is_none() {
            let boot = self
                .chrome()
                .args(["nodejs", "-e", "await listTaskSpaces()"])
                .output()?;
            if !boot.status.success() {
                return Err(String::from_utf8_lossy(&boot.stderr).into_owned().into());
            }
        }
        Ok(())
    }

    fn entries(&self) -> Result<Vec<Entry>> {
        let Some(socket) = self.connect()? else {
            return Ok(vec![]);
        };
        let rows = call(socket, "desktopList", None, json!([]))?;
        let mut entries: Vec<Entry> = serde_json::from_value(rows)?;
        // PID-only ownership is valid only for a wholly legacy snapshot.
        if entries.iter().any(|s| s.addresses.is_some()) {
            for entry in &mut entries {
                entry.addresses.get_or_insert_default();
            }
        }
        Ok(entries)
    }

    fn summary(&self) -> Result<Value> {
        let (mut agent, mut waiting, mut human, mut kept) = (0, 0, 0, 0);
        for space in self.entries()? {
            match space.state() {
                State::Agent => agent += 1,
                State::Waiting => waiting += 1,
                State::Human => human += 1,
                State::Kept => kept += 1,
            }
        }
        Ok(json!({ "agent": agent, "waiting": waiting, "human": human, "kept": kept }))
    }

    fn labeled_entries(&self) -> Result<Vec<Entry>> {
        let mut entries = self.entries()?;
        let mut labels: Labels = self.read_map("labels")?;
        for entry in &mut entries {
            if let Some(label) = labels.remove(entry.instance()) {
                entry.name = label;
            }
        }
        Ok(entries)
    }

    fn list(&self) -> Result<Value> {
        let entries = self.labeled_entries()?;
        let windows = if entries.is_empty() {
            vec![]
        } else {
            window::clients()?
        };
        let spaces: Vec<_> = entries
            .iter()
            .map(|s| {
                let visible = windows.iter().any(|w| s.visible_in(w));
                json!({
                    "id": s.id, "name": s.name, "profile": s.profile,
                    "state": s.state(), "revision": s.revision, "visible": visible
                })
            })
            .collect();
        let profiles = profiles::list(&self.root.join("profiles"))?;
        let settings = self.read_map::<Value>("settings")?;
        let preferred = settings.get("defaultProfile").and_then(Value::as_str);
        let selected = profiles
            .iter()
            .find(|p| Some(p.id.as_str()) == preferred)
            .or_else(|| profiles.first())
            .map_or("", |p| p.id.as_str());
        Ok(json!({"profiles": profiles, "defaultProfile": selected, "spaces": spaces}))
    }

    fn set_default_profile(&self, id: &str) -> Result<()> {
        let _lock = self.display_lock()?;
        if !profiles::list(&self.root.join("profiles"))?
            .iter()
            .any(|p| p.id == id)
        {
            return Err("Unknown profile".into());
        }
        let mut settings = self.read_map::<Value>("settings")?;
        settings.insert("defaultProfile".into(), id.into());
        self.write_map("settings", &settings)
    }

    fn overview(&self) -> Result<Value> {
        let entries = self.labeled_entries()?;
        if entries.is_empty() {
            return Ok(json!([]));
        }
        let socket = self.connect()?.ok_or("Host disconnected")?;
        let tasks = call(socket, "listTaskSpaces", None, json!([]))?;
        let profiles = profiles::list(&self.root.join("profiles"))?;
        let pins = self.read_map::<u32>("pins")?;
        let mut spaces: Vec<Value> = entries
            .iter()
            .filter_map(|s| {
                let pid = s.pid?;
                let tabs = tasks["quotas"][&s.id]["tabs"].as_u64()?;
                let name = profiles
                    .iter()
                    .find(|p| p.id == s.profile)
                    .map(|p| &p.name)
                    .unwrap_or(&s.profile);
                let mut row = json!({
                    "id": s.id, "name": s.name, "profileName": name,
                    "pinned": pins.get(&s.id) == Some(&pid),
                    "state": s.state(), "revision": s.revision, "pid": pid, "tabs": tabs
                });
                if let Some(addresses) = &s.addresses {
                    row["addresses"] = json!(addresses);
                }
                Some(row)
            })
            .collect();
        spaces.sort_by_key(|s| s["pinned"] != true);
        Ok(json!(spaces))
    }

    fn read_map<T: serde::de::DeserializeOwned>(&self, key: &str) -> Result<BTreeMap<String, T>> {
        match fs::read(self.root.join(format!("{key}.json"))) {
            Ok(data) => Ok(serde_json::from_slice(&data)?),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(BTreeMap::new()),
            Err(e) => Err(e.into()),
        }
    }

    fn write_map(&self, key: &str, values: &impl Serialize) -> Result<()> {
        let tmp = self.root.join(format!("{key}.new"));
        fs::write(&tmp, serde_json::to_vec(values)?)?;
        fs::rename(tmp, self.root.join(format!("{key}.json")))?;
        fs::write(self.root.join("desktop.changed"), key)?;
        Ok(())
    }

    // The host calls back into this controller during a transfer.
    // Display preferences apply only to the Space holding the current lock.
    fn requested(&self, action: &str, target: &window::Target) -> Result<bool> {
        let file = self.root.join("display.lock");
        Ok(File::open(&file)
            .is_ok_and(|lock| matches!(lock.try_lock(), Err(fs::TryLockError::WouldBlock)))
            && fs::read_to_string(&file)? == display_key(action, target.pid, target.id()))
    }

    fn peers_to_park<'a>(
        &self,
        target: &window::Target,
        mut peers: Vec<window::Target<'a>>,
    ) -> Result<Vec<window::Target<'a>>> {
        if self.requested("openWindow", target)? {
            return Ok(vec![]);
        }
        let pins = self.read_map::<u32>("pins")?;
        peers.retain(|p| match p.id() {
            Some(id) => pins.get(id) != Some(&p.pid),
            None => !pins.values().any(|v| *v == p.pid),
        });
        Ok(peers)
    }

    fn display_lock(&self) -> Result<File> {
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.root.join("display.lock"))?;
        lock.lock()?;
        lock.set_len(0)?;
        Ok(lock)
    }

    fn rename(&self, id: &str, raw: &str) -> Result<()> {
        let _lock = self.display_lock()?;
        let entries = self.entries()?;
        let entry = entries
            .iter()
            .find(|e| e.id == id)
            .ok_or("Space is no longer available")?;
        let mut labels: Labels = self.read_map("labels")?;
        let name = space_name(raw, &entries, &labels, Some(id))?;
        labels.retain(|key, _| entries.iter().any(|e| e.instance() == key));
        if name == entry.name {
            labels.remove(entry.instance());
        } else {
            labels.insert(entry.instance().into(), name);
        }
        self.write_map("labels", &labels)
    }

    fn act(&self, action: &str, id: &str, revision: Option<&str>) -> Result<()> {
        let mut lock = self.display_lock()?;
        let entries = self.entries()?;
        let entry = entries
            .iter()
            .find(|e| e.id == id)
            .ok_or("Space is no longer available")?;
        if revision.is_some_and(|r| r != entry.revision) {
            return Err("Space changed, refresh and try again".into());
        }
        let mut pins = self.read_map::<u32>("pins")?;
        let before = pins.clone();
        pins.retain(|id, pid| entries.iter().any(|e| e.id == *id && e.pid == Some(*pid)));
        if action == "pin" {
            pins.insert(id.into(), entry.pid.ok_or("No Chrome instance")?);
        } else if action == "unpin" || action == "close" {
            pins.remove(id);
        }
        if before != pins {
            self.write_map("pins", &pins)?;
        }
        if matches!(action, "pin" | "unpin") {
            return Ok(());
        }
        let action = if matches!(action, "openWindow" | "take-visible" | "return-visible") {
            let pid = entry.pid.ok_or("No Chrome instance")?;
            let id = entry.addresses.as_ref().map(|_| entry.id.as_str());
            let host_action = match (action, entry.state()) {
                ("openWindow", State::Agent | State::Waiting) => "take",
                ("openWindow", _) => "show",
                ("return-visible", State::Human) if id.is_some() => "return",
                ("take-visible", State::Agent | State::Waiting) if id.is_some() => "take",
                _ => return Err("Control of this window has changed".into()),
            };
            // A take pauses the agent before the host calls back to show Chrome.
            if action == "take-visible" && !window::clients()?.iter().any(|w| entry.visible_in(w)) {
                return Err("Space is no longer on the desktop".into());
            }
            write!(lock, "{}", display_key(action, pid, id))?;
            host_action
        } else {
            action
        };
        let socket = self.connect()?.ok_or("Host disconnected")?;
        call(
            socket,
            "desktopControl",
            Some(id.parse()?),
            json!([action, entry.revision]),
        )?;
        if action == "close" {
            let mut labels: Labels = self.read_map("labels")?;
            if labels.remove(entry.instance()).is_some() {
                self.write_map("labels", &labels)?;
            }
        }
        Ok(())
    }

    fn new_space(&self, name: &str, profile: &str, page: StartPage) -> Result<()> {
        let settings = page == StartPage::ChromeSettings;
        if (settings || !profile.is_empty())
            && !profiles::list(&self.root.join("profiles"))?
                .iter()
                .any(|p| p.id == profile)
        {
            return Err("Unknown profile".into());
        }
        self.ensure()?;
        // Keep selection and creation together across concurrent panel/CLI opens.
        let lock = self.display_lock()?;
        let name = space_name(name, &self.entries()?, &self.read_map("labels")?, None)?;
        let create = self
            .chrome()
            .args([
                "nodejs",
                "-e",
                r#"
const profileId=process.env.OMA_PROFILE
const task=await taskSpace(process.env.OMA_NAME,{profileId:profileId||'Default'})
if(process.env.OMA_PAGE==="settings"){
  try {
    await task.page("p1").goto("chrome://settings/")
    await task.finish({keep:["p1"]})
  } catch(error) {
    await task.finish({keep:[]}).catch(()=>{})
    throw error
  }
}
console.log(task.spaceId)
"#,
            ])
            .env("OMA_PROFILE", profile)
            .env("OMA_NAME", name)
            .env("OMA_PAGE", if settings { "settings" } else { "blank" })
            .output()?;
        drop(lock);
        if !create.status.success() {
            return Err(String::from_utf8_lossy(&create.stderr).into_owned().into());
        }
        let id = std::str::from_utf8(&create.stdout)?.trim();
        self.act(if settings { "openWindow" } else { "take" }, id, None)?;
        println!("{id}");
        Ok(())
    }
}

fn call(mut socket: UnixStream, method: &str, id: Option<u64>, args: Value) -> Result<Value> {
    let request = json!({"id":1,"method":method,"spaceId":id,"args":args});
    writeln!(socket, "{request}")?;
    for line in BufReader::new(socket.take(4 * 1024 * 1024)).lines() {
        let mut response: Value = serde_json::from_str(&line?)?;
        if response["id"] != 1 {
            continue;
        }
        if let Some(message) = response["error"]["message"].as_str() {
            return Err(message.to_owned().into());
        }
        return Ok(response["result"].take());
    }
    Err("Incomplete reply from OmaSpaces".into())
}

fn run() -> Result<()> {
    let args: Vec<_> = env::args().skip(1).collect();
    let app = App::load()?;
    let profile_root = app.root.join("profiles");
    let cmd = args.first().map(String::as_str).unwrap_or("panel");
    match cmd {
        "panel" | "settings" => {
            let mode = match (cmd, args.get(1).map(String::as_str)) {
                ("settings", None) | ("panel", Some("--settings")) => Some("--settings"),
                ("panel", Some("--new")) => Some("--new"),
                ("panel", None) => None,
                _ => return Err("Unknown panel option".into()),
            };
            if args.len() > 2 {
                return Err("Too many panel arguments".into());
            }
            if window::focus_panel()? && mode.is_none() {
                return Ok(());
            }
            let mut panel = Command::new(app.exe.with_file_name("omaspaces-panel"));
            panel.args(mode);
            return Err(panel.exec().into());
        }
        "list" => println!("{}", app.list()?),
        "overview" => println!("{}", app.overview()?),
        "summary" => println!("{}", app.summary()?),
        "graphics" if args.len() <= 2 => {
            println!("{}", app.graphics(args.get(1).map(String::as_str))?)
        }
        "profile" if args.len() == 2 => {
            let _lock = app.display_lock()?;
            let profile = profiles::create(&profile_root, &args[1])?;
            fs::write(app.root.join("desktop.changed"), b"profile")?;
            println!("{}", serde_json::to_string(&profile)?);
        }
        "profile-default" if args.len() == 2 => app.set_default_profile(&args[1])?,
        "profile-rename" if args.len() == 3 => {
            let _lock = app.display_lock()?;
            let profile = profiles::rename(&profile_root, &args[1], &args[2])?;
            fs::write(app.root.join("desktop.changed"), b"profile")?;
            println!("{}", serde_json::to_string(&profile)?);
        }
        "chrome-settings" if args.len() == 2 => {
            app.new_space("", &args[1], StartPage::ChromeSettings)?;
        }
        "import-sources" | "import-profile" | "import-files" => {
            return Err(Command::new("/usr/bin/python3")
                .arg("-I")
                .arg(app.runtime.join("profile-import.py"))
                .arg(&app.root)
                .args(&args)
                .exec()
                .into());
        }
        "return-active" if args.len() == 1 => {
            let active = window::active_browser()?;
            let entries = app.entries()?;
            let entry = Entry::active(&entries, &active)?;
            app.act("return", &entry.id, Some(&entry.revision))?;
        }
        "new" if args.len() <= 3 => app.new_space(
            args.get(1).map_or("", String::as_str),
            args.get(2).map_or("", String::as_str),
            StartPage::Blank,
        )?,
        "rename" if args.len() == 3 => app.rename(&args[1], &args[2])?,
        "take-visible" | "return-visible" if args.len() == 3 => {
            app.act(cmd, &args[1], Some(&args[2]))?
        }
        "take" | "show" | "return" | "close" | "openWindow" | "pin" | "unpin"
            if (2..=3).contains(&args.len()) =>
        {
            app.act(cmd, &args[1], args.get(2).map(String::as_str))?
        }
        "window" if args.len() >= 3 => {
            let (target, peers) = window::targets(&args[2..])?;
            if (args[1] == "park" && app.requested("return-visible", &target)?)
                || (args[1] == "show" && app.requested("take-visible", &target)?)
            {
                return target.check_visible();
            }
            let peers = if args[1] == "show" {
                app.peers_to_park(&target, peers)?
            } else {
                peers
            };
            window::update(&args[1], &target, &peers)?;
        }
        "notify" => {
            let language = fs::read_to_string(
                PathBuf::from(env::var_os("HOME").ok_or("Missing HOME")?)
                    .join(".config/omarchy/language"),
            )
            .unwrap_or_default();
            let message = match language.trim().split('-').next() {
                Some("pl") => "Agent czeka na Twoją pomoc. Otwórz Spaces skrótem Super + Alt + B.",
                Some("da") => "En agent venter på dig. Åbn OmaSpaces med Super + Alt + B.",
                _ => "An agent needs your help. Open OmaSpaces with Super + Alt + B.",
            };
            let status = Command::new("/usr/bin/notify-send")
                .args([
                    "--app-name=OmaSpaces",
                    "--icon=omaspaces-panel",
                    "OmaSpaces",
                    message,
                ])
                .status()?;
            if !status.success() {
                return Err("Notification failed".into());
            }
        }
        "run" if args.len() > 1 => {
            if !app.runtime.join("bin/ego-browser").is_file() {
                return Err("Missing OmaSpaces skill adapter. Run install.sh first".into());
            }
            let mut paths = vec![app.runtime.join("bin")];
            paths.extend(env::split_paths(&env::var_os("PATH").unwrap_or_default()));
            return Err(Command::new(&args[1])
                .args(&args[2..])
                .env("PATH", env::join_paths(paths)?)
                .env("OMASPACES_SESSION", "1")
                .exec()
                .into());
        }
        "--version" | "-v" if env::var_os("OMASPACES_SESSION").is_none() => {
            println!("OmaSpaces {}", env!("CARGO_PKG_VERSION"))
        }
        "skill" | "nodejs" | "stop" | "status" | "--version" | "-v" => {
            if cmd == "nodejs" {
                app.ensure()?
            }
            if cmd == "skill" {
                println!("{}", include_str!("../usage.txt"))
            }
            return Err(app.chrome().args(&args).exec().into());
        }
        _ => {
            println!(
                "OmaSpaces · Google Chrome / Hyprland\nomaspaces [panel [--new|--settings]|settings|list|overview|summary|new [NAME [PROFILE_ID]]]\nomaspaces profile NAME|profile-default ID|profile-rename ID NAME|chrome-settings ID\nomaspaces import-sources|import-profile [ARGS...]\nomaspaces import-files NAME BOOKMARKS_HTML HISTORY_JSON (pass \"\" to skip a file)\nomaspaces rename ID NAME\nomaspaces take|show|return|close|openWindow|pin|unpin ID\nomaspaces take-visible|return-visible ID REVISION\nomaspaces return-active|skill|nodejs|status|stop\nomaspaces graphics [auto|off]\nomaspaces run COMMAND [ARGS...]"
            );
            if !matches!(cmd, "--help" | "help" | "-h") {
                return Err("Unknown command or invalid arguments".into());
            }
        }
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("omaspaces: {e}");
        std::process::exit(1)
    }
}

#[test]
fn default_profile_follows_id_and_falls_back_to_real_profiles() -> Result<()> {
    let app = App {
        root: env::temp_dir().join(format!("omaspaces-profiles-{}", std::process::id())),
        runtime: PathBuf::new(),
        exe: PathBuf::new(),
    };
    fs::DirBuilder::new().mode(0o700).create(&app.root)?;
    let dir = app.root.join("profiles");
    assert_eq!(app.list()?["defaultProfile"], "");
    assert!(app.set_default_profile("").is_err());
    profiles::create(&dir, "Work")?;
    profiles::create(&dir, "Home")?;
    assert_eq!(app.list()?["defaultProfile"], "home");
    app.write_map("settings", &json!({"other":true}))?;
    app.set_default_profile("work")?;
    profiles::rename(&dir, "work", "Zespół")?;
    assert_eq!(app.list()?["defaultProfile"], "work");
    assert_eq!(app.read_map::<Value>("settings")?["other"], true);
    for id in ["", "../work", "Work", "unknown"] {
        assert!(app.set_default_profile(id).is_err());
        assert!(app.new_space("", id, StartPage::ChromeSettings).is_err());
    }
    assert_eq!(app.list()?["defaultProfile"], "work");
    fs::remove_dir_all(dir.join("work"))?;
    assert_eq!(app.list()?["defaultProfile"], "home");
    assert!(!app.root.join("host").exists());
    fs::remove_dir_all(&app.root)?;
    Ok(())
}

#[test]
fn ownership() {
    let mut entry = Entry {
        id: "12".into(),
        name: "Example".into(),
        profile: "work".into(),
        ownership: Owner::AgentDelegatedToUser,
        manual: false,
        revision: String::new(),
        pid: None,
        addresses: None,
    };
    assert_eq!(entry.state(), State::Waiting);
    entry.manual = true;
    assert_eq!(entry.state(), State::Human);
    entry.ownership = Owner::User;
    assert_eq!(entry.state(), State::Kept);
}

#[test]
fn return_active_matches_one_manual_space_even_with_a_shared_pid() -> Result<()> {
    let active = serde_json::from_value(json!({
        "address":"0xbb", "class":"OmaSpacesChrome", "mapped":true,
        "pid":42, "workspace":{"name":"3"}
    }))?;
    let mut row = json!({
        "id":"1","name":"One","profile":"team","pid":42,
        "ownership":"agentDelegatedToUser","manual":true,"revision":"a/1"
    });
    let legacy: Entry = serde_json::from_value(row.clone())?;
    assert!(legacy.visible_in(&active));
    row["addresses"] = json!(null);
    assert!(serde_json::from_value::<Entry>(row.clone()).is_err());
    row["addresses"] = json!([]);
    let pending: Entry = serde_json::from_value(row.clone())?;
    assert!(!pending.visible_in(&active));
    row["addresses"] = json!(["0xaa"]);
    let first = serde_json::from_value(row.clone())?;
    row["id"] = json!("2");
    row["addresses"] = json!(["0xcc", "0xbb"]);
    let mut spaces = [first, serde_json::from_value(row)?];
    assert_eq!(Entry::active(&spaces, &active)?.id, "2");
    spaces[1].manual = false;
    assert!(Entry::active(&spaces, &active).is_err());
    spaces[0].addresses = Some(vec!["0xbb".into()]);
    assert!(Entry::active(&spaces, &active).is_err());
    Ok(())
}

#[test]
fn pin_and_open_window_are_specific_to_one_space() -> Result<()> {
    let app = App {
        root: env::temp_dir().join(format!("omaspaces-display-{}", std::process::id())),
        runtime: PathBuf::new(),
        exe: PathBuf::new(),
    };
    fs::DirBuilder::new().mode(0o700).create(&app.root)?;
    app.write_map("pins", &json!({"2":42}))?;
    let args = ["42:1:0xaa".into(), "42:2:0xbb".into(), "42:3:0xcc".into()];
    let mut lock = app.display_lock()?;
    write!(lock, "{}", display_key("openWindow", 42, Some("3")))?;
    let (a, peers) = window::targets(&args)?;
    let park = app.peers_to_park(&a, peers)?;
    assert_eq!(park.len(), 1);
    assert_eq!(park[0].id(), Some("3"));
    let args = [args[2].clone(), args[0].clone()];
    let (c, peers) = window::targets(&args)?;
    assert!(app.peers_to_park(&c, peers)?.is_empty());
    assert!(!app.requested("return-visible", &c)?);
    drop(lock);
    let mut lock = app.display_lock()?;
    write!(lock, "{}", display_key("return-visible", 42, Some("3")))?;
    assert!(app.requested("return-visible", &c)?);
    assert!(!app.requested("return-visible", &a)?);
    assert!(!app.requested("openWindow", &c)?);
    drop(lock);
    assert!(!app.requested("return-visible", &c)?);
    let args = ["21".into(), "42".into()];
    let (legacy, peers) = window::targets(&args)?;
    assert!(app.peers_to_park(&legacy, peers)?.is_empty());
    fs::remove_dir_all(&app.root)?;
    Ok(())
}

#[test]
fn automatic_names_reserve_task_names_and_desktop_labels() {
    let mut entry = Entry {
        id: "92".into(),
        name: "Space 1".into(),
        profile: "test".into(),
        ownership: Owner::Agent,
        manual: false,
        revision: "sample/1/agent/auto".into(),
        pid: Some(12),
        addresses: None,
    };
    let labels = Labels::from([("sample".into(), "Space 2".into())]);
    assert_eq!(space_name("", &[], &labels, None).unwrap(), "Space 1");
    entry.revision = "sample/2/agentDelegatedToUser/manual".into();
    let entries = [entry];
    assert_eq!(space_name("", &entries, &labels, None).unwrap(), "Space 3");
    assert_eq!(
        space_name("  Rachunki  ", &entries, &labels, None).unwrap(),
        "Rachunki"
    );
    for duplicate in ["Space 1", "Space 2"] {
        assert!(space_name(duplicate, &entries, &labels, Some("23")).is_err());
        assert_eq!(
            space_name(duplicate, &entries, &labels, Some("92")).unwrap(),
            duplicate
        );
    }
}

#[test]
fn invalid_renames_do_not_generate_replacements() {
    for invalid in ["", "  ", "text\nline", "\tName", &"x".repeat(161)] {
        assert!(space_name(invalid, &[], &Labels::new(), Some("23")).is_err());
    }
}
