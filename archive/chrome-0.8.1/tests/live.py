#!/usr/bin/env python3
"""Exercise the installed app on Hyprland with disposable profiles and loopback pages."""
import argparse
import concurrent.futures
import contextlib
import http.server
import json
import os
from pathlib import Path
import secrets
import shutil
import socket
import subprocess as sp
import tempfile
import threading
import time

BINARY = os.environ.get("OMASPACES_CLI", "omaspaces")
CLASS = "OmaSpacesChrome"


class Fixture(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.send_header("Cache-Control", "no-store")
        if self.path == "/race-1/p1":
            self.send_header("Set-Cookie", self.server.test_cookie + "; HttpOnly; SameSite=Lax; Path=/; Max-Age=600")
        self.end_headers()
        if self.path == "/test-session":
            signed_in = self.server.test_cookie in self.headers.get("Cookie", "").split("; ")
            self.wfile.write(b"<main>signed in</main>" if signed_in else b"<main>guest</main>")
            return
        self.wfile.write(b"""<title>Private fixture</title><input id="field">
            <button onclick="this.textContent=event.isTrusted+' '+field.value">Save</button>
            <a target="_blank" href="/another">Another</a>""")

    def log_message(self, *args):
        pass


def command(*args, check=True, source=None):
    result = sp.run([BINARY, *args], input=source, capture_output=True, text=True, timeout=50)
    if check and result.returncode:
        raise RuntimeError(result.stderr[:1600])
    if not check:
        assert result.returncode != 0, (args, "unexpected success")
    return result.stdout.strip()


def js(source, **options):
    return command("run", "ego-browser", "nodejs", source=source, **options)


def hypr(command):
    return json.loads(sp.check_output(["hyprctl", "-j", command]))


def wait_for(predicate, seconds=8):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        value = predicate()
        if value:
            return value
        time.sleep(0.05)
    raise AssertionError(f"Deadline exceeded: {predicate}")


def spaces():
    return {s["name"]: s for s in json.loads(command("list"))["spaces"]}


def overview():
    return {s["id"]: s for s in json.loads(command("overview"))}


def own_windows():
    return [w for w in hypr("clients") if w["class"] == CLASS and w["pid"] not in previous]


def assert_visible(*windows):
    shown = {w["address"] for w in own_windows() if w["workspace"]["name"] != "special:omaspaces"}
    assert shown == {w["address"] for w in windows}, shown


def assert_focus(expected):
    assert hypr("activewindow").get("address") == expected


def focus_events():
    events = socket.socket(socket.AF_UNIX)
    events.connect(os.path.join(os.environ["XDG_RUNTIME_DIR"], "hypr",
                                os.environ["HYPRLAND_INSTANCE_SIGNATURE"], ".socket2.sock"))
    events.setblocking(False)
    return events


def assert_unchanged_focus(events, focused):
    assert_focus(focused)
    stream = b""
    with contextlib.suppress(BlockingIOError):
        while chunk := events.recv(65536):
            stream += chunk
    transitions = [line.partition(b">>")[2].removeprefix(b"0x") for line in stream.splitlines()
                   if line.startswith(b"activewindowv2>>")]
    if any(addr != (focused or "").removeprefix("0x").encode() for addr in transitions):
        raise AssertionError(f"Background focus changed {transitions} (initial {focused})")


def select_first_tab(window):
    address = window["address"]
    assert hex(int(address, 16)) == address
    assert window["class"] == CLASS and window["pid"] in {w["pid"] for w in own_windows()}
    for state in ("down", "up"):
        operation = ('hl.dsp.send_key_state({mods="CTRL", key="1", '
                     f'state="{state}", window="address:{address}"}})')
        assert sp.check_output(["hyprctl", "dispatch", operation], text=True).strip() == "ok"
    wait_for(lambda: hypr("activewindow").get("title", "").startswith("Private fixture"))
    assert_focus(address)


def close_window(window):
    address = window["address"]
    assert hex(int(address, 16)) == address
    assert any(w["pid"] == window["pid"] and w["address"] == address for w in own_windows())
    operation = f'hl.dsp.window.close({{window="address:{address}"}})'
    assert sp.check_output(["hyprctl", "dispatch", operation], text=True).strip() == "ok"


def shared_profile():
    focused = hypr("activewindow").get("address")
    with focus_events() as events:
        with concurrent.futures.ThreadPoolExecutor() as pool:
            contenders = [pool.submit(command, "nodejs", "-e", f"""
const t=await taskSpace("race-{i}",{{profileId:"beta"}})
await t.page("p1").goto(process.env.OMA_TEST_URL+"/race-{i}/p1")
""") for i in [1, 2]]
            for job in contenders:
                job.result()
        created = spaces()
        assert set(created) == {"race-1", "race-2"}
        assert all(s["profile"] == "beta" and s["state"] == "agent" for s in created.values())
        a, b = created["race-1"]["id"], created["race-2"]["id"]
        assert a != b
        targets = json.loads(js(f"""
const a=await taskSpace({a}), b=await taskSpace({b})
await a.page("p1").evaluate(()=>localStorage.setItem("shared","from-a"))
if(await b.page("p1").evaluate(()=>localStorage.getItem("shared"))!=="from-a") throw Error("not shared")
const targets=[]
for(const [name,t] of [["race-1",a],["race-2",b]]){{
  const q=await t.newPage()
  await q.goto(process.env.OMA_TEST_URL+"/"+name+"/p2")
  await q.evaluate(s=>document.title=s,name)
}}
for(const t of [a,b]){{
  const tabs=await t.tabs()
  if(tabs.length!==2) throw Error("wrong tab count")
  for(const label of ["p1","p2"]){{
    const tab=tabs.find(tab=>tab.page?.label===label)
    targets.push([tab.targetId,new URL(tab.url).pathname])
  }}
}}
console.log(JSON.stringify(targets))
"""))
        assert [path for _, path in targets] == ["/race-1/p1", "/race-1/p2", "/race-2/p1", "/race-2/p2"]
        assert len({target for target, _ in targets if target}) == 4
        windows = own_windows()
        assert len(windows) == 2 and len({w["pid"] for w in windows}) == 1
        assert_visible()
        assert_unchanged_focus(events, focused)
    print("PASS concurrent Spaces share a profile and storage, four distinct tabs, unchanged foreground")

    command("take", a)
    wait_for(lambda: "race-1" in hypr("activewindow").get("title", ""))
    first = hypr("activewindow")
    assert "race-1" in first["title"]
    assert_visible(first)
    assert not spaces()["race-2"]["visible"]
    tiles = overview()
    assert set(tiles) == {a, b}
    assert all(t["pid"] == first["pid"] and t["tabs"] == 2 for t in tiles.values())
    assert tiles[a]["addresses"] == [first["address"]]
    command("openWindow", b, tiles[b]["revision"])
    wait_for(lambda: "race-2" in hypr("activewindow").get("title", ""))
    second = hypr("activewindow")
    assert "race-2" in second["title"]
    assert first["address"] != second["address"] and second["pid"] == first["pid"]
    assert tiles[b]["addresses"] == [second["address"]]
    assert_visible(first, second)
    command("pin", a)
    tiles = overview()
    assert tiles[a]["pinned"] and not tiles[b]["pinned"]
    command("return-visible", b, tiles[b]["revision"])
    assert_visible(first, second)
    assert_focus(second["address"])
    assert overview()[a]["state"] == "human" and overview()[b]["state"] == "agent"
    command("take-visible", b, overview()[b]["revision"])
    assert_visible(first, second)
    command("return-visible", b, tiles[b]["revision"], check=False)
    assert overview()[b]["state"] == "human"
    print("PASS visible handback leaves a same-process peer alone and rejects an old click")
    command("show", a)
    assert_visible(first)
    command("show", b)
    assert_visible(first, second)
    select_first_tab(second)
    command("return-active")
    returned = spaces()
    assert returned["race-1"]["state"] == "human" and returned["race-1"]["visible"]
    assert returned["race-2"]["state"] == "agent" and not returned["race-2"]["visible"]
    assert_visible(first)
    command("show", a)
    assert_focus(first["address"])
    with focus_events() as events:
        js(f"""
const t=await takeOverTaskSpace({b})
if(t.userPage()?.targetId!=={json.dumps(targets[2][0])}) throw Error("wrong shared-profile handback")
const p3=await t.newPage()
await p3.goto(process.env.OMA_TEST_URL+"/test-session")
if((await t.tabs()).length!==3 || !(await p3.snapshot()).includes("signed in"))
  throw Error("background tab did not share the test login")
await p3.close()
await t.page("p1").click("button")
if(!(await t.page("p1").snapshot()).includes("true")) throw Error("background tab lost control")
await t.page("p2").close()
""")
        assert_unchanged_focus(events, first["address"])
    assert hypr("activewindow")["title"] == first["title"]
    assert_visible(first)
    assert overview()[a]["tabs"] == 2
    print("PASS background tab opens, shares the HttpOnly test login and closes without switching the human window")
    command("take", b)
    assert_focus(second["address"])
    assert_visible(first, second)
    assert overview()[b]["tabs"] == 1
    close_window(second)
    wait_for(lambda: set(spaces()) == {"race-1"} and len(own_windows()) == 1)
    assert_visible(first)
    assert overview()[a]["pinned"]
    print("PASS same-PID take, openWindow, pin, park, exact handback and closing the last tab of one Space")

    sibling = command("new", "", "beta")
    assert overview()[sibling]["pid"] == first["pid"]
    assert_visible(first, hypr("activewindow"))
    command("close", sibling)
    assert set(spaces()) == {"race-1"}
    assert_visible(first)
    command("return", a)
    js(f"""
const t=await takeOverTaskSpace({a})
const tabs=await t.tabs()
if(tabs.length!==2 || !{json.dumps([target for target, _ in targets[:2]])}.every(id=>tabs.some(tab=>tab.targetId===id)))
  throw Error("sibling close changed original tabs")
if(await t.page("p1").evaluate(()=>localStorage.getItem("shared"))!=="from-a") throw Error("lost storage")
""")
    command("take", a)
    assert_focus(first["address"])
    close_window(first)
    wait_for(lambda: not spaces() and not own_windows())
    print("PASS panel creation and CLI close preserve sibling targets, closing the last window frees profile")
    js("""
for(const id of ["beta","alpha"]){
  const task=await taskSpace("reopened-"+id,{profileId:id})
  const p=task.page("p1")
  await p.goto(process.env.OMA_TEST_URL+"/test-session")
  const expected=id==="beta"?"signed in":"guest"
  if(!(await p.snapshot()).includes(expected)) throw Error("unexpected test login on "+id)
  await task.finish({keep:[]})
}
""")
    wait_for(lambda: not spaces() and not own_windows())
    print("PASS test login survives reopening the profile and remains isolated from a different profile")


def run(root, graphics):
    assert not spaces() and not (root / "host/host.sock").exists()
    guide = command("run", "ego-browser", "skill")
    assert "OmaSpaces" in guide and "page.actIntent({ kind," in guide and "page.act(" not in guide
    assert not (root / "host/host.sock").exists()
    assert json.loads(command("graphics")) == {"mode": "auto", "spaces": []}
    command("graphics", "invalid", check=False)
    assert json.loads(command("graphics", graphics)) == {"mode": graphics, "spaces": []}
    assert not (root / "host/host.sock").exists()
    for profile in ["Alpha", "Beta"]:
        assert json.loads(command("profile", profile))["id"] == profile.lower()
    command("profile", "Alpha", check=False)
    focused = hypr("activewindow").get("address")
    events = focus_events()
    empty = {"agent": 0, "human": 0, "waiting": 0, "kept": 0}
    assert json.loads(command("summary")) == empty
    marker = root / "desktop.changed"
    stamp = marker.stat().st_mtime_ns
    js("""
const ids=(await profiles()).map(p=>p.id)
if(!ids.includes("alpha")||!ids.includes("beta")) throw Error("profiles")
for(const id of ["alpha","beta"]){
  const task=await taskSpace(id,{profileId:id})
  const p=task.page("p1")
  await p.goto(process.env.OMA_TEST_URL)
  if(await p.evaluate(()=>localStorage.getItem('marker'))) throw Error('profile leak')
  await p.evaluate(s=>localStorage.setItem('marker',s),id)
  if(id==="alpha"){
    await p.fill('#field',id)
    await p.click('button')
  }else{
    await p.actIntent({kind:'fill',target:'#field',value:id})
    await p.actIntent({kind:'click',target:'button'})
  }
  if(!(await p.snapshot()).includes("true "+id))throw Error("untrusted click")
  await p.screenshot({path:process.env.OMASPACES_HOME+"/"+id+".png"})
  if(id==="alpha"){
    const q=await task.newPage()
    await q.goto(process.env.OMA_TEST_URL+"/second")
    await q.click("button")
    if(!(await q.snapshot()).includes("true"))throw Error("second tab")
    await q.evaluate(()=>document.title='Second tab')
  }
}
const tmp=await taskSpace("scratch")
await tmp.page("p1").goto(process.env.OMA_TEST_URL)
if(await tmp.page("p1").evaluate(()=>localStorage.getItem("marker")))throw Error("temporary leak")
""")
    assert marker.stat().st_mtime_ns > stamp
    assert json.loads(command("summary")) == dict(empty, agent=3)
    for p in ["alpha", "beta"]:
        assert (root / (p + ".png")).read_bytes().startswith(b"\x89PNG")
    for bad in ["missing", "../escape"]:
        js("await taskSpace('invalid',{profileId:" + json.dumps(bad) + "})", check=False)
    js('if (!(await listTaskSpaces()).some(s => s.profileName==="Alpha")) throw Error("profile name")')
    first = spaces()
    assert len(first) == 3 and first["scratch"]["profile"] == ""
    windows = own_windows()
    command("graphics", "off" if graphics == "auto" else "auto", check=False)
    status = json.loads(command("graphics"))
    assert status["mode"] == graphics
    assert {s["id"] for s in status["spaces"]} == {s["id"] for s in first.values()}
    for info in status["spaces"]:
        assert info.get("compositing") and info.get("webgl"), info
        if graphics == "off":
            assert info["compositing"] != "enabled" and info["rasterization"] != "enabled", info
    print("Chrome", graphics, status["spaces"][0])
    assert len({w["pid"] for w in windows}) == 3
    assert all(w["workspace"]["name"] == "special:omaspaces" for w in windows)
    wait_for(lambda: len({tuple(w["size"]) for w in own_windows()}) == 1)
    width, height = own_windows()[0]["size"]
    assert width >= 800 and abs(width * 9 - height * 16) < 20, (width, height)
    print("PASS parked windows retain a desktop viewport", width, height)
    for window in windows:
        argv = Path(f"/proc/{window['pid']}/cmdline").read_bytes().replace(b"\0", b" ").split()
        assert argv[0].endswith(b"/google/chrome/chrome") and b"--remote-debugging-pipe" in argv
        assert (b"--disable-gpu" in argv) == (graphics == "off")
        assert not any(a.startswith((b"--no-sandbox", b"--remote-debugging-port", b"--proxy-server")) for a in argv)
        assert any(a.startswith(b"--user-data-dir=" + bytes(root)) for a in argv)
    a, b = first["alpha"]["id"], first["beta"]["id"]
    hidden = overview()
    assert len(hidden) == 3
    command("take-visible", a, hidden[a]["revision"], check=False)
    assert overview()[a]["state"] == "agent"
    with concurrent.futures.ThreadPoolExecutor() as pool:
        future = pool.submit(js, """
const t=await taskSpace("alpha")
const target=(await t.tabs()).find(tab=>tab.page?.label==="p2")?.targetId
if(!target)throw Error('missing target')
await t.handOff()
const outcome=await t.waitForControl({timeout:20000})
if(!outcome.resumed||t.userPage()?.targetId!==target)throw Error('wrong resume')
if(!(await t.page("p2").snapshot()).includes("true"))throw Error("lost page")
console.log("resumed")
""")
        wait_for(lambda: spaces()["alpha"]["state"] == "waiting")
        wait_for(lambda: b"OmaSpaces" in (root / "notify.log").read_bytes())
        assert json.loads(command("summary")) == dict(empty, agent=2, waiting=1)
        try:
            assert_unchanged_focus(events, focused)
        except AssertionError:
            command("return", a)
            raise
        finally:
            events.close()
        print("PASS isolation, 3 Chrome processes, trusted clicks, second tab, PNGs, notification, unchanged foreground address")
        js(f"await takeOverTaskSpace({a})", check=False)
        command("take", a, first["alpha"]["revision"], check=False)
        command("return-visible", a, overview()[a]["revision"], check=False)
        command("take", a)
        active = hypr("activewindow")
        assert active["class"] == CLASS and "Second tab" in active["title"]
        assert spaces()["alpha"]["state"] == "human"
        assert sum(w["workspace"]["name"] != "special:omaspaces" for w in own_windows()) == 1
        js(f"await takeOverTaskSpace({a})", check=False)
        js(f"await (await taskSpace({a})).page('p2').click('button')", check=False)
        js(f"await (await taskSpace({b})).page('p1').click('button')")
        assert_focus(active["address"])
        command("return-visible", a, check=False)
        command("return-visible", a, overview()[a]["revision"])
        assert "resumed" in future.result(timeout=22)
    assert_focus(active["address"])
    assert_visible(active)
    assert overview()[a]["state"] == "agent"
    js(f'const t=await takeOverTaskSpace({a});await t.page("p2").click("button")')
    command("take-visible", a, overview()[a]["revision"])
    js(f"await takeOverTaskSpace({a})", check=False)
    assert overview()[a]["state"] == "human"
    command("return-active")
    print("PASS explicit visible handback resumes work, taking control again blocks the agent")
    assert_focus(focused)
    command("return-active", check=False)
    command("take", a)
    first_window = hypr("activewindow")
    select_first_tab(first_window)
    command("take", b)
    second_window = hypr("activewindow")
    assert second_window["pid"] != first_window["pid"]
    switched = spaces()
    assert switched["alpha"]["state"] == "human" and not switched["alpha"]["visible"]
    command("return-visible", a, switched["alpha"]["revision"], check=False)
    assert switched["beta"]["state"] == "human" and switched["beta"]["visible"]
    assert json.loads(command("summary")) == dict(empty, human=2, agent=1)
    js(f"await takeOverTaskSpace({a})", check=False)
    command("show", a)
    assert_focus(first_window["address"])
    assert not spaces()["beta"]["visible"]
    assert_visible(first_window)
    tiles = overview()
    assert set(tiles) == {a, b, first["scratch"]["id"]}
    assert tiles[a]["pid"] == first_window["pid"] and tiles[a]["tabs"] == 2
    assert tiles[b]["pid"] == second_window["pid"] and tiles[b]["profileName"] == "Beta"
    assert tiles[a]["addresses"] == [first_window["address"]]
    assert tiles[b]["addresses"] == [second_window["address"]]
    assert tiles[first["scratch"]["id"]]["state"] == "agent"
    assert not tiles[a]["pinned"]
    command("openWindow", b, tiles[b]["revision"])
    assert_focus(second_window["address"])
    assert_visible(first_window, second_window)
    command("pin", a, tiles[a]["revision"])
    assert overview()[a]["pinned"]
    command("show", b)
    assert_visible(first_window, second_window)
    command("unpin", a)
    assert not overview()[a]["pinned"]
    command("show", b)
    assert_visible(second_window)
    command("show", a)
    assert_visible(first_window)
    assert_focus(first_window["address"])
    print("PASS overview, separate windows, pin, unpin and normal switching")
    command("return-active")
    assert spaces()["beta"]["state"] == "human"
    print("PASS one visible profile, exact active return, hidden manual session retained")
    js(f'const t=await takeOverTaskSpace({a});if(t.userPage()?.label!=="p1")throw Error("wrong tab after Ctrl+1")')
    print("PASS handback after the human switches to the first tab")
    command("show", b)
    assert hypr("activewindow")["class"] == CLASS
    js(f"await takeOverTaskSpace({b})", check=False)
    command("return", b)
    js(f'const t=await takeOverTaskSpace({b});if(t.userPage()?.label!=="p1")throw Error("wrong return tab")')
    command("close", first["scratch"]["id"])
    command("return", b, check=False)
    print("PASS explicit takeover, stale revision, blocked agent, concurrent work, return and resume")
    js(f'const t=await taskSpace({a});await t.finish({{keep:["p2"]}})')
    assert spaces()["alpha"]["state"] == "kept"
    assert json.loads(command("summary")) == dict(empty, agent=1, kept=1)
    command("show", a)
    command("return-active", check=False)
    command("return-visible", a, overview()[a]["revision"], check=False)
    js(f"const t=await claimTaskSpace({a});if((await t.tabs()).length!==1)throw Error('claim')")
    assert not spaces()["alpha"]["visible"]
    command("close", a)
    js(f"await (await taskSpace({b})).finish({{keep:[]}})")
    assert not spaces()
    command("stop")
    wait_for(lambda: not (root / "host/host.sock").exists())
    js("""
for (const id of ["alpha","beta"]) {
  const t=await taskSpace(id,{profileId:id})
  const p=t.page("p1")
  await p.goto(process.env.OMA_TEST_URL)
  if(await p.evaluate(()=>localStorage.getItem("marker"))!==id) throw Error("lost session "+id)
  await t.finish({keep:[]})
}
""")
    blank = command("new")
    ui = command("new", "", "alpha")
    created = spaces()
    assert created["Space 1"]["id"] == blank and created["Space 1"]["profile"] == ""
    assert created["Space 2"]["id"] == ui and created["Space 2"]["profile"] == "alpha"
    assert created["Space 2"]["state"] == "human" and blank != ui
    command("rename", ui, "  ", check=False)
    assert overview()[ui]["name"] == "Space 2"
    command("rename", ui, "New panel space")
    renamed = spaces()
    assert set(renamed) == {"Space 1", "New panel space"}
    assert renamed["New panel space"]["id"] == ui and renamed["New panel space"]["visible"]
    assert overview()[ui]["name"] == "New panel space"
    command("close", blank)
    command("return", ui)
    js(f"const t=await taskSpace({ui});if(!t.page('p1'))throw Error('no label')")
    command("close", ui)
    assert not spaces()
    print("PASS keep, claim, close, restart, profile persistence, automatic names and rename")
    shared_profile()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--graphics", choices=["auto", "off"], default="auto")
    args = parser.parse_args()
    previous = {w["pid"] for w in hypr("clients") if w["class"] == CLASS}
    root = Path(tempfile.mkdtemp(prefix="oma-test-", dir="/var/tmp"))
    os.environ["OMASPACES_HOME"] = str(root)
    with http.server.ThreadingHTTPServer(("127.0.0.1", 0), Fixture) as server, (root / "notify.log").open("wb") as notify:
        server.test_cookie = "oma_test_session=" + secrets.token_urlsafe(32)
        os.environ["OMA_TEST_URL"] = f"http://127.0.0.1:{server.server_port}"
        threading.Thread(target=server.serve_forever, daemon=True).start()
        listener = sp.Popen(["dbus-monitor", "--session", "type='method_call',interface='org.freedesktop.Notifications',member='Notify',arg0='OmaSpaces'"], stdout=notify)
        try:
            run(root, args.graphics)
        finally:
            listener.terminate()
            listener.wait(timeout=3)
            server.shutdown()
            command("stop")
            wait_for(lambda: not own_windows() and not (root / "host/host.sock").exists())
            shutil.rmtree(root)
