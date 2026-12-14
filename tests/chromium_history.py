"""Read back Chromium's own History file after a clean, offline test run."""
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from chromium_pipe import connection

launcher = Path("chromium/target/release/omaspaces-chromium")


class Site(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/html;charset=utf-8")
        self.end_headers()
        self.wfile.write("<title>Łódź</title>History fixture".encode())


def check(root, url):
    launch = """exec 3<&0 4>&1 </dev/null >/dev/null
exec "$1" --headless --remote-debugging-pipe --no-first-run --no-default-browser-check --user-data-dir="$2" about:blank"""
    binary = os.environ.get("OMA_CHROMIUM_BIN", "/usr/lib/chromium/chromium")
    with subprocess.Popen(["bash", "-c", launch, "probe", binary, root],
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as browser:
        try:
            call = connection(browser)
            target = call("Target.createTarget", {"url": url})
            for _ in range(150):
                info = call("Target.getTargetInfo", target)["targetInfo"]
                if info["title"] == "Łódź":
                    break
                time.sleep(.04)
            else:
                raise RuntimeError("The history fixture never loaded")
            call("Browser.close")
            assert browser.wait(timeout=10) == 0
        finally:
            if browser.poll() is None:
                browser.terminate()

    profile = root / "Default"
    database = profile / "History"
    before = database.read_bytes()
    inventory = json.loads(subprocess.check_output([launcher, "inspect-profile", profile]))
    assert inventory["history"] == {"available": True, "urls": 1}, inventory["history"]
    assert url not in json.dumps(inventory)
    output = root / "history.json"
    cmd = [launcher, "export-history", profile, output]
    subprocess.run(cmd, check=True)
    record, = json.loads(output.read_text())
    assert record["url"] == url and record["title"] == "Łódź", record
    assert record["visit_count"] == 1 and record["last_visit_time"].isdigit()
    assert subprocess.run(cmd, capture_output=True).returncode
    assert json.loads(output.read_text()) == [record]
    assert before == database.read_bytes()

    empty = root / "empty"
    empty.mkdir()
    with sqlite3.connect(empty / "History") as db:
        db.execute("CREATE TABLE urls(id, url, title, visit_count, typed_count, last_visit_time, hidden)")
        db.executemany("INSERT INTO urls VALUES(1,?,'',1,0,1,?)",
                       [("file:///fixture", 0), ("https://hidden.example/", 1)])
    output = root / "empty.json"
    subprocess.run([launcher, "export-history", empty, output], check=True)
    assert json.loads(output.read_text()) == []
    print("History preview, export, filtering and source preservation OK")


with tempfile.TemporaryDirectory() as work, ThreadingHTTPServer(("127.0.0.1", 0), Site) as site:
    threading.Thread(target=site.serve_forever, daemon=True).start()
    try:
        check(Path(work), f"http://127.0.0.1:{site.server_port}/sample")
    finally:
        site.shutdown()
