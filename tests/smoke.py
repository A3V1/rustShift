"""Run the public CLI against both example APIs."""

import argparse
import json
import os
import socket
import subprocess
import sys
import tempfile
import time
from contextlib import contextmanager
from pathlib import Path
from urllib.error import HTTPError
from urllib.request import urlopen

ROOT = Path(__file__).resolve().parents[1]


def free_port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


@contextmanager
def service(command, port, env=None):
    with subprocess.Popen(command, cwd=ROOT, env={**os.environ, **(env or {})}) as proc:
        try:
            for _ in range(100):
                if proc.poll() is not None:
                    raise RuntimeError(f"service exited with {proc.returncode}: {command}")
                try:
                    with socket.create_connection(("127.0.0.1", port), timeout=0.1):
                        break
                except OSError:
                    time.sleep(0.05)
            else:
                raise RuntimeError(f"service did not listen on {port}")
            yield proc
        finally:
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=10)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cli", type=Path)
    parser.add_argument("target", type=Path)
    parser.add_argument("--count", type=int, default=100)
    parser.add_argument("--seed", type=int, default=2718)
    parser.add_argument("--benchmark-output", type=Path)
    parser.add_argument("--profile-output", type=Path)
    args = parser.parse_args()
    cli, target = args.cli.resolve(), args.target.resolve()

    with tempfile.TemporaryDirectory(dir=ROOT / "target") as directory:
        work = Path(directory)
        config = work / "rustshift.yaml"
        source_port, target_port = free_port(), free_port()
        source_url = f"http://127.0.0.1:{source_port}"
        target_url = f"http://127.0.0.1:{target_port}"
        command = [cli, "--config", config]

        def invoke(*items, expected=0):
            run = subprocess.run([*command, *items], cwd=ROOT, capture_output=True, text=True)
            assert run.returncode == expected, (items, run.returncode, run.stdout, run.stderr)
            return run.stdout

        invoke("init")
        assert "corpus: corpus.jsonl" in config.read_text()
        config.write_text(f"source: {source_url}\ntarget: {target_url}\n")
        invoke("generate", "--python", sys.executable, "--count", "10")
        with service([sys.executable, "examples/python-api/app.py"], source_port,
                     {"PORT": str(source_port)}) as source:
            invoke("baseline")
            with service([target], target_port,
                         {"PORT": str(target_port), "RUSTSHIFT_DEMO_BUG": "1"}):
                failed = json.loads(invoke("verify", expected=1))
                failed_run = str(failed["run_id"])
                assert failed["total"] - failed["passed"] == 1, failed
                fingerprints = json.loads(invoke("mismatches"))
                fingerprint, = fingerprints
                failure = json.loads(invoke("reproduce", fingerprint))
                assert failure["current_differences"][0]["location"] == "/sha256", failure
                case_id = failure["recorded"]["baseline"]["case"]["id"]
                benchmark_args = ("benchmark", "--service", "target", "--repeats", "1")
                for flags, exit_code in [((), 0), (("--require-parity",), 1)]:
                    row, = json.loads(invoke(*benchmark_args, *flags, expected=exit_code))
                    assert row["unexpected_responses"] == 1, row
                with subprocess.Popen([*command, "mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                      text=True, cwd=ROOT) as mcp:
                    try:
                        def send(method, params=None, request_id=None):
                            message = {"jsonrpc": "2.0", "method": method}
                            if request_id is not None:
                                message["id"] = request_id
                            if params is not None:
                                message["params"] = params
                            mcp.stdin.write(json.dumps(message) + "\n")
                            mcp.stdin.flush()
                            if request_id is not None:
                                response = json.loads(mcp.stdout.readline())
                                return response["result"]

                        send("initialize", {"protocolVersion": "2025-03-26", "capabilities": {},
                                            "clientInfo": {"name": "smoke", "version": "1"}}, 1)
                        send("notifications/initialized")
                        tools = send("tools/list", {}, 2)
                        assert {"verify", "mismatches", "reproduce"} <= {tool["name"] for tool in tools["tools"]}
                        result = send("tools/call", {"name": "mismatches", "arguments": {}}, 3)
                        assert json.loads(result["content"][0]["text"])["groups"] == fingerprints
                    finally:
                        mcp.terminate()

            replay_port = free_port()
            replay_url = f"http://127.0.0.1:{replay_port}"
            cassette = work / "cassette.sqlite"
            replay = [*command, "replay", "--listen", f"127.0.0.1:{replay_port}", "--cassette", cassette]
            with service([*replay, "--upstream", source_url, "--label", "source"], replay_port):
                with urlopen(f"{replay_url}/digest?text=record", timeout=5) as response:
                    recorded = response.read()
                with urlopen(f"{replay_url}/events?text=record", timeout=5) as response:
                    recorded_events = response.read()
                    assert b"event: digest" in recorded_events
            invoke("generate", "--python", sys.executable, "--count", str(args.count), "--seed", str(args.seed))
            invoke("baseline")
            with service([target], target_port, {"PORT": str(target_port)}) as migrated:
                verified = json.loads(invoke("verify"))
                assert verified["passed"] == verified["total"] == args.count, verified
                assert json.loads(invoke("report")) == verified
                assert json.loads(invoke("mismatches")) == {}
                fixed = json.loads(invoke("reproduce", "--run-id", failed_run, "--case", case_id))
                assert fixed["recorded"] == failure["recorded"] and fixed["current_differences"] == []
                if args.benchmark_output:
                    report = json.loads(invoke("benchmark", "--require-parity", "--repeats", "3"))
                    assert len(report) == 6 and all(row["unexpected_responses"] == 0 for row in report)
                    args.benchmark_output.write_text(json.dumps(report, indent=2) + "\n")
                if args.profile_output:
                    metrics = {}
                    for name, proc in [("source", source), ("target", migrated)]:
                        output = subprocess.check_output(
                            [sys.executable, "tools/profile.py", "--cli", cli, "--config", config,
                             "--service", name, "--pid", str(proc.pid)], cwd=ROOT, text=True,
                        )
                        metrics[name] = json.loads(output)
                    args.profile_output.write_text(json.dumps(metrics, indent=2) + "\n")
                print(json.dumps(verified))
            assert json.loads(invoke("report", "--run-id", failed_run)) == failed
            assert "1 failed" in invoke("report", "--run-id", failed_run, "--format", "terminal")
            assert json.loads(invoke("mismatches", "--run-id", failed_run)) == fingerprints
            inspected = json.loads(invoke("inspect", "--run-id", failed_run, "--case", case_id))
            assert inspected == failure["recorded"]
            expected_body = json.loads(bytes(inspected["baseline"]["response"]["body"]))
            actual_body = json.loads(bytes(inspected["actual"]["body"]))
            assert expected_body["sha256"] != actual_body["sha256"]
            assert json.loads(invoke("inspect", "--run-id", failed_run, fingerprint)) == inspected
        with service([*replay, "--label", "target"], replay_port):
            with urlopen(f"{replay_url}/digest?text=record", timeout=5) as response:
                assert response.read() == recorded
            with urlopen(f"{replay_url}/events?text=record", timeout=5) as response:
                assert response.read() == recorded_events
            assert json.loads(invoke("replay-diff", "--cassette", cassette)) == []
            try:
                with urlopen(f"{replay_url}/digest?text=unknown", timeout=5):
                    raise AssertionError("expected a cassette miss")
            except HTTPError as exc:
                assert exc.code == 502 and b"cassette miss" in exc.read()
        changed = json.loads(invoke("replay-diff", "--cassette", cassette, expected=1))
        assert len(changed) == 1 and changed[0]["source_count"] == 0 and changed[0]["target_count"] == 1


if __name__ == "__main__":
    main()
