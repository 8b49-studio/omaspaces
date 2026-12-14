// Read the current web URLs only. Format references live in Chromium's
// components/sessions/core/{command_storage_backend,session_service_commands}.cc.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::Path,
};

#[derive(Default)]
struct Tab<'a> {
    window: i32,
    position: i32,
    active: i32,
    history: BTreeMap<i32, &'a str>,
}

fn invalid() -> io::Error {
    io::Error::other("Incomplete or malformed Chromium session")
}

fn number(bytes: &[u8], offset: usize) -> io::Result<i32> {
    Ok(i32::from_le_bytes(
        bytes
            .get(offset..offset + 4)
            .ok_or_else(invalid)?
            .try_into()
            .unwrap(),
    ))
}

struct Page<'a> {
    window: i32,
    index: i32,
    id: i32,
    url: &'a str,
}

impl Page<'_> {
    fn token(&self) -> String {
        format!("{}-{:x}", self.id, Sha256::digest(self.url.as_bytes()))
    }
}

fn parse(mut bytes: &[u8]) -> io::Result<Vec<Page<'_>>> {
    if !bytes.starts_with(b"SNSS") {
        return Err(invalid());
    }
    if number(bytes, 4)? != 3 {
        return Err(io::Error::other(
            "Expected an unencrypted Chromium v3 session",
        ));
    }
    bytes = &bytes[8..];
    let mut marker = false;
    let mut windows = BTreeSet::new();
    let mut tabs = BTreeMap::<i32, Tab>::new();
    while !bytes.is_empty() {
        let len = u16::from_le_bytes(bytes.first_chunk().copied().ok_or_else(invalid)?) as usize;
        let (&kind, p) = bytes
            .get(2..2 + len)
            .and_then(|b| b.split_first())
            .ok_or_else(invalid)?;
        bytes = &bytes[2 + len..];
        let field = |offset| number(p, offset);
        match kind {
            0 => tabs.entry(field(4)?).or_default().window = field(0)?,
            2 => tabs.entry(field(0)?).or_default().position = field(4)?,
            6 => {
                if field(0)? as usize + 4 != p.len() {
                    return Err(invalid());
                }
                let size = usize::try_from(field(12)?).map_err(|_| invalid())?;
                let url = std::str::from_utf8(p.get(16..16 + size).ok_or_else(invalid)?)
                    .map_err(|_| invalid())?;
                tabs.entry(field(4)?)
                    .or_default()
                    .history
                    .insert(field(8)?, url);
            }
            7 => tabs.entry(field(0)?).or_default().active = field(4)?,
            9 => {
                let id = field(0)?;
                if field(4)? == 0 {
                    windows.insert(id);
                } else {
                    windows.remove(&id);
                }
            }
            16 => {
                tabs.remove(&field(0)?);
            }
            17 => {
                windows.remove(&field(0)?);
            }
            24 => {
                let tab = tabs.entry(field(0)?).or_default();
                let (start, count) = (field(4)?, field(8)?);
                if start < 0 || count <= 0 {
                    return Err(invalid());
                }
                let end = start.checked_add(count).ok_or_else(invalid)?;
                if tab.active >= end {
                    tab.active -= count;
                } else if tab.active >= start {
                    tab.active = start - 1;
                }
                let later = tab.history.split_off(&end);
                tab.history.split_off(&start);
                tab.history
                    .extend(later.into_iter().map(|(index, url)| (index - count, url)));
            }
            5 | 11 => return Err(io::Error::other("Unsupported legacy navigation record")),
            255 => marker = true,
            _ => {}
        }
    }
    if !marker {
        return Err(invalid());
    }
    let mut rows = Vec::new();
    for (id, tab) in tabs {
        if !windows.contains(&tab.window) {
            continue;
        }
        let Some(url) = tab
            .history
            .get(&tab.active)
            .filter(|url| crate::checkpoints::web(url))
        else {
            continue;
        };
        rows.push(Page {
            window: tab.window,
            index: tab.position,
            id,
            url,
        });
    }
    Ok(rows)
}

fn latest(profile: &Path) -> io::Result<Vec<u8>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(profile.join("Sessions"))? {
        let entry = entry?;
        if let Some(timestamp) = entry
            .file_name()
            .to_str()
            .and_then(|s| s.strip_prefix("Session_"))
            .and_then(|s| s.parse::<u64>().ok())
        {
            files.push((timestamp, entry.path()));
        }
    }
    let (_, path) = files
        .into_iter()
        .max()
        .ok_or_else(|| io::Error::other("No saved Chromium session"))?;
    fs::read(path)
}

pub fn inspect(profile: &Path) -> io::Result<Vec<Value>> {
    let bytes = latest(profile)?;
    let mut rows = parse(&bytes)?;
    rows.sort_unstable_by_key(|r| (r.window, r.index, r.id));
    Ok(rows
        .into_iter()
        .map(|r| {
            json!({
                "window":r.window, "index":r.index, "url":r.url, "token":r.token()
            })
        })
        .collect())
}

pub fn select(profile: &Path, tokens: &[&str]) -> io::Result<Vec<String>> {
    // parse returns BTreeMap iteration order. Only hash the requested tabs.
    let bytes = latest(profile)?;
    let rows = parse(&bytes)?;
    let mut seen = BTreeSet::new();
    let mut urls = Vec::new();
    for token in tokens {
        let row = token
            .rsplit_once('-')
            .and_then(|(id, _)| id.parse::<i32>().ok())
            .and_then(|id| rows.binary_search_by_key(&id, |row| row.id).ok())
            .map(|index| &rows[index])
            .filter(|row| row.token() == *token)
            .ok_or_else(|| io::Error::other("Session selection changed. Preview tabs again"))?;
        if seen.insert(row.url) {
            urls.push(row.url.to_owned());
        }
    }
    Ok(urls)
}
