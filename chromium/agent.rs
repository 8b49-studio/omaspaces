// In-process adapter for the existing agent.mjs protocol.
use crate::{
    page,
    task_tab::{TaskTab, Transport},
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Default)]
pub struct Agent {
    next: u64,
    spaces: BTreeMap<u64, Space>,
}
struct Space {
    name: String,
    tabs: BTreeMap<String, TaskTab>,
    manual: Option<String>,
}

impl Agent {
    pub fn give_back(&mut self, send: &mut Transport, id: u64) -> Result<(), String> {
        let space = self.spaces.get_mut(&id).ok_or("Unknown task")?;
        let label = space.manual.as_ref().ok_or("No pending handoff")?;
        space.tabs.get_mut(label).unwrap().return_control(send)?;
        space.manual = None;
        Ok(())
    }

    pub fn request<R: std::io::BufRead, W: std::io::Write>(
        &mut self,
        pipe: &mut crate::pipe::Pipe<R, W>,
        msg: &Value,
    ) -> Result<Value, String> {
        let send: &mut Transport = &mut |m, p, s| pipe.send(m, p, s);
        let op = msg["op"].as_str().ok_or("Missing operation")?;
        if op == "create" {
            if msg["durable"] == true {
                return Err("Durable JS spaces are not connected yet".into());
            }
            let name = msg["name"]
                .as_str()
                .filter(|n| !n.trim().is_empty())
                .ok_or("Missing task name")?;
            let tab = TaskTab::create(send)?;
            self.next += 1;
            self.spaces.insert(
                self.next,
                Space {
                    name: name.into(),
                    tabs: BTreeMap::from([("p1".into(), tab)]),
                    manual: None,
                },
            );
            return Ok(json!(self.next));
        }
        if op == "list" {
            return Ok(Value::Array(self.spaces.iter().map(|(id,s)|{
                json!({"spaceId":id,"name":s.name,"displayName":s.name,"durable":false,"attached":true,
                "agent":s.manual.is_none(),"labels":s.tabs.keys().collect::<Vec<_>>()})
            }).collect()));
        }
        let id = msg["id"].as_u64().ok_or("Missing task ID")?;
        let space = self.spaces.get_mut(&id).ok_or("Unknown task")?;
        let label = msg["label"].as_str().unwrap_or("p1");
        match op {
            "control" => return Ok(json!(space.manual.is_none())),
            "pages" => return Ok(json!(space.tabs.keys().collect::<Vec<_>>())),
            _ if space.manual.is_some() => return Err("Human has control".into()),
            "snapshots" => {
                let labels = msg["labels"].as_array().ok_or("Missing page labels")?;
                let tabs = labels
                    .iter()
                    .map(|l| {
                        l.as_str()
                            .and_then(|key| space.tabs.get(key))
                            .ok_or("Unknown page")
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                return Ok(json!(pipe.snapshots(&tabs)?));
            }
            "finish" => {
                if !msg["keep"].as_array().is_some_and(Vec::is_empty) {
                    return Err("Only finish with keep: [] is supported".into());
                }
                while let Some((key, tab)) = space.tabs.first_key_value() {
                    tab.close(send)?;
                    let key = key.clone();
                    space.tabs.remove(&key);
                }
                self.spaces.remove(&id);
                return Ok(json!(true));
            }
            "goto" => {
                let url = msg["arg"]
                    .as_str()
                    .filter(|s| crate::checkpoints::web(s))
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
                if new && result.is_err() && tab.close(send).is_ok() {
                    space.tabs.remove(label);
                }
                return result;
            }
            _ => {}
        }
        let tab = space.tabs.get_mut(label).ok_or("Unknown page")?;
        if op == "handoff" {
            space.manual = Some(label.into());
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
