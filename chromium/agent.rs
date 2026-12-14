// In-process adapter for the existing agent.mjs protocol.
use crate::{
    checkpoints::{self, SavedSpace},
    page,
    task_tab::{TaskTab, Transport, current_url},
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

pub struct Agent {
    next: u64,
    landing: Option<String>,
    spaces: BTreeMap<u64, Space>,
    file: PathBuf,
    records: BTreeMap<u64, Value>,
}

struct Space {
    data: SavedSpace,
    tabs: BTreeMap<String, TaskTab>,
    durable: bool,
    attached: bool,
}

fn store(
    file: &Path,
    records: &mut BTreeMap<u64, Value>,
    id: u64,
    entry: Option<&SavedSpace>,
) -> Result<(), String> {
    let row = entry.map(|data| json!({"name":data.name,"pages":data.pages,"manual":data.manual}));
    if records.get(&id) == row.as_ref() {
        return Ok(());
    }
    // Serialize by reference. Existing groups can have hundreds of saved URLs.
    let mut next: BTreeMap<_, _> = records.iter().map(|(key, value)| (*key, value)).collect();
    if let Some(value) = &row {
        next.insert(id, value);
    } else {
        next.remove(&id);
    }
    let tmp = file.with_extension("tmp");
    fs::write(
        &tmp,
        serde_json::to_vec(&next.into_values().collect::<Vec<_>>()).map_err(|e| e.to_string())?,
    )
    .and_then(|_| fs::rename(&tmp, file))
    .map_err(|e| e.to_string())?;
    if let Some(value) = row {
        records.insert(id, value);
    } else {
        records.remove(&id);
    }
    Ok(())
}

impl Space {
    // Listing and attaching are metadata operations. Only a page request loads a URL.
    fn load(&mut self, send: &mut Transport, label: &str) -> Result<(), String> {
        if self.tabs.contains_key(label) {
            return Ok(());
        }
        let url = self.data.pages.get(label).ok_or("Unknown page")?;
        let tab = TaskTab::create(send)?;
        if url != "about:blank"
            && let Err(e) = page::navigate_direct(&mut |m, p| tab.agent(send, m, p), url)
        {
            let _ = tab.close(send);
            return Err(e);
        }
        self.tabs.insert(label.into(), tab);
        Ok(())
    }
}

impl Agent {
    pub fn open(profile: &Path) -> Result<Self, String> {
        let (file, rows) = checkpoints::spaces(profile)?;
        let mut agent = Self {
            next: 0,
            landing: None,
            spaces: BTreeMap::new(),
            file,
            records: BTreeMap::new(),
        };
        for data in rows {
            agent.next += 1;
            agent.records.insert(
                agent.next,
                json!({"name":data.name,"pages":data.pages,"manual":data.manual}),
            );
            agent.spaces.insert(
                agent.next,
                Space {
                    data,
                    tabs: BTreeMap::new(),
                    durable: true,
                    attached: false,
                },
            );
        }
        Ok(agent)
    }

    pub fn set_landing(&mut self, target: String) {
        self.landing = Some(target);
    }

    pub fn show_pending(&mut self, send: &mut Transport, id: u64) -> Result<(), String> {
        let space = self.spaces.get_mut(&id).ok_or("Unknown task")?;
        let label = space.data.manual.clone().ok_or("No pending handoff")?;
        space.load(send, &label)?;
        space.tabs.get_mut(&label).unwrap().hand_off(send)
    }

    pub fn give_back(&mut self, send: &mut Transport, id: u64) -> Result<(), String> {
        let space = self.spaces.get_mut(&id).ok_or("Unknown task")?;
        let label = space.data.manual.clone().ok_or("No pending handoff")?;
        let tab = space
            .tabs
            .get_mut(&label)
            .ok_or("Open the pending task first")?;
        if let Some(target) = &self.landing
            && send("Target.activateTarget", json!({"targetId":target}), "").is_err()
        {
            let fresh = send("Target.createTarget", json!({"url":"about:blank"}), "")?;
            self.landing = Some(
                fresh["targetId"]
                    .as_str()
                    .ok_or("Missing landing tab")?
                    .into(),
            );
        }
        tab.return_after(send, |send, session| {
            if space.durable {
                let url = current_url(send, session)?;
                space.data.pages.insert(label.clone(), url);
                space.data.manual = None;
                if let Err(e) = store(&self.file, &mut self.records, id, Some(&space.data)) {
                    space.data.manual = Some(label);
                    return Err(e);
                }
            }
            space.data.manual = None;
            Ok(())
        })
    }

    pub fn request<R: std::io::BufRead, W: std::io::Write>(
        &mut self,
        pipe: &mut crate::pipe::Pipe<R, W>,
        msg: &Value,
    ) -> Result<Value, String> {
        let send: &mut Transport = &mut |m, p, s| pipe.send(m, p, s);
        let op = msg["op"].as_str().ok_or("Missing operation")?;
        if matches!(op, "create" | "importTabs") {
            let name = msg["name"]
                .as_str()
                .filter(|n| !n.trim().is_empty())
                .ok_or("Missing task name")?;
            let pages = if op == "importTabs" {
                let urls = msg["urls"]
                    .as_array()
                    .filter(|v| !v.is_empty())
                    .ok_or("Missing tab URLs")?;
                let mut pages = BTreeMap::new();
                for (i, url) in urls.iter().enumerate() {
                    let url = url
                        .as_str()
                        .filter(|u| checkpoints::web(u))
                        .ok_or("Invalid tab URL")?;
                    pages.insert(format!("p{}", i + 1), url.to_owned());
                }
                let mut existing = self
                    .spaces
                    .iter()
                    .filter(|(_, space)| space.data.name == name);
                if let Some((id, space)) = existing.next() {
                    if existing.next().is_none() && space.durable && space.data.pages == pages {
                        return Ok(json!(id));
                    }
                    return Err("Task name already in use".into());
                }
                pages
            } else {
                BTreeMap::from([("p1".into(), "about:blank".into())])
            };
            self.next += 1;
            let durable = op == "importTabs" || msg["durable"] == true;
            let data = SavedSpace {
                name: name.into(),
                pages,
                manual: None,
            };
            if durable {
                store(&self.file, &mut self.records, self.next, Some(&data))?;
            }
            self.spaces.insert(
                self.next,
                Space {
                    data,
                    tabs: BTreeMap::new(),
                    durable,
                    attached: true,
                },
            );
            return Ok(json!(self.next));
        }
        if op == "list" {
            let items = self
                .spaces
                .iter()
                .map(|(id, space)| {
                    json!({
                        "spaceId":id, "name":space.data.name, "displayName":space.data.name,
                        "durable":space.durable, "attached":space.attached,
                        "agent":space.attached && space.data.manual.is_none(),
                        "pendingHandoff":space.data.manual,
                        "labels":space.data.pages.keys().collect::<Vec<_>>(),
                    })
                })
                .collect();
            return Ok(Value::Array(items));
        }
        if matches!(op, "read" | "snapshots") {
            let entries = if op == "read" {
                &msg["pages"]
            } else {
                &msg["labels"]
            };
            let entries = entries
                .as_array()
                .filter(|v| (1..=4).contains(&v.len()))
                .ok_or("Expected one to four pages")?;
            // Validate the entire batch before restoring any lazy tab.
            let mut keys = Vec::with_capacity(entries.len());
            for entry in entries {
                let (id, label) = if op == "read" {
                    (&entry[0], &entry[1])
                } else {
                    (&msg["id"], entry)
                };
                let id = id.as_u64().ok_or("Missing task ID")?;
                let space = self.spaces.get(&id).ok_or("Unknown task")?;
                if !space.attached {
                    return Err("Reattach this task first".into());
                }
                if space.data.manual.is_some() {
                    return Err("Human has control".into());
                }
                let label = label
                    .as_str()
                    .filter(|key| space.data.pages.contains_key(*key))
                    .ok_or("Unknown page")?;
                keys.push((id, label));
            }
            for (id, label) in &keys {
                self.spaces.get_mut(id).unwrap().load(send, label)?;
            }
            let tabs = keys
                .iter()
                .map(|(id, label)| &self.spaces[id].tabs[*label])
                .collect::<Vec<_>>();
            return Ok(json!(pipe.snapshots(&tabs)?));
        }
        let id = msg["id"].as_u64().ok_or("Missing task ID")?;
        let space = self.spaces.get_mut(&id).ok_or("Unknown task")?;
        let label = msg["label"].as_str().unwrap_or("p1");
        match op {
            "attach" => {
                if space.data.manual.is_some() {
                    return Err("Human has control".into());
                }
                if space.attached {
                    return Err("Task already attached".into());
                }
                space.attached = true;
                return Ok(json!(true));
            }
            _ if !space.attached => return Err("Reattach this task first".into()),
            "control" => return Ok(json!(space.data.manual.is_none())),
            "pages" => return Ok(json!(space.data.pages.keys().collect::<Vec<_>>())),
            _ if space.data.manual.is_some() => return Err("Human has control".into()),
            "finish" => {
                let keep = msg["keep"].as_array().ok_or("Missing keep")?;
                let labels = keep
                    .iter()
                    .map(|key| {
                        key.as_str()
                            .filter(|label| space.data.pages.contains_key(*label))
                            .ok_or("Unknown page")
                    })
                    .collect::<Result<std::collections::BTreeSet<_>, _>>()?;
                for label in space
                    .tabs
                    .keys()
                    .filter(|key| !labels.contains(key.as_str()))
                    .cloned()
                    .collect::<Vec<_>>()
                {
                    space.tabs[&label].close(send)?;
                    space.tabs.remove(&label);
                }
                if labels.is_empty() {
                    if space.durable {
                        store(&self.file, &mut self.records, id, None)?;
                    }
                    self.spaces.remove(&id);
                } else {
                    let mut retained = space.data.pages.clone();
                    retained.retain(|key, _| labels.contains(key.as_str()));
                    let previous = std::mem::replace(&mut space.data.pages, retained);
                    if space.durable
                        && let Err(error) =
                            store(&self.file, &mut self.records, id, Some(&space.data))
                    {
                        space.data.pages = previous;
                        return Err(error);
                    }
                }
                return Ok(json!(true));
            }
            "goto" => {
                let url = msg["arg"]
                    .as_str()
                    .filter(|s| checkpoints::web(s))
                    .ok_or("Expected web URL")?;
                if label.is_empty() {
                    return Err("Empty page label".into());
                }
                let new = !space.tabs.contains_key(label);
                if new {
                    space.tabs.insert(label.into(), TaskTab::create(send)?);
                }
                let tab = &space.tabs[label];
                let result = page::navigate_direct(&mut |m, p| tab.agent(send, m, p), url);
                if result.is_err() {
                    if new && tab.close(send).is_ok() {
                        space.tabs.remove(label);
                    }
                    return result;
                }
                let saved = if space.durable {
                    current_url(send, tab.agent_session()?)?
                } else {
                    url.into()
                };
                space.data.pages.insert(label.into(), saved);
                if space.durable {
                    store(&self.file, &mut self.records, id, Some(&space.data))?;
                }
                return result;
            }
            "snapshot" | "ax" | "waitForSelector" | "click" | "fill" | "handoff" => {}
            _ => return Err("Unknown task operation".into()),
        }
        space.load(send, label)?;
        let tab = space.tabs.get_mut(label).unwrap();
        if op == "handoff" {
            if space.durable {
                let url = current_url(send, tab.agent_session()?)?;
                space.data.pages.insert(label.into(), url);
            }
            space.data.manual = Some(label.into());
            if space.durable
                && let Err(e) = store(&self.file, &mut self.records, id, Some(&space.data))
            {
                space.data.manual = None;
                return Err(e);
            }
            tab.hand_off(send)?;
            return Ok(json!(true));
        }
        if op == "click" {
            tab.agent(
                send,
                "Page.captureScreenshot",
                json!({"format":"png","clip":{"x":0,"y":0,"width":1,"height":1,"scale":1}}),
            )?;
        }
        page::run(msg, |m, p| tab.agent(send, m, p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipe::Pipe;

    #[test]
    fn listing_and_reattaching_do_not_open_targets() {
        let mut agent = Agent {
            file: PathBuf::from("/dev/null/spaces.json"),
            records: BTreeMap::new(),
            next: 1,
            landing: None,
            spaces: BTreeMap::from([(
                1,
                Space {
                    data: SavedSpace {
                        name: "Study".into(),
                        pages: BTreeMap::from([("p1".into(), "https://example.test/".into())]),
                        manual: None,
                    },
                    tabs: BTreeMap::new(),
                    durable: true,
                    attached: false,
                },
            )]),
        };
        let mut writes = Vec::new();
        let mut pipe = Pipe::new(std::io::empty(), &mut writes);
        let list = agent.request(&mut pipe, &json!({"op":"list"})).unwrap();
        assert_eq!(list[0]["attached"], false);
        assert!(
            agent
                .request(&mut pipe, &json!({"op":"snapshot","id":1}))
                .is_err()
        );
        assert_eq!(
            agent
                .request(&mut pipe, &json!({"op":"attach","id":1}))
                .unwrap(),
            true
        );
        assert!(
            agent
                .request(
                    &mut pipe,
                    &json!({"op":"snapshots","id":1,"labels":["p1","missing"]})
                )
                .is_err()
        );
        assert!(
            agent
                .request(&mut pipe, &json!({"op":"finish","id":1,"keep":["missing"]}))
                .is_err()
        );
        assert_eq!(
            agent
                .request(&mut pipe, &json!({"op":"pages","id":1}))
                .unwrap(),
            json!(["p1"])
        );
        assert!(writes.is_empty());
    }

    #[test]
    fn failed_write_keeps_previous_records() {
        let mut records = BTreeMap::from([(1, json!({"name":"Study"}))]);
        let previous = records.clone();
        assert!(store(Path::new("/dev/null/spaces.json"), &mut records, 1, None).is_err());
        assert_eq!(records, previous);
    }
}

#[cfg(test)]
mod restart_tests {
    use super::*;
    use crate::pipe::Pipe;

    #[test]
    fn keep_survives_restart_and_manual_page_is_identifiable_without_loading() {
        let root = std::env::temp_dir().join(format!("omaspaces-js-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let data = json!([
            {"name":"study","pages":{"p1":"https://example.test/","notes":"https://example.test/notes"},"manual":null},
            {"name":"review","pages":{"form":"https://example.test/form"},"manual":"form"}
        ]);
        fs::write(root.join("omaspaces-spaces-v1.json"), data.to_string()).unwrap();
        let mut writes = Vec::new();
        let mut pipe = Pipe::new(std::io::empty(), &mut writes);
        let mut agent = Agent::open(&root).unwrap();
        agent
            .request(&mut pipe, &json!({"op":"attach","id":1}))
            .unwrap();
        agent
            .request(&mut pipe, &json!({"op":"finish","id":1,"keep":["notes"]}))
            .unwrap();
        assert_eq!(
            agent.request(
                &mut pipe,
                &json!({"op":"read","pages":[[1,"notes"],[2,"form"]]})
            ),
            Err("Reattach this task first".into())
        );
        drop(agent);
        let mut next = Agent::open(&root).unwrap();
        let list = next.request(&mut pipe, &json!({"op":"list"})).unwrap();
        assert_eq!(list[0]["labels"], json!(["notes"]));
        assert_eq!(list[1]["pendingHandoff"], "form");
        assert!(
            next.request(&mut pipe, &json!({"op":"attach","id":2}))
                .is_err()
        );
        assert!(writes.is_empty());
        fs::remove_dir_all(root).unwrap();
    }
}
