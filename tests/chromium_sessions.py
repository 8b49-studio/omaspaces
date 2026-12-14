"""Small SNSS v3 command fixtures and whole-launcher timing. No installed profiles."""
import json
from pathlib import Path
import statistics
import struct
import subprocess
import tempfile
import time

LAUNCHER = Path("chromium/target/release/omaspaces-chromium")
HEADER = b"SNSS" + struct.pack("<i", 3)


def record(kind, *numbers, extra=b""):
    data = struct.pack("<B" + "i" * len(numbers), kind, *numbers) + extra
    return struct.pack("<H", len(data)) + data


def visit(tab, index, url):
    raw = url.encode()
    padded = raw + bytes(-len(raw) % 4)
    return record(6, 12 + len(padded), tab, index, len(raw), extra=padded)


def check(profile):
    sessions = profile / "Sessions"
    sessions.mkdir()
    status = [LAUNCHER, "session-status", profile]
    assert json.loads(subprocess.check_output(status))["status"] == "missing"
    src = sessions / "Session_10"
    marker = record(255)
    start = HEADER + record(9, 1, 0)
    args = [LAUNCHER, "inspect-tabs", profile]
    old = start + record(0, 1, 2) + visit(2, 0, "https://old.test/") + marker
    (sessions / "Session_9").write_bytes(old)
    (sessions / "Tabs_11").write_bytes(old)
    for broken in [b"", HEADER, old[:-1], old + b"\x00", old + record(6, -1),
                   old + record(24, 2, 1, -1), b"SNSS\x05\0\0\0" + marker]:
        src.write_bytes(broken)
        p = subprocess.run(args, capture_output=True, timeout=5)
        assert p.returncode and not p.stdout and src.read_bytes() == broken
    info = json.loads(subprocess.check_output(status))
    assert info["status"] == "encrypted" and info["version"] == 5 and info["alternative"]
    src.write_bytes(b"SNSS" + struct.pack("<i", 99))
    assert json.loads(subprocess.check_output(status))["status"] == "unsupported"
    rows = start + record(0, 1, 7) + record(2, 7, 1)
    rows += visit(7, 0, "https://old.test/") + visit(7, 1, "https://chosen.test/#fragment")
    rows += visit(7, 2, "https://forward.test/") + record(7, 7, 1) + marker
    rows += record(24, 7, 0, 1) + record(0, 1, 3) + visit(3, 0, "chrome://settings/")
    rows += record(9, 2, 0) + record(0, 2, 4) + visit(4, 0, "https://closed.test/") + record(17, 2)
    rows += record(0, 1, 5) + visit(5, 0, "https://deleted.test/") + record(16, 5)
    src.write_bytes(rows)
    assert [r["url"] for r in json.loads(subprocess.check_output(args))] == ["https://chosen.test/#fragment"]

    assert json.loads(subprocess.check_output(status))["status"] == "supported"
    export = profile / "urls.txt"
    export.write_bytes(b"\xef\xbb\xbfhttps://one.test/a#b\r\n\r\nhttp://two.test/\n")
    urls = json.loads(subprocess.check_output([LAUNCHER, "inspect-urls", export]))
    assert [r["url"] for r in urls] == ["https://one.test/a#b", "http://two.test/"]
    assert urls[0]["token"] in subprocess.check_output([LAUNCHER, "pick-urls", export], text=True)
    for invalid in ("", "file:///test", "https://", "https://bad host/", "https:///path"):
        export.write_text("https://one.test/\n" + invalid if invalid else "")
        result = subprocess.run([LAUNCHER, "inspect-urls", export], capture_output=True)
        assert result.returncode and not result.stdout

    encrypted = profile / "Sessions_Encrypted"
    encrypted.mkdir()
    latest = encrypted / "Session_11"
    latest.write_bytes(b"SNSS" + struct.pack("<i", 5))
    assert json.loads(subprocess.check_output(status))["status"] == "encrypted"
    assert subprocess.run(args, capture_output=True).returncode
    latest.unlink()

    for count in (8, 1000):
        data = bytearray(start)
        for i in range(count):
            data += record(0, 1, i+1) + record(2, i+1, i)
            for index in range(5):
                data += visit(i+1, index, f"https://example.test/{i}/{index}")
            data += record(7, i+1, 3)
        src.write_bytes(data + marker)
        samples = []
        for _ in range(30):
            start_ns = time.perf_counter_ns()
            output = subprocess.check_output(args, timeout=5)
            samples.append((time.perf_counter_ns() - start_ns) // 1000)
            preview = json.loads(output)
            assert len(preview) == count
            assert all(t["url"] == f"https://example.test/{i}/3" for i, t in enumerate(preview))
        print(json.dumps(dict(tabs=count, median_us=statistics.median(samples),
                              p95_us=sorted(samples)[28], samples_us=samples)))


with tempfile.TemporaryDirectory() as root:
    check(Path(root))
