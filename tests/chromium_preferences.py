"""Exercise a cooperating MV3 extension in two temporary Chromium profiles."""
import json
import os
import shutil
import subprocess
import tempfile
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path


class Report(BaseHTTPRequestHandler):
    def do_POST(self):
        self.server.result = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        self.send_response(204)
        self.end_headers()

    def log_message(self, *args):
        pass


def run(extension, profile, script, data=None):
    with HTTPServer(("127.0.0.1", 0), Report) as server:
        server.timeout = 15
        server.result = None
        (extension / "test.js").write_text(f"""
import {{ extensionPreferences }} from './extension-preferences.mjs'
const prefs = extensionPreferences(1, {{ theme: 'string', compact: 'boolean', size: 'integer' }})
const local = chrome.storage.local
const input = {json.dumps(data)}
async function rejects(action) {{
  try {{ await action() }} catch {{ return }}
  throw new Error('Expected rejection')
}}
async function test() {{
{script}
}}
let result
try {{ result = {{ value: await test() }} }} catch (error) {{ result = {{ error: error.stack }} }}
await fetch('http://127.0.0.1:{server.server_port}/', {{
  method: 'POST', body: JSON.stringify(result)
}})
""")
        env = os.environ.copy()
        for key in ("DISPLAY", "WAYLAND_DISPLAY"):
            env.pop(key, None)
        with subprocess.Popen([
            os.environ.get("OMA_CHROMIUM_BIN", "/usr/lib/chromium/chromium"),
            "--headless", "--no-first-run", "--no-default-browser-check",
            f"--user-data-dir={profile}", f"--load-extension={extension}",
            "about:blank",
        ], env=env, stderr=subprocess.DEVNULL) as browser:
            try:
                server.handle_request()
            finally:
                browser.terminate()
                try:
                    browser.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    browser.kill()
                    raise
        if not server.result or "error" in server.result:
            raise RuntimeError(f"{profile.name}: {server.result or 'No extension report'}")
        return server.result["value"]


def check(root):
    extension = root / "extension"
    extension.mkdir()
    shutil.copy(Path(__file__).parents[1] / "chromium/extension-preferences.mjs", extension)
    (extension / "manifest.json").write_text(json.dumps({
        "name": "OmaSpaces preference test", "version": "1.0", "manifest_version": 3,
        "background": {"service_worker": "worker.js"},
        "permissions": ["storage"], "host_permissions": ["http://127.0.0.1/*"],
    }))
    (extension / "test.html").write_text('<script type="module" src="test.js"></script>')
    (extension / "worker.js").write_text("""
let started = false
function start() {
  if (!started) chrome.tabs.create({ url: 'test.html' })
  started = true
}
chrome.runtime.onInstalled.addListener(start)
chrome.runtime.onStartup.addListener(start)
""")
    source, target = root / "source", root / "target"
    packet = run(extension, source, """
await local.set({ theme: 'dark', compact: false, size: {}, token: 'private', other: {} })
if ('size' in (await prefs.snapshot()).values) throw new Error('Exported object')
await local.set({ size: 12 })
return prefs.snapshot()
""")
    assert packet["schemaVersion"] == 1 and packet["extensionId"]
    assert packet["values"] == {"theme": "dark", "compact": False, "size": 12}
    packet["values"]["token"] = "excluded"
    original = {"theme": "light", "size": 12, "token": "local"}
    preview, before, keep, kept, replace, repeat = run(extension, target, """
await local.set({ theme: 'light', size: 12, token: 'local' })
await rejects(() => prefs.apply(input))
await rejects(() => prefs.apply({ ...input, extensionId: 'other' }, 'replace'))
await rejects(() => prefs.apply({ ...input, schemaVersion: 2 }, 'replace'))
for (const size of [null, [], {}, 1.5, '12']) {
  await rejects(() => prefs.apply({ ...input, values: { theme: 'dark', size } }, 'replace'))
}
const preview = await prefs.preview(input)
const before = await local.get()
const keep = await prefs.apply(input, 'keep')
const kept = await local.get()
const replace = await prefs.apply(input, 'replace')
return [preview, before, keep, kept, replace, await prefs.apply(input, 'replace')]
""", packet)
    assert {c["key"]: c["status"] for c in preview} == {
        "theme": "conflict", "size": "same", "compact": "new"}
    assert before == original and kept == dict(original, compact=False)
    assert [c["key"] for c in keep["changes"]] == ["compact"]
    assert [c["key"] for c in replace["changes"]] == ["theme"]
    assert repeat["changes"] == []
    after, edited = run(extension, target, """
const after = await local.get()
await rejects(() => prefs.rollback({ ...input.replace, changes: [
  { key: 'token', status: 'new', incoming: 'local' }
] }))
await local.set({ theme: 'custom' })
await rejects(() => prefs.rollback(input.replace))
const edited = await local.get()
await local.set({ theme: 'dark' })
await prefs.rollback(input.replace)
await prefs.rollback(input.keep)
await prefs.rollback(input.keep)
return [after, edited]
""", {"replace": replace, "keep": keep})
    assert after == dict(kept, theme="dark") and edited == dict(kept, theme="custom")
    assert run(extension, target, "return local.get()") == original
    print("MV3 preferences: preview, keep, replace, repeat, restart and rollback passed")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as work:
        check(Path(work))
