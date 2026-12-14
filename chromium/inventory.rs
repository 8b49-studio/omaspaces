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

pub fn extensions(profile: &Path) -> io::Result<Vec<Value>> {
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
            let manifest = &info["manifest"];
            let source = match info["location"].as_u64() {
                Some(4 | 8) => "unpacked",
                Some(7 | 9) => "managed",
                Some(5 | 10) => continue,
                Some(1) if manifest.get("app").is_some() => "app",
                Some(1) if manifest.get("theme").is_some() => "theme",
                Some(1) if manifest.get("export").is_some() => "shared-module",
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
            let version = info["manifest"]["version"]
                .as_str()
                .filter(|value| !value.trim().is_empty());
            let mut item = json!({
                "id":id, "name":info["manifest"]["name"], "version":version,
                "source":source, "disabled":disabled
            });
            if source == "unpacked" {
                item["directory"] = info["path"].clone();
                if let Some(path) = info["path"]
                    .as_str()
                    .map(Path::new)
                    .filter(|p| p.is_absolute())
                {
                    item["manifestPresent"] = json!(path.join("manifest.json").is_file());
                }
            }
            found.insert(id.clone(), item);
        }
    }
    Ok(found.into_values().collect())
}

pub fn store_name(row: &Value) -> Option<&str> {
    let name = row["name"].as_str()?.trim();
    (row["source"] == "store" && !name.is_empty() && !store_id(name) && !name.starts_with("__MSG_"))
        .then_some(name)
}

// The picker needs only names and store links. Storage conflicts belong to the detailed report.
pub fn reinstall_options(source: &Path, destination: &Path) -> io::Result<Vec<Value>> {
    let installed = if destination.try_exists()? {
        extensions(destination)?
    } else {
        Vec::new()
    };
    let ids: std::collections::BTreeSet<_> = installed
        .iter()
        .filter_map(|row| row["id"].as_str())
        .collect();
    let mut options = Vec::new();
    for row in extensions(source)? {
        let Some(name) = store_name(&row) else {
            continue;
        };
        let id = row["id"].as_str().unwrap();
        if !ids.contains(id) {
            options.push(json!({"name": name, "id": id, "disabled": row["disabled"]}));
        }
    }
    Ok(options)
}

pub fn inspect(profile: &Path) -> io::Result<Value> {
    let extensions = extensions(profile)?;
    let bookmarks = profile.join("Bookmarks");
    let history = crate::history::preview(profile)
        .unwrap_or_else(|e| json!({"available":false, "error":e.to_string()}));
    Ok(json!({"bookmarks":bookmarks.is_file(),
        "bookmarkCount":crate::transfer::count(&bookmarks).ok(),
        "history":history,"extensions":extensions}))
}

// Mirror components/crx_file/id_util.cc for a Linux manifest or checkout path.
// Chromium can normalize filesystem aliases, so always label this as a preview.
pub fn preview(dir: &Path, previous: Option<&str>) -> io::Result<Value> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use sha2::{Digest, Sha256};
    use std::os::unix::ffi::OsStrExt;

    if previous.is_some_and(|id| !store_id(id)) {
        return Err(io::Error::other(
            "expected an extension ID with 32 letters a-p",
        ));
    }
    let file = dir.join("manifest.json");
    if !file.is_file() {
        return Err(io::Error::other(format!("missing {}", file.display())));
    }
    let manifest = read(&file)?;
    if !manifest.is_object() {
        return Err(io::Error::other("expected a manifest object"));
    }
    let (digest, source) = match manifest.get("key") {
        Some(key) => {
            let encoded = key
                .as_str()
                .ok_or_else(|| io::Error::other("expected a manifest key string"))?;
            let bytes = STANDARD
                .decode(encoded.split_whitespace().collect::<String>())
                .map_err(|_| io::Error::other("invalid base64 manifest key"))?;
            if bytes.is_empty() {
                return Err(io::Error::other("empty manifest key"));
            }
            (Sha256::digest(bytes), "manifest-key")
        }
        None => (Sha256::digest(dir.as_os_str().as_bytes()), "path"),
    };
    let id: String = digest[..16]
        .iter()
        .flat_map(|b| [b >> 4, b & 15])
        .map(|n| char::from(b'a' + n))
        .collect();
    Ok(
        json!({"directory":dir,"name":manifest["name"],"version":manifest["version"],
        "predictedId":id,"idSource":source,"previousId":previous,
        "changed":previous.map(|old|old!=id)}),
    )
}
