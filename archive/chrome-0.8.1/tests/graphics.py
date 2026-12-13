#!/usr/bin/env python3
"""Compare real headed Chrome renderers with disposable Spaces and the same local fixture."""
import json
import os
from pathlib import Path
import statistics
import tempfile
import threading
import time
from http.server import ThreadingHTTPServer

from live import Fixture, command, hypr, js, wait_for


def measure(mode):
    with tempfile.TemporaryDirectory(prefix="oma-graphics-", dir="/var/tmp") as tmp:
        os.environ["OMASPACES_HOME"] = tmp
        command("graphics", mode)
        try:
            start = time.monotonic()
            js("""
const task = await taskSpace("Graphics trial")
const page = task.page("p1")
await page.goto(process.env.OMA_TEST_URL)
await page.fill("#field", "test")
await page.click("button")
if (!(await page.snapshot()).includes("true test")) throw Error("Input failed")
""")
            ready = round((time.monotonic() - start) * 1000)
            info, = json.loads(command("graphics"))["spaces"]
            result = json.loads(js("""
const page = (await taskSpace("Graphics trial")).page("p1")
const frames = []
for (let i=0; i<3; ++i) {
    const start = Date.now()
    await page.screenshot({path: process.env.OMASPACES_HOME + "/" + i + ".png"})
    frames.push(Date.now() - start)
}
const gl = await page.evaluate(() => !!document.createElement("canvas").getContext("webgl"))
console.log(JSON.stringify({gl, frames}))
"""))
            for index in range(3):
                assert (Path(tmp) / f"{index}.png").read_bytes().startswith(b"\x89PNG")
            return dict(mode=mode, ready_ms=ready, capture_ms=statistics.median(result["frames"]),
                        webgl=result["gl"], renderer=info["renderer"], compositing=info["compositing"])
        finally:
            command("stop")
            wait_for(lambda: not (Path(tmp) / "host/host.sock").exists())


if __name__ == "__main__":
    with ThreadingHTTPServer(("127.0.0.1", 0), Fixture) as server:
        os.environ["OMA_TEST_URL"] = f"http://127.0.0.1:{server.server_port}"
        threading.Thread(target=server.serve_forever, daemon=True).start()
        initial = hypr("activewindow").get("address")
        trials = []
        for mode in ("auto", "off", "off", "auto") * 2:
            trial = measure(mode)
            trials.append(trial)
            print(json.dumps(trial), flush=True)
            assert hypr("activewindow").get("address") == initial
        server.shutdown()
        for mode in ("auto", "off"):
            rows = [r for r in trials if r["mode"] == mode]
            print(mode, "medians", {key: statistics.median(r[key] for r in rows)
                                    for key in ("ready_ms", "capture_ms")})
