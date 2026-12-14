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

// The JS client groups several page labels under one ownership decision.
pub struct SavedSpace {
    pub name: String,
    pub pages: BTreeMap<String, String>,
    pub manual: Option<String>,
}

pub fn spaces(profile: &Path) -> Result<(PathBuf, Vec<SavedSpace>), String> {
    let file = profile.join("omaspaces-spaces-v1.json");
    let rows: Vec<Value> = match fs::read(&file) {
        Ok(raw) => serde_json::from_slice(&raw).map_err(|e| e.to_string())?,
        Err(e) if e.kind() == ErrorKind::NotFound => vec![],
        Err(e) => return Err(e.to_string()),
    };
    let mut result = Vec::new();
    for mut row in rows {
        let name = row["name"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or("Missing space name")?
            .to_owned();
        let pages: BTreeMap<String, String> =
            serde_json::from_value(row["pages"].take()).map_err(|e| e.to_string())?;
        let manual: Option<String> =
            serde_json::from_value(row.get("manual").ok_or("Missing ownership")?.clone())
                .map_err(|e| e.to_string())?;
        if pages.is_empty()
            || pages
                .iter()
                .any(|(key, url)| key.is_empty() || (!web(url) && url != "about:blank"))
            || manual
                .as_ref()
                .is_some_and(|label| !pages.contains_key(label))
        {
            return Err("Invalid saved space".into());
        }
        result.push(SavedSpace {
            name,
            pages,
            manual,
        });
    }
    Ok((file, result))
}
