// One foreground controller owns the browser pipe for the lifetime of a profile.
use crate::{agent::Agent, pipe::Pipe};
use serde_json::json;
use std::{
    env, fs,
    io::{self, BufRead, BufReader, Write},
    os::unix::{
        net::{UnixListener, UnixStream},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

struct Socket(PathBuf);
impl Drop for Socket {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

enum Event {
    Client(UnixStream, String),
    User(String),
    Exit(io::Result<std::process::ExitStatus>),
}

struct Waiting {
    id: u64,
    deadline: Instant,
    stream: UnixStream,
}

// Sleep until either a controller event or the first client deadline.
fn next_event(rx: &mpsc::Receiver<Event>, waiting: &mut Vec<Waiting>) -> Option<Event> {
    loop {
        let now = Instant::now();
        waiting.retain_mut(|w| {
            if w.deadline > now {
                return true;
            }
            let _ = writeln!(w.stream, "{}", json!({"error":"Still under human control"}));
            false
        });
        let Some(deadline) = waiting.iter().map(|w| w.deadline).min() else {
            return rx.recv().ok();
        };
        match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(event) => return Some(event),
            Err(mpsc::RecvTimeoutError::Disconnected) => return None,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
        }
    }
}

pub fn socket_path(name: &str) -> io::Result<PathBuf> {
    Ok(
        PathBuf::from(env::var_os("XDG_RUNTIME_DIR").ok_or(io::ErrorKind::NotFound)?)
            .join(format!("omaspaces-chromium-{name}.sock")),
    )
}

pub type BrowserPipe = Pipe<BufReader<std::process::ChildStdout>, std::process::ChildStdin>;

pub fn launch_pipe(cmd: &Command) -> io::Result<(std::process::Child, BrowserPipe)> {
    // Chromium reads commands on fd 3 and sends replies on fd 4.
    let mut child = Command::new("bash")
        .args([
            "-c",
            r#"exec 3<&0 4>&1 </dev/null >/dev/null
exec "$@""#,
            "omaspaces",
        ])
        .arg(cmd.get_program())
        .args(cmd.get_args())
        .envs(cmd.get_envs().filter_map(|(k, v)| v.map(|v| (k, v))))
        .args(["--no-first-run", "--remote-debugging-pipe"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let pipe = Pipe::new(
        BufReader::new(child.stdout.take().unwrap()),
        child.stdin.take().unwrap(),
    );
    Ok((child, pipe))
}

pub fn run(mode: &str, name: &str, profile: &Path, mut cmd: Command) -> io::Result<()> {
    let path = socket_path(name)?;
    if mode == "nodejs" {
        return Err(Command::new("node")
            .args([
                "--input-type=module",
                "-e",
                include_str!("../src/agent.mjs"),
            ])
            .env("OMASPACES_PROFILE", name)
            .env("OMASPACES_SOCKET", path)
            .env("OMA_BATCH_READS", "1")
            .env("OMA_CONTROL_EVENTS", "1")
            .exec());
    }
    fs::create_dir_all(profile)?;
    let lock = fs::File::create(profile.join("omaspaces-controller.lock"))?;
    lock.try_lock()
        .map_err(|_| io::Error::other("Controller already running"))?;
    let mut agent = Agent::open(profile).map_err(io::Error::other)?;
    if path.exists() {
        if UnixStream::connect(&path).is_ok() {
            return Err(io::Error::other("Profile socket already in use"));
        }
        fs::remove_file(&path)?;
    }
    let listener = UnixListener::bind(&path)?;
    let _socket = Socket(path);
    let (mut child, mut pipe) = launch_pipe(cmd.arg("about:blank"))?;
    let (tx, rx) = mpsc::channel();
    let exit = tx.clone();
    thread::spawn(move || {
        let _ = exit.send(Event::Exit(child.wait()));
    });
    let started = std::time::Instant::now();
    loop {
        let targets = pipe
            .send("Target.getTargets", json!({}), "")
            .map_err(io::Error::other)?;
        if let Some(id) = targets["targetInfos"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|t| t["type"] == "page" && t["url"] == "about:blank")
            .and_then(|t| t["targetId"].as_str())
        {
            agent.set_landing(id.into());
            break;
        }
        if started.elapsed() > Duration::from_secs(15) {
            return Err(io::Error::other("Missing initial tab"));
        }
        thread::sleep(Duration::from_millis(10));
    }
    let user = tx.clone();
    thread::spawn(move || {
        for line in io::stdin().lines().map_while(Result::ok) {
            if user.send(Event::User(line)).is_err() {
                break;
            }
        }
    });
    thread::spawn(move || {
        for stream in listener.incoming().map_while(Result::ok) {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut line = String::new();
            if BufReader::new(&stream).read_line(&mut line).is_ok()
                && !line.is_empty()
                && tx.send(Event::Client(stream, line)).is_err()
            {
                break;
            }
        }
    });
    println!("Ready {name}. Commands: list, show ID, return ID, quit");
    let mut waiting = Vec::new();
    while let Some(event) = next_event(&rx, &mut waiting) {
        match event {
            Event::Exit(status) => {
                return if status?.success() {
                    Ok(())
                } else {
                    Err(io::Error::other("Browser failed"))
                };
            }
            Event::Client(mut stream, line) => {
                let msg = serde_json::from_str::<serde_json::Value>(&line);
                let response = match msg {
                    Err(e) => json!({"error":e.to_string()}),
                    Ok(msg) => match agent.request(&mut pipe, &msg) {
                        Ok(result)
                            if msg["op"] == "control"
                                && result == false
                                && msg["waitMs"].is_u64() =>
                        {
                            let duration = Duration::from_millis(
                                msg["waitMs"].as_u64().unwrap().min(86_400_000),
                            );
                            waiting.push(Waiting {
                                id: msg["id"].as_u64().unwrap(),
                                deadline: Instant::now() + duration,
                                stream,
                            });
                            continue;
                        }
                        Ok(result) => json!({"result":result}),
                        Err(error) => json!({"error":error}),
                    },
                };
                let _ = writeln!(stream, "{response}");
            }
            Event::User(line) => {
                let mut send = |m: &str, p, s: &str| pipe.send(m, p, s);
                let result = match line.split_whitespace().collect::<Vec<_>>().as_slice() {
                    ["quit"] => pipe.send("Browser.close", json!({}), ""),
                    ["list"] => agent.request(&mut pipe, &json!({"op":"list"})),
                    [op @ ("show" | "return"), id] => id
                        .parse()
                        .map_err(|_| "Invalid task ID".to_string())
                        .and_then(|id| {
                            if *op == "show" {
                                agent.show_pending(&mut send, id)
                            } else {
                                agent.give_back(&mut send, id)?;
                                let now = Instant::now();
                                waiting.retain_mut(|w| {
                                    if w.id != id {
                                        return true;
                                    }
                                    let reply = if w.deadline > now {
                                        json!({"result":true})
                                    } else {
                                        json!({"error":"Still under human control"})
                                    };
                                    let _ = writeln!(w.stream, "{reply}");
                                    false
                                });
                                Ok(())
                            }
                        })
                        .map(|_| json!(true)),
                    _ => Err("Expected list, show ID, return ID or quit".into()),
                };
                match result {
                    Ok(value) => println!("{value}"),
                    Err(e) => eprintln!("{e}"),
                }
            }
        }
    }
    Err(io::Error::other("Controller stopped"))
}
