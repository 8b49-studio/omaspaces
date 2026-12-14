"""Check unpacked Manifest V3 operation on stock Linux Chromium, without a desktop."""
import json
import os
import subprocess
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path


class Site(BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.end_headers()
        self.wfile.write(b"<body>original</body>")

    def log_message(self, *args):
        pass


def check(root, port):
    extension = root / "extension"
    extension.mkdir()
    manifest = {
        "name": "OmaSpaces local test",
        "manifest_version": 3,
        "version": "1.0",
        "content_scripts": [{
            "matches": ["http://127.0.0.1/*"],
            "js": ["test.js"],
            "run_at": "document_end",
        }],
    }
    (extension / "manifest.json").write_text(json.dumps(manifest))
    (extension / "test.js").write_text('document.body.textContent = "MV3 OK"')
    env = os.environ.copy()
    for key in ("DISPLAY", "WAYLAND_DISPLAY"):
        env.pop(key, None)
    for profile, load in (("control", False), ("first", True),
                          ("first", False), ("second", True)):
        args = [
            os.environ.get("OMA_CHROMIUM_BIN", "/usr/lib/chromium/chromium"),
            "--headless", "--no-first-run",
            "--no-default-browser-check", f"--user-data-dir={root / profile}", "--dump-dom",
        ]
        if load:
            args.append(f"--load-extension={extension}")
        args.append(f"http://127.0.0.1:{port}/")
        result = subprocess.run(args, capture_output=True, text=True, timeout=15,
                                env=env, check=True)
        expected = "MV3 OK" if load else "original"
        if f"<body>{expected}</body>" not in result.stdout:
            raise RuntimeError(f"{profile}, load={load}: {result.stdout[:200]}")
        print(f"{profile}, load={load}: {expected}")


if __name__ == "__main__":
    with ThreadingHTTPServer(("127.0.0.1", 0), Site) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            with tempfile.TemporaryDirectory() as work:
                check(Path(work), server.server_port)
        finally:
            server.shutdown()
