"""Check profile isolation and URL forwarding on the private Sway compositor."""

import json
import os
import subprocess as sp
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path


class Probe(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        if self.path == "/forward":
            forwarded.set()
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        if self.path == "/set":
            self.send_header("Set-Cookie", "probe=one; Path=/")
        self.end_headers()
        self.wfile.write(b"""<body><script>
if(location.pathname==='/set') localStorage.test='one'
document.body.append('State:'+document.cookie+'|'+localStorage.test)
</script></body>""")


def check(env, path, expected):
    sp.run([binary, "nodejs"], env=env, text=True, timeout=10, check=True, input=f"""
import assert from 'node:assert/strict'
const t = await createTaskSpace('Isolation')
await t.page().goto('http://127.0.0.1:{server.server_port}/{path}')
assert.equal(await t.page().snapshot(), '{expected}')
await t.finish({{keep:[]}})
""")


outputs = json.loads(sp.check_output(["swaymsg", "-t", "get_outputs"]))
assert len(outputs) == 1 and outputs[0]["name"] == "HEADLESS-1"
assert os.environ["OMASPACES_PROFILE"] == "integration"
binary = os.environ.get("OMASPACES_BIN", "target/release/omaspaces")
forwarded = threading.Event()
server = ThreadingHTTPServer(("127.0.0.1", 0), Probe)
threading.Thread(target=server.serve_forever, daemon=True).start()
second = dict(os.environ, OMASPACES_PROFILE="second")
sock = Path(second["XDG_RUNTIME_DIR"]) / "omaspaces-second.sock"
assert not sock.exists()
check(os.environ, "set", "State:probe=one|one")
browser = sp.Popen([binary], env=second)
try:
    for _ in range(100):
        if sock.exists():
            break
        time.sleep(.05)
    check(second, "read", "State:|undefined")
    check(os.environ, "read", "State:probe=one|one")
    sp.run([binary, f"http://127.0.0.1:{server.server_port}/forward"],
           env=second, timeout=4, check=True)
    assert forwarded.wait(3) and browser.poll() is None
finally:
    sp.run(["swaymsg", "-q", f"[pid={browser.pid}] kill"], check=True)
    browser.wait(timeout=8)
    server.shutdown()
