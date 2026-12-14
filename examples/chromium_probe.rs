// Disposable Chromium experiment. No installed profile.
use serde_json::{Value, json};
use std::{
    io::BufReader,
    process::{Command, Stdio},
    sync::OnceLock,
    time::Instant,
};

#[path = "../chromium/agent.rs"]
mod agent;
#[path = "../chromium/checkpoints.rs"]
mod checkpoints;
#[path = "../src/page.rs"]
mod page;
#[path = "../chromium/pipe.rs"]
mod pipe;
#[path = "../chromium/task_tab.rs"]
mod task_tab;
#[path = "../chromium/tasks.rs"]
mod tasks;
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
    let mut pipe = pipe::Pipe::new(
        BufReader::new(child.stdout.take().unwrap()),
        child.stdin.take().unwrap(),
    );
    let mut send = |method: &str, params: Value, session: &str| pipe.send(method, params, session);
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
    let fresh = prior == "-";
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
    if let Ok(rounds) = std::env::var("OMA_READ_ROUNDS") {
        reads(
            &mut pipe,
            front["sessionId"].as_str().unwrap(),
            rounds.parse().unwrap(),
        );
    }
    if std::env::var_os("OMA_JS_AGENT").is_some() {
        javascript(&mut pipe, &first, &origin, &profile, fresh);
    }
    if std::env::var_os("OMA_RESUME").is_some() {
        durable(
            &mut |m, p, s| pipe.send(m, p, s),
            &profile,
            &origin,
            &first,
            front["sessionId"].as_str().unwrap(),
            previous.as_str(),
            fresh,
        );
    }
    pipe.send("Browser.close", json!({}), "").unwrap();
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
        let waiting = tabs[i].control_wait();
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
        assert_eq!(
            waiting.wait(std::time::Duration::ZERO),
            Err("Still under human control")
        );
        tabs[i].return_control(send).unwrap();
        waiting.wait(std::time::Duration::ZERO).unwrap();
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

fn reads<R: std::io::BufRead, W: std::io::Write>(
    pipe: &mut pipe::Pipe<R, W>,
    home: &str,
    rounds: usize,
) {
    let mut tabs = Vec::new();
    let mut expected = Vec::new();
    for i in 0..4 {
        let mut send = |m: &str, p, s: &str| pipe.send(m, p, s);
        let tab = TaskTab::create(&mut send).unwrap();
        let marker = format!("task-{i}");
        let state = tab.agent(&mut send,"Runtime.evaluate",json!({"expression":format!("document.body.innerText='{marker}';document.visibilityState")})).unwrap();
        assert_eq!(state["result"]["value"], "hidden");
        expected.push(marker);
        tabs.push(tab);
    }
    let mut samples = [Vec::new(), Vec::new()];
    for i in 0..rounds {
        for j in [i % 2, 1 - i % 2] {
            let start = Instant::now();
            let result: Vec<String> = if j == 0 {
                tabs.iter()
                    .map(|tab| {
                        page::run(&json!({"op":"snapshot"}), |method, params| {
                            tab.agent(&mut |m, p, s| pipe.send(m, p, s), method, params)
                        })
                        .unwrap()
                        .as_str()
                        .unwrap()
                        .to_string()
                    })
                    .collect()
            } else {
                pipe.snapshots(&tabs.iter().collect::<Vec<_>>()).unwrap()
            };
            samples[j].push(start.elapsed().as_micros());
            assert_eq!(result, expected);
        }
        assert_eq!(
            pipe.send(
                "Runtime.evaluate",
                json!({"expression":"document.visibilityState"}),
                home
            )
            .unwrap()["result"]["value"],
            "visible"
        );
    }
    tabs[0].hand_off(&mut |m, p, s| pipe.send(m, p, s)).unwrap();
    assert_eq!(
        pipe.snapshots(&tabs.iter().collect::<Vec<_>>())
            .unwrap_err(),
        "Under human control"
    );
    // End the disposable run with the human-owned tab untouched.
    for tab in &tabs[1..] {
        tab.close(&mut |m, p, s| pipe.send(m, p, s)).unwrap();
    }
    println!(
        "{}",
        json!({"sequential_us":samples[0],"parallel_us":samples[1]})
    );
}

