"""Verify unpacked extension updates across restarts and profile isolation on Arch Chromium."""
import json
import os
import queue
import subprocess
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path


SCRIPT = """
async function probe() {
  const prior = (await chrome.storage.local.get("build")).build ?? null;
  const db = await new Promise((resolve, reject) => {
    const open = indexedDB.open("test", 1);
    open.onupgradeneeded = () => open.result.createObjectStore("data");
    open.onerror = () => reject(open.error);
    open.onsuccess = () => resolve(open.result);
  });
  const previous = await new Promise((resolve, reject) => {
    const tx = db.transaction("data", "readwrite");
    const store = tx.objectStore("data");
    const read = store.get("build");
    store.put(build, "build");
    tx.oncomplete = () => resolve(read.result ?? null);
    tx.onabort = () => reject(tx.error);
  });
  db.close();
  await chrome.storage.local.set({build});
  await fetch(endpoint, {
    method: "POST",
    body: JSON.stringify([chrome.runtime.id, build, prior, previous])
  });
}
probe();
"""


class Report(BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.end_headers()
        self.wfile.write(b'<body>local fixture')

    def do_POST(self):
        result = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        self.send_response(200)
        self.end_headers()
        self.server.reports.put(result)

    def log_message(self, *args):
        pass


def write_build(server, build):
    endpoint = f"http://127.0.0.1:{server.server_port}/"
    (server.extension / "probe.js").write_text(
        f'const build = {build}, endpoint = "{endpoint}";\n' + SCRIPT
    )


def check(root, server):
    server.reports = queue.Queue()
    threading.Thread(target=server.serve_forever, daemon=True).start()
    server.extension = root / "extension"
    server.extension.mkdir()
    manifest = {
        "name": "OmaSpaces development fixture",
        "manifest_version": 3,
        "version": "1.0",
        "content_scripts": [{"matches": ["http://127.0.0.1/*"], "js": ["frame.js"]}],
        "web_accessible_resources": [{"resources": ["test.html"],
                                      "matches": ["http://127.0.0.1/*"]}],
        "permissions": ["storage"],
        "host_permissions": ["http://127.0.0.1/*"],
    }
    (server.extension / "manifest.json").write_text(json.dumps(manifest))
    (server.extension / "test.html").write_text('<script src="probe.js"></script>')
    (server.extension / "frame.js").write_text("""
const frame = document.createElement("iframe");
frame.src = chrome.runtime.getURL("test.html");
document.body.append(frame);
""")
    launcher = Path(__file__).parent.parent / "chromium/target/release/omaspaces-chromium"
    env = {k: v for k, v in os.environ.items() if k not in ("DISPLAY", "WAYLAND_DISPLAY")}

    def launch(profile, build, previous, old_id=None, changed=None):
        preview = json.loads(subprocess.check_output(
            [launcher, "inspect-dev", server.extension] + ([old_id] if old_id else [])))
        assert preview["changed"] == changed, preview
        extension_id = preview["predictedId"]
        write_build(server, build)
        args = [
            os.environ.get("OMA_CHROMIUM_BIN", "/usr/lib/chromium/chromium"),
            "--headless", "--no-first-run",
            "--no-default-browser-check", f"--user-data-dir={root / profile}",
            f"--load-extension={server.extension}", f"http://127.0.0.1:{server.server_port}/",
        ]
        with subprocess.Popen(args, env=env) as browser:
            try:
                result = server.reports.get(timeout=8)
                if not extension_id or result != [extension_id, build, previous, previous]:
                    raise RuntimeError(f"Unexpected extension state {result}")
                print(profile, result, flush=True)
                return extension_id
            finally:
                browser.terminate()
                try:
                    browser.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    browser.kill()

    first = launch("dev", 1, None)
    launch("dev", 2, 1, first, False)
    launch("dev", 2, 2, first, False)
    launch("clean", 2, None, first, False)
    old = server.extension
    server.extension = old.rename(root / "moved")
    missing = subprocess.run([launcher, "inspect-dev", old], capture_output=True)
    assert missing.returncode and b"missing" in missing.stderr
    launch("dev", 3, None, first, True)

    # A fixed fixture key makes the ID independent of the checkout path.
    manifest["key"] = "T21hU3BhY2VzIGZpeHR1cmU="
    (server.extension / "manifest.json").write_text(json.dumps(manifest))
    stable = launch("keyed", 4, None)
    server.extension = server.extension.rename(root / "moved again")
    launch("keyed", 5, 4, stable, False)


if __name__ == "__main__":
    with ThreadingHTTPServer(("127.0.0.1", 0), Report) as server:
        with tempfile.TemporaryDirectory() as work:
            try:
                check(Path(work), server)
            finally:
                server.shutdown()
