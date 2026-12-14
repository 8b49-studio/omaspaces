"""Drive the actual chooser over its disposable Chromium pipe, offline."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


def bridge():
    root = Path(os.environ["XDG_CONFIG_HOME"])
    args = sys.argv[2:]
    if "--remote-debugging-pipe" not in args:
        (root / "destination").write_text(json.dumps(args))
        return 0
    temp = next(arg.split("=", 1)[1] for arg in args if arg.startswith("--user-data-dir="))
    (root / "temporary").write_text(temp)
    # Pass browser replies straight through. Inject clicks only in the test
    # process, once the real chooser script has created its promise.
    read, write = os.pipe()
    flags = [] if os.environ.get("OMA_CHOOSER_WAYLAND") == "1" else ["--headless", "--ozone-platform=headless"]
    cmd = ["bash", "-c", f'exec 3<&{read}; exec "$@"', "test", os.environ["OMA_CHROMIUM_BIN"],
           *args, *flags, "--disable-background-networking",
           "--host-resolver-rules=MAP * ~NOTFOUND"]
    with subprocess.Popen(cmd, pass_fds=(read, 4)) as browser:
        os.close(read)
        os.close(4)
        buf = b""
        with os.fdopen(write, "wb", buffering=0) as out:
            while data := os.read(3, 65536):
                buf += data
                while b"\0" in buf:
                    packet, buf = buf.split(b"\0", 1)
                    req = json.loads(packet)
                    if req["method"] == "Runtime.evaluate":
                        action = os.environ["ACTION"]
                        if action == "close":
                            req = {"id": 0, "method": "Browser.close"}
                        else:
                            expr = req["params"]["expression"]
                            clicks = """
                                const boxes = document.querySelectorAll('#addons input[type=checkbox]');
                                if (boxes.length !== 3) throw Error('Unexpected choices');
                                boxes[0].click();
                                boxes[2].click();
                                document.querySelector('#restore-selected').click();
                            """ if action == "accept" else "document.querySelector('#cancel-restore').click();"
                            req["params"]["expression"] = expr.replace("return window.omaSelection;",
                                                                      clicks + "return window.omaSelection;")
                    try:
                        out.write(json.dumps(req).encode() + b"\0")
                        if req["method"] == "Browser.close":
                            return browser.wait()
                    except BrokenPipeError:
                        return browser.wait()
    return browser.returncode


def check(root):
    launcher = root / "launcher"
    shutil.copy("chromium/target/release/omaspaces-chromium", launcher)
    chrome = root / "chrome"
    chrome.write_text('#!/bin/bash\nexec python3 "$BRIDGE" --bridge "$@"\n')
    chrome.chmod(0o700)
    source = root / "Source profile"
    source.mkdir()
    ids = [s * 32 for s in "abc"]
    entries = {key: dict(location=1, from_webstore=True, manifest=dict(name=name, version="1"))
               for key, name in zip(ids, ["Alpha", "Beta", "Gamma"])}
    prefs = source / "Preferences"
    prefs.write_text(json.dumps({"extensions": {"settings": entries}}))
    before = prefs.read_bytes()
    target = root / "destination"
    for action, mode in [("cancel", "--store"), ("accept", "--store"), ("accept", "--prompt"), ("close", "--store")]:
        env = dict(os.environ, XDG_CONFIG_HOME=str(root), OMASPACES_PROFILE="work",
                   BRIDGE=str(Path(__file__).absolute()), ACTION=action)
        result = subprocess.run([launcher, "choose-extensions", source, mode], env=env, timeout=12)
        assert not Path((root / "temporary").read_text()).exists()
        assert prefs.read_bytes() == before
        if action != "accept":
            assert not target.exists()
            result.check_returncode()
            continue
        result.check_returncode()
        args = json.loads(target.read_text())
        assert f"--user-data-dir={root}/omaspaces-chromium/work" in args
        assert "--profile-directory=Default" in args and "--remote-debugging-pipe" not in args
        if mode == "--store":
            assert [a for a in args if a.startswith("https:")] == [
                "https://chromewebstore.google.com/detail/" + key for key in ids[::2]]
        else:
            assert "--omaspaces-install-extensions=" + ",".join(ids[::2]) in args
        target.unlink()
    print("Integrated extension chooser, cancellation, routing and cleanup OK")


if __name__ == "__main__":
    if "--bridge" in sys.argv:
        sys.exit(bridge())
    with tempfile.TemporaryDirectory() as work:
        check(Path(work))
