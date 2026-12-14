use crate::inventory::{extensions, store_id, store_name};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::Path,
};

pub fn inspect(source: &Path, destination: &Path, selection: &Path) -> io::Result<Value> {
    let plan: Value = serde_json::from_slice(&fs::read(selection)?)?;
    check(source, destination, &plan)
}

pub fn check(source: &Path, destination: &Path, plan: &Value) -> io::Result<Value> {
    if plan["version"] != 1 {
        return Err(io::Error::other("expected extension selection version 1"));
    }
    let ids = plan["extensions"]
        .as_array()
        .filter(|ids| !ids.is_empty())
        .ok_or_else(|| io::Error::other("expected a nonempty extension selection"))?;
    // Keep the picker's name rules, but retain already installed IDs on reruns.
    let from = extensions(source)?;
    let mut available = BTreeMap::new();
    for row in &from {
        if let Some(name) = store_name(row) {
            available.insert(row["id"].as_str().unwrap(), (name, &row["disabled"]));
        }
    }
    let to = match fs::symlink_metadata(destination) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
        Ok(_) => extensions(destination)?,
    };
    let installed: BTreeMap<_, _> = to
        .iter()
        .map(|row| (row["id"].as_str().unwrap(), row))
        .collect();
    let mut seen = BTreeSet::new();
    let mut rows = Vec::with_capacity(ids.len());
    for value in ids {
        let id = value
            .as_str()
            .filter(|id| store_id(id))
            .ok_or_else(|| io::Error::other("invalid extension ID"))?;
        if !seen.insert(id) {
            return Err(io::Error::other("duplicate extension ID"));
        }
        let (name, disabled) = available.get(id).ok_or_else(|| {
            io::Error::other(format!(
                "selected extension {id} is no longer a named store extension"
            ))
        })?;
        let status = match installed.get(id) {
            None => "pending",
            Some(row) if row["source"] != "store" || row["version"].is_null() => "conflict",
            Some(row) if row["disabled"] == true => "disabled",
            Some(_) => "installed",
        };
        rows.push(json!({"id": id, "name": name, "status": status, "sourceDisabled": disabled}));
    }
    Ok(Value::Array(rows))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        path::PathBuf,
        sync::atomic::{AtomicUsize, Ordering},
    };

    const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let root = std::env::temp_dir().join(format!(
                "reinstall-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&root).unwrap();
            let fixture = Self(root);
            fixture.profile("source", json!({A: store("Alpha"), B: store("Beta")}));
            fixture.select(json!({"version":1,"extensions":[B,A]}));
            fixture
        }

        fn profile(&self, name: &str, settings: Value) {
            let path = self.0.join(name);
            fs::create_dir_all(&path).unwrap();
            fs::write(
                path.join("Secure Preferences"),
                json!({"extensions":{"settings":settings}}).to_string(),
            )
            .unwrap();
        }

        fn select(&self, plan: Value) {
            fs::write(self.0.join("selection.json"), plan.to_string()).unwrap();
        }

        fn inspect(&self) -> io::Result<Value> {
            inspect(
                &self.0.join("source"),
                &self.0.join("destination"),
                &self.0.join("selection.json"),
            )
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    fn store(name: &str) -> Value {
        json!({"location":1,"from_webstore":true,"manifest":{"name":name,"version":"1.0"}})
    }

    #[test]
    fn rejects_invalid_and_duplicate_selections() {
        let f = Fixture::new();
        for plan in [
            json!({"version":2,"extensions":[A]}),
            json!({"extensions":[A]}),
            json!({"version":1,"extensions":A}),
            json!({"version":1,"extensions":[]}),
            json!({"version":1,"extensions":[A,null]}),
            json!({"version":1,"extensions":[A,"short"]}),
            json!({"version":1,"extensions":[A,B,A]}),
        ] {
            f.select(plan.clone());
            assert!(f.inspect().is_err(), "{plan}");
        }
    }

    #[test]
    fn rechecks_the_whole_selection_even_when_already_installed() {
        let f = Fixture::new();
        f.profile("destination", json!({A:store("Alpha")}));
        assert_eq!(f.inspect().unwrap()[1]["status"], "installed");
        f.profile("source", json!({B:store("Beta")}));
        assert!(f.inspect().is_err());
        let mut managed = store("Alpha");
        managed["location"] = json!(7);
        for changed in [managed, store(" "), store(A), store("__MSG_name__")] {
            f.profile("source", json!({A:changed,B:store("Beta")}));
            assert!(f.inspect().is_err(), "{changed}");
        }
    }

    #[test]
    fn reruns_preserve_order_and_distinguish_source_and_destination_disabled() {
        let f = Fixture::new();
        let mut alpha = store(" Alpha ");
        alpha["state"] = json!(0);
        f.profile("source", json!({A:alpha,B:store("Beta")}));
        let mut rows = json!([
            {"id":B,"name":"Beta","status":"pending","sourceDisabled":false},
            {"id":A,"name":"Alpha","status":"pending","sourceDisabled":true}
        ]);
        assert_eq!(f.inspect().unwrap(), rows);
        assert!(!f.0.join("destination").exists());
        let mut beta = store("Beta");
        beta["disable_reasons"] = json!([1]);
        f.profile("destination", json!({A:store("Alpha"),B:beta}));
        rows[0]["status"] = json!("disabled");
        rows[1]["status"] = json!("installed");
        assert_eq!(f.inspect().unwrap(), rows);
        assert_eq!(f.inspect().unwrap(), rows);
        f.profile("destination", json!({A:store("Alpha")}));
        rows[0]["status"] = json!("pending");
        assert_eq!(f.inspect().unwrap(), rows);
    }

    #[test]
    fn non_store_and_stale_entries_are_conflicts() {
        let f = Fixture::new();
        let mut unpacked = store("Alpha");
        unpacked["location"] = json!(4);
        let mut stale = store("Beta");
        stale["manifest"]["version"] = json!(" ");
        stale["state"] = json!(0);
        f.profile("destination", json!({A:unpacked,B:stale}));
        let rows = f.inspect().unwrap();
        assert_eq!(rows[0]["status"], "conflict");
        assert_eq!(rows[1]["status"], "conflict");
        let mut missing = store("Alpha");
        missing["manifest"] = json!({"name":"Alpha"});
        f.profile("destination", json!({A:missing}));
        assert_eq!(f.inspect().unwrap()[1]["status"], "conflict");
    }

    #[test]
    fn broken_destination_is_not_a_new_profile() {
        let f = Fixture::new();
        f.profile("destination", json!({}));
        fs::write(f.0.join("destination/Preferences"), "{").unwrap();
        assert!(f.inspect().is_err());
    }
}
