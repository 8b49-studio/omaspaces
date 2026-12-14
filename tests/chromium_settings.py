"""Verify the settings view in a disposable profile using Chromium's test pipe."""
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

from chromium_pipe import connection


def check(browser, profile):
    call = connection(browser)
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
              !page.querySelector('#oma-addons') ||
              (CHECK_IMPORT && !page.querySelector('#oma-import-extensions'))) return 'missing';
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
    # The first Linux build was already compiling with the previous template.
    # Require the import row for every other downstream template, including
    # stand-alone binaries with no adjacent source tree.
    require_import = downstream
    if downstream:
        tree = Path(os.environ["OMA_CHROMIUM_BIN"]).parent.parent.parent
        template = tree / "chrome/browser/resources/settings/people_page/people_page.html.ts"
        previous = "22dae2a8a1d77eaa1bf765e70f89948854bdded635afc9bc164c7227c0a11bcd"
        if template.is_file() and hashlib.sha256(template.read_bytes()).hexdigest() == previous:
            require_import = False
            print("Earlier template: extension import row not covered by this build")
    result = evaluate(script.replace("CHECK_OMA", json.dumps(downstream))
                      .replace("CHECK_IMPORT", json.dumps(require_import)))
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
