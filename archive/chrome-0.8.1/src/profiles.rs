use crate::Result;
use serde::Serialize;
use serde_json::Value;
use std::{fs, io::Write, os::unix::fs::DirBuilderExt, path::Path};

#[derive(Serialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
}

fn valid(id: &str) -> bool {
    id != "default"
        && !id.is_empty()
        && id.len() <= 32
        && id.as_bytes()[0].is_ascii_alphanumeric()
        && id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'_'))
}

pub fn list(root: &Path) -> Result<Vec<Profile>> {
    let mut profiles = vec![];
    if !root.exists() {
        return Ok(profiles);
    }
    for entry in fs::read_dir(root)? {
        let e = entry?;
        let id = e.file_name().to_string_lossy().to_string();
        let meta = e.path().join("meta.json");
        if !e.file_type()?.is_dir() || !valid(&id) || !meta.is_file() || meta.is_symlink() {
            continue;
        }
        let data: serde_json::Value = serde_json::from_slice(&fs::read(meta)?)?;
        let name = data["name"].as_str().unwrap_or(&id).to_owned();
        profiles.push(Profile { id, name });
    }
    profiles.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
    Ok(profiles)
}

fn display_name<'a>(profiles: &[Profile], raw: &'a str, editing: Option<&str>) -> Result<&'a str> {
    let name = raw.trim();
    if name.is_empty() || name.len() > 96 || raw.chars().any(char::is_control) {
        return Err("Invalid profile name".into());
    }
    let folded = name.to_lowercase();
    if profiles
        .iter()
        .any(|p| Some(p.id.as_str()) != editing && p.name.to_lowercase() == folded)
    {
        return Err("Profile name already in use".into());
    }
    Ok(name)
}

fn write_meta(dir: &Path, meta: &impl Serialize) -> Result<()> {
    let tmp = dir.join(format!(".meta-{}", std::process::id()));
    let mut file = fs::File::create_new(&tmp)?;
    let result = (|| {
        file.write_all(&serde_json::to_vec(meta)?)?;
        file.sync_all()?;
        fs::rename(&tmp, dir.join("meta.json"))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

pub fn rename(root: &Path, id: &str, raw: &str) -> Result<Profile> {
    let profiles = list(root)?;
    if !profiles.iter().any(|p| p.id == id) {
        return Err("Unknown profile".into());
    }
    let name = display_name(&profiles, raw, Some(id))?;
    // The directory name is the permanent identity used by Chrome and live Spaces.
    let dir = root.join(id);
    let mut meta: Value = serde_json::from_slice(&fs::read(dir.join("meta.json"))?)?;
    meta.as_object_mut()
        .ok_or("Invalid profile metadata")?
        .insert("name".into(), name.into());
    write_meta(&dir, &meta)?;
    Ok(Profile {
        id: id.into(),
        name: name.into(),
    })
}

pub fn create(root: &Path, name: &str) -> Result<Profile> {
    let name = display_name(&list(root)?, name, None)?;
    let id = name
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect::<String>();
    let id = id.trim_matches('-');
    if !valid(id) {
        return Err(
            "Use a profile name with 1–32 ASCII letters or digits. Default is reserved.".into(),
        );
    }
    let profile = Profile {
        id: id.into(),
        name: name.into(),
    };
    let dir = root.join(id);
    fs::DirBuilder::new()
        .mode(0o700)
        .recursive(true)
        .create(root)?;
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&dir)
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                "Profile ID already exists".to_string()
            } else {
                e.to_string()
            }
        })?;
    if let Err(error) = write_meta(&dir, &profile) {
        let _ = fs::remove_dir(&dir);
        return Err(error);
    }
    Ok(profile)
}

#[test]
fn renaming_updates_only_the_display_name() -> Result<()> {
    let root = std::env::temp_dir().join(format!("omaspaces-rename-{}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&root)?;
    create(&root, "Home")?;
    create(&root, "Work")?;
    let dir = root.join("home");
    let marker = dir.join("data/test");
    fs::create_dir(dir.join("data"))?;
    fs::write(&marker, "present")?;
    write_meta(
        &dir,
        &serde_json::json!({"id":"home","name":"Home","createdAt":42}),
    )?;
    for invalid in ["", "  ", "WoRK", "a\tb", &"x".repeat(97)] {
        assert!(rename(&root, "home", invalid).is_err());
    }
    assert!(rename(&root, "../home", "Elsewhere").is_err());
    let renamed = rename(&root, "home", "  Mój dom  ")?;
    assert_eq!(renamed.id, "home");
    assert_eq!(renamed.name, "Mój dom");
    assert!(create(&root, "MÓJ DOM").is_err());
    let data: Value = serde_json::from_slice(&fs::read(dir.join("meta.json"))?)?;
    assert_eq!(
        data,
        serde_json::json!({"id":"home","name":"Mój dom","createdAt":42})
    );
    assert_eq!(fs::read_to_string(marker)?, "present");
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn rejects_aliases() {
    for s in [
        "", ".", "../other", "Default", "default", "-a", "a/b", "a\n", "~guest",
    ] {
        assert!(!valid(s))
    }
    assert!(valid("team-2"));
}
