"""Exercise the actual foreground launcher and embedded client on a disposable profile."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile


def check_controller(origin):
    with tempfile.TemporaryDirectory() as folder:
        root = Path(folder)
        launcher = root / "omaspaces-chromium"
        shutil.copy2("chromium/target/release/omaspaces-chromium", launcher)
        (root / "chrome").symlink_to(os.environ["OMA_CHROMIUM_BIN"])
        env = dict(os.environ, XDG_CONFIG_HOME=str(root / "config"), OMA_TEST_ORIGIN=origin,
                   OMASPACES_PROFILE="controller-test")
        socket = Path(env["XDG_RUNTIME_DIR"]) / "omaspaces-chromium-controller-test.sock"

        def client(stage):
            script = "chromium_agent" if stage == "second" else "chromium_reconnect"
            subprocess.run([launcher, "nodejs"], check=True, timeout=20,
                           input=Path(f"tests/{script}.mjs").read_bytes(),
                           stdout=subprocess.PIPE, env=dict(env, OMA_TEST_STAGE=stage))

        def command(line):
            print(line, file=browser.stdin, flush=True)
            return json.loads(browser.stdout.readline())

        for fresh in (True, False):
            with subprocess.Popen([launcher, "agent"], env=env, text=True,
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE) as browser:
                try:
                    assert browser.stdout.readline().startswith("Ready controller-test.")
                    assert socket.is_socket()
                    duplicate = subprocess.run([launcher, "agent"], env=env, capture_output=True, timeout=3)
                    assert duplicate.returncode and b"already running" in duplicate.stderr
                    if fresh:
                        with subprocess.Popen([launcher, "nodejs"], env=env, text=True,
                                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as first:
                            first.stdin.write(Path("tests/chromium_agent.mjs").read_text())
                            first.stdin.write("""
const pending = await useTaskSpace(1)
await assert.rejects(pending.waitForControl({timeout:150, interval:25}), /Still under human control/)
console.log('waiting')
await pending.waitForControl({timeout:5000})
""")
                            first.stdin.close()
                            assert "js_snapshot_us" in json.loads(first.stdout.readline())
                            assert first.stdout.readline().strip() == "waiting"
                            assert command("list")[0]["pendingHandoff"] == "p1"
                            assert command("return 1") is True
                            assert first.wait(timeout=8) == 0
                        client("second")
                        client("save")
                    else:
                        client("resume")
                        assert command("show 2") is True
                        assert command("return 2") is True
                        client("returned")
                        from chromium_cli import check_cli
                        check_cli(launcher, env, command)
                        assert command("list") == []
                finally:
                    if browser.poll() is None:
                        print("quit", file=browser.stdin, flush=True)
                        browser.wait(timeout=12)
            assert browser.returncode == 0 and not socket.exists()
            rows = json.loads(subprocess.check_output([launcher, "tasks"], env=env))
            assert len(rows) == (2 if fresh else 0)
        print("Launcher agent passed two launches and five JS clients plus native task commands", flush=True)
