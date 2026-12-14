use serde_json::{Value, json};
use std::collections::HashMap;
use std::time::{Duration, Instant};

type Reply = Result<Value, String>;
type Cdp<'a> = dyn FnMut(&str, Value) -> Reply + 'a;

fn document(cdp: &mut Cdp) -> Result<String, String> {
    let tree = cdp("Page.getFrameTree", json!({}))?;
    tree["frameTree"]["frame"]["loaderId"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(String::from)
        .ok_or_else(|| "No active document".into())
}

fn check(cdp: &mut Cdp, loader: &str) -> Result<(), String> {
    if document(cdp)? != loader {
        return Err("Document changed during operation".into());
    }
    Ok(())
}

fn returned(response: Value) -> Reply {
    if response.get("exceptionDetails").is_some() {
        return Err(response["result"]["description"]
            .as_str()
            .unwrap_or("Page script failed")
            .into());
    }
    response["result"]
        .get("value")
        .cloned()
        .ok_or_else(|| "Missing page result".into())
}

fn evaluate(cdp: &mut Cdp, expression: &str) -> Reply {
    returned(cdp(
        "Runtime.evaluate",
        json!({"expression":expression, "returnByValue":true}),
    )?)
}

fn wait(mut ready: impl FnMut() -> Result<bool, String>) -> Reply {
    let end = Instant::now() + Duration::from_secs(15);
    while !ready()? {
        if Instant::now() >= end {
            return Err("Timed out waiting for page".into());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok(json!(true))
}

fn navigate(cdp: &mut Cdp, url: &str) -> Reply {
    // On a background same-origin cross-path navigation Chromium can retain
    // the old surface and drop trusted input for the new document. Start
    // those explicit agent navigations from a fresh document. Keep fragment,
    // query and cross-origin navigations intact.
    if (url.starts_with("https://") || url.starts_with("http://"))
        && evaluate(
            cdp,
            &format!(
                "(()=>{{const u=new URL({});return u.origin===location.origin && u.pathname!==location.pathname}})()",
                json!(url)
            ),
        )? == true
    {
        navigate(cdp, "about:blank")?;
        // Give the intermediate surface two refresh intervals to settle.
        std::thread::sleep(Duration::from_millis(34));
    }
    navigate_direct(cdp, url)
}

// Full Chromium can explicitly request a surface before trusted input.
pub(super) fn navigate_direct(cdp: &mut Cdp, url: &str) -> Reply {
    let previous = document(cdp)?;
    let nav = cdp("Page.navigate", json!({"url":url}))?;
    if let Some(error) = nav["errorText"].as_str() {
        return Err(error.into());
    }
    if nav["isDownload"] == true {
        return Err("Navigation became a download".into());
    }
    // Fragment navigation retains the current loader.
    let target = nav["loaderId"].as_str().unwrap_or(&previous);
    wait(|| {
        let current = document(cdp)?;
        if current == previous && current != target {
            return Ok(false);
        }
        if current != target {
            return Err("Navigation superseded".into());
        }
        let ready = evaluate(cdp, "document.readyState === 'complete'")?;
        check(cdp, target)?;
        Ok(ready == true)
    })
}

fn accessibility(cdp: &mut Cdp, loader: &str) -> Reply {
    let tree = cdp("Accessibility.getFullAXTree", json!({}))?;
    let nodes = tree["nodes"]
        .as_array()
        .ok_or("Missing accessibility tree")?;
    let by_id: HashMap<_, _> = nodes
        .iter()
        .filter_map(|n| Some((n["nodeId"].as_str()?, n)))
        .collect();
    let mut pending = vec![(nodes.first().ok_or("Empty accessibility tree")?, 0usize)];
    let mut lines = Vec::new();
    while let Some((node, depth)) = pending.pop() {
        let role = node["role"]["value"].as_str().unwrap_or("unknown");
        let visible = node["ignored"] != true && role != "InlineTextBox";
        if let Some(children) = node["childIds"].as_array() {
            for id in children.iter().rev().filter_map(Value::as_str) {
                if let Some(&child) = by_id.get(id) {
                    pending.push((child, depth + usize::from(visible)));
                }
            }
        }
        if !visible {
            continue;
        }
        let mut line = format!("{}{role}", "  ".repeat(depth.min(40)));
        if let Some(name) = node["name"]["value"].as_str().filter(|s| !s.is_empty()) {
            line.push_str(&format!(" {name:?}"));
        }
        if let Some(id) = node["backendDOMNodeId"].as_u64() {
            line.push_str(&format!(" @{loader}-{id}"));
        }
        lines.push(line);
    }
    check(cdp, loader)?;
    Ok(Value::String(lines.join("\n")))
}

const CLICK: &str = r#"function() {
    if (!this || !this.isConnected || this.ownerDocument !== document || this.matches(':disabled')) return null;
    this.scrollIntoView({block:'center', inline:'center', behavior:'instant'});
    const r = this.getBoundingClientRect();
    const x = (Math.max(0,r.left) + Math.min(innerWidth,r.right))/2;
    const y = (Math.max(0,r.top) + Math.min(innerHeight,r.bottom))/2;
    if (!this.contains(document.elementFromPoint(x,y))) return null;
    return [x,y];
}"#;

const FILL: &str = r#"function() {
    if (!this || !this.isConnected || this.ownerDocument !== document || this.readOnly ||
        !this.matches('textarea,input:is([type=text i],[type=email i],[type=url i],[type=tel i],[type=search i],[type=password i],:not([type]))')) return false;
    this.focus();
    if (this.getRootNode().activeElement !== this) return false;
    this.select();
    return this.getRootNode().activeElement === this;
}"#;

fn prepare(cdp: &mut Cdp, loader: &str, arg: &str, function: &str) -> Reply {
    if let Some(reference) = arg.strip_prefix('@') {
        let (generation, id) = reference.rsplit_once('-').ok_or("Invalid reference")?;
        if generation != loader {
            return Err("Stale document reference".into());
        }
        let backend = id.parse::<u64>().map_err(|_| "Invalid reference")?;
        let node = cdp("DOM.resolveNode", json!({"backendNodeId":backend}))?;
        let object = node["object"]["objectId"]
            .as_str()
            .ok_or("Stale node reference")?;
        let result = cdp(
            "Runtime.callFunctionOn",
            json!({
                "objectId":object, "functionDeclaration":function, "returnByValue":true
            }),
        )?;
        cdp("Runtime.releaseObject", json!({"objectId":object}))?;
        returned(result)
    } else {
        evaluate(
            cdp,
            &format!(
                "'use strict'; ({}).call(document.querySelector({}))",
                function,
                json!(arg)
            ),
        )
    }
}

pub fn run(msg: &Value, mut cdp: impl FnMut(&str, Value) -> Reply) -> Reply {
    let op = msg["op"].as_str().ok_or("Missing operation")?;
    let arg = || msg["arg"].as_str().ok_or("Missing URL or selector");
    if op == "goto" {
        return navigate(&mut cdp, arg()?);
    }
    let loader = document(&mut cdp)?;
    match op {
        "snapshot" => {
            let text = evaluate(&mut cdp, "document.body?.innerText ?? ''")?;
            check(&mut cdp, &loader)?;
            Ok(text)
        }
        "ax" => accessibility(&mut cdp, &loader),
        "waitForSelector" => {
            let expression = format!("!!document.querySelector({})", json!(arg()?));
            let found = evaluate(&mut cdp, &expression)?;
            if document(&mut cdp)? != loader {
                return Ok(json!(false));
            }
            Ok(found)
        }
        "click" => {
            // During the initial Wayland configure the surface may still be resizing.
            if let Some(start) = super::WINDOW_START.get() {
                std::thread::sleep(Duration::from_millis(300).saturating_sub(start.elapsed()));
            }
            let point = prepare(&mut cdp, &loader, arg()?, CLICK)?;
            if !point[0].is_number() || !point[1].is_number() {
                return Err("No clickable target".into());
            }
            check(&mut cdp, &loader)?;
            for (event, buttons) in [("mousePressed", 1), ("mouseReleased", 0)] {
                cdp(
                    "Input.dispatchMouseEvent",
                    json!({
                        "type":event, "x":point[0], "y":point[1], "button":"left",
                        "buttons":buttons, "clickCount":1
                    }),
                )?;
            }
            Ok(json!(true))
        }
        "fill" => {
            let text = msg["value"].as_str().ok_or("Missing fill value")?;
            if prepare(&mut cdp, &loader, arg()?, FILL)? != true {
                return Err("No editable text field".into());
            }
            check(&mut cdp, &loader)?;
            if text.is_empty() {
                for event in ["rawKeyDown", "keyUp"] {
                    cdp(
                        "Input.dispatchKeyEvent",
                        json!({
                            "type":event, "key":"Backspace", "code":"Backspace", "windowsVirtualKeyCode":8
                        }),
                    )?;
                }
            } else {
                cdp("Input.insertText", json!({"text":text}))?;
            }
            check(&mut cdp, &loader)?;
            Ok(json!(true))
        }
        _ => Err("Unknown page operation".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(loader: &str) -> Reply {
        Ok(json!({"frameTree":{"frame":{"loaderId":loader}}}))
    }

    #[test]
    fn rejects_stale_node_before_resolving_it() {
        let result = run(&json!({"op":"click","arg":"@previous-3"}), |method, _| {
            assert_eq!(method, "Page.getFrameTree");
            frame("current")
        });
        assert_eq!(result.unwrap_err(), "Stale document reference");
    }

    #[test]
    fn discards_text_from_a_replaced_document() {
        let mut current = "old";
        let result = run(&json!({"op":"snapshot"}), |method, _| match method {
            "Page.getFrameTree" => frame(current),
            "Runtime.evaluate" => {
                current = "next";
                Ok(json!({"result":{"value":"expired"}}))
            }
            _ => panic!("unexpected {method}"),
        });
        assert_eq!(result.unwrap_err(), "Document changed during operation");
    }

    #[test]
    fn a_failed_click_is_never_replayed() {
        let mut events = vec![];
        let result = run(
            &json!({"op":"click","arg":"button"}),
            |method, args| match method {
                "Page.getFrameTree" => frame("current"),
                "Runtime.evaluate" => Ok(json!({"result":{"value":[10,20]}})),
                "Input.dispatchMouseEvent" => {
                    events.push(args["type"].clone());
                    Err("disconnected".into())
                }
                _ => panic!("unexpected {method}"),
            },
        );
        assert_eq!(result.unwrap_err(), "disconnected");
        assert_eq!(events, vec!["mousePressed"]);
    }
}
