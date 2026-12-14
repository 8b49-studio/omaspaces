"""Single-request CDP transport for disposable Chromium test profiles."""
import json


def connection(browser):
    def call(method, params=None, session=None):
        msg = dict(id=1, method=method, params=params or {})
        if session:
            msg["sessionId"] = session
        browser.stdin.write(json.dumps(msg).encode() + b"\0")
        browser.stdin.flush()
        while True:
            data = bytearray()
            while (chunk := browser.stdout.read(1)) != b"\0":
                if not chunk:
                    raise RuntimeError("Browser closed the test pipe")
                data.extend(chunk)
            reply = json.loads(data)
            if reply.get("id") == 1:
                assert "error" not in reply, reply
                return reply["result"]

    return call
