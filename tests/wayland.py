"""Run a disposable Hyprland window, optionally visible on a named laptop output."""

import json
import os
import runpy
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
        self.wfile.write(b"""<input aria-label="Name"><button>Ready</button><output></output><script>
const out = document.querySelector("output")
out.textContent = localStorage.receipt + "|" + document.cookie
document.querySelector("button").onclick = e => {
  if (!e.isTrusted || document.querySelector("input").value !== location.search.slice(1)) return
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


def node(source):
    return sp.check_output([binary, "nodejs"], text=True, input=source, timeout=12,
                           env={**os.environ, "OMASPACES_PROFILE": profile}).strip()


def replay(root, start):
    trial = legacy["Trial"]("omaspaces", root)
    trial.env.update(PATH=str(Path(binary).parent) + ":" + os.environ["PATH"],
                     OMASPACES_PROFILE=profile)
    ready = time.monotonic()
    for cold in (True, False):
        server.route = "/" + secrets.token_hex(8)
        server.receipt = "Verified-" + secrets.token_hex(10)
        server.arrivals = []
        if not cold:
            start = time.monotonic()
        result = trial.execute(f"http://127.0.0.1:{server.server_port}{server.route}", cold)
        elapsed = round(1000 * (time.monotonic() - start))
        assert server.receipt in result and "Booking" in result and "Confirm" in result.split(server.receipt)[0], result
        assert len(server.arrivals) == 1
        print(json.dumps(dict(cold=cold, socket_ms=round(1000*(ready-start)) if cold else 0,
                              get_ms=round(1000*(server.arrivals[0]-start)), receipt_ms=elapsed)),
              flush=True)


def check_theme(client, palette):
    from io import BytesIO
    from PIL import Image

    def matches(top, background):
        win = client()
        assert win["monitor"] == screen_id
        x, y = win["at"]
        w, h = win["size"]
        # Probe both native controls and document pixels without saving any images.
        def sample(dx, dy):
            data = sp.check_output(["grim", "-g", f"{x+dx},{y+dy} 3x3", "-"])
            return Image.open(BytesIO(data)).convert("RGB").getpixel((1, 1))
        return sample(3, 14) == top and sample(12, h-16) == background

    screen_id = client()["monitor"]
    until(lambda: matches((9, 15, 13), (17, 28, 24)))
    palette.write_text('background = "#eff1f5"\nforeground = "#4c4f69"\ndarker_background = "#d7d8dc"\n')
    until(lambda: matches((215, 216, 220), (239, 241, 245)))
    print("Native toolbar and new tab changed together", flush=True)


def run(root, previous, old=None):
    pidfile = root / "pid"
    pidfile.unlink(missing_ok=True)
    env = dict(XDG_DATA_HOME=root / "data", XDG_CACHE_HOME=root / "cache",
               OMASPACES_PROFILE=profile)
    if os.getenv("CHECK_THEME"):
        assert os.getenv("LAPTOP_OUTPUT") and not legacy
        env["XDG_STATE_HOME"] = root / "state"
        palette = root / "state/omarchy/current/theme/colors.toml"
        palette.parent.mkdir(parents=True, exist_ok=True)
        palette.write_text('background = "#111c18"\nforeground = "#c1c497"\ndarker_background = "#090f0d"\n')
    launcher = root / "launch"
    launcher.write_text("#!/bin/sh\necho $$ > " + str(pidfile) + "\nexec env " +
                        shlex.join([f"{k}={v}" for k, v in env.items()] + [binary]) +
                        f" >{root}/log 2>&1\n")
    launcher.chmod(0o700)
    before = json.loads(command("hyprctl", "activewindow", "-j")).get("address")
    rules = f"workspace special:{profile} silent; no_initial_focus on"
    screen = os.getenv("LAPTOP_OUTPUT")
    if screen:
        assert screen.startswith("eDP-")
        monitor, = [m for m in json.loads(command("hyprctl", "monitors", "-j")) if m["name"] == screen]
        workspace = monitor["activeWorkspace"]["id"]
        assert workspace > 0
        rules = f"monitor {screen}; workspace {workspace} silent; no_initial_focus on"
    start = time.monotonic()
    command("hyprctl", "dispatch", f"hl.dsp.exec_cmd('[{rules}] {launcher}')")
    pid = int(until(lambda: pidfile.exists() and pidfile.read_text().strip()))
    sock = Path(os.environ["XDG_RUNTIME_DIR"]) / f"omaspaces-{profile}.sock"

    def client():
        return next((w for w in json.loads(command("hyprctl", "clients", "-j"))
                     if w["pid"] == pid), None)

    try:
        until(sock.exists)
        if screen:
            assert until(client)["monitor"] == monitor["id"]
        if os.getenv("CHECK_THEME"):
            return check_theme(client, palette)
        if legacy:
            return replay(root, start)
        if old:
            node(f"""
import assert from 'node:assert/strict'
const [saved] = await listTaskSpaces()
assert.equal(saved.attached,false)
assert.equal(saved.name,"Test")
assert.equal(saved.displayName,"Desktop alias")
assert.deepEqual(saved.labels,['p1','p2'])
await assert.rejects(useTaskSpace({old}),/closed or unknown/)
const t=await reattachTaskSpace(saved.spaceId)
await t.page("p2").waitForSelector("button")
assert.ok((await t.page("p2").snapshot()).includes("{previous}|test={previous}"))
await t.finish({{keep:[]}})
""")
        for i in range(2):
            token = secrets.token_hex(8)
            source = f"""
import assert from 'node:assert/strict'
const t = {'await useTaskSpace(' + task + ')' if i else 'await createTaskSpace("Test", {durable:true})'}
const p = t.page('p1')
await p.goto('http://127.0.0.1:{server.server_port}/?{token}')
const initial = await p.snapshot()
assert.ok(initial.includes('Ready'), initial)
assert.ok(initial.includes('{previous + "|test=" + previous if previous else "undefined|"}'), initial)
const tree=await p.ax()
const ref=tree.split('\\n').find(row=>row.includes('textbox')).split(' ').at(-1)
await p.fill(ref,"{token}")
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
        assert win["class"]=="omaspaces" and not win["xwayland"] and win["mapped"]
        assert win["workspace"]["name"] == (str(workspace) if screen else "special:" + profile)
        focus = before == json.loads(command("hyprctl", "activewindow", "-j")).get("address")
        node(f"""
import assert from 'node:assert/strict'
const t = await useTaskSpace({task})
await t.page("p2").goto('http://127.0.0.1:{server.server_port}/?restore')
await t.handOff()
await assert.rejects(t.page('p1').snapshot(), /Human has control/)
await assert.rejects(t.waitForControl({{timeout:40}}), /Still under human control/)
const other = await createTaskSpace("Independent")
await other.finish({{keep:[]}})
""")
        def cli(*args):
            return json.loads(command("env", f"OMASPACES_PROFILE={profile}", binary, *args))

        status = sock.with_suffix(".waiting")
        assert status.read_text() == "1"
        assert cli("rename", task, "Desktop alias")
        if screen:
            assert cli("show", task, "p2") == int(task)
            assert cli("waiting") == int(task)
        other = cli("new")
        listing = cli("list")
        assert listing[0]["name"] == "Test" and listing[0]["displayName"] == "Desktop alias"
        assert not listing[0]["agent"] and listing[1]["name"] == "Space 1"
        if screen:
            assert cli("show", str(other)) == other
            assert cli("waiting") == int(task)
        node(f"""
import assert from 'node:assert/strict'
await assert.rejects((await useTaskSpace({task})).page().snapshot(), /Human has control/)
await (await useTaskSpace({other})).finish({{keep:[]}})
""")
        print(json.dumps(dict(first_ms=first, warm_ms=elapsed, same_focus=focus)), flush=True)
        return previous, task
    finally:
        if win := until(client):
            command("hyprctl", "dispatch", 'hl.dsp.window.close({window="address:' + win["address"] + '"})')
        until(lambda: not Path(f"/proc/{pid}").exists())


binary = os.path.abspath(os.environ.get("OMASPACES_BIN", "target/release/omaspaces"))
legacy = runpy.run_path("archive/chrome-0.8.1/tests/compare.py") if os.getenv("REPLAY") else None
server = HTTPServer(("127.0.0.1", 0), legacy["Form"] if legacy else Page)
threading.Thread(target=server.serve_forever, daemon=True).start()
for _ in range(int(os.environ.get("ROUNDS", 1))):
    profile = "probe" + secrets.token_hex(5)
    with tempfile.TemporaryDirectory() as folder:
        receipt = run(Path(folder), "")
        if not legacy and not os.getenv("CHECK_THEME"):
            run(Path(folder), *receipt)
