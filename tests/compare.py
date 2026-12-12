#!/usr/bin/env python3
"""Short, local CLI benchmark for headed Chrome on Omarchy. See BENCHMARK.md."""
import argparse
import http.server
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import statistics
import subprocess as sp
import sys
import tempfile
import threading
import time
import uuid

TOOLS = ("omaspaces", "cairn", "agent-browser", "playwright-cli", "browser-harness", "chrome-devtools")
CHROME = "/usr/bin/google-chrome-stable"
clock = time.perf_counter


class Form(http.server.BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_GET(self):
        if self.path != self.server.route:
            self.send_error(404)
            return
        self.server.arrivals.append(clock())
        html = f"""<!doctype html><meta charset=utf-8><title>Local test</title>
<h1>Booking</h1><label>City <input id=field></label>
<button id=go>Confirm</button>
<script>
document.querySelector('#go').onclick = e => {{
  if (e.isTrusted && document.querySelector('#field').value === 'Wroclaw 42')
    e.target.textContent = '{self.server.receipt}'
}}
</script>""".encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.send_header("Content-Length", str(len(html)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(html)


def hypr(command):
    return json.loads(sp.check_output(["hyprctl", "-j", command], timeout=4))


class Trial:
    def __init__(self, tool, root):
        self.tool = tool
        self.root = root
        self.name = uuid.uuid4().hex
        self.session = "-s=" + self.name[:12]
        self.browser = None
        self.calls = 0
        self.env = {k: v for k, v in os.environ.items() if not k.startswith(
            ("OMASPACES_", "CAIRN_", "EGO_", "BU_", "BH_", "AGENT_BROWSER_", "PLAYWRIGHT_", "CHROME_DEVTOOLS_"))}
        self.env.update(
            PATH="/usr/bin:" + os.environ["PATH"], OMASPACES_HOME=str(root / "oma"),
            CAIRN_LINUX_STATE_DIR=str(root / "state"), EGO_LINUX_STATE_DIR=str(root / "state"),
            CAIRN_PROFILE_DIR=str(root / "profiles"), CAIRN_BROWSER_STATE_DIR=str(root / "browser"),
            CAIRN_SHELL="chrome", CAIRN_LINUX_HEADLESS="0", CAIRN_CHROME_PROXY="off",
            CAIRN_CHROME_BIN=CHROME, CHROME_DEVTOOLS_SESSION_ID=self.name,
            BH_HOME=str(root / "bh"), BH_TMP_DIR=str(root / "ipc"), BU_NAME=self.name[:12], BH_TELEMETRY="0",
        )

    def run(self, *args, stdin=None):
        self.calls += 1
        p = sp.run(args, cwd=self.root, env=self.env, input=stdin, text=True,
                   capture_output=True, timeout=30)
        if p.returncode or "### Error" in p.stdout:
            raise RuntimeError(f"{args[0]} ({p.returncode}) {(p.stderr or p.stdout)[-500:]}")
        return p.stdout

    def start(self):
        if self.tool in ("omaspaces", "cairn"):
            return  # These CLIs start their own headed browser.
        data = self.root / "chrome"
        self.browser = sp.Popen([
            CHROME, "--class=OmaSpacesChrome", "--ozone-platform=wayland",
            f"--user-data-dir={data}", "--remote-debugging-address=127.0.0.1",
            "--remote-debugging-port=0", "--no-first-run", "--no-default-browser-check",
            "--disable-background-networking", "about:blank",
        ], cwd=self.root, env=self.env, stdout=sp.DEVNULL, stderr=sp.DEVNULL, start_new_session=True)
        port_file = data / "DevToolsActivePort"
        deadline = clock() + 10
        while not port_file.exists() or not port_file.stat().st_size:
            if self.browser.poll() is not None or clock() > deadline:
                raise RuntimeError("private Chrome did not start")
            time.sleep(.005)
        self.addr = f"http://127.0.0.1:{int(port_file.read_text().splitlines()[0])}"
        if self.tool == "playwright-cli":
            self.run(self.tool, self.session, "attach", "--cdp=" + self.addr)
        if self.tool == "chrome-devtools":
            self.run(self.tool, "start", "--browserUrl=" + self.addr,
                     "--usageStatistics=false", "--workspace=" + str(self.root))
        if self.tool == "browser-harness":
            self.env["BU_CDP_URL"] = self.addr

    def execute(self, url, cold):
        tool = self.tool
        if tool in ("omaspaces", "cairn"):
            prefix = ["omaspaces", "run", "ego-browser"] if tool == "omaspaces" else ["cairn"]
            return self.run(*prefix, "nodejs", stdin=f"""
const t = await taskSpace('Bench')
const p = t.page('p1')
await p.goto('{url}')
console.log(await p.snapshot())
await p.fill('#field', 'Wroclaw 42')
await p.click('#go')
console.log(await p.snapshot())
""")
        if tool == "agent-browser":
            return self.run(tool, "--session", self.name[:12], "--cdp", self.addr, "batch", "--bail",
                            stdin=json.dumps([["open", url], ["snapshot"], ["fill", "#field", "Wroclaw 42"],
                                              ["click", "#go"], ["snapshot"]]))
        if tool == "playwright-cli":
            return self.run(tool, self.session, "run-code", f"""async page => {{
await page.goto('{url}')
const body = page.locator('body')
const before = await body.ariaSnapshot()
await page.fill('#field', 'Wroclaw 42')
await page.click('#go')
return [before, await body.ariaSnapshot()]
}}""")
        if tool == "browser-harness":
            return self.run(tool, stdin=f"""
{'new_tab' if cold else 'goto_url'}('{url}')
wait_for_element('#field')
def snap():
    print([n.get('name', {{}}).get('value') for n in cdp('Accessibility.getFullAXTree')['nodes']])
snap()
cdp('Emulation.setFocusEmulationEnabled', enabled=True)
try:
    fill_input('#field', 'Wroclaw 42', clear_first=False)
    click_at_xy(*js("(() => {{const r=document.querySelector('#go').getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]}})()"))
    snap()
finally:
    cdp('Emulation.setFocusEmulationEnabled', enabled=False)
""")
        if tool == "chrome-devtools":
            self.run(tool, "navigate_page", "1", "--url=" + url)
            before = self.run(tool, "take_snapshot", "1")

            def uid(role):
                m = re.search(r"uid=([\w-]+)\s+" + role, before)
                if not m:
                    raise RuntimeError(before[-500:])
                return m[1]

            self.run(tool, "fill", "1", uid("textbox"), "Wroclaw 42")
            return before + self.run(tool, "click", "1", uid("button"), "--includeSnapshot")
        raise ValueError(tool)

    def measure(self, server, cold):
        server.route = "/" + secrets.token_hex(8)
        server.receipt = "Verified-" + secrets.token_hex(10)
        server.arrivals = []
        url = f"http://127.0.0.1:{server.server_port}{server.route}"
        self.calls = 0
        start = clock()
        if cold:
            self.start()
        output = self.execute(url, cold)
        end = clock()
        before, receipt, _ = output.partition(server.receipt)
        if (len(server.arrivals) != 1 or "Booking" not in before or "Confirm" not in before
                or not receipt):
            raise RuntimeError(f"GET count {len(server.arrivals)}, unverified output {output[-490:]}")
        return {"ms": round(1000 * (end - start), 1),
                "to_get_ms": round(1000 * (server.arrivals[0] - start), 1), "calls": self.calls}

    def close(self):
        try:
            if self.tool in ("omaspaces", "cairn"):
                self.run(self.tool, "stop")
            elif self.tool == "agent-browser":
                self.run(self.tool, "--session", self.name[:12], "close")
            elif self.tool == "playwright-cli":
                self.run(self.tool, self.session, "detach")
            elif self.tool == "chrome-devtools":
                self.run(self.tool, "stop")
            elif self.tool == "browser-harness" and "BU_CDP_URL" in self.env:
                self.run(self.tool, "--reload")
        finally:
            if self.browser and self.browser.poll() is None:
                self.browser.terminate()
                self.browser.wait(timeout=10)


def compare(tools, rounds, server):
    rows = []
    for i in range(rounds):
        offset = i % len(tools)
        for tool in tools[offset:] + tools[:offset]:
            row = {"round": i + 1, "tool": tool}
            print(i + 1, tool, file=sys.stderr, end=" ", flush=True)
            with tempfile.TemporaryDirectory(prefix="ob-", dir="/var/tmp") as tmp:
                trial = Trial(tool, Path(tmp))
                before = hypr("activewindow").get("address")
                existing = {w["address"] for w in hypr("clients")}
                try:
                    row["cold"] = trial.measure(server, True)
                    row["warm"] = trial.measure(server, False)
                    windows = [w for w in hypr("clients") if w["address"] not in existing
                               and w["class"] == ("Cairn" if tool == "cairn" else "OmaSpacesChrome")]
                    row["parked"] = bool(windows) and all(
                        w["workspace"]["name"] == ("special:cairn" if tool == "cairn" else "special:omaspaces")
                        for w in windows)
                    row["same_focus"] = before == hypr("activewindow").get("address")
                except (RuntimeError, sp.SubprocessError) as error:
                    row["error"] = type(error).__name__
                    print(str(error)[:600], file=sys.stderr)
                finally:
                    trial.close()
            print(row, file=sys.stderr, flush=True)
            rows.append(row)
    for tool in tools:
        for phase in ("cold", "warm"):
            times = [r[phase]["ms"] for r in rows if r["tool"] == tool and phase in r]
            if times:
                print(tool, phase, len(times), statistics.median(times), min(times), max(times), file=sys.stderr)
    return rows


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rounds", type=int, default=len(TOOLS))
    parser.add_argument("--tools", nargs="+", choices=TOOLS, default=list(TOOLS))
    args = parser.parse_args()
    if args.rounds < 1:
        parser.error("rounds must be positive")
    for cmd in [*args.tools, CHROME, "hyprctl"]:
        if not shutil.which(cmd):
            parser.error(f"not installed: {cmd}")
    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), Form) as httpd:
        threading.Thread(target=httpd.serve_forever, daemon=True).start()
        try:
            results = compare(args.tools, args.rounds, httpd)
        finally:
            httpd.shutdown()
    print(json.dumps(results, indent=2))
    sys.exit(any("error" in row or not row["parked"] for row in results))
