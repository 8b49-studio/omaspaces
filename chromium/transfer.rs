// Only ordinary bookmark fields cross profiles. Never copy sync metadata.
use serde_json::{Value, json};
use std::{fs, io, path::Path};

fn invalid() -> io::Error {
    io::Error::other("invalid Chromium bookmarks")
}

fn node(value: &Value, count: &mut usize) -> io::Result<Value> {
    let name = value["name"].as_str().ok_or_else(invalid)?;
    let mut entry = match value["type"].as_str() {
        Some("url") => {
            let url = value["url"].as_str().ok_or_else(invalid)?;
            *count += 1;
            json!({"name":name,"type":"url","url":url})
        }
        Some("folder") => {
            let children = value["children"]
                .as_array()
                .ok_or_else(invalid)?
                .iter()
                .map(|child| node(child, count))
                .collect::<io::Result<Vec<_>>>()?;
            json!({"name":name,"type":"folder","children":children})
        }
        _ => return Err(invalid()),
    };
    for key in ["id", "guid", "date_added", "date_modified"] {
        if let Some(s) = value[key].as_str() {
            entry[key] = json!(s);
        }
    }
    Ok(entry)
}

pub fn count(file: &Path) -> io::Result<usize> {
    fn urls(entry: &Value) -> io::Result<usize> {
        match entry["type"].as_str() {
            Some("url") if entry["url"].is_string() => Ok(1),
            Some("folder") => entry["children"]
                .as_array()
                .ok_or_else(invalid)?
                .iter()
                .try_fold(0, |total, child| Ok(total + urls(child)?)),
            _ => Err(invalid()),
        }
    }
    let data: Value = serde_json::from_slice(&fs::read(file)?)?;
    if data["version"] != 1 {
        return Err(invalid());
    }
    ["bookmark_bar", "other", "synced"]
        .iter()
        .try_fold(0, |total, key| Ok(total + urls(&data["roots"][key])?))
}

fn bookmarks(file: &Path) -> io::Result<(Vec<u8>, usize)> {
    let data: Value = serde_json::from_slice(&fs::read(file)?)?;
    if data["version"] != 1 {
        return Err(invalid());
    }
    let mut out = json!({"version":1,"roots":{}});
    let mut count = 0;
    for key in ["bookmark_bar", "other", "synced"] {
        let root = &data["roots"][key];
        if root["type"] != "folder" {
            return Err(invalid());
        }
        out["roots"][key] = node(root, &mut count)?;
    }
    Ok((serde_json::to_vec(&out)?, count))
}

pub fn run(root: &Path, op: &str, file: &Path) -> io::Result<()> {
    let profile = root.join("Default");
    let importing = op == "import-bookmarks";
    let local = profile.join("Bookmarks");
    let (data, count) = bookmarks(if importing { file } else { &local })?;
    if importing {
        fs::create_dir_all(root.parent().ok_or_else(invalid)?)?;
        // Reserve a fresh user-data directory, including on concurrent retries.
        fs::create_dir(root)?;
        fs::create_dir(&profile)?;
    }
    let destination = if importing { &local } else { file };
    use io::Write;
    let mut output = fs::File::create_new(destination)?;
    output.write_all(&data)?;
    output.sync_all()?;
    println!("{}", json!({"operation":op,"bookmarks":count}));
    Ok(())
}
