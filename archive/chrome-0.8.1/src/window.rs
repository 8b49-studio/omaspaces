use crate::Result;
use serde::Deserialize;
use std::{
    collections::HashSet,
    process::Command,
    thread::sleep,
    time::{Duration, Instant},
};

const PARK: &str = "special:omaspaces";
const CLASS: &str = "OmaSpacesChrome";

fn valid_address(address: &str) -> bool {
    address.strip_prefix("0x").is_some_and(|hex| {
        (1..=16).contains(&hex.len())
            && !hex.starts_with('0')
            && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    })
}

// Only an absent field denotes a legacy host. In particular, [] never matches
// another Space's windows while the host is still binding a new Chrome window.
pub fn read_addresses<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Option<Vec<String>>, D::Error> {
    let addresses = Vec::<String>::deserialize(deserializer)?;
    if addresses.iter().any(|a| !valid_address(a)) {
        return Err(serde::de::Error::custom("Invalid window address"));
    }
    Ok(Some(addresses))
}

pub struct Target<'a> {
    pub pid: u32,
    space: Option<(&'a str, Vec<String>)>,
}

impl<'a> Target<'a> {
    fn parse(arg: &'a str) -> Result<Self> {
        let mut parts = arg.split(':');
        let raw_pid = parts.next().unwrap();
        let pid = raw_pid.parse::<u32>()?;
        if pid == 0 || raw_pid != pid.to_string() {
            return Err("Invalid Chrome PID".into());
        }
        let space = match (parts.next(), parts.next(), parts.next()) {
            (None, None, None) => None,
            (Some(id), Some(raw), None) if id != "0" && id.parse::<u64>()?.to_string() == id => {
                let addresses = if raw.is_empty() {
                    Vec::new()
                } else {
                    raw.split(',').map(str::to_owned).collect()
                };
                Some((id, addresses))
            }
            _ => return Err("Invalid Space window selector".into()),
        };
        Ok(Self { pid, space })
    }

    pub fn id(&self) -> Option<&str> {
        self.space.as_ref().map(|(id, _)| *id)
    }

    fn addresses(&self) -> Option<&[String]> {
        self.space
            .as_ref()
            .map(|(_, addresses)| addresses.as_slice())
    }

    pub fn check_visible(&self) -> Result<()> {
        let addresses = self.addresses().ok_or("Missing Space window addresses")?;
        if clients()?
            .iter()
            .any(|w| w.visible(self.pid, Some(addresses)))
        {
            return Ok(());
        }
        Err("Space is no longer on the desktop".into())
    }
}

pub fn targets(args: &[String]) -> Result<(Target<'_>, Vec<Target<'_>>)> {
    let (first, rest) = args.split_first().ok_or("Missing window selector")?;
    let target = Target::parse(first)?;
    if target.addresses() == Some(&[]) {
        return Err("Space has no mapped window yet".into());
    }
    let peers = rest
        .iter()
        .map(|a| Target::parse(a))
        .collect::<Result<Vec<_>>>()?;
    let mut ids = HashSet::new();
    let mut addresses = HashSet::new();
    for group in std::iter::once(&target).chain(&peers) {
        if group.space.is_some() != target.space.is_some() {
            return Err("Mixed window selector formats".into());
        }
        if let Some((id, group_addresses)) = &group.space {
            if !ids.insert(id) {
                return Err("Duplicate Space window selector".into());
            }
            for address in group_addresses {
                if !valid_address(address) || !addresses.insert(address) {
                    return Err("Invalid or ambiguous window address".into());
                }
            }
        }
    }
    Ok((target, peers))
}

#[derive(Deserialize)]
struct Workspace {
    name: String,
}

#[derive(Deserialize)]
pub struct Window {
    address: String,
    class: String,
    pid: i64,
    workspace: Workspace,
    mapped: bool,
    #[serde(rename = "focusHistoryID", default)]
    rank: i64,
}

impl Window {
    fn owned(&self, pid: u32, addresses: Option<&[String]>) -> bool {
        self.mapped
            && self.class == CLASS
            && self.pid == i64::from(pid)
            && addresses.is_none_or(|a| a.contains(&self.address))
    }
    pub fn visible(&self, pid: u32, addresses: Option<&[String]>) -> bool {
        self.owned(pid, addresses) && self.workspace.name != PARK
    }
    fn selector(&self) -> Result<String> {
        if !valid_address(&self.address) {
            return Err("Invalid window address".into());
        }
        Ok(format!("address:{}", self.address))
    }
}

fn hypr(args: &[&str]) -> Result<Vec<u8>> {
    let output = Command::new("/usr/bin/hyprctl").args(args).output()?;
    if !output.status.success() || (args[0] == "dispatch" && output.stdout.trim_ascii() != b"ok") {
        return Err("Hyprland refused the window operation".into());
    }
    Ok(output.stdout)
}

pub fn clients() -> Result<Vec<Window>> {
    Ok(serde_json::from_slice(&hypr(&["-j", "clients"])?)?)
}

pub fn preflight() -> Result<()> {
    let binds: Vec<serde_json::Value> = serde_json::from_slice(&hypr(&["-j", "binds"])?)?;
    if !binds.iter().any(|b| b["description"] == "OmaSpaces") {
        return Err("Load hypr-omaspaces.lua in Hyprland before starting Chrome".into());
    }
    Ok(())
}

