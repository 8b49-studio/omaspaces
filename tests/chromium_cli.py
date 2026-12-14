"""Measure whole client processes against the same live task and document."""
import json
import os
import subprocess
import time


def check_cli(launcher, env, command):
    def task(*args, error=None):
        p = subprocess.run([launcher, "task", *args], env=env, text=True,
                           capture_output=True, timeout=10)
        if error:
            assert p.returncode and error in p.stderr, p
            return
        assert p.returncode == 0, p.stderr
        return json.loads(p.stdout)

    assert task("list") == []
    key = str(task("create", "Form"))
    task("goto", key, "p1", env["OMA_TEST_ORIGIN"] + "/js")
    field = next(line.split()[-1] for line in task("ax", key, "p1").splitlines() if "textbox" in line)
    task("fill", key, "p1", field, "Łódź")
    task("click", key, "p1", "button")
    task("goto", key, "notes", env["OMA_TEST_ORIGIN"] + "/home")
    assert task("pages", key) == ["notes", "p1"]
    expected = "Łódź|true|hidden"
    assert task("snapshots", key, "p1", "notes")[0] == expected
    task("snapshot", key, "missing", error="Unknown page")
    task("finish", key, "missing", error="Unknown page")
    task("return", key, error="Unknown task command")
    samples = {"rust_us": [], "node_us": []}
    source = f"console.log(JSON.stringify(await (await useTaskSpace({key})).page().snapshot()))"
    for i in range(int(os.getenv("OMA_CLI_ROUNDS", "2"))):
        for kind in (["rust_us", "node_us"] if i % 2 == 0 else ["node_us", "rust_us"]):
            start = time.perf_counter_ns()
            if kind == "rust_us":
                result = task("snapshot", key, "p1")
            else:
                result = json.loads(subprocess.check_output([launcher, "nodejs"], env=env,
                                                           input=source, text=True, timeout=10))
            samples[kind].append((time.perf_counter_ns() - start) // 1000)
            assert result == expected
    other = str(task("create", "--durable", "Independent"))
    task("goto", other, "p1", env["OMA_TEST_ORIGIN"] + "/home")
    extra = [str(task("create", name)) for name in ("Three", "Four")]
    for item in extra:
        task("goto", item, "p1", env["OMA_TEST_ORIGIN"] + "/saved/" + item)
    keys = [extra[1], key, extra[0], other]
    args = [arg for item in keys for arg in (item, "p1")]
    receipts = [extra[1]+"|hidden", expected, extra[0]+"|hidden", "OmaSpaces / Chromium test"]
    assert task("read", *args) == receipts
    pairs = json.dumps([[int(item), "p1"] for item in keys])
    script = f"console.log(JSON.stringify(await snapshotTaskPages({pairs})))"
    assert json.loads(subprocess.check_output([launcher, "nodejs"], env=env, input=script,
                                              text=True, timeout=10)) == receipts
    task("read", *args, key, "p1", error="Unknown task command")
    task("read", key, "p1", other, "missing", error="Unknown page")
    timings = {"four_clients_us": [], "one_client_us": []}
    for i in range(int(os.getenv("OMA_MULTI_ROUNDS", "2"))):
        for batch in (i % 2 == 0, i % 2 != 0):
            start = time.perf_counter_ns()
            values = task("read", *args) if batch else [task("snapshot", item, "p1") for item in keys]
            timings["one_client_us" if batch else "four_clients_us"].append(
                (time.perf_counter_ns() - start) // 1000)
            assert values == receipts
    print(json.dumps(timings), flush=True)
    assert task("handoff", key, "p1")
    task("read", *args, error="Human has control")
    for item in extra:
        assert task("finish", item)
    assert task("handoff", other, "p1")
    assert task("control", key) is False
    task("snapshot", key, "p1", error="Human has control")
    task("wait", key, "35", error="Still under human control")
    with subprocess.Popen([launcher, "task", "wait", key, "5000"], env=env,
                          text=True, stdout=subprocess.PIPE) as waiter:
        assert command("return " + other)
        task("wait", key, "40", error="Still under human control")
        assert waiter.poll() is None
        assert command("return " + key)
        assert waiter.wait(timeout=2) == 0
        assert json.load(waiter.stdout) is True
    assert task("wait", key, "0")
    assert task("finish", other)
    assert task("finish", key, "notes")
    assert task("pages", key) == ["notes"]
    assert task("finish", key)
    assert task("list") == []
    print(json.dumps(samples), flush=True)
