// Directory presence is only a preview. Never open a database or enumerate its files.
use crate::inventory;
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, io, path::Path};

fn directory(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => Ok(true),
        Ok(_) => Err(io::Error::other(
            "expected a storage directory without symlinks",
        )),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

fn storage(profile: &Path, id: &str) -> io::Result<Vec<&'static str>> {
    let mut found = Vec::new();
    for folder in [
        "Local Extension Settings",
        "IndexedDB",
        "Sync Extension Settings",
    ] {
        let root = profile.join(folder);
        if !directory(&root)? {
            continue;
        }
        let present = if folder == "IndexedDB" {
            let origin = format!("chrome-extension_{id}_0.indexeddb");
            directory(&root.join(format!("{origin}.leveldb")))?
                || directory(&root.join(format!("{origin}.blob")))?
        } else {
            directory(&root.join(id))?
        };
        if present {
            found.push(folder);
        }
    }
    Ok(found)
}

pub fn inspect(source: &Path, dest: &Path) -> io::Result<Value> {
    let from = inventory::extensions(source)?;
    let to = inventory::extensions(dest)?;
    let installed: BTreeMap<_, _> = to
        .iter()
        .map(|item| (item["id"].as_str().unwrap(), &item["source"]))
        .collect();
    let mut extensions = Vec::new();
    for item in &from {
        let id = item["id"].as_str().unwrap();
        let target = installed.get(id).copied();
        let src = storage(source, id)?;
        let dst = storage(dest, id)?;
        let conflicts: Vec<_> = src.iter().filter(|folder| dst.contains(folder)).collect();
        let status = match (item["source"].as_str(), target.and_then(Value::as_str)) {
            (Some("managed"), _) | (_, Some("managed")) => "skip-managed",
            (Some("unpacked"), _) | (_, Some("unpacked")) => "skip-unpacked",
            (Some("store"), None) => "not-installed",
            (Some("store"), Some("store")) if src.is_empty() => "no-data",
            (Some("store"), Some("store")) if !conflicts.is_empty() => "conflict",
            (Some("store"), Some("store")) => "ready",
            _ => "skip-other",
        };
        extensions.push(json!({
            "id": id, "name": item["name"], "source": item["source"],
            "destinationSource": target, "status": status,
            "sourceStorage": src, "destinationStorage": dst, "conflicts": conflicts,
        }));
    }
    Ok(json!({"extensions": extensions}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        os::unix::fs::symlink,
        path::PathBuf,
        sync::atomic::{AtomicUsize, Ordering},
    };

    struct Profiles(PathBuf);

    impl Drop for Profiles {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    fn profiles() -> (Profiles, PathBuf, PathBuf) {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "extension-plan-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let src = root.join("source");
        let dst = root.join("destination");
        fs::create_dir(&src).unwrap();
        fs::create_dir(&dst).unwrap();
        (Profiles(root), src, dst)
    }

    fn install(profile: &Path, locations: &[u8]) {
        let mut settings = json!({});
        for (index, location) in locations.iter().enumerate() {
            let id = char::from(b'a' + index as u8).to_string().repeat(32);
            settings[id] = json!({"location": location, "from_webstore": true});
        }
        fs::write(
            profile.join("Secure Preferences"),
            json!({"extensions":{"settings":settings}}).to_string(),
        )
        .unwrap();
    }

    #[test]
    fn distinguishes_installation_types_on_both_sides() {
        let (_root, src, dst) = profiles();
        install(&src, &[4, 8, 7, 9, 2, 1, 1, 1, 1, 1]);
        install(&dst, &[1, 1, 1, 1, 1, 4, 9, 2, 1]);
        let plan = inspect(&src, &dst).unwrap();
        let statuses: Vec<_> = plan["extensions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["status"].as_str().unwrap())
            .collect();
        assert_eq!(
            statuses,
            [
                "skip-unpacked",
                "skip-unpacked",
                "skip-managed",
                "skip-managed",
                "skip-other",
                "skip-unpacked",
                "skip-managed",
                "skip-other",
                "no-data",
                "not-installed"
            ]
        );
    }

    #[test]
    fn reports_only_matching_origins_and_leaves_existing_data_alone() {
        let (_root, src, dst) = profiles();
        install(&src, &[1]);
        install(&dst, &[1]);
        let id = "a".repeat(32);
        let local = Path::new("Local Extension Settings").join(&id);
        let sync = Path::new("Sync Extension Settings").join(&id);
        let origin = format!("IndexedDB/chrome-extension_{id}_0.indexeddb");
        fs::create_dir_all(src.join(&local)).unwrap();
        fs::create_dir_all(src.join(&sync)).unwrap();
        fs::create_dir_all(src.join(format!("{origin}.leveldb"))).unwrap();
        fs::create_dir_all(dst.join("IndexedDB/https_example.org_0.indexeddb.leveldb")).unwrap();
        let plan = inspect(&src, &dst).unwrap();
        let row = &plan["extensions"][0];
        assert_eq!(row["status"], "ready");
        assert_eq!(
            row["sourceStorage"],
            json!([
                "Local Extension Settings",
                "IndexedDB",
                "Sync Extension Settings"
            ])
        );
        assert!(!dst.join(&local).exists());
        fs::create_dir_all(dst.join(&local)).unwrap();
        fs::create_dir_all(dst.join(format!("{origin}.blob"))).unwrap();
        let marker = dst.join(&local).join("CURRENT");
        fs::write(&marker, b"private marker").unwrap();
        let plan = inspect(&src, &dst).unwrap();
        let row = &plan["extensions"][0];
        assert_eq!(row["status"], "conflict");
        assert_eq!(
            row["conflicts"],
            json!(["Local Extension Settings", "IndexedDB"])
        );
        assert!(!plan.to_string().contains("private marker"));
        assert_eq!(fs::read(marker).unwrap(), b"private marker");
        assert!(!dst.join(sync).exists());
    }

    #[test]
    fn missing_installation_does_not_hide_leftover_sync_data() {
        let (_root, src, dst) = profiles();
        install(&src, &[1]);
        let sync = Path::new("Sync Extension Settings").join("a".repeat(32));
        fs::create_dir_all(src.join(&sync)).unwrap();
        fs::create_dir_all(dst.join(&sync)).unwrap();
        let plan = inspect(&src, &dst).unwrap();
        let row = &plan["extensions"][0];
        assert_eq!(row["status"], "not-installed");
        assert_eq!(row["conflicts"], json!(["Sync Extension Settings"]));
    }

    #[test]
    fn rejects_symlinks_instead_of_reporting_an_empty_destination() {
        let (_root, src, dst) = profiles();
        install(&src, &[1]);
        symlink(&src, dst.join("IndexedDB")).unwrap();
        assert!(inspect(&src, &dst).is_err());
    }
}
