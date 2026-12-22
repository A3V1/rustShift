"""Exercise the local browser workspace against two small HTTP fixtures."""

import json
import sys
import tempfile
from contextlib import contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import Thread
from urllib.error import HTTPError
from urllib.request import Request, urlopen

from smoke import ROOT, free_port, service


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        body = json.dumps({"value": self.server.value}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        pass


@contextmanager
def fixture(value):
    with ThreadingHTTPServer(("127.0.0.1", 0), Handler) as server:
        server.value = value
        thread = Thread(target=server.serve_forever)
        thread.start()
        try:
            yield server
        finally:
            server.shutdown()
            thread.join()


def exercise(base, target, other):
    def fetch(path, payload=None, headers=None, expected=200):
        headers = dict(headers or {})
        data = None
        if payload is not None:
            data = json.dumps(payload).encode()
            headers.setdefault("Content-Type", "application/json")
        try:
            with urlopen(Request(base + path, data=data, headers=headers), timeout=10) as response:
                assert expected == response.status, (path, response.status)
                return response.read()
        except HTTPError as error:
            assert expected == error.code, (path, error.code, error.read())
            return error.read()

    def action(name, **fields):
        return json.loads(fetch("/api/action", {"action": name, **fields}))

    assert b"Migration overview" in fetch("/")
    assert b"renderFailure" in fetch("/app.js")
    assert b".metrics" in fetch("/app.css")
    fetch("/api/project", headers={"Host": "foreign.invalid"}, expected=403)
    fetch("/api/action", {"action": "baseline"}, {"Origin": "https://foreign.invalid"}, expected=403)
    project = json.loads(fetch("/api/project"))
    assert project["latest"] is None and project["cases"] is None

    spec = {"openapi": "3.1.0", "paths": {"/items/{id}": {"get": {}, "parameters": []}}}
    assert action("operations", document=json.dumps(spec)) == [{"path": "/items/{id}", "method": "GET"}]
    fetch("/api/action", {"action": "operations", "document": "{}"}, expected=422)
    entry = {"request": {"url": "https://example.org/items?a=1", "method": "GET"}}
    converted = action("collection", document=json.dumps({"log": {"entries": [entry]}}))
    assert converted[0]["path"] == "/items?a=1"
    fetch("/api/action", {"action": "collection", "document": "invalid"}, expected=422)
    assert json.loads(fetch("/api/project")) == project

    comparison = {
        "source": project["source"],
        "target": f"http://127.0.0.1:{other.server_port}",
        "request": {"id": "quick", "method": "GET", "path": "/example"},
    }
    direct = action("compare", **comparison)
    assert direct["source"]["status"] == direct["target"]["status"] == 200
    assert json.loads(bytes(direct["target"]["body"])) == {"value": "other"}
    assert direct["differences"][0]["location"] == "/value"
    comparison["target"] = project["source"]
    assert action("compare", **comparison)["differences"] == []
    comparison["target"] += "/invalid"
    fetch("/api/action", {"action": "compare", **comparison}, expected=422)
    assert json.loads(fetch("/api/project")) == project

    case = json.dumps({"id": "fixture", "method": "GET", "path": "/example"})
    assert action("upload", corpus=case)["cases"] == 1
    fetch("/api/action", {"action": "upload", "corpus": case + "\n" + case}, expected=422)
    assert action("baseline")["cases"] == 1
    failed = action("verify")
    assert failed["total"] == 1 and failed["passed"] == 0
    fingerprint, = failed["groups"]
    saved = action("inspect", run_id=failed["run_id"], fingerprint=fingerprint)
    assert saved["baseline"]["case"]["id"] == "fixture"
    assert saved["differences"][0]["location"] == "/value"
    bad_rows = action("benchmark", repeats=1)
    assert sum(row["unexpected_responses"] for row in bad_rows) == 1
    assert all(row["latency_us"]["mean"] >= 0 for row in bad_rows)

    target.value = "source"
    fixed = action("reproduce", run_id=failed["run_id"], case="fixture")
    assert fixed["current_differences"] == []
    passed = action("verify")
    assert passed["passed"] == 1 and passed["run_id"] != failed["run_id"]
    assert action("inspect", run_id=failed["run_id"], fingerprint=fingerprint) == saved
    assert action("benchmark", repeats=1)[1]["unexpected_responses"] == 0
    assert json.loads(fetch("/api/project"))["latest"] == passed


def main():
    cli = Path(sys.argv[1]).resolve()
    port = free_port()
    with (
        tempfile.TemporaryDirectory(dir=ROOT / "target") as work,
        fixture("source") as source,
        fixture("target") as target,
        fixture("other") as other,
    ):
        config = Path(work) / "rustshift.json"
        config.write_text(json.dumps({
            "source": f"http://127.0.0.1:{source.server_port}",
            "target": f"http://127.0.0.1:{target.server_port}",
        }))
        with service([cli, "--config", config, "ui", "--port", str(port)], port):
            exercise(f"http://127.0.0.1:{port}", target, other)
    print("Workspace HTTP flow passed.")


if __name__ == "__main__":
    main()
