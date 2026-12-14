"""Run the Rust page driver against two real full Chromium launches under private Sway."""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import subprocess
import tempfile
import threading


class Site(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        if self.path.startswith("/saved/"):
            self.server.saved_requests.append(self.path)
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.end_headers()
        if self.path.startswith("/saved/"):
            self.wfile.write(b"""<body><script>document.body.innerText =
                location.pathname.split('/').pop()+'|'+document.visibilityState</script>""")
        elif self.path == "/js":
            self.wfile.write(b"""<input aria-label="City"><button>Confirm</button>
<script>document.querySelector("button").onclick = e => {
document.body.innerText=[document.querySelector("input").value,e.isTrusted,document.visibilityState].join("|")
}</script>""")
        elif self.path.startswith("/resume/"):
            self.wfile.write(b"""<body><script>document.body.innerText =
                location.pathname.split('/').pop()+'|'+localStorage.receipt</script>""")
        elif self.path == "/home":
            self.wfile.write(b'<title>OmaSpaces probe</title><body style="background:#111c18;color:#8CD3CB;display:grid;place-items:center;font:20px monospace">OmaSpaces / Chromium test</body>')
        else:
            self.wfile.write(b"""<input aria-label="City"><button>Verify</button><output></output>
<script>
document.querySelector("output").textContent = [localStorage.receipt || "-", document.cookie.slice(8) || "-", document.visibilityState].join("|")
document.querySelector("button").onclick = e => {
  const token = location.search.slice(1)
  if (!e.isTrusted || document.querySelector("input").value !== token) return
  localStorage.receipt = token
  document.cookie = "receipt=" + token + "; Max-Age=300; Path=/"
  document.body.textContent = "Trusted-" + token + "-" + document.visibilityState
}
</script>""")


site = ThreadingHTTPServer(("127.0.0.1", 0), Site)
site.saved_requests = []
threading.Thread(target=site.serve_forever, daemon=True).start()
outputs = json.loads(subprocess.check_output(["swaymsg", "-t", "get_outputs"]))
assert len(outputs) == 1 and outputs[0]["name"] == "HEADLESS-1"
binary = Path.cwd() / "target/release/examples/chromium_probe"
assert binary.is_file()


def pair(delay=False, direct=False):
    env = os.environ.copy()
    if direct:
        env["OMA_DIRECT"] = "1"
    else:
        env.pop("OMA_DIRECT", None)
    if delay:
        env["OMA_PROBE_DELAY"] = "1"
    else:
        env.pop("OMA_PROBE_DELAY", None)
    with tempfile.TemporaryDirectory() as root:
        folder = Path(root) / "omaspaces-chromium" / "trial"
        folder.mkdir(parents=True)
        prior = "-"
        for stage in ("fresh", "restart"):
            cmd = [binary, folder, f"http://127.0.0.1:{site.server_port}", prior]
            count = int(env.get("OMA_HANDOFF_ROUNDS", "0"))
            if stage == "restart" or count == 0:
                env.pop("OMA_HANDOFF_ROUNDS", None)
                count = 0
            proc = subprocess.run(cmd, env=env, text=True, capture_output=True, timeout=60 if count else 20)
            assert proc.returncode == 0, proc.stderr[-1000:]
            if "OMA_RESUME" in env:
                launcher = Path.cwd() / "chromium/target/release/omaspaces-chromium"
                def saved(name):
                    return json.loads(subprocess.check_output([launcher, "tasks"], timeout=5,
                        env=dict(env, XDG_CONFIG_HOME=root, OMASPACES_PROFILE=name)))
                assert saved("other") == []
                assert not (folder.parent / "other").exists()
                expected = [{"label":"agent","human":False},{"label":"manual","human":True}]
                if "OMA_JS_AGENT" in env:
                    expected.extend([{"label":"Research","human":False,"pages":["notes","p1"]},
                                     {"label":"Review","human":True,"pages":["p1"]}])
                assert saved("trial") == (expected if stage == "fresh" else [])
            rows = list(map(json.loads, proc.stdout.splitlines()))
            if "OMA_RESUME" in env and stage == "restart":
                result = rows.pop()
                assert set(result) == {"list_us", "resume_us", "attached_us"}
                print(json.dumps(result), flush=True)
            if "OMA_JS_AGENT" in env:
                report = rows.pop()
                if stage == "fresh":
                    assert len(report["js_snapshot_us"]) == len(report["js_sequential_us"]) == 50
                else:
                    assert set(report) == {"attach_us","first_read_us","warm_read_us"}
                print(json.dumps(report), flush=True)
            if "OMA_READ_ROUNDS" in env:
                reads = rows.pop()
                assert len(reads["sequential_us"]) == len(reads["parallel_us"]) == int(env.pop("OMA_READ_ROUNDS"))
                print(json.dumps(reads), flush=True)
            if count:
                report = rows.pop()
                assert report["handoffs"] == len(report["activation_us"]) == count
                print(json.dumps(report), flush=True)
            assert len(rows) == 2
            prior = rows[-1]["token"]
            print(json.dumps(dict(stage=stage, delay=delay, direct=direct, product=rows[0]["product"], first_ms=rows[0]["ms"],
                                  warm_ms=rows[1]["ms"])), flush=True)


if os.getenv("OMA_JS_AGENT") and os.getenv("OMA_CHROMIUM_BIN"):
    from chromium_controller import check_controller
    check_controller(f"http://127.0.0.1:{site.server_port}", site.saved_requests)

for index in range(int(os.getenv("ROUNDS", 1))):
    if os.getenv("COMPARE_PATH") == "1":
        os.environ["OMA_CROSS_PATH"] = "1"
        pair(direct=index % 2 == 0)
        pair(direct=index % 2 != 0)
    elif os.getenv("COMPARE_DELAY") == "1":
        pair(index % 2 == 0)
        pair(index % 2 != 0)
    else:
        pair("OMA_PROBE_DELAY" in os.environ, direct=True)
    os.environ.pop("OMA_HANDOFF_ROUNDS", None)
    os.environ.pop("OMA_READ_ROUNDS", None)
    if os.getenv("OMA_JS_REPEAT") != "1":
        os.environ.pop("OMA_JS_AGENT", None)
