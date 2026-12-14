"""Measure the standalone saved-task command without launching Chromium."""
import json
import os
from pathlib import Path
import statistics
import subprocess
import tempfile
import time


def check(root):
    launcher = Path("chromium/target/release/omaspaces-chromium")
    env = dict(os.environ, XDG_CONFIG_HOME=root, OMASPACES_PROFILE="trial")
    file = Path(root) / "omaspaces-chromium/trial/omaspaces-tasks-v1.json"
    file.parent.mkdir(parents=True)
    for data in [b"{", b'{"task":{"url":"https://example.test/"}}',
                 b'{"task":{"human":false,"url":false}}']:
        file.write_bytes(data)
        proc = subprocess.run([launcher, "tasks"], env=env, capture_output=True, timeout=3)
        assert proc.returncode and not proc.stdout and file.read_bytes() == data

    for count in (2, 1000):
        tasks = {f"label-{i}": {"url": f"https://example.test/{i}", "human": bool(i % 2)}
                 for i in range(count)}
        file.write_text(json.dumps(tasks))
        before = file.stat().st_mtime_ns
        expected = [{"label": label, "human": tasks[label]["human"]} for label in sorted(tasks)]
        timings = []
        for _ in range(100):
            start = time.monotonic_ns()
            out = subprocess.check_output([launcher, "tasks"], env=env, timeout=3)
            timings.append((time.monotonic_ns() - start) // 1000)
            assert json.loads(out) == expected
        assert file.stat().st_mtime_ns == before
        print(json.dumps(dict(labels=count, median_us=statistics.median(timings),
                              p95_us=sorted(timings)[94], samples_us=timings)))


with tempfile.TemporaryDirectory() as folder:
    check(folder)
