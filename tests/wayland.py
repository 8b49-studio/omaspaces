"""Run a disposable native window on a silent Hyprland workspace."""

import json
import os
import secrets
import shlex
import subprocess as sp
import tempfile
import threading
import time
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path


class Page(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(b"""<button>Ready</button><output></output><script>
const out = document.querySelector("output")
out.textContent = localStorage.receipt + "|" + document.cookie
document.querySelector("button").onclick = e => {
  if (!e.isTrusted) return
  const token = location.search.slice(1)
  document.cookie = "test=" + token + "; Max-Age=3600; Path=/"
  localStorage.receipt = token
  out.textContent = "Trusted-" + token
}
</script>""")


def until(check):
    end = time.monotonic() + 10
    while time.monotonic() < end:
        if result := check():
            return result
        time.sleep(0.02)
    raise TimeoutError(check)


def command(*args):
    return sp.check_output(args, text=True, timeout=12).strip()


def return_button(pid):
    def find():
        data = json.loads(command("agent-desktop", "list-windows", "--app", "omaspaces"))
        return next((w["id"] for w in data.get("data", []) if w["pid"] == pid
                     and w["title"].endswith(profile)), None)

    window = until(find)
    tree = command("agent-desktop", "snapshot", "--session", profile, "--app",
                   "omaspaces", "--window-id", window, "-i")
    ref = sp.check_output(
        ["jq", "-er", '..|objects|select(.name?=="Return to agent")|.ref_id'],
        input=tree, text=True).strip()
    assert json.loads(command("agent-desktop", "click", "--session", profile, ref))["ok"]


def node(source):
    return sp.check_output([binary, "nodejs"], text=True, input=source, timeout=12,
                           env={**os.environ, "OMASPACES_PROFILE": profile}).strip()


def run(root, previous):
    pidfile = root / "pid"
    pidfile.unlink(missing_ok=True)
    env = dict(XDG_DATA_HOME=root / "data", XDG_CACHE_HOME=root / "cache",
               OMASPACES_PROFILE=profile, QT_QPA_PLATFORM="wayland")
    launcher = root / "launch"
    launcher.write_text("#!/bin/sh\necho $$ > " + str(pidfile) + "\nexec env " +
                        shlex.join([f"{k}={v}" for k, v in env.items()] + [binary]) +
                        f" >{root}/log 2>&1\n")
    launcher.chmod(0o700)
    before = json.loads(command("hyprctl", "activewindow", "-j")).get("address")
    start = time.monotonic()
    command("hyprctl", "dispatch",
            f"hl.dsp.exec_cmd('[workspace special:{profile} silent; no_initial_focus on] {launcher}')")
    pid = int(until(lambda: pidfile.exists() and pidfile.read_text().strip()))
    sock = Path(os.environ["XDG_RUNTIME_DIR"]) / f"omaspaces-{profile}.sock"

    def client():
        return next((w for w in json.loads(command("hyprctl", "clients", "-j"))
                     if w["pid"] == pid), None)

    try:
        until(sock.exists)
        for i in range(2):
            token = secrets.token_hex(8)
            source = f"""
import assert from 'node:assert/strict'
const t = {'await useTaskSpace(' + task + ')' if i else 'await createTaskSpace("Test")'}
const p = t.page('p1')
await p.goto('http://127.0.0.1:{server.server_port}/?{token}')
const initial = await p.snapshot()
assert.ok(initial.includes('Ready'), initial)
assert.ok(initial.includes('{previous + "|test=" + previous if previous else "undefined|"}'), initial)
await p.click('button')
for(let n=0; n<100; n++) {{
  if((await p.snapshot()).includes('Trusted-{token}')) break
  await new Promise(resolve => setTimeout(resolve,10))
}}
assert.ok((await p.snapshot()).includes('Trusted-{token}'))
console.log(t.spaceId)
"""
            if i:
                start = time.monotonic()
            task = str(int(node(source)))
            elapsed = round(1000 * (time.monotonic() - start))
            if not i:
                first = elapsed
            previous = token
        win = until(client)
        assert not win["xwayland"] and win["mapped"]
        assert win["workspace"]["name"] == "special:" + profile
        focus = before == json.loads(command("hyprctl", "activewindow", "-j")).get("address")
        node(f"""
import assert from 'node:assert/strict'
const t = await useTaskSpace({task})
await t.handOff()
await assert.rejects(t.page('p1').snapshot(), /Human has control/)
await assert.rejects(t.waitForControl({{timeout:40}}), /Still under human control/)
const other = await createTaskSpace("Independent")
await other.finish({{keep:[]}})
""")
        return_button(pid)
        node(f"""
import assert from 'node:assert/strict'
const t = await useTaskSpace({task})
assert.ok((await t.waitForControl({{timeout:2000}})).resumed)
assert.ok((await t.page('p1').snapshot()).includes('Trusted-{token}'))
await t.finish({{keep:[]}})
await assert.rejects(useTaskSpace({task}), /closed or unknown/)
""")
        print(json.dumps(dict(first_ms=first, warm_ms=elapsed, same_focus=focus)), flush=True)
        return previous
    finally:
        if win := client():
            command("hyprctl", "dispatch", 'hl.dsp.window.close({window="address:' + win["address"] + '"})')
        until(lambda: not Path(f"/proc/{pid}").exists())


binary = os.path.abspath(os.environ.get("OMASPACES_BIN", "target/release/omaspaces"))
server = HTTPServer(("127.0.0.1", 0), Page)
threading.Thread(target=server.serve_forever, daemon=True).start()
for _ in range(int(os.environ.get("ROUNDS", 1))):
    profile = "probe" + secrets.token_hex(5)
    with tempfile.TemporaryDirectory() as folder:
        receipt = run(Path(folder), "")
        run(Path(folder), receipt)
