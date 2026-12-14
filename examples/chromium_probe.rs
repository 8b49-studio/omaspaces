// Transport experiment only. No CEF client, agent task controller or installed profile.
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
    sync::OnceLock,
    time::Instant,
};

#[path = "../src/page.rs"]
mod page;
#[path = "../chromium/task_tab.rs"]
mod task_tab;
use task_tab::TaskTab;

static WINDOW_START: OnceLock<Instant> = OnceLock::new();

struct Browser(std::process::Child);

impl Drop for Browser {
    fn drop(&mut self) {
        // Both pipes have closed by now, including on assertion failures.
        let _ = self.0.wait();
    }
}

fn main() {
    assert!(
        std::env::var_os("SWAYSOCK").is_some()
            && std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none()
    );
    let start = Instant::now();
    let mut args = std::env::args().skip(1);
    let profile = args.next().unwrap();
    let origin = args.next().unwrap();
    let prior = args.next().unwrap();
    // Chromium reads commands on fd 3 and sends replies on fd 4.
    let launcher = r#"exec 3<&0 4>&1 </dev/null >/dev/null
exec "${OMA_CHROMIUM_BIN:-/usr/lib/chromium/chromium}" --ozone-platform=wayland --remote-debugging-pipe \
    --no-first-run --no-default-browser-check --user-data-dir="$1" "$2/home""#;
    let mut browser = Browser(
        Command::new("bash")
            .args(["-c", launcher, "probe", &profile, &origin])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let child = &mut browser.0;
    let mut out = child.stdin.take().unwrap();
    let mut input = BufReader::new(child.stdout.take().unwrap());
    let mut seq = 0;
    let mut send = |method: &str, params: Value, session: &str| -> Result<Value, String> {
        seq += 1;
        let mut req = json!({"id":seq,"method":method,"params":params});
        if !session.is_empty() {
            req["sessionId"] = json!(session);
        }
        write!(out, "{req}\0").map_err(|e| e.to_string())?;
        loop {
            let mut line = Vec::new();
            if input.read_until(0, &mut line).map_err(|e| e.to_string())? == 0 {
                return Err("Chromium exited".into());
            }
            line.pop();
            let reply: Value = serde_json::from_slice(&line).map_err(|e| e.to_string())?;
            if reply["id"] != seq {
                continue;
            }
            if !reply["error"].is_null() {
                return Err(reply["error"].to_string());
            }
            return Ok(reply["result"].clone());
        }
    };
    let version = send("Browser.getVersion", json!({}), "").unwrap();
    let first = loop {
        let targets = send("Target.getTargets", json!({}), "").unwrap();
        if let Some(t) = targets["targetInfos"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["type"] == "page" && t["url"] == format!("{origin}/home"))
        {
            break t["targetId"].clone();
        }
        assert!(start.elapsed().as_secs() < 10);
        std::thread::sleep(std::time::Duration::from_millis(10))
    };
    // The hidden page waits for a rendered frame. Keep the CEF delay as a control.
    if std::env::var_os("OMA_PROBE_DELAY").is_some() {
        WINDOW_START.set(Instant::now()).unwrap();
    }
    let front = send(
        "Target.attachToTarget",
        json!({"targetId":first,"flatten":true}),
        "",
    )
    .unwrap();
    let task = TaskTab::create(&mut send).unwrap();
    let mut previous = prior;
    for i in 0..2 {
        let now = if i == 0 { start } else { Instant::now() };
        let token = format!("t{}-{i}", child.id());
        let path = if i == 1 && std::env::var_os("OMA_CROSS_PATH").is_some() {
            "confirm"
        } else {
            "form"
        };
        let url = format!("{origin}/{path}?{token}");
        let mut transport = |method: &str, params| task.agent(&mut send, method, params);
        if std::env::var_os("OMA_DIRECT").is_some() {
            page::navigate_direct(&mut transport, &url).unwrap();
        } else {
            page::run(&json!({"op":"goto","arg":url}), &mut transport).unwrap();
        }
        let mut run = |cmd: Value| page::run(&cmd, &mut transport).unwrap();
        let body = run(json!({"op":"snapshot"}));
        assert!(
            body.as_str()
                .unwrap()
                .contains(&format!("{previous}|{previous}|hidden")),
            "{body}"
        );
        let ax = run(json!({"op":"ax"}));
        let field = ax
            .as_str()
            .unwrap()
            .lines()
            .find(|s| s.contains("textbox"))
            .unwrap()
            .split_whitespace()
            .last()
            .unwrap();
        run(json!({"op":"fill","arg":field,"value":token}));
        // Force a frame on a newly hidden WebContents before dispatching input.
        if std::env::var_os("NO_FRAME").is_none() {
            task.agent(
                &mut send,
                "Page.captureScreenshot",
                json!({"format":"png","clip":{"x":0,"y":0,"width":1,"height":1,"scale":1}}),
            )
            .unwrap();
        }
        let mut run = |cmd: Value| {
            page::run(&cmd, |method, params| task.agent(&mut send, method, params)).unwrap()
        };
        run(json!({"op":"click","arg":"button"}));

        let receipt = run(json!({"op":"snapshot"}));
        assert_eq!(receipt, format!("Trusted-{token}-hidden"));
        let visible = send(
            "Runtime.evaluate",
            json!({"expression":"document.visibilityState"}),
            front["sessionId"].as_str().unwrap(),
        )
        .unwrap();
        assert_eq!(visible["result"]["value"], "visible");
        println!(
            "{}",
            json!({"product":version["product"],"pid":child.id(),"token":token,"first":i==0,"ms":now.elapsed().as_millis()})
        );
        previous = token;
    }
    task.close(&mut send).unwrap();
    if let Ok(count) = std::env::var("OMA_HANDOFF_ROUNDS") {
        handoffs(
            &mut send,
            &first,
            front["sessionId"].as_str().unwrap(),
            count.parse().unwrap(),
        );
    }
    send("Browser.close", json!({}), "").unwrap();
    assert!(child.wait().unwrap().success());
}

fn handoffs(send: &mut task_tab::Transport, home: &Value, front: &str, count: usize) {
    let mut tabs = [
        TaskTab::create(send).unwrap(),
        TaskTab::create(send).unwrap(),
    ];
    for (i, tab) in tabs.iter().enumerate() {
        tab.agent(
            send,
            "Runtime.evaluate",
            json!({"expression":format!("document.body.textContent='task-{i}'")}),
        )
        .unwrap();
    }
    let mut samples = Vec::new();
    for index in 0..count {
        let i = index % 2;
        let start = Instant::now();
        tabs[i].hand_off(send).unwrap();
        samples.push(start.elapsed().as_micros());
        let blocked = tabs[i].agent(
            send,
            "Runtime.evaluate",
            json!({"expression":"document.body.textContent='unexpected'"}),
        );
        assert_eq!(blocked.unwrap_err(), "Under human control");
        let other = 1 - i;
        let read = |tab: &TaskTab, send: &mut task_tab::Transport| {
            page::run(&json!({"op":"snapshot"}), |method, params| {
                tab.agent(send, method, params)
            })
            .unwrap()
        };
        assert_eq!(read(&tabs[other], send), format!("task-{other}"));
        send("Target.activateTarget", json!({"targetId":home}), "").unwrap();
        assert!(tabs[i].close(send).is_err());
        assert!(tabs[i].agent(send, "Page.reload", json!({})).is_err());
        tabs[i].return_control(send).unwrap();
        let visible = send(
            "Runtime.evaluate",
            json!({"expression":"document.visibilityState"}),
            front,
        )
        .unwrap();
        assert_eq!(visible["result"]["value"], "visible");
        assert_eq!(read(&tabs[i], send), format!("task-{i}"));
    }
    for tab in tabs {
        tab.close(send).unwrap();
    }
    println!("{}", json!({"handoffs":count, "activation_us":samples}));
}
