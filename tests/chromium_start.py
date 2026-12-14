"""Run the Rust start command against an explicit disposable Chromium binary."""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import threading
import time

from chromium_pipe import connection


class Site(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/plain")
        self.end_headers()
        self.wfile.write(self.path.encode())


def check(browser, origin):
    call = connection(browser)
    for _ in range(150):
        pages = [t for t in call("Target.getTargets")["targetInfos"]
                 if t["type"] == "page" and t["url"].endswith("/start.html")]
        if pages:
            break
        time.sleep(.02)
    page, = pages
    session = call("Target.attachToTarget", dict(targetId=page["targetId"], flatten=True))["sessionId"]

    def evaluate(expression):
        response = call("Runtime.evaluate", dict(expression=expression, returnByValue=True), session)
        return response["result"].get("value")

    def wait(expression, expected):
        for _ in range(150):
            try:
                if evaluate(expression) == expected:
                    return
            except AssertionError as exc:
                if "context" not in str(exc).lower():
                    raise
            time.sleep(.02)
        raise AssertionError((expression, expected, evaluate(expression)))

    wait("document.body.style.getPropertyValue('--bg')", "#012345")
    for width, height, scale in [(390, 740, 2), (760, 420, 1), (1300, 860, 1.6)]:
        call("Emulation.setDeviceMetricsOverride",
             dict(width=width, height=height, deviceScaleFactor=scale, mobile=False), session)
        wait("document.querySelector('canvas').height", round(640 * height / width))
        assert evaluate("""['h1','form','input','button'].every(selector=>{
            const box=document.querySelector(selector).getBoundingClientRect()
            return box.left>=0 && box.right<=innerWidth && box.top>=0 &&
                   box.bottom<=innerHeight && box.width>0
        })""")
    for value, expected in [(origin + "/direct", "/direct"), ("jade & łódź", "/?q=jade%20%26%20%C5%82%C3%B3d%C5%BA")]:
        wait("document.title", "OmaSpaces")
        wait("document.body.style.getPropertyValue('--bg')", "#012345")
        assert evaluate("document.querySelector('canvas').width") == 640
        assert evaluate("document.querySelector('input').placeholder").startswith("Search DuckDuckGo")
        evaluate(f"""window.omaSearch(['Local','{origin}/?q=']);
          document.querySelector('input').value={json.dumps(value)};
          document.querySelector('form').requestSubmit()""")
        wait("document.body?.innerText", expected)
        call("Page.navigate", dict(url=page["url"]), session)
    call("Browser.close")
    assert browser.wait(timeout=10) == 0


with tempfile.TemporaryDirectory(prefix="start test ") as folder:
    root = Path(folder)
    launcher = root / "bin/omaspaces-chromium"
    launcher.parent.mkdir()
    shutil.copy("chromium/target/release/omaspaces-chromium", launcher)
    # Test-only executable beside the launcher. Keep the system browser out of production lookup.
    shim = launcher.with_name("chrome")
    shim.write_text('''#!/bin/bash
exec 3<&0 4>&1 </dev/null >/dev/null
exec "$OMA_CHROMIUM_BIN" "$@" --headless --ozone-platform=headless --remote-debugging-pipe --no-first-run
''')
    shim.chmod(0o755)
    theme = root / "omarchy/current/theme/colors.toml"
    theme.parent.mkdir(parents=True)
    theme.write_text('background = "#012345"\nforeground = "#eeeeee"\n')
    env = dict(os.environ, XDG_STATE_HOME=folder, XDG_CONFIG_HOME=str(root / "config"), OMASPACES_PROFILE="launch")
    exported = subprocess.check_output([launcher, "start-page"], env=env)
    with ThreadingHTTPServer(("127.0.0.1", 0), Site) as site:
        threading.Thread(target=site.serve_forever, daemon=True).start()
        with subprocess.Popen([launcher, "start"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, env=env) as browser:
            try:
                check(browser, f"http://127.0.0.1:{site.server_port}")
            finally:
                if browser.poll() is None:
                    browser.terminate()
        site.shutdown()
    assert (root / "omaspaces-chromium/launch/start.html").read_bytes() == exported
    print("OmaSpaces start, palette, URL and Unicode search OK")
