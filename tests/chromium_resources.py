"""Measure one private Wayland browser at stable tab counts under local load."""
import json
import os
import subprocess
import tempfile
import time

import psutil
from browser_metrics import measure
from chromium_pipe import connection


def run(browser):
    call = connection(browser)
    root = psutil.Process(browser.pid)
    idle = int(os.getenv("OMA_IDLE_SECONDS", "60"))
    product = call("Browser.getVersion")["product"]
    tabs = []

    def evaluate(session, expression):
        reply = call("Runtime.evaluate", {"expression": expression, "returnByValue": True}, session)
        return reply["result"]["value"]

    def attach(target):
        session = call("Target.attachToTarget", dict(targetId=target, flatten=True))["sessionId"]
        marker = f"task-{len(tabs)}"
        evaluate(session, f"""document.body.innerHTML='<button>{marker}</button>';
          window.changes=0; document.addEventListener('visibilitychange',()=>changes++); true""")
        tabs.append((target, session, marker))

    def activate(index):
        target, session, _ = tabs[index]
        start = time.monotonic_ns()
        call("Target.activateTarget", {"targetId": target})
        while evaluate(session, "document.visibilityState") != "visible":
            if time.monotonic_ns() - start > 2_000_000_000:
                raise RuntimeError("visibility timeout")
            time.sleep(.002)
        return (time.monotonic_ns() - start) // 1000

    def pages():
        return [t["targetId"] for t in call("Target.getTargets")["targetInfos"] if t["type"] == "page"]

    for _ in range(200):
        if pages():
            break
        time.sleep(.02)
    first, = pages()
    attach(first)
    for count in (1, 8, 32, 1):
        while len(tabs) < count:
            attach(call("Target.createTarget", {"url":"about:blank","background":True})["targetId"])
        while len(tabs) > count:
            call("Target.closeTarget", {"targetId": tabs.pop()[0]})
        time.sleep(idle)
        assert set(pages()) == {t[0] for t in tabs}
        result = dict(product=product, tabs=count, idle_seconds=idle, idle=measure(root))
        if count > 1:
            result["switch_us"] = [activate(i % count) for i in range(1, 101)]
            activate(0)
            home = tabs[0][1]
            before = evaluate(home, "changes")
            loads = []
            for n, parallel in [(1, False), (4, False), (4, True)]:
                requests = [("Runtime.evaluate", {"expression":
                    "document.body.innerText+'|'+document.visibilityState"}, session)
                    for _, session, _ in tabs[1:n+1]]
                expected = [marker+"|hidden" for _, _, marker in tabs[1:n+1]]
                start = time.monotonic_ns()
                for _ in range(50):
                    replies = call.batch(requests) if parallel else [call(*r) for r in requests]
                    assert [r["result"]["value"] for r in replies] == expected
                ms = round((time.monotonic_ns()-start)/1e6, 2)
                assert evaluate(home, "[changes,document.visibilityState]") == [before,"visible"]
                loads.append(dict(tasks=n, parallel=parallel, reads=n*50, ms=ms, sample=measure(root)))
            result["loads"] = loads
        print(json.dumps(result), flush=True)
    call("Browser.close")
    assert browser.wait(timeout=15) == 0


if "SWAYSOCK" not in os.environ or "HYPRLAND_INSTANCE_SIGNATURE" in os.environ:
    raise RuntimeError("use the private compositor")
outputs = json.loads(subprocess.check_output(["swaymsg", "-t", "get_outputs"]))
if len(outputs) != 1 or outputs[0]["name"] != "HEADLESS-1":
    raise RuntimeError("expected exactly one virtual output")
with tempfile.TemporaryDirectory() as work:
    launch = """exec 3<&0 4>&1 </dev/null >/dev/null
exec "$1" --ozone-platform=wayland --remote-debugging-pipe --no-first-run --no-default-browser-check --user-data-dir="$2" about:blank"""
    with subprocess.Popen(["bash", "-c", launch, "probe", os.environ["OMA_CHROMIUM_BIN"], work],
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as browser:
        try:
            run(browser)
        finally:
            if browser.poll() is None:
                browser.terminate()
