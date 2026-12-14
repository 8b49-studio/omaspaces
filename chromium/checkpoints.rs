use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

pub fn web(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

pub fn read(profile: &Path) -> Result<(PathBuf, BTreeMap<String, Value>), String> {
    let file = profile.join("omaspaces-tasks-v1.json");
    let saved: BTreeMap<String, Value> = match fs::read(&file) {
        Ok(raw) => serde_json::from_slice(&raw).map_err(|e| e.to_string())?,
        Err(e) if e.kind() == ErrorKind::NotFound => BTreeMap::new(),
        Err(e) => return Err(e.to_string()),
    };
    for (label, entry) in &saved {
        if label.is_empty()
            || !entry["url"].as_str().is_some_and(web)
            || !entry["human"].is_boolean()
        {
            return Err("Invalid task checkpoint".into());
        }
    }
    Ok((file, saved))
}
