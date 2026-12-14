use serde_json::{Value, json};
use std::{
    env,
    io::{BufRead, BufReader, Write},
    os::unix::{net::UnixStream, process::CommandExt},
    process::Command,
    time::Duration,
};

fn request(mut socket: UnixStream, msg: Value) -> Result<Value, Box<dyn std::error::Error>> {
    socket.set_read_timeout(Some(Duration::from_secs(35)))?;
    writeln!(socket, "{msg}")?;
    let mut line = String::new();
    BufReader::new(socket).read_line(&mut line)?;
    let reply: Value = serde_json::from_str(&line)?;
    if let Some(err) = reply["error"].as_str() {
        return Err(err.to_owned().into());
    }
    Ok(reply["result"].clone())
}

fn raise_profile(socket: &str) {
    if env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some()
        && let Ok(stream) = UnixStream::connect(socket)
        && let Ok(value) = request(stream, json!({"op":"pid"}))
        && let Some(pid) = value.as_u64()
    {
        let _ = Command::new("hyprctl")
            .args(["dispatch", &format!("hl.dsp.focus({{window='pid:{pid}'}})")])
            .output();
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let input: Vec<_> = env::args().skip(1).collect();
    let args = match input.as_slice() {
        [cmd, browser, action]
            if cmd == "run"
                && browser == "ego-browser"
                && matches!(action.as_str(), "skill" | "nodejs") =>
        {
            &input[2..]
        }
        _ => input.as_slice(),
    };
    if args == ["skill"] {
        print!("{}", include_str!("../skills/omaspaces/SKILL.md"));
        return Ok(());
    }
    if args == ["--help"] {
        println!(
            "omaspaces [URL | skill | nodejs | rpc | list | new [NAME] | rename ID NAME | show ID [LABEL] | waiting | focus | settings | tabs vertical|horizontal]\nOMASPACES_PROFILE selects one local profile (default: personal)."
        );
        return Ok(());
    }
    let profile = env::var("OMASPACES_PROFILE").unwrap_or_else(|_| "personal".into());
    if profile.is_empty()
        || profile.len() > 32
        || !profile
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-')
    {
        return Err("invalid profile name".into());
    }
    let socket = format!("{}/omaspaces-{profile}.sock", env::var("XDG_RUNTIME_DIR")?);
    if args == ["nodejs"] {
        return Err(Command::new("node")
            .args(["--input-type=module", "-e", include_str!("agent.mjs")])
            .env("OMASPACES_SOCKET", socket)
            .env("OMASPACES_PROFILE", profile)
            .exec()
            .into());
    }
    if args == ["rpc"] {
        for line in std::io::stdin().lock().lines() {
            let out = request(UnixStream::connect(&socket)?, serde_json::from_str(&line?)?)?;
            println!("{out}");
        }
        return Ok(());
    }
    if args == ["focus"]
        && let Ok(stream) = UnixStream::connect(&socket)
    {
        request(stream, json!({"op":"focus"}))?;
        raise_profile(&socket);
        return Ok(());
    }
    let args = if args == ["focus"] { &[][..] } else { args };
    let command = match args {
        [cmd] if matches!(cmd.as_str(), "list" | "waiting" | "settings") => Some(json!({"op":cmd})),
        [cmd, value] if cmd == "tabs" && matches!(value.as_str(), "vertical" | "horizontal") => {
            Some(json!({"op":"tabs","vertical":value=="vertical"}))
        }
        [cmd] if cmd == "new" => Some(json!({"op":"create","durable":true})),
        [cmd, name] if cmd == "new" => Some(json!({"op":"create","name":name,"durable":true})),
        [cmd, id, name] if cmd == "rename" => {
            Some(json!({"op":"rename","id":id.parse::<u64>()?,"name":name}))
        }
        [cmd, id, rest @ ..] if cmd == "show" && rest.len() <= 1 => {
            Some(json!({"op":"show","id":id.parse::<u64>()?,"label":rest.first()}))
        }
        _ => None,
    };
    if let Some(msg) = command {
        let result = request(UnixStream::connect(&socket)?, msg)?;
        if matches!(args[0].as_str(), "settings" | "waiting" | "show") {
            raise_profile(&socket);
        }
        println!("{result}");
        return Ok(());
    }
    if args.len() > 1
        || args.first().is_some_and(|url| {
            !["http://", "https://", "about:blank"]
                .iter()
                .any(|prefix| url.starts_with(prefix))
        })
    {
        return Err("expected one URL, skill or nodejs".into());
    }
    let url = args.first().map_or("about:blank", String::as_str);
    if let Ok(stream) = UnixStream::connect(&socket) {
        request(stream, json!({"op":"open","arg":url}))?;
        return Ok(());
    }
    let engine = env::current_exe()?.with_file_name("omaspaces-cef");
    Err(Command::new(engine)
        .args([
            "--ozone-platform=wayland",
            "--class=omaspaces",
            "--name=omaspaces",
        ])
        .env("CHROME_DEVEL_SANDBOX", "/usr/lib/cef/chrome-sandbox")
        .env("OMASPACES_PROFILE", profile)
        .env("OMASPACES_SOCKET", socket)
        .env("OMASPACES_URL", url)
        .env(
            "OMASPACES_DEFAULT_START",
            if args.is_empty() { "1" } else { "0" },
        )
        .exec()
        .into())
}
