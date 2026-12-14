// A task keeps the same target and session while ownership changes.
use serde_json::{Value, json};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

type Reply = Result<Value, String>;
pub type Transport<'a> = dyn FnMut(&str, Value, &str) -> Reply + 'a;

// Wait on the client thread. The controller must remain free to process the return.
#[derive(Clone, Default)]
pub struct ControlWait(Arc<(Mutex<Option<bool>>, Condvar)>);

impl ControlWait {
    fn complete(&self, returned: bool) {
        let (state, wake) = &*self.0;
        *state.lock().unwrap() = Some(returned);
        wake.notify_all();
    }

    pub fn wait(&self, timeout: Duration) -> Result<(), &'static str> {
        let (state, wake) = &*self.0;
        let (outcome, _) = wake
            .wait_timeout_while(state.lock().unwrap(), timeout, |result| result.is_none())
            .unwrap();
        match *outcome {
            Some(true) => Ok(()),
            Some(false) => Err("Task closed"),
            None => Err("Still under human control"),
        }
    }
}

pub struct TaskTab {
    target: String,
    session: String,
    human: Option<ControlWait>,
}

impl TaskTab {
    pub fn create(send: &mut Transport) -> Result<Self, String> {
        let target = send(
            "Target.createTarget",
            json!({"url":"about:blank","background":true}),
            "",
        )?;
        let id = target["targetId"].as_str().ok_or("Missing target ID")?;
        let attach = send(
            "Target.attachToTarget",
            json!({"targetId":id,"flatten":true}),
            "",
        );
        let session = attach.and_then(|a| {
            a["sessionId"]
                .as_str()
                .map(String::from)
                .ok_or_else(|| "Missing session ID".to_string())
        });
        match session {
            Ok(session) => Ok(Self {
                target: id.into(),
                session,
                human: None,
            }),
            Err(error) => {
                let _ = send("Target.closeTarget", json!({"targetId":id}), "");
                Err(error)
            }
        }
    }

    pub fn agent(&self, send: &mut Transport, method: &str, params: Value) -> Reply {
        send(method, params, self.agent_session()?)
    }

    pub(crate) fn agent_session(&self) -> Result<&str, String> {
        if self.human.is_some() {
            return Err("Under human control".into());
        }
        Ok(&self.session)
    }

    pub fn control_wait(&self) -> ControlWait {
        self.human.clone().unwrap_or_else(|| {
            let ready = ControlWait::default();
            ready.complete(true);
            ready
        })
    }

    pub fn suspend(&mut self) {
        self.human.get_or_insert_with(ControlWait::default);
    }

    pub fn hand_off(&mut self, send: &mut Transport) -> Result<(), String> {
        self.suspend();
        send("Target.activateTarget", json!({"targetId":self.target}), "")?;
        self.wait_visibility(send, "visible")
    }

    // Only the explicit return command may release a human-owned target.
    pub fn return_control(&mut self, send: &mut Transport) -> Result<(), String> {
        self.return_after(send, |_, _| Ok(()))
    }

    pub fn return_after(
        &mut self,
        send: &mut Transport,
        commit: impl FnOnce(&mut Transport, &str) -> Result<(), String>,
    ) -> Result<(), String> {
        if self.human.is_none() {
            return Err("Already under agent control".into());
        }
        self.wait_visibility(send, "hidden")?;
        commit(send, &self.session)?;
        self.human.take().unwrap().complete(true);
        Ok(())
    }

    fn wait_visibility(&self, send: &mut Transport, expected: &str) -> Result<(), String> {
        let start = Instant::now();
        loop {
            let state = send(
                "Runtime.evaluate",
                json!({"expression":"document.visibilityState"}),
                &self.session,
            )?;
            if state["result"]["value"] == expected {
                return Ok(());
            }
            if start.elapsed() >= Duration::from_secs(2) {
                return Err(format!("Task tab failed to become {expected}"));
            }
            std::thread::sleep(Duration::from_millis(4));
        }
    }

    pub fn close(&self, send: &mut Transport) -> Reply {
        if self.human.is_some() {
            return Err("Under human control".into());
        }
        send("Target.closeTarget", json!({"targetId":self.target}), "")
    }
}

impl Drop for TaskTab {
    fn drop(&mut self) {
        if let Some(wait) = &self.human {
            wait.complete(false);
        }
    }
}

pub(crate) fn current_url(send: &mut Transport, session: &str) -> Result<String, String> {
    let frame = send("Page.getFrameTree", json!({}), session)?;
    let info = &frame["frameTree"]["frame"];
    let url = info["url"]
        .as_str()
        .filter(|s| crate::checkpoints::web(s))
        .ok_or("No resumable URL")?;
    Ok(format!(
        "{}{}",
        url,
        info["urlFragment"].as_str().unwrap_or_default()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lost_target_does_not_return_control() {
        let mut tab = TaskTab {
            target: "t".into(),
            session: "s".into(),
            human: None,
        };
        let mut lost = |_: &str, _: Value, _: &str| Err("Target closed".to_string());
        assert!(tab.hand_off(&mut lost).is_err());
        let waiting = tab.control_wait();
        assert!(tab.return_control(&mut lost).is_err());
        assert_eq!(
            waiting.wait(Duration::ZERO),
            Err("Still under human control")
        );
        let mut never = |_: &str, _: Value, _: &str| panic!("Unexpected dispatch");
        assert!(
            tab.agent(&mut never, "Input.insertText", json!({}))
                .is_err()
        );
        assert!(tab.close(&mut never).is_err());
        drop(tab);
        assert_eq!(waiting.wait(Duration::ZERO), Err("Task closed"));
    }

    #[test]
    fn only_explicit_return_wakes_the_current_waiters() {
        let mut tab = TaskTab {
            target: "t".into(),
            session: "s".into(),
            human: None,
        };
        tab.control_wait().wait(Duration::ZERO).unwrap();
        let mut visible = |_: &str, _: Value, _: &str| Ok(json!({"result":{"value":"visible"}}));
        let mut hidden = |_: &str, _: Value, _: &str| Ok(json!({"result":{"value":"hidden"}}));
        tab.hand_off(&mut visible).unwrap();
        let wait = tab.control_wait();
        let worker = std::thread::spawn(move || wait.wait(Duration::from_secs(2)));
        let second = tab.control_wait();
        tab.return_control(&mut hidden).unwrap();
        tab.hand_off(&mut visible).unwrap();
        worker.join().unwrap().unwrap();
        second.wait(Duration::ZERO).unwrap();
        assert!(tab.control_wait().wait(Duration::ZERO).is_err());
    }

    #[test]
    fn failed_attach_closes_only_new_target() {
        let mut calls = Vec::new();
        let result = TaskTab::create(&mut |method, params, _| {
            calls.push(method.to_owned());
            match method {
                "Target.createTarget" => Ok(json!({"targetId":"new"})),
                "Target.attachToTarget" => Err("attach failed".into()),
                "Target.closeTarget" => {
                    assert_eq!(params["targetId"], "new");
                    Ok(json!({}))
                }
                _ => panic!("Unexpected dispatch"),
            }
        });
        assert!(result.is_err());
        assert_eq!(calls.len(), 3);
    }
}