fn durable(
    send: &mut task_tab::Transport,
    profile: &str,
    origin: &str,
    home: &Value,
    front: &str,
    token: &str,
    fresh: bool,
) {
    let start = Instant::now();
    let mut tasks = tasks::Tasks::open(profile.as_ref()).unwrap();
    if fresh {
        assert!(tasks.list().is_empty());
        for label in ["agent", "manual"] {
            tasks
                .create(send, label, &format!("{origin}/resume/{label}"))
                .unwrap();
        }
        tasks
            .resume(send, "agent")
            .unwrap()
            .agent(
                send,
                "Runtime.evaluate",
                json!({"expression":"history.replaceState(null,'','/resume/checkpoint')"}),
            )
            .unwrap();
        tasks.save_progress(send, "agent").unwrap();
        tasks.hand_off(send, "manual").unwrap();
        assert!(tasks.finish(send, "manual").is_err());
        return;
    }
    assert_eq!(
        json!(tasks.list()),
        json!([{"label":"agent","human":false,"attached":false},{"label":"manual","human":true,"attached":false}])
    );
    let list = start.elapsed().as_micros();
    let pages = |send: &mut task_tab::Transport| {
        send("Target.getTargets", json!({}), "").unwrap()["targetInfos"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|t| {
                t["type"] == "page"
                    && t["url"]
                        .as_str()
                        .unwrap()
                        .starts_with(&format!("{origin}/resume/"))
            })
            .count()
    };
    assert_eq!(pages(send), 0);
    let read = |tab: &TaskTab, send: &mut task_tab::Transport| {
        page::run(&json!({"op":"snapshot"}), |m, p| tab.agent(send, m, p)).unwrap()
    };
    let start = Instant::now();
    let tab = tasks.resume(send, "agent").unwrap();
    assert_eq!(read(tab, send), format!("checkpoint|{token}"));
    let first = start.elapsed().as_micros();
    assert_eq!(pages(send), 1);
    let start = Instant::now();
    let tab = tasks.resume(send, "agent").unwrap();
    assert_eq!(read(tab, send), format!("checkpoint|{token}"));
    let warm = start.elapsed().as_micros();
    assert_eq!(pages(send), 1);
    assert!(tasks.resume(send, "manual").is_err());
    assert!(tasks.finish(send, "manual").is_err());
    assert_eq!(pages(send), 1);
    assert_eq!(
        send(
            "Runtime.evaluate",
            json!({"expression":"document.visibilityState"}),
            front
        )
        .unwrap()["result"]["value"],
        "visible"
    );
    let manual = tasks.show_pending(send, "manual").unwrap();
    assert!(manual.agent(send, "Page.reload", json!({})).is_err());
    let wait = manual.control_wait();
    assert_eq!(pages(send), 2);
    send("Target.activateTarget", json!({"targetId":home}), "").unwrap();
    assert!(wait.wait(std::time::Duration::ZERO).is_err());
    tasks.return_control(send, "manual").unwrap();
    wait.wait(std::time::Duration::ZERO).unwrap();
    assert_eq!(
        read(tasks.resume(send, "manual").unwrap(), send),
        format!("manual|{token}")
    );
    for label in ["manual", "agent"] {
        tasks.finish(send, label).unwrap();
    }
    assert!(
        tasks::Tasks::open(profile.as_ref())
            .unwrap()
            .list()
            .is_empty()
    );
    println!(
        "{}",
        json!({"list_us":list,"resume_us":first,"attached_us":warm})
    );
}

fn javascript<R: std::io::BufRead, W: std::io::Write>(
    pipe: &mut pipe::Pipe<R, W>,
    home: &Value,
    origin: &str,
    profile: &str,
    fresh: bool,
) {
    use std::{
        fs,
        io::{BufRead, Write},
        os::unix::net::{UnixListener, UnixStream},
        path::PathBuf,
    };
    let mut agent = agent::Agent::open(profile.as_ref()).unwrap();
    let socket =
        PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap()).join("test-agent.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let stages: &[&str] = if fresh {
        &["first", "second", "save"]
    } else {
        &["resume", "returned"]
    };
    for &stage in stages {
        let script = if matches!(stage, "first" | "second") {
            "tests/chromium_agent.mjs"
        } else {
            "tests/chromium_reconnect.mjs"
        };
        let mut client = Command::new("node")
            .arg("src/agent.mjs")
            .env("OMASPACES_SOCKET", &socket)
            .env("OMA_TEST_ORIGIN", origin)
            .env("OMA_BATCH_READS", "1")
            .env("OMA_TEST_STAGE", stage)
            .stdin(fs::File::open(script).unwrap())
            .spawn()
            .unwrap();
        let wake = socket.clone();
        let done = std::thread::spawn(move || {
            let status = client.wait().unwrap();
            let _ = UnixStream::connect(wake);
            status
        });
        loop {
            let (mut stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            if BufReader::new(&stream).read_line(&mut line).unwrap() == 0 {
                break;
            }
            let msg: Value = serde_json::from_str(&line).unwrap();
            let response = match agent.request(pipe, &msg) {
                Ok(result) => json!({"result":result}),
                Err(error) => json!({"error":error}),
            };
            writeln!(stream, "{response}").unwrap();
        }
        assert!(done.join().unwrap().success());
        if stage == "resume" {
            let targets = pipe.send("Target.getTargets", json!({}), "").unwrap();
            let saved = targets["targetInfos"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|t| t["url"].as_str())
                .filter(|u| u.starts_with(&format!("{origin}/saved/")))
                .collect::<Vec<_>>();
            assert_eq!(saved, [format!("{origin}/saved/notes")]);
            agent
                .show_pending(&mut |m, p, s| pipe.send(m, p, s), 2)
                .unwrap();
        }
        if matches!(stage, "first" | "resume") {
            // Simulate the user's explicit return between two independent clients.
            pipe.send("Target.activateTarget", json!({"targetId":home}), "")
                .unwrap();
            agent
                .give_back(&mut |m, p, s| pipe.send(m, p, s), if fresh { 1 } else { 2 })
                .unwrap();
        }
    }
    fs::remove_file(socket).unwrap();
}
