// Single controller per profile. Only explicitly checkpointed GET pages are resumable.
use crate::{
    checkpoints::web,
    page,
    task_tab::{TaskTab, Transport},
};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

pub struct Tasks {
    file: PathBuf,
    saved: BTreeMap<String, Value>,
    live: BTreeMap<String, TaskTab>,
}

pub(crate) fn current_url(send: &mut Transport, session: &str) -> Result<String, String> {
    let frame = send("Page.getFrameTree", json!({}), session)?;
    let info = &frame["frameTree"]["frame"];
    let url = info["url"]
        .as_str()
        .filter(|s| web(s))
        .ok_or("No resumable URL")?;
    Ok(format!(
        "{}{}",
        url,
        info["urlFragment"].as_str().unwrap_or_default()
    ))
}

impl Tasks {
    pub fn open(profile: &Path) -> Result<Self, String> {
        let (file, saved) = crate::checkpoints::read(profile)?;
        Ok(Self {
            file,
            saved,
            live: BTreeMap::new(),
        })
    }

    pub fn list(&self) -> Vec<Value> {
        self.saved.iter().map(|(label,row)| {
            json!({"label":label,"human":row["human"],"attached":self.live.contains_key(label)})
        }).collect()
    }

    fn save(
        file: &Path,
        saved: &mut BTreeMap<String, Value>,
        label: &str,
        row: Option<Value>,
    ) -> Result<(), String> {
        let mut next = saved.clone();
        if let Some(value) = row {
            next.insert(label.into(), value);
        } else {
            next.remove(label);
        }
        let tmp = file.with_extension("tmp");
        fs::write(&tmp, serde_json::to_vec(&next).map_err(|e| e.to_string())?)
            .and_then(|_| fs::rename(&tmp, file))
            .map_err(|e| e.to_string())?;
        *saved = next;
        Ok(())
    }

    pub fn create(&mut self, send: &mut Transport, label: &str, url: &str) -> Result<(), String> {
        if label.is_empty() || !web(url) || self.saved.contains_key(label) {
            return Err("Invalid or duplicate task".into());
        }
        let tab = Self::load(send, url)?;
        if let Err(e) = Self::save(
            &self.file,
            &mut self.saved,
            label,
            Some(json!({"url":url,"human":false})),
        ) {
            let _ = tab.close(send);
            return Err(e);
        }
        self.live.insert(label.into(), tab);
        Ok(())
    }

    fn load(send: &mut Transport, url: &str) -> Result<TaskTab, String> {
        let tab = TaskTab::create(send)?;
        if let Err(e) = page::navigate_direct(&mut |m, p| tab.agent(send, m, p), url) {
            let _ = tab.close(send);
            return Err(e);
        }
        Ok(tab)
    }

    pub fn resume(&mut self, send: &mut Transport, label: &str) -> Result<&TaskTab, String> {
        if !self.live.contains_key(label) {
            let row = self.saved.get(label).ok_or("Unknown task")?;
            if row["human"] == true {
                return Err("Under human control".into());
            }
            let tab = Self::load(send, row["url"].as_str().unwrap())?;
            self.live.insert(label.into(), tab);
        }
        Ok(&self.live[label])
    }

    fn checkpoint(&mut self, send: &mut Transport, label: &str, human: bool) -> Result<(), String> {
        let tab = self.live.get(label).ok_or("Detached task")?;
        let url = current_url(send, tab.agent_session()?)?;
        let row = json!({"url":url,"human":human});
        if self.saved[label] != row {
            Self::save(&self.file, &mut self.saved, label, Some(row))?;
        }
        Ok(())
    }

    pub fn save_progress(&mut self, send: &mut Transport, label: &str) -> Result<(), String> {
        self.checkpoint(send, label, false)
    }

    // Only a user action can reopen an outstanding handoff.
    pub fn show_pending(&mut self, send: &mut Transport, label: &str) -> Result<&TaskTab, String> {
        let row = self.saved.get(label).ok_or("Unknown task")?;
        if row["human"] != true {
            return Err("No pending handoff".into());
        }
        if !self.live.contains_key(label) {
            let mut tab = Self::load(send, row["url"].as_str().unwrap())?;
            tab.suspend();
            self.live.insert(label.into(), tab);
        }
        let tab = self.live.get_mut(label).unwrap();
        tab.hand_off(send)?;
        Ok(tab)
    }

    pub fn hand_off(&mut self, send: &mut Transport, label: &str) -> Result<(), String> {
        self.checkpoint(send, label, true)?;
        self.live.get_mut(label).unwrap().hand_off(send)
    }

    pub fn return_control(&mut self, send: &mut Transport, label: &str) -> Result<(), String> {
        let tab = self.live.get_mut(label).ok_or("Detached task")?;
        tab.return_after(send, |send, session| {
            let url = current_url(send, session)?;
            Self::save(
                &self.file,
                &mut self.saved,
                label,
                Some(json!({"url":url,"human":false})),
            )
        })
    }

    pub fn finish(&mut self, send: &mut Transport, label: &str) -> Result<(), String> {
        if let Some(tab) = self.live.get(label) {
            tab.close(send)?;
            self.live.remove(label);
        } else if self.saved.get(label).ok_or("Unknown task")?["human"] == true {
            return Err("Under human control".into());
        }
        Self::save(&self.file, &mut self.saved, label, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn failed_checkpoint_does_not_signal_return() {
        let mut send = |method: &str, _: Value, _: &str| match method {
            "Target.createTarget" => Ok(json!({"targetId":"target"})),
            "Target.attachToTarget" => Ok(json!({"sessionId":"session"})),
            "Runtime.evaluate" => Ok(json!({"result":{"value":"hidden"}})),
            "Page.getFrameTree" => Ok(
                json!({"frameTree":{"frame":{"url":"https://example.test/","urlFragment":"#here"}}}),
            ),
            _ => panic!("Unexpected call {method}"),
        };
        let mut tab = TaskTab::create(&mut send).unwrap();
        tab.suspend();
        let wait = tab.control_wait();
        let mut tasks = Tasks {
            file: PathBuf::from("/dev/null/tasks.json"),
            saved: BTreeMap::from([(
                "task".into(),
                json!({"url":"https://example.test/","human":true}),
            )]),
            live: BTreeMap::from([("task".into(), tab)]),
        };
        assert_eq!(
            current_url(&mut send, "session").unwrap(),
            "https://example.test/#here"
        );
        assert!(tasks.return_control(&mut send, "task").is_err());
        assert_eq!(wait.wait(Duration::ZERO), Err("Still under human control"));
        assert!(tasks.live["task"].agent_session().is_err());
        assert_eq!(tasks.list()[0]["human"], true);
    }

    #[test]
    fn detached_manual_task_never_opens_on_agent_request() {
        let mut tasks = Tasks {
            file: PathBuf::from("/dev/null/tasks.json"),
            saved: BTreeMap::from([(
                "task".into(),
                json!({"url":"https://example.test/","human":true}),
            )]),
            live: BTreeMap::new(),
        };
        let mut never = |_: &str, _: Value, _: &str| panic!("Unexpected dispatch");
        assert!(tasks.resume(&mut never, "task").is_err());
        assert!(tasks.finish(&mut never, "task").is_err());
        assert!(
            tasks
                .create(&mut never, "task", "https://example.test/")
                .is_err()
        );
        assert!(tasks.resume(&mut never, "unknown").is_err());
    }
}
