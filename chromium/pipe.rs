// Only independent reads across separate targets share a round trip.
use crate::task_tab::TaskTab;
use serde_json::{Value, json};
use std::io::{BufRead, Write};

pub struct Pipe<R, W> {
    input: R,
    output: W,
    seq: u64,
    packet: Vec<u8>,
    line: Vec<u8>,
}

impl<R: BufRead, W: Write> Pipe<R, W> {
    pub fn new(input: R, output: W) -> Self {
        Self {
            input,
            output,
            seq: 0,
            packet: Vec::new(),
            line: Vec::new(),
        }
    }

    pub fn send(&mut self, method: &str, params: Value, session: &str) -> Result<Value, String> {
        Ok(self.request(method, &params, &[session])?.remove(0))
    }

    fn request(
        &mut self,
        method: &str,
        params: &Value,
        sessions: &[&str],
    ) -> Result<Vec<Value>, String> {
        let start = self.seq + 1;
        self.packet.clear();
        for session in sessions {
            self.seq += 1;
            let mut req = json!({"id":self.seq,"method":method,"params":params});
            if !session.is_empty() {
                req["sessionId"] = json!(session);
            }
            serde_json::to_writer(&mut self.packet, &req).map_err(|e| e.to_string())?;
            self.packet.push(0);
        }
        self.output
            .write_all(&self.packet)
            .and_then(|_| self.output.flush())
            .map_err(|e| e.to_string())?;
        let mut results = vec![None; sessions.len()];
        let mut remaining = sessions.len();
        while remaining != 0 {
            self.line.clear();
            if self
                .input
                .read_until(0, &mut self.line)
                .map_err(|e| e.to_string())?
                == 0
                || self.line.pop() != Some(0)
            {
                return Err("Chromium exited".into());
            }
            let mut reply: Value = serde_json::from_slice(&self.line).map_err(|e| e.to_string())?;
            let Some(id) = reply["id"]
                .as_u64()
                .filter(|id| (start..=self.seq).contains(id))
            else {
                continue;
            };
            let index = (id - start) as usize;
            if results[index].is_some() {
                continue;
            }
            results[index] = Some(if !reply["error"].is_null() {
                Err(reply["error"].to_string())
            } else if let Some(result) = reply.get_mut("result") {
                Ok(result.take())
            } else {
                Err("Missing CDP result".into())
            });
            remaining -= 1;
        }
        results.into_iter().flatten().collect()
    }

    pub fn snapshots(&mut self, tabs: &[&TaskTab]) -> Result<Vec<String>, String> {
        if !(1..=4).contains(&tabs.len()) {
            return Err("Expected one to four task tabs".into());
        }
        let sessions = tabs
            .iter()
            .map(|tab| tab.agent_session())
            .collect::<Result<Vec<_>, _>>()?;
        let before = self.request("Page.getFrameTree", &json!({}), &sessions)?;
        let text = self.request(
            "Runtime.evaluate",
            &json!({"expression":"document.body?.innerText ?? ''","returnByValue":true}),
            &sessions,
        )?;
        let after = self.request("Page.getFrameTree", &json!({}), &sessions)?;
        text.into_iter()
            .enumerate()
            .map(|(i, mut reply)| {
                let loader = &before[i]["frameTree"]["frame"]["loaderId"];
                if loader.as_str().is_none_or(str::is_empty)
                    || loader != &after[i]["frameTree"]["frame"]["loaderId"]
                {
                    return Err("Document changed during operation".into());
                }
                if reply.get("exceptionDetails").is_none()
                    && let Value::String(value) = reply["result"]["value"].take()
                {
                    return Ok(value);
                }
                Err("Missing snapshot".into())
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_navigation_between_read_and_delivery() {
        let tab = TaskTab::create(&mut |m, _, _| match m {
            "Target.createTarget" => Ok(json!({"targetId":"target"})),
            "Target.attachToTarget" => Ok(json!({"sessionId":"session"})),
            _ => panic!(),
        })
        .unwrap();
        let data = [
            json!({"frameTree":{"frame":{"loaderId":"first"}}}),
            json!({"result":{"value":"old page"}}),
            json!({"frameTree":{"frame":{"loaderId":"second"}}}),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, r)| format!("{}\0", json!({"id":i+1,"result":r})))
        .collect::<String>();
        let mut pipe = Pipe::new(data.as_bytes(), Vec::new());
        assert_eq!(
            pipe.snapshots(&[&tab]).unwrap_err(),
            "Document changed during operation"
        );
    }

    #[test]
    fn orders_replies_and_drains_failed_batch() {
        let data = b"{\"method\":\"event\"}\0{\"id\":2,\"result\":42}\0{\"id\":1,\"result\":21}\0{\"id\":3,\"error\":\"lost\"}\0{\"id\":4,\"result\":5}\0{\"id\":5,\"result\":6}\0";
        let mut pipe = Pipe::new(&data[..], Vec::new());
        assert_eq!(
            pipe.request("read", &json!({}), &["a", "b"]).unwrap(),
            vec![json!(21), json!(42)]
        );
        assert!(pipe.request("read", &json!({}), &["a", "b"]).is_err());
        assert_eq!(pipe.send("next", json!({}), "").unwrap(), 6);
    }
}
