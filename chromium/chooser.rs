// The chooser has its own disposable browser. Only the validated IDs cross
// into the named profile, which never needs a debugging connection.
use crate::controller::{BrowserPipe, launch_pipe};
use serde_json::json;
use std::{
    fs, io,
    process::Command,
    time::{Duration, Instant},
};

fn selection(pipe: &mut BrowserPipe, url: &str) -> Result<Vec<String>, String> {
    let start = Instant::now();
    let target = loop {
        let targets = pipe.send("Target.getTargets", json!({}), "")?;
        if let Some(page) = targets["targetInfos"]
            .as_array()
            .and_then(|list| list.iter().find(|t| t["type"] == "page" && t["url"] == url))
        {
            break page["targetId"].clone();
        }
        if start.elapsed() > Duration::from_secs(15) {
            return Err("Missing chooser window".into());
        }
        std::thread::sleep(Duration::from_millis(15));
    };
    let attached = pipe.send(
        "Target.attachToTarget",
        json!({"targetId":target,"flatten":true}),
        "",
    )?;
    let session = attached["sessionId"]
        .as_str()
        .ok_or("Missing chooser session")?;
    // A target can advertise its destination before the old about:blank
    // context is replaced. Wait for the chooser document, then sleep inside
    // the browser until a decision, without polling during user input.
    let expression = format!(
        r#"(async () => {{
        if (location.href !== {}) return 'navigating';
        if (document.readyState !== 'complete')
            await new Promise(done => window.addEventListener('load', done, {{once:true}}));
        return window.omaSelection;
    }})()"#,
        json!(url)
    );
    let params = json!({"expression":expression, "awaitPromise":true, "returnByValue":true});
    loop {
        match pipe.send("Runtime.evaluate", params.clone(), session) {
            Ok(reply) if reply["result"]["value"] == "navigating" => {}
            Err(e)
                if e.contains("Execution context was destroyed")
                    || e.contains("Cannot find context") => {}
            Err(e) => return Err(e),
            Ok(reply) => {
                if !reply["exceptionDetails"].is_null() {
                    return Err(format!(
                        "Chooser script failed: {}",
                        reply["exceptionDetails"]["exception"]["description"]
                    ));
                }
                return serde_json::from_value(reply["result"]["value"].clone())
                    .map_err(|_| "No extension selection returned".into());
            }
        }
        if start.elapsed() > Duration::from_secs(15) {
            return Err("Chooser page did not load".into());
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}

pub fn choose(destination: &Command, html: String) -> io::Result<Vec<String>> {
    let tmp = Command::new("mktemp")
        .args(["-d", "/tmp/omaspaces-choose.XXXXXXXXXX"])
        .output()?;
    if !tmp.status.success() {
        return Err(io::Error::other("Cannot create chooser profile"));
    }
    let dir = std::str::from_utf8(&tmp.stdout)
        .map_err(io::Error::other)?
        .trim();
    let path = format!("{dir}/choose.html");
    let url = format!("file://{path}");
    let mut cmd = Command::new(destination.get_program());
    cmd.args(
        destination
            .get_args()
            .filter(|arg| !arg.as_encoded_bytes().starts_with(b"--user-data-dir=")),
    )
    .arg(format!("--user-data-dir={dir}"))
    .arg(format!("--app={url}"))
    .arg("--window-size=1150,760");
    let result = fs::write(path, html)
        .and_then(|_| launch_pipe(&cmd))
        .and_then(|(mut child, mut pipe)| {
            let result = selection(&mut pipe, &url);
            let _ = pipe.send("Browser.close", json!({}), "");
            let status = child.wait()?;
            match result {
                Err(e) if e == "Chromium exited" && status.success() => Ok(Vec::new()),
                other => other.map_err(io::Error::other),
            }
        });
    fs::remove_dir_all(dir)?;
    result
}
