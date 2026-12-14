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
    assert task("handoff", key, "p1")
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
