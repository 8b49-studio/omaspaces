"""Verify a bookmarks round trip through Chromium's own bookmarks API."""
import json
import os
import queue
import subprocess
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path


class Report(BaseHTTPRequestHandler):
    def do_POST(self):
        tree = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        self.send_response(204)
        self.end_headers()
        self.server.results.put(tree)

    def log_message(self, *args):
        pass


def check(root, server):
    env = dict(os.environ, XDG_CONFIG_HOME=str(root), OMASPACES_PROFILE="trial")
    env.pop("DISPLAY", None)
    env.pop("WAYLAND_DISPLAY", None)
    launcher = Path("chromium/target/release/omaspaces-chromium")
    source = root / "Bookmarks"
    roots = {key: {"type": "folder", "name": key, "children": [], "id": str(i)}
             for i, key in enumerate(("bookmark_bar", "other", "synced"), 1)}
    url = "https://example.org/omaspaces"
    roots["bookmark_bar"]["children"].append({
        "name": "Łódź", "type": "folder", "id": "4", "children": [
            {"name": "OmaSpaces", "id": "5", "type": "url", "url": url}
        ]})
    original = json.dumps({"version": 1, "roots": roots, "sync_metadata": "excluded"})
    source.write_text(original)
    ext = root / "reader"
    ext.mkdir()
    (ext / "manifest.json").write_text(json.dumps({
        "name": "Bookmark test", "version": "1", "manifest_version": 3,
        "background": {"service_worker": "read.js"}, "permissions": ["bookmarks"],
        "host_permissions": ["http://127.0.0.1/*"],
    }))
    (ext / "read.js").write_text(f"""
chrome.bookmarks.getTree().then(tree => fetch('http://127.0.0.1:{server.server_port}/',
  {{method:'POST', body:JSON.stringify(tree)}}));
""")
    for profile in ("trial", "roundtrip"):
        env["OMASPACES_PROFILE"] = profile
        transfer = [launcher, "import-bookmarks", source]
        subprocess.run(transfer, env=env, check=True)
        assert subprocess.run(transfer, env=env, capture_output=True).returncode != 0
        data = root / "omaspaces-chromium" / profile
        for _ in range(2):
            cmd = [env.get("OMA_CHROMIUM_BIN", "/usr/lib/chromium/chromium"),
                   "--headless", "--no-first-run", "--no-default-browser-check",
                   f"--load-extension={ext}", f"--user-data-dir={data}", "about:blank"]
            with subprocess.Popen(cmd, env=env) as browser:
                try:
                    tree = server.results.get(timeout=12)
                    folder, = tree[0]["children"][0]["children"]
                    assert folder["title"] == "Łódź"
                    child, = folder["children"]
                    assert child["url"] == url and child["title"] == "OmaSpaces"
                finally:
                    browser.terminate()
                    try:
                        browser.wait(timeout=5)
                    except subprocess.TimeoutExpired:
                        browser.kill()
        if profile == "trial":
            assert source.read_text() == original
            source = root / "export.json"
            subprocess.run([launcher, "export-bookmarks", source], env=env, check=True)
            assert "sync_metadata" not in json.loads(source.read_text())


if __name__ == "__main__":
    with ThreadingHTTPServer(("127.0.0.1", 0), Report) as server:
        server.results = queue.Queue()
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            with tempfile.TemporaryDirectory() as work:
                check(Path(work), server)
        finally:
            server.shutdown()
