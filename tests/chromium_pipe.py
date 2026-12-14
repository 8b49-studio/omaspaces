"""One reader per disposable browser, with ordered replies for concurrent reads."""
import itertools
import json


class Connection:
    def __init__(self, browser):
        self.browser = browser
        self.ids = itertools.count(1)
        self.buffer = bytearray()

    def __call__(self, method, params=None, session=None):
        return self.batch([(method, params, session)])[0]

    def batch(self, requests):
        pending = {}
        packet = bytearray()
        for index, (method, params, session) in enumerate(requests):
            seq = next(self.ids)
            pending[seq] = index
            msg = dict(id=seq, method=method, params=params or {})
            if session:
                msg["sessionId"] = session
            packet.extend(json.dumps(msg).encode() + b"\0")
        self.browser.stdin.write(packet)
        self.browser.stdin.flush()
        results = [None] * len(pending)
        error = None
        while pending:
            while (end := self.buffer.find(0)) < 0:
                chunk = self.browser.stdout.read1(65536)
                if not chunk:
                    raise RuntimeError("Browser closed the test pipe")
                self.buffer.extend(chunk)
            reply = json.loads(self.buffer[:end])
            del self.buffer[:end+1]
            seq = reply.get("id")
            if seq not in pending:
                continue
            index = pending.pop(seq)
            if "error" in reply:
                error = reply["error"]
            else:
                results[index] = reply["result"]
        if error is not None:
            raise AssertionError(error)
        return results


def connection(browser):
    return Connection(browser)
