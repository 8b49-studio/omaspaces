"""Exercise the launcher with a disposable browser and offline store URLs."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

from chromium_pipe import connection


def test(root):
    launcher = root / "launcher"
    shutil.copy("chromium/target/release/omaspaces-chromium", launcher)
    env = dict(os.environ, XDG_CONFIG_HOME=str(root), OMASPACES_PROFILE="restore-test")
    profile = root / "omaspaces-chromium/restore-test/Default"
    source = root / "source"
    source.mkdir()
    first, second = "a" * 32, "b" * 32
    selection = root / "selection.json"
    selection.write_text(json.dumps({"version": 1, "extensions": [second, first]}))
    entry = dict(location=1, from_webstore=True, manifest=dict(name="Example", version="1"))
    prefs = source / "Preferences"
    prefs.write_text(json.dumps({"extensions": {"settings": {first: entry, second: entry}}}))
    args = [launcher, "restore-extensions", source, selection]

    def status(*options):
        output = subprocess.check_output(args + list(options), env=env)
        return [row["status"] for row in json.loads(output)["extensions"]]

    assert status() == ["pending", "pending"] and not profile.exists()
    missing = env.copy()
    del missing["OMASPACES_PROFILE"]
    assert subprocess.run(args + ["--store"], env=missing, capture_output=True).returncode
    chrome = root / "chrome"
    chrome.write_text("""#!/bin/bash
exec 3<&0 4>&1 </dev/null >/dev/null
exec "$OMA_CHROMIUM_BIN" "$@" --headless --ozone-platform=headless --remote-debugging-pipe \\
  --no-first-run --host-resolver-rules='MAP * ~NOTFOUND' --disable-background-networking
""")
    chrome.chmod(0o700)
    before = prefs.read_bytes()
    with subprocess.Popen(args + ["--store"], env=env, stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE) as browser:
        try:
            assert json.loads(browser.stdout.readline())["profile"] == "restore-test"
            call = connection(browser)
            targets = call("Target.getTargets")["targetInfos"]
            assert any(t["url"] == "https://chromewebstore.google.com/detail/" + second
                       for t in targets), targets
            call("Browser.close")
            assert browser.wait(timeout=10) == 0
        finally:
            if browser.poll() is None:
                browser.terminate()
    assert (profile / "Preferences").exists() and prefs.read_bytes() == before
    assert status() == ["pending", "pending"]
    # Model a later browser write. This is not a real Web Store installation.
    chrome.write_text('#!/bin/sh\nprintf "%s\\n" "$@" > "$XDG_CONFIG_HOME/args"\n')
    (profile / "Secure Preferences").write_text(json.dumps({"extensions": {"settings": {second: entry}}}))
    assert status("--prompt") == ["installed", "pending"]
    assert "--omaspaces-install-extensions=" + first in (root / "args").read_text().splitlines()
    chrome.unlink()
    shutil.copy(prefs, profile / "Secure Preferences")
    assert status("--prompt") == ["installed", "installed"]
    assert status("--store") == ["installed", "installed"]
    print("Extension queue, offline destination and simulated resume OK")


with tempfile.TemporaryDirectory() as work:
    test(Path(work))
