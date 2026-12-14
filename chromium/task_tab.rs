// A task keeps the same target and session while ownership changes.
use serde_json::{Value, json};
use std::time::{Duration, Instant};

type Reply = Result<Value, String>;
pub type Transport<'a> = dyn FnMut(&str, Value, &str) -> Reply + 'a;

pub struct TaskTab {
    target: String,
    session: String,
    human: bool,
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
                human: false,
            }),
            Err(error) => {
                let _ = send("Target.closeTarget", json!({"targetId":id}), "");
                Err(error)
            }
        }
    }

    pub fn agent(&self, send: &mut Transport, method: &str, params: Value) -> Reply {
        if self.human {
            return Err("Under human control".into());
        }
        send(method, params, &self.session)
    }

    pub fn hand_off(&mut self, send: &mut Transport) -> Result<(), String> {
        self.human = true;
        send("Target.activateTarget", json!({"targetId":self.target}), "")?;
        self.wait_visibility(send, "visible")
    }

    // Only the explicit return command may release a human-owned target.
    pub fn return_control(&mut self, send: &mut Transport) -> Result<(), String> {
        if !self.human {
            return Err("Already under agent control".into());
        }
        self.wait_visibility(send, "hidden")?;
        self.human = false;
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
        if self.human {
            return Err("Under human control".into());
        }
        send("Target.closeTarget", json!({"targetId":self.target}), "")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lost_target_does_not_return_control() {
        let mut tab = TaskTab {
            target: "t".into(),
            session: "s".into(),
            human: false,
        };
        let mut lost = |_: &str, _: Value, _: &str| Err("Target closed".to_string());
        assert!(tab.hand_off(&mut lost).is_err());
        assert!(tab.return_control(&mut lost).is_err());
        let mut never = |_: &str, _: Value, _: &str| panic!("Unexpected dispatch");
        assert!(
            tab.agent(&mut never, "Input.insertText", json!({}))
                .is_err()
        );
        assert!(tab.close(&mut never).is_err());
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