fn focus(window: &Window) -> Result<()> {
    let target = window.selector()?;
    hypr(&[
        "dispatch",
        &format!(r#"hl.dsp.focus({{window="{target}"}})"#),
    ])?;
    Ok(())
}

pub fn focus_panel() -> Result<bool> {
    let panel = clients()?
        .into_iter()
        .find(|w| w.mapped && w.class == "omaspaces-panel");
    if let Some(window) = panel {
        focus(&window)?;
        return Ok(true);
    }
    Ok(false)
}

pub fn active_browser() -> Result<Window> {
    Ok(serde_json::from_slice(&hypr(&["-j", "activewindow"])?)?)
}

pub fn update(action: &str, target: &Target, peers: &[Target]) -> Result<()> {
    if !matches!(action, "park" | "check" | "show") {
        return Err("Invalid window command".into());
    }
    let owns = |w: &Window| w.owned(target.pid, target.addresses());
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut group = loop {
        let owned: Vec<_> = clients()?.into_iter().filter(owns).collect();
        if !owned.is_empty() && target.addresses().is_none_or(|a| a.len() == owned.len()) {
            break owned;
        }
        if Instant::now() >= deadline {
            return Err("Chrome did not map an OmaSpaces window".into());
        }
        sleep(Duration::from_millis(25));
    };
    let show = action == "show";
    let dest = if show {
        let current: serde_json::Value =
            serde_json::from_slice(&hypr(&["-j", "activeworkspace"])?)?;
        current["id"]
            .as_i64()
            .filter(|id| *id > 0)
            .ok_or("Select a regular workspace first")?
            .to_string()
    } else {
        PARK.to_string()
    };
    // Include popups and detached tabs bound to this Space only.
    group.sort_by_key(|w| w.rank);
    let mut misplaced = false;
    for w in &group {
        if w.workspace.name != dest {
            misplaced = true;
            let target = w.selector()?;
            hypr(&[
                "dispatch",
                &format!(
                    r#"hl.dsp.window.move({{window="{target}",workspace="{dest}",follow=false}})"#
                ),
            ])?;
        }
    }
    let fresh = clients()?;
    if !group.iter().all(|w| {
        fresh
            .iter()
            .any(|v| owns(v) && v.address == w.address && v.workspace.name == dest)
    }) || fresh.iter().any(|w| owns(w) && w.workspace.name != dest)
    {
        return Err("Chrome changed windows during transfer. Try again.".into());
    }
    if action == "check" && misplaced {
        return Err("Chrome did not start in the background. Check the Hyprland rule.".into());
    }
    if show {
        focus(&group[0])?;
        // Never hand control back implicitly. Only hide other Spaces belonging
        // to this host, even if a test host uses the same Chrome class.
        for peer in peers {
            if (peer.id().is_some() || peer.pid != target.pid)
                && fresh.iter().any(|w| w.visible(peer.pid, peer.addresses()))
            {
                update("park", peer, &[])?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_owner() -> Result<()> {
        let args = [
            "34:1:0xabc,0xdef".into(),
            "34:2:0x123".into(),
            "34:3:".into(),
        ];
        let (target, peers) = targets(&args)?;
        let mut w = Window {
            class: CLASS.into(),
            pid: 34,
            mapped: true,
            rank: 0,
            address: "0xabc".into(),
            workspace: Workspace { name: PARK.into() },
        };
        assert!(w.owned(target.pid, target.addresses()));
        assert!(!w.visible(34, target.addresses()));
        w.workspace.name = "1".into();
        w.address = "0xdef".into();
        assert!(w.visible(34, target.addresses()));
        assert!(!w.visible(33, target.addresses()));
        assert!(!w.visible(34, peers[0].addresses()));
        assert!(!w.visible(34, peers[1].addresses()));
        w.address = "0x123".into();
        assert!(w.visible(34, peers[0].addresses()));
        assert!(!w.visible(34, target.addresses()));
        assert!(w.visible(34, None));
        w.mapped = false;
        assert!(!w.visible(34, peers[0].addresses()));
        w.mapped = true;
        w.class = "google-chrome".into();
        assert!(!w.owned(34, peers[0].addresses()));
        w.address = "0x1\"})".into();
        assert!(w.selector().is_err());
        Ok(())
    }

    #[test]
    fn invalid_targets_never_fall_back_to_pid() {
        for raw in [
            "0",
            "1:0:0xa",
            "1:abc:0xa",
            "1:1",
            "1:1:",
            "1:1:0x0",
            "1:1:0x+1",
            "1:1:0x01",
            "1:1:0x1,",
            "1:1:0x1,0x1",
            "1:1:0x10000000000000000",
            "1:1:0x1:0x2",
            "1:1:0x1\"})",
        ] {
            assert!(targets(&[raw.into()]).is_err(), "{raw}");
        }
        for peer in ["1", "2", "1:2:0x1", "2:1:0x2", "1:2:bad"] {
            assert!(targets(&["1:1:0x1".into(), peer.into()]).is_err(), "{peer}");
        }
        assert!(targets(&["1".into(), "2:2:0x2".into()]).is_err());
        assert!(targets(&["1".into(), "2".into()]).is_ok());
    }
}
