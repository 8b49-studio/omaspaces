"""Start the downstream launcher on a private output and check profile preferences."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time


def sway(message):
    return json.loads(subprocess.check_output(["swaymsg", "-t", message]))


def find(node, pid):
    if node.get("pid") == pid:
        return node
    for child in node["nodes"] + node["floating_nodes"]:
        match = find(child, pid)
        if match:
            return match


def check(root):
    launcher = Path(os.environ["OMA_CHROMIUM_BIN"]).with_name("omaspaces-chromium")
    colors = root / "omarchy/current/theme/colors.toml"
    colors.parent.mkdir(parents=True)
    colors.write_text("background='#112233'\nforeground='#abcdef'\naccent='#ff2288'\n")
    env = dict(os.environ, XDG_CONFIG_HOME=str(root), XDG_STATE_HOME=str(root),
               OMASPACES_PROFILE="launch-test")
    profile = root / "omaspaces-chromium/launch-test"
    for layout in ("compact", "vertical", "horizontal"):
        with subprocess.Popen([launcher, "tabs", layout], env=env) as browser:
            try:
                for _ in range(200):
                    if browser.poll() is not None:
                        raise RuntimeError(f"Launcher exited with {browser.returncode}")
                    window = find(sway("get_tree"), browser.pid)
                    if window:
                        break
                    time.sleep(.1)
                else:
                    raise RuntimeError("No visible browser window")
                args = Path(f"/proc/{browser.pid}/cmdline").read_bytes().replace(b"\0", b" ").split()
                assert b"--omaspaces-palette=112233abcdef112233112233ff2288" in args
                assert f"--user-data-dir={profile}".encode() in args
                print(layout, window.get("app_id"), window.get("name"), flush=True)
                subprocess.run(["swaymsg", "-q", f"[pid={browser.pid}] kill"], check=True)
                browser.wait(timeout=15)
            finally:
                if browser.poll() is None:
                    browser.kill()
        prefs = json.loads((profile / "Default/Preferences").read_text())
        tabs = prefs["vertical_tabs"]
        assert tabs.get("enabled", False) == (layout != "horizontal")
        if layout != "horizontal":
            assert tabs.get("collapsed_state", False) == (layout == "compact")
        if layout == "compact":
            assert tabs.get("expand_on_hover", True)


if __name__ == "__main__":
    outputs = sway("get_outputs")
    if len(outputs) != 1 or outputs[0]["name"] != "HEADLESS-1":
        raise RuntimeError("Expected private Sway compositor")
    with tempfile.TemporaryDirectory() as work:
        check(Path(work))
