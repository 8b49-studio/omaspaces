"""Verify the settings view in a disposable profile using Chromium's test pipe."""
import json
import os
from pathlib import Path
import subprocess
import tempfile


def check(browser, profile):
    def call(method, params=None, session=None):
        msg = dict(id=1, method=method, params=params or {})
        if session:
            msg["sessionId"] = session
        browser.stdin.write(json.dumps(msg).encode() + b"\0")
        browser.stdin.flush()
        while True:
            data = bytearray()
            while (chunk := browser.stdout.read(1)) != b"\0":
                if not chunk:
                    raise RuntimeError("Browser closed the test pipe")
                data.extend(chunk)
            reply = json.loads(data)
            if reply.get("id") == 1:
                assert "error" not in reply, reply
                return reply["result"]

    target = call("Target.createTarget", {"url": "about:blank"})
    session = call("Target.attachToTarget", dict(target, flatten=True))["sessionId"]
    call("Page.navigate", {"url": "chrome://settings/people"}, session)
    find_element = """(async () => {
      function find(root, sel) {
        const match = root.querySelector(sel);
        if (match) return match;
        for (const element of root.querySelectorAll('*')) {
          if (!element.shadowRoot) continue;
          const child = find(element.shadowRoot, sel);
          if (child) return child;
        }
      }
    """
    script = find_element + """
      for (let i=0; i<100; i++) {
        const page = find(document, 'settings-people-page')?.shadowRoot;
        if (page?.querySelector('#importDataDialogTrigger')) {
          if (!CHECK_OMA) return 'stock';
          const row = page.querySelector('#oma-counts');
          if (!row || !page.querySelector('#oma-export') ||
              !page.querySelector('#oma-addons')) return 'missing';
          row.click();
          for (let j=0; j<100; j++) {
            await new Promise(resolve => setTimeout(resolve, 50));
            if (/Bookmarks [0-9]+/.test(row.subLabel) && !row.subLabel.includes('…'))
              return page.querySelector('.secondary.oma-path').textContent.trim();
          }
          return row.subLabel;
        }
        await new Promise(resolve => setTimeout(resolve, 50));
      }
      return 'timeout';
    })()"""
    downstream = os.getenv("OMA_CHECK_LAUNCHER") == "1"
    def evaluate(js):
        for _ in range(10):
            try:
                result = call("Runtime.evaluate", {
                    "expression": js, "awaitPromise": True, "returnByValue": True}, session)
                return result["result"].get("value")
            except AssertionError as error:
                if "context" not in str(error).lower():
                    raise
        raise RuntimeError("The page kept changing during evaluation")

    expected = str(profile / "Default") if downstream else "stock"
    result = evaluate(script.replace("CHECK_OMA", json.dumps(downstream)))
    assert result == expected, result
    call("Page.navigate", {"url": "chrome://bookmarks/"}, session)
    toolbar = find_element + """
      for (let i=0; i<100; i++) {
        const bar = find(document, 'bookmarks-toolbar')?.shadowRoot;
        if (bar?.querySelector('#menuButton')) {
          const actions = ['#oma-import-html', '#oma-export-html'];
          return actions.filter(selector => bar.querySelector(selector)).length;
        }
        await new Promise(resolve => setTimeout(resolve, 50));
      }
      return 'timeout';
    })()"""
    result = evaluate(toolbar)
    assert result == (2 if downstream else 0), result
    call("Browser.close")
    assert browser.wait(timeout=10) == 0
    print("Settings page OK", flush=True)


with tempfile.TemporaryDirectory() as work:
    launch = """exec 3<&0 4>&1 </dev/null >/dev/null
exec "$1" --headless --window-size=1600,1000 --remote-debugging-pipe --no-first-run --no-default-browser-check --user-data-dir="$2" about:blank"""
    with subprocess.Popen(["bash", "-c", launch, "probe", os.environ["OMA_CHROMIUM_BIN"], work],
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as browser:
        try:
            check(browser, Path(work))
        finally:
            if browser.poll() is None:
                browser.terminate()
