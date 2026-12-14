// Only explicit inventory and export requests start SQLite.
use serde_json::{Value, json};
use std::{
    fs::{self, File},
    io::{self, Write},
    path::Path,
    process::Command,
};

fn query(profile: &Path) -> io::Result<Command> {
    let history = std::path::absolute(profile.join("History"))?;
    if !history.is_file() {
        return Err(io::Error::other("no History database in this profile"));
    }
    let mut cmd = Command::new("/usr/bin/sqlite3");
    cmd.args(["-batch", "-readonly", "-init", "/dev/null", "-json"])
        .arg(history);
    Ok(cmd)
}

const FROM: &str = "FROM urls WHERE hidden=0 AND (url LIKE 'http://%' OR url LIKE 'https://%')";

pub fn preview(profile: &Path) -> io::Result<Value> {
    if !profile.join("History").exists() {
        return Ok(json!({"available":false}));
    }
    let result = query(profile)?
        .arg(format!("SELECT count(*) AS urls {FROM}"))
        .output()?;
    if !result.status.success() {
        return Err(io::Error::other("could not read History"));
    }
    let rows: Value = serde_json::from_slice(&result.stdout)?;
    Ok(json!({"available":true,"urls":rows[0]["urls"]}))
}

pub fn export(profile: &Path, destination: &Path) -> io::Result<()> {
    let mut cmd = query(profile)?;
    // The History table contains one row per URL. Keep Chromium timestamps exact.
    cmd.arg(format!(
        "SELECT url,title,visit_count,typed_count,CAST(last_visit_time AS TEXT) AS last_visit_time {FROM} ORDER BY id"
    ));
    let mut file = File::create_new(destination)?;
    let result = (|| -> io::Result<()> {
        if !cmd.stdout(file.try_clone()?).status()?.success() {
            return Err(io::Error::other("history export failed"));
        }
        // The CLI prints nothing for an empty result in JSON mode.
        if file.metadata()?.len() == 0 {
            file.write_all(b"[]\n")?;
        }
        file.sync_all()
    })();
    if result.is_err() {
        let _ = fs::remove_file(destination);
    }
    result
}
