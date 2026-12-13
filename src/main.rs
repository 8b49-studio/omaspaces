use std::{
    collections::HashMap,
    env,
    ffi::{CString, c_char},
    os::unix::process::CommandExt,
    process::Command,
};

#[derive(PartialEq, Debug, Clone, Copy)]
enum Owner {
    Human,
    Agent,
}

#[derive(Default)]
struct Tasks {
    tabs: HashMap<u64, Owner>,
    next: u64,
}

impl Tasks {
    fn create(&mut self) -> u64 {
        self.next += 1;
        self.tabs.insert(self.next, Owner::Agent);
        self.next
    }
    fn switch(&mut self, id: u64, to: Owner) -> bool {
        let Some(owner) = self.tabs.get_mut(&id) else {
            return false;
        };
        if *owner == to {
            return false;
        }
        *owner = to;
        true
    }
}

unsafe extern "C" {
    fn window(
        tasks: *mut std::ffi::c_void,
        profile: *const c_char,
        socket: *const c_char,
        url: *const c_char,
    ) -> i32;
}

#[unsafe(no_mangle)]
unsafe extern "C" fn new_task(tasks: &mut Tasks) -> u64 {
    tasks.create()
}
#[unsafe(no_mangle)]
unsafe extern "C" fn agent_controls(tasks: &Tasks, id: u64) -> bool {
    tasks.tabs.get(&id) == Some(&Owner::Agent)
}
#[unsafe(no_mangle)]
unsafe extern "C" fn transfer(tasks: &mut Tasks, id: u64, agent: bool) -> bool {
    tasks.switch(id, if agent { Owner::Agent } else { Owner::Human })
}
#[unsafe(no_mangle)]
unsafe extern "C" fn forget(tasks: &mut Tasks, id: u64) {
    tasks.tabs.remove(&id);
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let input: Vec<_> = env::args().skip(1).collect();
    let args = match input.as_slice() {
        [cmd, browser, action]
            if cmd == "run"
                && browser == "ego-browser"
                && matches!(action.as_str(), "skill" | "nodejs") =>
        {
            &input[2..]
        }
        _ => input.as_slice(),
    };
    if args == ["skill"] {
        print!("{}", include_str!("../skills/omaspaces/SKILL.md"));
        return Ok(());
    }
    if args == ["--help"] {
        println!(
            "omaspaces [URL | skill | nodejs]\nOMASPACES_PROFILE selects one local profile (default: personal)."
        );
        return Ok(());
    }
    let profile = env::var("OMASPACES_PROFILE").unwrap_or_else(|_| "personal".into());
    if profile.is_empty()
        || profile.len() > 32
        || !profile
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-')
    {
        return Err("invalid profile name".into());
    }
    let socket = format!("{}/omaspaces-{profile}.sock", env::var("XDG_RUNTIME_DIR")?);
    if args == ["nodejs"] {
        return Err(Command::new("node")
            .args(["--input-type=module", "-e", include_str!("agent.mjs")])
            .env("OMASPACES_SOCKET", socket)
            .env("OMASPACES_PROFILE", profile)
            .exec()
            .into());
    }
    if args.len() > 1
        || args.first().is_some_and(|url| {
            !["http://", "https://", "about:blank"]
                .iter()
                .any(|prefix| url.starts_with(prefix))
        })
    {
        return Err("expected one URL, skill or nodejs".into());
    }
    let url = CString::new(args.first().map_or("about:blank", String::as_str))?;
    let profile = CString::new(profile)?;
    let socket = CString::new(socket)?;
    let mut tasks = Tasks::default();
    let result = unsafe {
        window(
            (&raw mut tasks).cast(),
            profile.as_ptr(),
            socket.as_ptr(),
            url.as_ptr(),
        )
    };
    if result != 0 {
        return Err(format!("window exited with {result}").into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn transfer_only_changes_one_live_task() {
        let mut t = Tasks::default();
        let a = t.create();
        let b = t.create();
        assert!(t.switch(a, Owner::Human));
        assert!(!t.switch(a, Owner::Human));
        assert_eq!(t.tabs[&b], Owner::Agent);
        assert!(t.switch(a, Owner::Agent));
        t.tabs.remove(&a);
        assert!(!t.switch(a, Owner::Human));
    }
}
