"""Benchmark lazy URL imports through the release controller on private Sway."""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import threading
import time

import psutil
from browser_metrics import measure


class Page(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def parse_request(self):
        if not super().parse_request():
            return False
        self.server.requests.append(self.path)
        return True

    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.end_headers()
        self.wfile.write(b"""<link rel="icon" href="data:,"><body><script>
            document.body.innerText = location.pathname + '|' + document.visibilityState
            </script>""")


def run(root, server):
    launcher = root / "omaspaces-chromium"
    shutil.copy2("chromium/target/release/omaspaces-chromium", launcher)
    chrome = Path(os.getenv("OMA_CHROMIUM_BIN", "/usr/lib/chromium/chromium"))
    (root / "chrome").symlink_to(chrome)
    env = dict(os.environ, HOME=str(root), XDG_CONFIG_HOME=str(root / "config"),
               OMASPACES_PROFILE="lazy-test")
    origin = f"http://127.0.0.1:{server.server_port}"
    product = subprocess.check_output([chrome, "--version"], env=env, text=True).strip()

    def cli(*args):
        return json.loads(subprocess.check_output([launcher, *args], env=env, timeout=30))

    imports = {}
    for i in range(4):
        name = f"task-{i}"
        export = root / f"{name}.txt"
        export.write_text("".join(f"{origin}/{name}/{n}\n" for n in range(1, 251)))
        selection = root / f"{name}.json"
        selection.write_text(json.dumps([row["token"] for row in cli("inspect-urls", export)]))
        imports[name] = (export, "--selection", selection)

    def sample(stage, expected, **timings):
        time.sleep(1)
        metrics = measure(browser)
        assert sorted(server.requests) == sorted(expected), server.requests
        print(json.dumps(dict(stage=stage, product=product, requests=len(server.requests),
                              **metrics, **timings)), flush=True)

    with subprocess.Popen([launcher, "agent"], env=env, text=True,
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as agent:
        try:
            assert agent.stdout.readline().startswith("Ready lazy-test.")
            browser, = psutil.Process(agent.pid).children()
            assert chrome.samefile(browser.exe())
            assert cli("task", "list") == []
            sample("baseline", [])

            start = time.monotonic_ns()
            ids = {name: str(cli("task", "import-urls", name, *args))
                   for name, args in imports.items()}
            import_us = (time.monotonic_ns() - start) // 1000
            assert len(set(ids.values())) == 4
            saved = cli("tasks")
            assert len(saved) == 4 and {row["label"] for row in saved} == set(ids)
            labels = sorted(f"p{n}" for n in range(1, 251))
            assert all(sorted(row["pages"]) == labels for row in saved)
            sample("imported", [], tasks=4, pages=1000, import_us=import_us)

            args = []
            paths = []
            for (name, task), n in zip(ids.items(), (1, 83, 167, 250)):
                args.extend((task, f"p{n}"))
                paths.append(f"/{name}/{n}")
            assert not server.requests
            start = time.monotonic_ns()
            result = cli("task", "read", *args)
            read_us = (time.monotonic_ns() - start) // 1000
            assert result == [path + "|hidden" for path in paths], result
            sample("read", paths, read_us=read_us)

            start = time.monotonic_ns()
            for task in ids.values():
                assert cli("task", "finish", task)
            finish_us = (time.monotonic_ns() - start) // 1000
            assert cli("task", "list") == [] and cli("tasks") == []
            sample("finished", paths, tasks=0, finish_us=finish_us)
        finally:
            if agent.poll() is None:
                try:
                    print("quit", file=agent.stdin, flush=True)
                    agent.wait(timeout=15)
                finally:
                    if agent.poll() is None:
                        agent.kill()
    assert agent.returncode == 0 and not browser.is_running()
    assert sorted(server.requests) == sorted(paths), server.requests


if not __debug__:
    raise RuntimeError("benchmark requires Python assertions")
if "SWAYSOCK" not in os.environ or "HYPRLAND_INSTANCE_SIGNATURE" in os.environ:
    raise RuntimeError("use tests/headless.sh")
outputs = json.loads(subprocess.check_output(["swaymsg", "-t", "get_outputs"]))
if [output["name"] for output in outputs] != ["HEADLESS-1"]:
    raise RuntimeError("expected exactly one virtual output")
with tempfile.TemporaryDirectory() as work, ThreadingHTTPServer(("127.0.0.1", 0), Page) as server:
    server.requests = []
    threading.Thread(target=server.serve_forever, daemon=True).start()
    try:
        run(Path(work), server)
    finally:
        server.shutdown()
