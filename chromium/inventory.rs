// Profile discovery never runs on normal browser startup.
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, io, path::Path};

fn read(file: &Path) -> io::Result<Value> {
    match fs::read(file) {
        Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Value::Null),
        Err(e) => Err(e),
    }
}

pub fn profiles(config: &Path) -> io::Result<Value> {
    let mut list = Vec::new();
    for browser in ["google-chrome", "chromium"] {
        let root = config.join(browser);
        let state = read(&root.join("Local State"))?;
        if let Some(profiles) = state
            .pointer("/profile/info_cache")
            .and_then(Value::as_object)
        {
            for (dir, props) in profiles {
                if Path::new(dir)
                    .file_name()
                    .is_none_or(|name| name != dir.as_str())
                {
                    continue;
                }
                let path = root.join(dir);
                if path.is_dir() {
                    list.push(
                        json!({"browser":browser,"profile":dir,"name":props["name"],"path":path}),
                    );
                }
            }
        }
    }
    let root = config.join("omaspaces-chromium");
    if root.is_dir() {
        for entry in fs::read_dir(root)? {
            let entry = entry?;
            let path = entry.path().join("Default");
            if path.is_dir() {
                list.push(json!({"browser":"omaspaces-chromium","profile":entry.file_name().to_string_lossy(),"path":path}));
            }
        }
    }
    list.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
    Ok(Value::Array(list))
}

pub fn store_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|c| (b'a'..=b'p').contains(&c))
}

pub fn inspect(profile: &Path) -> io::Result<Value> {
    if !profile.is_dir() {
        return Err(io::Error::other("expected an existing profile folder"));
    }
    let mut found = BTreeMap::new();
    for file in ["Preferences", "Secure Preferences"] {
        let prefs = read(&profile.join(file))?;
        let Some(settings) = prefs
            .pointer("/extensions/settings")
            .and_then(Value::as_object)
        else {
            continue;
        };
        for (id, info) in settings {
            if !store_id(id) {
                continue;
            }
            // Chromium extensions/common/mojom/manifest.mojom ManifestLocation.
            let source = match info["location"].as_u64() {
                Some(4 | 8) => "unpacked",
                Some(7 | 9) => "managed",
                Some(5 | 10) => continue,
                Some(1)
                    if info["from_webstore"] == true
                        && info["was_installed_by_default"] != true =>
                {
                    "store"
                }
                _ => "other",
            };
            let disabled = info["state"] == 0
                || info["disable_reasons"]
                    .as_array()
                    .is_some_and(|r| !r.is_empty())
                || info["disable_reasons"].as_u64().unwrap_or_default() != 0;
            let mut item = json!({"id":id,"name":info["manifest"]["name"],"source":source,"disabled":disabled});
            if source == "unpacked" {
                item["directory"] = info["path"].clone();
            }
            found.insert(id.clone(), item);
        }
    }
    Ok(
        json!({"bookmarks":profile.join("Bookmarks").is_file(),"extensions":found.into_values().collect::<Vec<_>>()}),
    )
}
