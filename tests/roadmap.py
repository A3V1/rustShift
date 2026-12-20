"""Exercise real CLI commands in an isolated workspace with synthetic data."""
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import Thread, Event
from urllib.error import HTTPError
from urllib.request import urlopen, Request
import json
import sqlite3
import subprocess
import sys
import tempfile
import time
import xml.etree.ElementTree as ET

from smoke import ROOT, free_port, service


class Handler(BaseHTTPRequestHandler):
    def do_GET(self):
        server = self.server
        server.records.append((self.path, self.headers.get("Authorization")))
        if self.path == "/slow" and server.slow:
            server.slow.wait(3)
        key = server.key
        data = {"result": 1.01 if key == 2 else 1.00, "id": key, "token": "demo-secret"}
        if self.path.startswith("/item/"):
            data = {"match": self.path == f"/item/{key}"}
        if "bug=1" in self.path:
            data["bug"] = key
        body = json.dumps(data).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Set-Cookie", "secret-cookie")
        self.end_headers()
        try:
            self.wfile.write(body)
        except OSError:
            pass

    def log_message(self, *args):
        pass


def start(key):
    api = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    api.key, api.records, api.slow = key, [], None
    Thread(target=api.serve_forever, daemon=True).start()
    return api


def exercise(work, source, target):
    cli = Path(sys.argv[1]).resolve()
    config = work / "rustshift.json"
    settings = dict(source=f"http://127.0.0.1:{source.server_port}",
                    target=f"http://127.0.0.1:{target.server_port}",
                    ignore_json_pointers=["/id"], json_number_tolerances={"/result": .01})
    config.write_text(json.dumps(settings))
    command = [cli, "--config", config]

    def run(*args, code=0):
        result = subprocess.run([*command, *args], capture_output=True, encoding="utf-8")
        assert result.returncode == code, (args, result.stderr, result.stdout)
        return result.stdout

    old_db = work / "legacy.sqlite"
    with sqlite3.connect(old_db) as conn:
        conn.execute("CREATE TABLE runs(id INTEGER PRIMARY KEY,total INTEGER NOT NULL,passed INTEGER NOT NULL)")
        conn.execute("INSERT INTO runs VALUES(1,3,3)")
    conn.close()
    config.write_text(json.dumps(dict(settings, database=old_db.name)))
    legacy = json.loads(run("report"))
    assert legacy["passed"] == 3 and legacy["readiness"] is None
    config.write_text(json.dumps(dict(settings, config_version=99)))
    run("verify", code=2)
    config.write_text(json.dumps(settings))
    corpus = work / "corpus.jsonl"
    run("verify", code=2)
    cases = [dict(id="one", method="GET", path="/slow", headers={"Authorization": "demo-auth"}),
             dict(id="two", method="GET", path="/item?bug=1&remove=1")]
    corpus.write_text("".join(json.dumps(c) + "\n" for c in cases))
    run("baseline")
    baseline = work / "baseline.jsonl"
    valid = baseline.read_bytes()
    assert b"demo-auth" not in valid
    for row in valid.splitlines():
        response = json.loads(row)["response"]
        assert b"demo-secret" not in bytes(response["body"])
        assert b"secret-cookie" not in bytes(response["headers"]["set-cookie"][0])
    before = len(target.records)
    baseline.write_bytes(valid.splitlines()[0] + b"\n")
    run("verify", code=2)
    assert len(target.records) == before
    baseline.write_bytes(valid)
    config.write_text(json.dumps(dict(settings, source=settings["target"])))
    run("verify", code=2)
    config.write_text(json.dumps(settings))
    first = json.loads(run("verify", code=1))
    assert first["passed"] == 1
    assert any(e["kinds"] == ["json"] for e in first["readiness"]["endpoints"])
    assert json.loads(run("minimize", "--case", "two"))["request"]["path"] == "/item?bug=1"
    xml = ET.fromstring(run("report", "--format", "junit"))
    assert xml.find("testcase[@name='two']/failure") is not None
    assert "GET /item" in run("report", "--format", "html")
    target.key = 1
    fixed = json.loads(run("verify"))
    assert fixed["readiness"]["resolved"] == ["two"]
    target.key = 2
    assert json.loads(run("verify", code=1))["readiness"]["new_failures"] == ["two"]
    assert len(json.loads(run("history"))) == 3

    flow = work / "steps.json"
    flow.write_text(json.dumps([{"request": cases[0], "extract": {"id": "/id"}},
                                {"request": dict(id="detail", method="GET", path="/item/{{id}}")}]))
    run("scenario", flow)
    assert target.records[-1][0] == "/item/2"
    assert source.records[-1][0] == "/item/1"

    for name, content in [("har", {"log": {"entries": [{"request": {"method": "GET", "url": "http://host/a?q=1"}}]}}),
                          ("postman", {"item": [{"item": [{"request": {"method": "GET", "url": {"raw": "http://host/a?q=1"}}}]}]})]:
        exported = work / (name + ".json")
        exported.write_text(json.dumps(content))
        output = work / (name + ".jsonl")
        run("import", exported, "--output", output)
        assert json.loads(output.read_text())["path"] == "/a?q=1"

    proxy_port = free_port()
    tape = work / "tape.sqlite"
    with service([*command, "replay", "--cassette", tape, "--listen", f"127.0.0.1:{proxy_port}",
                  "--upstream", settings["source"]], proxy_port):
        raw = urlopen(f"http://127.0.0.1:{proxy_port}/private", timeout=5)
        assert json.load(raw)["token"] == "demo-secret"
    with sqlite3.connect(tape) as connection:
        saved = json.loads(connection.execute("SELECT response FROM cassette").fetchone()[0])
        assert b"demo-secret" not in b"".join(map(bytes, saved["chunks"]))
        assert b"secret-cookie" not in bytes(dict(saved["headers"])["set-cookie"])
    connection.close()
    port = free_port()
    base = f"http://127.0.0.1:{port}"
    with service([*command, "shadow", "--port", str(port), "--path", "/mirror", "--query", "bug"], port):
        req = Request(base + "/mirror?bug=1", headers={"Authorization": "source-only"})
        assert json.load(urlopen(req, timeout=5))["id"] == 1
        for _ in range(100):
            if target.records[-1][0] == "/mirror?bug=1":
                break
            time.sleep(.02)
        assert target.records[-1] == ("/mirror?bug=1", None)
        assert source.records[-1][1] == "source-only"
        for method, path, status in [("POST", "/mirror", 405), ("GET", "/other", 403)]:
            try:
                urlopen(Request(base + path, method=method), timeout=5)
                raise AssertionError("Unexpected proxy success")
            except HTTPError as error:
                assert error.code == status
        before = len(target.records)
        json.load(urlopen(base + "/mirror?token=x", timeout=5))
        time.sleep(.1)
        assert len(target.records) == before

    def api(path, payload=None):
        data = json.dumps(payload).encode() if payload is not None else None
        req = Request(base + "/api/" + path, data=data, headers={"Content-Type": "application/json"})
        return json.load(urlopen(req, timeout=8))

    with service([*command, "ui", "--port", str(port)], port):
        assert not api("project")["stale"]
        assert not api("action", dict(action="compare", request=cases[0], source=settings["source"],
                                      target=settings["target"]))["differences"]
        target.slow = Event()
        errors = []

        def verify():
            try:
                api("action", {"action": "verify"})
            except HTTPError as exc:
                errors.append(exc.read())

        worker = Thread(target=verify)
        worker.start()
        for _ in range(100):
            if api("progress"):
                break
            time.sleep(.02)
        assert api("cancel", {})["requested"]
        worker.join(5)
        target.slow.set()
        assert errors and b"cancelled" in errors[0]
        assert len(api("project")["history"]) == 3
        api("action", dict(action="upload", corpus=json.dumps(cases[0])))
        api("action", dict(action="baseline"))
        project = api("project")
        assert project["latest"] is None and project["stale"]
        assert api("action", dict(action="verify"))["readiness"]["previous_run"] is None


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(dir=ROOT / "target") as folder, start(1) as a, start(2) as b:
        try:
            exercise(Path(folder), a, b)
        finally:
            a.shutdown()
            b.shutdown()
    print("Roadmap integration tests passed.")
