"""Verify MV3 content and worker code after a reload in one browser process."""
import json
import os
from pathlib import Path
import queue
import subprocess
import tempfile
import threading
import time
from http.server import ThreadingHTTPServer

from chromium_dev import Report
from chromium_pipe import connection


def build(path, version, endpoint):
    (path / "manifest.json").write_text(json.dumps({
        "name": "OmaSpaces local reload fixture", "manifest_version": 3,
        "version": "1.0", "permissions": ["storage"],
        "background": {"service_worker": "worker.js"},
        "content_scripts": [{"matches": ["http://127.0.0.1/*"], "js": ["content.js"]}],
    }))
    (path / "worker.js").write_text(f"""
chrome.runtime.onMessage.addListener((message, sender, reply) => {{
  chrome.storage.local.get("build").then(async state => {{
    await chrome.storage.local.set({{build: {version}}});
    reply([{version}, state.build ?? null]);
  }});
  return true;
}});
""")
    (path / "content.js").write_text(f"""
chrome.runtime.sendMessage('test').then(report => fetch('{endpoint}', {{
  method: 'POST',
  body: JSON.stringify([chrome.runtime.id, {version}, ...report])
}}));
""")


def run(browser, server, path, endpoint):
    call = connection(browser)

    def attach(url):
        target = call("Target.createTarget", {"url": url})
        return call("Target.attachToTarget", dict(target, flatten=True))["sessionId"]

    tab = attach(endpoint)
    extension, content, worker, previous = server.reports.get(timeout=10)
    assert [content, worker, previous] == [1, 1, None]
    manager = attach("chrome://extensions/")
    for _ in range(100):
        try:
            ready = call("Runtime.evaluate", {
                "expression": "!!globalThis.chrome?.developerPrivate?.reload"}, manager)
            if ready["result"].get("value"):
                break
        except AssertionError as error:
            if "context" not in str(error).lower():
                raise
        time.sleep(.05)
    else:
        raise RuntimeError("Extensions manager did not load")
    # Same operation as the developer mode toggle, only on the test profile.
    mode = call("Runtime.evaluate", {
        "expression": """(async () => {
          await chrome.developerPrivate.updateProfileConfiguration({inDeveloperMode:true});
          return (await chrome.developerPrivate.getProfileConfiguration()).inDeveloperMode;
        })()""", "awaitPromise": True}, manager)
    assert mode["result"].get("value") is True, mode
    for version in (2, 3):
        build(path, version, endpoint)
        start = time.monotonic()
        result = call("Runtime.evaluate", {
            "expression": f"""chrome.developerPrivate.reload({json.dumps(extension)},
              {{failQuietly:true, populateErrorForUnpacked:true}}).then(error => error || true)""",
            "returnByValue": True, "awaitPromise": True}, manager)
        assert result["result"].get("value") is True, result
        call("Page.reload", {}, tab)
        receipt = server.reports.get(timeout=10)
        assert receipt == [extension, version, version, version - 1], receipt
        print("MV3 reload", receipt, round(1000 * (time.monotonic() - start)), "ms")
    call("Browser.close")
    assert browser.wait(timeout=10) == 0


with tempfile.TemporaryDirectory() as work, ThreadingHTTPServer(("127.0.0.1", 0), Report) as server:
    server.reports = queue.Queue()
    threading.Thread(target=server.serve_forever, daemon=True).start()
    endpoint = f"http://127.0.0.1:{server.server_port}/"
    path = Path(work) / "extension"
    path.mkdir()
    build(path, 1, endpoint)
    launch = """exec 3<&0 4>&1 </dev/null >/dev/null
exec "$1" --headless --remote-debugging-pipe --no-first-run --no-default-browser-check \
  --user-data-dir="$2/profile" --load-extension="$2/extension" about:blank"""
    binary = os.environ.get("OMA_CHROMIUM_BIN", "/usr/lib/chromium/chromium")
    with subprocess.Popen(["bash", "-c", launch, "probe", binary, work],
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as browser:
        try:
            run(browser, server, path, endpoint)
        finally:
            if browser.poll() is None:
                browser.terminate()
            server.shutdown()
