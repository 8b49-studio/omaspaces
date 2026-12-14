"""Exercise the actual foreground launcher and embedded client on a disposable profile."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile


def check_controller(origin, requests):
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

        def task(*args):
            return json.loads(subprocess.check_output([launcher, "task", *args], env=env, timeout=10))

        for stage in ("fresh", "resume", "imported"):
            requests.clear()
            with subprocess.Popen([launcher, "agent"], env=env, text=True,
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE) as browser:
                try:
                    assert browser.stdout.readline().startswith("Ready controller-test.")
                    assert socket.is_socket()
                    duplicate = subprocess.run([launcher, "agent"], env=env, capture_output=True, timeout=3)
                    assert duplicate.returncode and b"already running" in duplicate.stderr
                    if stage == "fresh":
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
                    elif stage == "resume":
                        client("resume")
                        assert command("show 2") is True
                        assert command("return 2") is True
                        client("returned")
                        from chromium_cli import check_cli
                        check_cli(launcher, env, command)
                        assert command("list") == []

                        requests.clear()
                        tokens = [preview[i]["token"] for i in (0, 1, 0)]
                        args = ["import-tabs", "Selected", source, *tokens]
                        stale = subprocess.run([launcher, "task", *args, "stale"], env=env,
                                               capture_output=True, timeout=5)
                        assert stale.returncode and b"selection changed" in stale.stderr
                        assert command("list") == []
                        key = str(task(*args))
                        selection = root / "omaspaces-tabs.json"
                        if os.getenv("OMA_PICKER_TEST") == "1":
                            subprocess.run(["node", "tests/chromium_tab_picker.mjs", launcher, source, selection],
                                           env=dict(env, CHROMIUM=env["OMA_CHROMIUM_BIN"]),
                                           timeout=30, check=True)
                        else:
                            selection.write_text(json.dumps(tokens))
                        assert key == str(task("import-tabs", "Selected", source, "--selection", selection))
                        assert task("pages", key) == ["p1", "p2"]
                        assert len(command("list")) == 1 and not requests
                        assert task("snapshot", key, "p2") == "notes|hidden"
                        assert requests == ["/saved/notes"], requests
                    else:
                        saved, = command("list")
                        assert saved["name"] == "Selected" and not saved["attached"]
                        key = str(saved["spaceId"])
                        assert key == str(task(*args))
                        assert not command("list")[0]["attached"]
                        assert task("attach", key)
                        assert not requests
                        assert task("snapshot", key, "p1") == "first|hidden"
                        assert requests == ["/saved/first"], requests
                        assert task("finish", key)
                        assert {f: f.read_bytes() for f in (source / "Sessions").iterdir()} == original
                        print("Session preview, selection, deduplication and lazy restore OK", flush=True)
                finally:
                    if browser.poll() is None:
                        print("quit", file=browser.stdin, flush=True)
                        browser.wait(timeout=12)
            assert browser.returncode == 0 and not socket.exists()
            if stage == "fresh":
                source = root / "source"
                shutil.copytree(root / "config/omaspaces-chromium/controller-test/Default/Sessions",
                                source / "Sessions")
                original = {f: f.read_bytes() for f in (source / "Sessions").iterdir()}
                preview = json.loads(subprocess.check_output([launcher, "inspect-tabs", source], env=env))
                assert [t["url"] for t in preview] == [
                    origin + "/saved/" + name for name in ("first", "notes", "manual")
                ], preview
            rows = json.loads(subprocess.check_output([launcher, "tasks"], env=env))
            assert len(rows) == {"fresh": 2, "resume": 1, "imported": 0}[stage]
        print("Launcher agent passed three launches and five JS clients plus native task commands", flush=True)
