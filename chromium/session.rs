// Read the current web URLs only. Format references live in Chromium's
// components/sessions/core/{command_storage_backend,session_service_commands}.cc.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    io::Read,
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

fn latest(profile: &Path) -> io::Result<fs::File> {
    let mut newest = None;
    // Chromium 159 stores encrypted sessions separately. Prefer them on a tie.
    for folder in ["Sessions", "Sessions_Encrypted"] {
        let entries = match fs::read_dir(profile.join(folder)) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        for entry in entries {
            let entry = entry?;
            if let Some(timestamp) = entry
                .file_name()
                .to_str()
                .and_then(|s| s.strip_prefix("Session_"))
                .and_then(|s| s.parse::<u64>().ok())
            {
                newest = newest.max(Some((timestamp, folder, entry.path())));
            }
        }
    }
    let (_, _, path) = newest
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "No saved Chromium session"))?;
    fs::File::open(path)
}

const ALTERNATIVE: &str = "Export tab URLs to a text file.";

fn header(file: &mut fs::File) -> io::Result<(&'static str, Option<i32>)> {
    let mut bytes = Vec::with_capacity(8);
    file.take(8).read_to_end(&mut bytes)?;
    if bytes.starts_with(b"SNSS") {
        Ok(("SNSS", number(&bytes, 4).ok()))
    } else {
        Ok(("unknown", None))
    }
}

fn rejection(version: i32) -> Option<&'static str> {
    match version {
        3 => None,
        5 => Some("encrypted"),
        _ => Some("unsupported"),
    }
}

pub fn status(profile: &Path) -> io::Result<Value> {
    let (format, version, state, alternative) = match latest(profile) {
        Ok(mut file) => {
            let (format, version) = header(&mut file)?;
            let (state, alternative) = match version {
                None => ("invalid", None),
                Some(v) => match rejection(v) {
                    None => ("supported", None),
                    Some(reason) => (reason, Some(ALTERNATIVE)),
                },
            };
            (format, version, state, alternative)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => ("unknown", None, "missing", None),
        Err(e) => return Err(e),
    };
    Ok(json!({"format":format, "version":version, "status":state, "alternative":alternative}))
}

fn commands(profile: &Path) -> io::Result<Vec<u8>> {
    let mut file = latest(profile)?;
    let version = header(&mut file)?.1.ok_or_else(invalid)?;
    if let Some(reason) = rejection(version) {
        return Err(io::Error::other(format!(
            "Chromium session v{version} is {reason}. {ALTERNATIVE}"
        )));
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    Ok(bytes)
}

pub enum Source<'a> {
    Profile(&'a Path),
    Urls(&'a Path),
}

impl Source<'_> {
    fn read(&self) -> io::Result<Vec<u8>> {
        match self {
            Self::Profile(profile) => commands(profile),
            Self::Urls(path) => fs::read(path),
        }
    }

    fn pages<'a>(&self, bytes: &'a [u8]) -> io::Result<Vec<Page<'a>>> {
        if matches!(self, Self::Profile(_)) {
            return parse(bytes);
        }
        let text =
            std::str::from_utf8(bytes).map_err(|_| io::Error::other("Expected UTF-8 URLs"))?;
        let mut pages = Vec::new();
        for (line, value) in text.trim_start_matches('\u{feff}').lines().enumerate() {
            let url = value.trim();
            if url.is_empty() {
                continue;
            }
            if !crate::checkpoints::web(url)
                || url.chars().any(|c| c.is_whitespace() || c.is_control())
                || url
                    .split_once("://")
                    .is_none_or(|(_, rest)| rest.is_empty() || rest.starts_with(['/', '?', '#']))
            {
                return Err(io::Error::other(format!(
                    "Expected a web URL on line {}",
                    line + 1
                )));
            }
            let index = i32::try_from(pages.len()).map_err(|_| invalid())?;
            pages.push(Page {
                window: 1,
                index,
                id: index,
                url,
            });
        }
        if pages.is_empty() {
            return Err(io::Error::other("Empty URL list"));
        }
        Ok(pages)
    }

    pub fn inspect(&self) -> io::Result<Vec<Value>> {
        let bytes = self.read()?;
        let mut rows = self.pages(&bytes)?;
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

    pub fn select(&self, tokens: &[&str]) -> io::Result<Vec<String>> {
        // Both parsers return rows in ID order. Only hash the requested tabs.
        let bytes = self.read()?;
        let rows = self.pages(&bytes)?;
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_header_controls_status_and_import() -> io::Result<()> {
        let profile =
            std::env::temp_dir().join(format!("omaspaces-session-{}", std::process::id()));
        fs::create_dir(&profile)?;
        let sessions = profile.join("Sessions");
        let missing =
            json!({"format":"unknown","version":null,"status":"missing","alternative":null});
        assert_eq!(status(&profile)?, missing);
        fs::create_dir(&sessions)?;
        assert_eq!(status(&profile)?, missing);
        fs::write(sessions.join("Session_9"), b"SNSS\x03\0\0\0\x01\0\xff")?;
        assert!(Source::Profile(&profile).inspect()?.is_empty());
        let newest = sessions.join("Session_10");
        for (version, state) in [(5_i32, "encrypted"), (42, "unsupported")] {
            let header = [b"SNSS".as_slice(), &version.to_le_bytes()].concat();
            fs::write(&newest, header)?;
            let report = status(&profile)?;
            assert_eq!(
                report,
                json!({"format":"SNSS","version":version,"status":state,"alternative":ALTERNATIVE})
            );
            for error in [
                Source::Profile(&profile).inspect().unwrap_err(),
                Source::Profile(&profile).select(&[]).unwrap_err(),
            ] {
                let message = error.to_string();
                assert!(message.contains(state));
                assert!(message.contains(&format!("v{version}")));
                assert!(message.contains("Export tab URLs to a text file"));
            }
        }
        fs::write(&newest, b"SNSS\x03\0\0\0broken")?;
        assert_eq!(
            status(&profile)?,
            json!({"format":"SNSS","version":3,"status":"supported","alternative":null})
        );
        assert!(Source::Profile(&profile).inspect().is_err());
        for (bytes, format) in [
            (b"SNSS\x03".as_slice(), "SNSS"),
            (b"junk\x03\0\0\0", "unknown"),
        ] {
            fs::write(&newest, bytes)?;
            assert_eq!(
                status(&profile)?,
                json!({"format":format,"version":null,"status":"invalid","alternative":null})
            );
        }
        fs::remove_dir_all(profile)
    }
}
