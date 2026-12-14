// One request to the same controller used by the JavaScript client.
use serde_json::{Value, json};
use std::{
    io::{self, Write},
    os::unix::net::UnixStream,
    time::Duration,
};

fn request(args: &[String]) -> io::Result<Value> {
    let args = args.iter().map(String::as_str).collect::<Vec<_>>();
    let id = |s: &str| {
        s.parse::<u64>()
            .map_err(|_| io::Error::other("Expected numeric task ID"))
    };
    Ok(match args.as_slice() {
        [
            mode @ ("import-tabs" | "import-urls"),
            name,
            path,
            tokens @ ..,
        ] if !tokens.is_empty() => {
            let saved: Vec<String>;
            let selected;
            let tokens = if let ["--selection", file] = tokens {
                saved = serde_json::from_slice(&std::fs::read(file)?)?;
                if saved.is_empty() {
                    return Err(io::Error::other("Empty tab selection"));
                }
                selected = saved.iter().map(String::as_str).collect::<Vec<_>>();
                &selected[..]
            } else {
                tokens
            };
            let path = std::path::Path::new(path);
            let input = if *mode == "import-urls" {
                crate::session::Source::Urls(path)
            } else {
                crate::session::Source::Profile(path)
            };
            let urls = input.select(tokens)?;
            json!({"op":"importTabs","name":name,"urls":urls})
        }
        ["read", pairs @ ..] if matches!(pairs.len(), 2 | 4 | 6 | 8) => {
            let mut pages = Vec::new();
            for pair in pairs.as_chunks::<2>().0 {
                pages.push((id(pair[0])?, pair[1]));
            }
            json!({"op":"read","pages":pages})
        }
        ["list"] => json!({"op":"list"}),
        ["wait", key, ms] => {
            json!({"op":"control","id":id(key)?,"waitMs":ms.parse::<u64>().ok().filter(|v|*v<=86_400_000).ok_or_else(||io::Error::other("Expected milliseconds up to 86400000"))?})
        }
        ["create", name] => json!({"op":"create","name":name}),
        ["create", "--durable", name] => json!({"op":"create","name":name,"durable":true}),
        [op @ ("attach" | "pages" | "control"), key] => json!({"op":op,"id":id(key)?}),
        [op @ ("snapshot" | "ax" | "handoff"), key, label] => {
            json!({"op":op,"id":id(key)?,"label":label})
        }
        [op @ ("goto" | "click"), key, label, arg] => {
            json!({"op":op,"id":id(key)?,"label":label,"arg":arg})
        }
        ["fill", key, label, arg, value] => {
            json!({"op":"fill","id":id(key)?,"label":label,"arg":arg,"value":value})
        }
        ["snapshots", key, labels @ ..] if (1..=4).contains(&labels.len()) => {
            json!({"op":"snapshots","id":id(key)?,"labels":labels})
        }
        ["finish", key, keep @ ..] => json!({"op":"finish","id":id(key)?,"keep":keep}),
        _ => {
            return Err(io::Error::other(
                "Unknown task command or arguments. Expected list, read ID PAGE [ID PAGE...], import-tabs NAME DIR TOKEN..., import-urls NAME FILE TOKEN..., create [--durable] NAME, attach|pages|control ID, wait ID MS, snapshot|ax|handoff ID PAGE, goto|click ID PAGE ARG, fill ID PAGE TARGET TEXT, snapshots ID PAGE... or finish ID [KEEP...]",
            ));
        }
    })
}

pub fn run(name: &str, args: Vec<String>) -> io::Result<()> {
    let msg = request(&args)?;
    let mut stream = UnixStream::connect(crate::controller::socket_path(name)?)
        .map_err(|e| io::Error::other(format!("Cannot reach controller for {name}: {e}")))?;
    let timeout = msg["waitMs"]
        .as_u64()
        .map(|ms| Duration::from_millis(ms + 1000))
        .unwrap_or(Duration::from_secs(30));
    stream.set_read_timeout(Some(timeout))?;
    writeln!(stream, "{msg}")?;
    let reply: Value = serde_json::from_reader(stream)?;
    if let Some(error) = reply["error"].as_str() {
        return Err(io::Error::other(error.to_owned()));
    }
    println!(
        "{}",
        reply
            .get("result")
            .ok_or_else(|| io::Error::other("Missing result"))?
    );
    Ok(())
}

#[test]
fn rejects_incomplete_commands_before_connecting() {
    for s in [
        "finish",
        "finish bad",
        "read 2 p1 3",
        "read bad p1",
        "fill 1 p1 input",
        "snapshots 1",
        "snapshots 1 a b c d e",
        "return 1",
    ] {
        assert!(request(&s.split_whitespace().map(String::from).collect::<Vec<_>>()).is_err());
    }
}
