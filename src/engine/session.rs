use super::*;
use ui::Controls;

#[derive(Clone, Copy, PartialEq)]
enum Owner {
    Agent,
    Human,
    Detached,
}
struct Space {
    display: Option<String>,
    selected: Option<u64>,
    name: String,
    owner: Owner,
    durable: bool,
    revision: u64,
}
pub struct Tab {
    pub task: u64,
    pub label: String,
    pub title: String,
    pub url: String,
    pub view: Option<BrowserView>,
    observer: Option<Registration>,
    busy: bool,
    crashed: bool,
    navigating: bool,
}
impl Tab {
    pub fn browser(&self) -> Option<Browser> {
        self.view.as_ref()?.browser()
    }
}
pub struct Shell {
    waiting_count: std::cell::Cell<Option<usize>>,
    status_path: PathBuf,
    pub controls: Controls,
    pub tabs: BTreeMap<u64, Tab>,
    pub active: u64,
    spaces: BTreeMap<u64, Space>,
    next: u64,
    seq: i32,
}
fn label(msg: &Value) -> &str {
    msg["label"].as_str().unwrap_or("p1")
}
impl Shell {
    pub fn new(controls: Controls) -> Self {
        let mut s = Self {
            waiting_count: Default::default(),
            status_path: PathBuf::from(env::var_os("OMASPACES_SOCKET").unwrap())
                .with_extension("waiting"),
            controls,
            tabs: BTreeMap::new(),
            active: 0,
            spaces: BTreeMap::new(),
            next: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_micros() as u64,
            seq: 0,
        };
        if let Ok(bytes) = fs::read(root().join("tasks.json")) {
            let saved: Vec<Value> =
                serde_json::from_slice(&bytes).expect("Invalid saved task file");
            for entry in saved {
                let id = s.alloc();
                s.spaces.insert(
                    id,
                    Space {
                        name: entry["name"].as_str().unwrap().into(),
                        display: entry["displayName"].as_str().map(str::to_owned),
                        selected: None,
                        owner: Owner::Detached,
                        durable: true,
                        revision: 0,
                    },
                );
                for tab in entry["tabs"].as_array().unwrap() {
                    s.add(
                        id,
                        tab["label"].as_str().unwrap(),
                        tab["url"].as_str().unwrap(),
                        true,
                    );
                }
            }
        }
        let mut initial = env::var("OMASPACES_URL").unwrap();
        if env::var("OMASPACES_DEFAULT_START").as_deref() == Ok("1")
            && let Some(url) = s.controls.prefs.startup.clone()
        {
            initial = url;
        }
        s.open(&initial);
        s
    }
    fn alloc(&mut self) -> u64 {
        self.next += 1;
        self.next
    }
    pub fn save(&self) {
        let tasks: Vec<_> = self
            .spaces
            .iter()
            .filter(|(_, s)| s.durable)
            .map(|(id, s)| {
                let tabs: Vec<_> = self
                    .tabs
                    .values()
                    .filter(|t| t.task == *id)
                    .map(|t| json!({"label":t.label,"url":t.url}))
                    .collect();
                json!({"name":s.name,"displayName":s.display,"tabs":tabs})
            })
            .collect();
        let tmp = root().join("tasks.new");
        if let Err(e) = fs::write(&tmp, serde_json::to_vec(&tasks).unwrap())
            .and_then(|_| fs::rename(tmp, root().join("tasks.json")))
        {
            eprintln!("Cannot persist tasks: {e}")
        }
    }
    fn add(&mut self, task: u64, label: &str, url: &str, lazy: bool) -> u64 {
        let key = self.alloc();
        self.tabs.insert(
            key,
            Tab {
                task,
                label: label.into(),
                title: label.into(),
                url: url.into(),
                view: None,
                observer: None,
                busy: false,
                crashed: false,
                navigating: false,
            },
        );
        if !lazy {
            self.mount(key)
        }
        key
    }
    fn mount(&mut self, key: u64) {
        let t = self.tabs.get_mut(&key).unwrap();
        if t.view.is_some() {
            return;
        }
        let view = ui::browser(key, &t.url);
        view.set_size(Some(&self.controls.deck.size()));
        self.controls
            .deck
            .add_child_view_at(Some(&mut View::from(&view)), 0);
        view.set_size(Some(&self.controls.deck.size()));
        self.controls.deck.layout();
        view.set_visible(0);
        view.set_enabled((t.task == 0 || self.spaces[&t.task].owner == Owner::Human) as i32);
        self.controls.deck.layout();
        t.view = Some(view);
    }
    pub fn start_page(&self, key: u64) {
        if let Some(t) = self.tabs.get(&key)
            && t.task == 0
            && t.url == "about:blank"
            && let Some(f) = t.browser().and_then(|b| b.main_frame())
        {
            let html = json!(include_str!("start.html"));
            let js = format!(
                "(()=>{{if(location.href!=='about:blank'||document.body.hasChildNodes())return;document.title='New tab';document.body.innerHTML={html};{};window.omaRecolor=recolor}})()",
                include_str!("start.js")
                    .replace("PALETTE", &self.controls.palette.colors())
                    .replace(
                        "SEARCH_ENGINE",
                        &json!(preferences::ENGINES[self.controls.prefs.engine]).to_string()
                    )
            );
            f.execute_java_script(Some(&CefString::from(js.as_str())), None, 0);
        }
    }
    pub fn configure(&mut self, id: i32) {
        let t = &self.tabs[&self.active];
        let mut prefs = self.controls.prefs.clone();
        match id {
            12 => self.controls.settings_open = !self.controls.settings_open,
            13 => prefs.vertical = !prefs.vertical,
            14..=16 => prefs.engine = (id - 14) as usize,
            17 => prefs.startup = None,
            18 if t.task == 0 && preferences::web_url(&t.url) => {
                prefs.startup = Some(t.url.clone())
            }
            _ => return,
        }
        if id != 12 {
            if let Err(e) = prefs.save() {
                eprintln!("Cannot save preferences: {e}");
                return;
            }
            self.controls.prefs = prefs;
        }
        self.controls.apply_preferences();
        if matches!(id, 14..=16) {
            for t in self
                .tabs
                .values()
                .filter(|t| t.task == 0 && t.url == "about:blank")
            {
                if let Some(f) = t.browser().and_then(|b| b.main_frame()) {
                    let js = format!(
                        "if(location.href==='about:blank')window.omaSearch?.({})",
                        json!(preferences::ENGINES[self.controls.prefs.engine])
                    );
                    f.execute_java_script(Some(&CefString::from(js.as_str())), None, 0);
                }
            }
        }
        self.refresh();
    }
    pub fn retheme(&mut self, p: theme::Palette) {
        self.controls.style(p);
        for t in self
            .tabs
            .values()
            .filter(|t| t.task == 0 && t.url == "about:blank")
        {
            if let Some(f) = t.browser().and_then(|b| b.main_frame()) {
                let js = format!(
                    "if(location.href==='about:blank')window.omaRecolor?.({})",
                    p.colors()
                );
                f.execute_java_script(Some(&CefString::from(js.as_str())), None, 0);
            }
        }
        self.refresh()
    }
    pub fn open(&mut self, url: &str) {
        let key = self.add(0, "New tab", url, false);
        self.select(key)
    }
    pub fn select(&mut self, key: u64) {
        if !self.tabs.contains_key(&key) {
            return;
        }
        self.mount(key);
        if let Some(old) = self.tabs.get(&self.active).and_then(|t| t.view.as_ref()) {
            old.set_visible(0)
        }
        self.active = key;
        if let Some(space) = self.spaces.get_mut(&self.tabs[&key].task) {
            space.selected = Some(key)
        }
        let v = self.tabs[&key].view.as_ref().unwrap();
        v.set_visible(1);
        self.controls.deck.layout();
        let tab = &self.tabs[&key];
        self.controls
            .input
            .set_text(Some(&CefString::from(if tab.url == "about:blank" {
                ""
            } else {
                tab.url.as_str()
            })));
        self.refresh();
        if tab.task == 0 && tab.url == "about:blank" {
            self.controls.input.request_focus()
        } else if v.is_enabled() != 0 {
            v.request_focus()
        }
    }
    pub fn refresh(&self) {
        let count = self
            .spaces
            .values()
            .filter(|space| space.owner == Owner::Human)
            .count();
        if self.waiting_count.get() != Some(count)
            && fs::write(&self.status_path, count.to_string()).is_ok()
        {
            self.waiting_count.set(Some(count));
        }
        if let Some(t) = self.tabs.get(&self.active) {
            let owner = self.spaces.get(&t.task).map(|s| s.owner);
            self.controls.draw(
                &self.tabs,
                &|id| self.spaces.get(&id).and_then(|s| s.display.clone()),
                self.active,
                match owner {
                    None => "",
                    Some(Owner::Agent) => "Take control",
                    Some(Owner::Human) => "Return to agent",
                    Some(Owner::Detached) => "Restore",
                },
            );
        }
    }
    pub fn changed(&mut self, key: u64, url: Option<String>, title: Option<String>) {
        let Some(t) = self.tabs.get_mut(&key) else {
            return;
        };
        if title.as_ref().is_none_or(|v| v == &t.title) && url.as_ref().is_none_or(|v| v == &t.url)
        {
            return;
        }
        if let Some(title) = title {
            t.title = title;
        }
        if let Some(url) = url {
            if t.navigating && url == "about:blank" {
                return;
            }
            t.url = url;
            if self.spaces.get(&t.task).is_some_and(|s| s.durable) {
                self.save()
            }
        }
        self.refresh()
    }
    pub fn close(&mut self, key: u64) {
        let Some(t) = self.tabs.remove(&key) else {
            return;
        };
        // Removing the final BrowserView reference destroys this tab. Calling
        // close_browser here also asks CEF to close the enclosing window.
        let durable = self.spaces.get(&t.task).is_some_and(|s| s.durable);
        cancel_pending(key);
        if let Some(v) = t.view {
            self.controls
                .deck
                .remove_child_view(Some(&mut View::from(&v)));
        }
        if !self.tabs.values().any(|other| other.task == t.task) {
            self.spaces.remove(&t.task);
        }
        if durable {
            self.save()
        }
        if self.tabs.is_empty() {
            // Defer close because CEF calls can_close synchronously.
            post(|| {
                APP.with_borrow(|a| {
                    if let Some(s) = a
                        && s.tabs.is_empty()
                    {
                        s.controls.window.close()
                    }
                })
            });
        } else if self.active == key {
            self.select(*self.tabs.keys().next_back().unwrap())
        } else {
            self.refresh()
        }
    }
    fn change(&mut self, id: u64, owner: Owner) {
        let s = self.spaces.get_mut(&id).unwrap();
        s.owner = owner;
        s.revision += 1;
        for (&key, t) in self.tabs.iter_mut().filter(|(_, t)| t.task == id) {
            cancel_pending(key);
            if t.crashed
                && owner != Owner::Detached
                && let Some(b) = t.browser()
            {
                t.crashed = false;
                b.reload()
            }
            if let Some(v) = &t.view {
                v.set_enabled((owner == Owner::Human) as i32)
            }
        }
        self.refresh()
    }
    pub fn toggle(&mut self) {
        let id = self.tabs[&self.active].task;
        if let Some(s) = self.spaces.get(&id) {
            self.change(
                id,
                if s.owner == Owner::Human {
                    Owner::Agent
                } else {
                    Owner::Human
                },
            );
        }
    }
    pub fn lost(&mut self, key: u64) {
        if let Some(t) = self.tabs.get_mut(&key)
            && t.task != 0
        {
            t.crashed = true;
            let old = t.task;
            let new = self.alloc();
            let space = self.spaces.remove(&old).unwrap();
            self.spaces.insert(new, space);
            for tab in self.tabs.values_mut().filter(|t| t.task == old) {
                tab.task = new
            }
            self.change(new, Owner::Detached)
        }
    }
    fn find(&self, id: u64, name: &str) -> Option<u64> {
        self.tabs
            .iter()
            .find(|(_, t)| t.task == id && t.label == name)
            .map(|(k, _)| *k)
    }
    fn labels(&self, id: u64) -> Vec<&str> {
        self.tabs
            .values()
            .filter(|t| t.task == id)
            .map(|t| t.label.as_str())
            .collect()
    }
    fn owner(&self, id: u64) -> Result<Owner, String> {
        self.spaces
            .get(&id)
            .map(|s| s.owner)
            .ok_or("Task closed or unknown".into())
    }
    fn show_task(&mut self, id: u64, label: Option<&str>) -> Answer {
        let space = self.spaces.get(&id).ok_or("Task closed or unknown")?;
        let key = match label {
            Some(label) => self.find(id, label),
            None => space
                .selected
                .filter(|k| self.tabs.contains_key(k))
                .or_else(|| {
                    self.tabs
                        .iter()
                        .find(|(_, t)| t.task == id)
                        .map(|(&k, _)| k)
                }),
        }
        .ok_or("Unknown page")?;
        self.select(key);
        self.controls.window.activate();
        Ok(json!(id))
    }
    pub fn waiting(&mut self) -> Answer {
        let current = self.tabs.get(&self.active).map_or(0, |t| t.task);
        let mut ids = self
            .spaces
            .iter()
            .filter(|(_, s)| s.owner == Owner::Human)
            .map(|(&id, _)| id);
        let id = ids
            .clone()
            .find(|id| *id > current)
            .or_else(|| ids.next())
            .ok_or("No task waiting")?;
        self.show_task(id, None)
    }
    pub fn command(&mut self, msg: &Value) -> Answer {
        let id = msg["id"].as_u64().unwrap_or(0);
        match msg["op"].as_str().unwrap_or("") {
            "open" => {
                self.open(msg["arg"].as_str().unwrap_or("about:blank"));
                self.controls.window.activate();
            }
            "show" => return self.show_task(id, msg["label"].as_str()),
            "waiting" => return self.waiting(),
            "pid" => return Ok(json!(std::process::id())),
            "focus" => self.controls.window.activate(),
            "settings" => {
                if !self.controls.settings_open {
                    self.configure(12);
                }
                self.controls.window.activate();
            }
            "tabs" => {
                let vertical = msg["vertical"].as_bool().ok_or("Missing tab layout")?;
                if vertical != self.controls.prefs.vertical {
                    self.configure(13);
                }
                if vertical != self.controls.prefs.vertical {
                    return Err("Failed to save layout".into());
                }
            }
            "rename" => {
                let name = msg["name"]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or("Missing display name")?;
                let space = self.spaces.get_mut(&id).ok_or("Task closed or unknown")?;
                space.display = Some(name.to_owned());
                if space.durable {
                    self.save()
                }
                self.refresh();
            }
            "create" => {
                let id = self.alloc();
                let durable = msg["durable"] == true;
                let name = msg["name"]
                    .as_str()
                    .filter(|n| !n.trim().is_empty())
                    .map(str::to_owned)
                    .unwrap_or_else(|| {
                        (1..)
                            .map(|i| format!("Space {i}"))
                            .find(|name| self.spaces.values().all(|s| s.name != *name))
                            .unwrap()
                    });
                self.spaces.insert(
                    id,
                    Space {
                        name,
                        display: None,
                        selected: None,
                        owner: Owner::Agent,
                        durable,
                        revision: 0,
                    },
                );
                self.add(id, "p1", "about:blank", false);
                self.refresh();
                if durable {
                    self.save()
                }
                return Ok(json!(id));
            }
            "list" => {
                let spaces = self
                    .spaces
                    .iter()
                    .map(|(id, s)| {
                        json!({
                        "spaceId":id,"name":s.name,"displayName":s.display.as_ref().unwrap_or(&s.name),"durable":s.durable,"labels":self.labels(*id),
                        "agent":s.owner==Owner::Agent,"attached":s.owner!=Owner::Detached
                        })
                    })
                    .collect();
                return Ok(Value::Array(spaces));
            }
            "attach" => {
                if self.owner(id)? != Owner::Detached {
                    return Err("Task already attached".into());
                }
                self.change(id, Owner::Agent);
            }
            _ if self.owner(id)? == Owner::Detached => {
                return Err("Reattach this task first".into());
            }
            "control" => return Ok(json!(self.owner(id)? == Owner::Agent)),
            "pages" => return Ok(json!(self.labels(id))),
            _ if self.owner(id)? != Owner::Agent => return Err("Human has control".into()),
            "handoff" => {
                let key = self.find(id, label(msg)).ok_or("Unknown page")?;
                self.change(id, Owner::Human);
                self.select(key);
            }
            "finish" => {
                let keep = msg["keep"].as_array().ok_or("Missing keep")?;
                for l in keep {
                    self.find(id, l.as_str().ok_or("Invalid label")?)
                        .ok_or("Unknown page")?;
                }
                let remove: Vec<_> = self
                    .tabs
                    .iter()
                    .filter(|(_, t)| t.task == id && !keep.iter().any(|l| l == &t.label))
                    .map(|(k, _)| *k)
                    .collect();
                for k in remove {
                    self.close(k)
                }
            }
            _ => return Err("Unknown operation".into()),
        }
        Ok(json!(true))
    }
    pub fn begin(&mut self, msg: &Value) -> Answer {
        let id = msg["id"].as_u64().ok_or("Missing task")?;
        match self.owner(id)? {
            Owner::Agent => (),
            Owner::Human => return Err("Human has control".into()),
            Owner::Detached => return Err("Reattach this task first".into()),
        }
        let key = match self.find(id, label(msg)) {
            Some(k) => k,
            None if msg["op"] == "goto" => {
                let k = self.add(id, label(msg), "about:blank", false);
                self.refresh();
                k
            }
            None => return Err("Unknown page".into()),
        };
        self.mount(key);
        let t = self.tabs.get_mut(&key).unwrap();
        if t.busy {
            return Err("Page busy".into());
        }
        t.navigating = msg["op"] == "goto" && msg["arg"] != "about:blank";
        t.busy = true;
        Ok(json!([key, self.spaces[&id].revision]))
    }
    fn valid(&self, key: u64, rev: u64) -> bool {
        self.tabs
            .get(&key)
            .and_then(|t| self.spaces.get(&t.task))
            .is_some_and(|s| s.owner == Owner::Agent && s.revision == rev)
    }
    pub fn send(&mut self, key: u64, rev: u64, method: String, params: Value, tx: Reply) {
        if !self.valid(key, rev) {
            let _ = tx.send(Err("Control changed".into()));
            return;
        }
        let t = self.tabs.get_mut(&key).unwrap();
        let Some(host) = t.browser().and_then(|b| b.host()) else {
            let _ = tx.send(Err("No browser".into()));
            return;
        };
        if t.observer.is_none() {
            t.observer = host.add_dev_tools_message_observer(Some(&mut Observer::new()));
        }
        self.seq += 1;
        let id = self.seq;
        let msg = json!({"id":id,"method":method,"params":params}).to_string();
        PENDING.with_borrow_mut(|map| map.insert(id, (key, tx)));
        if host.send_dev_tools_message(Some(msg.as_bytes())) == 0 {
            PENDING.with_borrow_mut(|map| map.remove(&id));
        }
    }
    pub fn complete(&mut self, key: u64, rev: u64, output: Answer) -> Answer {
        cancel_pending(key);
        if let Some(t) = self.tabs.get_mut(&key) {
            t.navigating = false;
            t.busy = false
        }
        if !self.valid(key, rev) {
            return Err("Control changed".into());
        }
        output
    }
}
