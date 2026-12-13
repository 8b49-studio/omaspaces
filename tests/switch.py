"""Measure keyboard to visible page on the disposable Sway test output."""

import json
import os
import subprocess as sp
import time
from io import BytesIO

from PIL import Image


def pixel():
    image = sp.check_output(["grim", "-g", "10,200 5x5", "-"])
    return Image.open(BytesIO(image)).convert("RGB").getpixel((1, 1))


outputs = json.loads(sp.check_output(["swaymsg", "-t", "get_outputs"]))
assert len(outputs) == 1 and outputs[0]["name"] == "HEADLESS-1"
binary = os.environ.get("OMASPACES_BIN", "target/release/omaspaces")
sp.run([binary, "nodejs"], check=True, text=True, input="""
import assert from 'node:assert/strict'
assert.deepEqual(await listTaskSpaces(), [])
for (const color of ['red', 'blue']) {
  const t = await createTaskSpace(color)
  await t.page().goto("data:text/html," + encodeURIComponent('<body style="background:'+color+'">'+color))
  await t.handOff()
}
""")
for scale in ("1.5", "1"):
    sp.run(["swaymsg", "-q", "output", "HEADLESS-1", "scale", scale], check=True)
    time.sleep(.4)
    assert pixel() == (0, 0, 255)
    for n in range(32):
        reverse = n % 2 == 0
        start = time.monotonic()
        sp.run(["wtype", "-M", "ctrl", *(["-M", "shift"] if reverse else []),
                "-s", "10", "-k", "Tab", "-s", "10", *(["-m", "shift"] if reverse else []),
                "-m", "ctrl", "-s", "5"], check=True)
        expected = (255, 0, 0) if reverse else (0, 0, 255)
        while pixel() != expected:
            if time.monotonic() - start > 1:
                raise TimeoutError("Expected page did not appear")
        print(json.dumps(dict(scale=scale, ms=round((time.monotonic()-start)*1000))), flush=True)
