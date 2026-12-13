"""Verify a scoped Axum port against a pinned upstream Calculator API."""

import argparse
import json
import random
import subprocess
import sys
import tempfile
from pathlib import Path

from smoke import ROOT, free_port, service

UPSTREAM_REVISION = "9c960ad433a75dace54528e153973664ce416359"


def corpus(seed):
    rng = random.Random(seed)
    cases = [
        ("divide", 1, 0), ("modulo", 1, 0), ("floor_divide", 1, 0),
        ("power", 0, -1), ("power", -1, 0.5), ("power", 2, 1001),
        ("add", 1e308, 1e308), ("multiply", 1e100, 1e210),
        ("floor_divide", 1.0, 0.1), ("floor_divide", -5.0, 3.0),
        ("modulo", -5.0, 3.0), ("modulo", 5.0, -3.0),
    ]
    for name in ("add", "subtract", "multiply", "divide", "power", "modulo", "floor_divide"):
        cases.extend((name, rng.randint(1, 30), rng.randint(1, 5)) for _ in range(3))

    yield {"id": "operations", "method": "GET", "path": "/operations"}
    for index, (name, a, b) in enumerate(cases):
        yield {
            "id": f"calculation-{index}",
            "method": "POST",
            "path": "/calculate",
            "headers": {"content-type": "application/json"},
            "body": json.dumps({"a": a, "b": b, "operation": name}),
        }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cli", type=Path)
    parser.add_argument("target", type=Path)
    parser.add_argument("upstream", type=Path)
    parser.add_argument("--seed", type=int, default=2026)
    args = parser.parse_args()
    upstream = args.upstream.resolve()
    actual = subprocess.check_output(
        ["git", "-c", f"safe.directory={upstream.as_posix()}", "-C", upstream, "rev-parse", "HEAD"],
        text=True,
    ).strip()
    if actual != UPSTREAM_REVISION:
        raise RuntimeError(f"upstream must be checked out at {UPSTREAM_REVISION}")

    source_port, target_port = free_port(), free_port()
    with tempfile.TemporaryDirectory(dir=ROOT / "target") as directory:
        work = Path(directory)
        config = work / "calculator.json"
        command = [args.cli.resolve(), "--config", config]
        rows = list(corpus(args.seed))
        (work / "cases.jsonl").write_text("".join(json.dumps(row) + "\n" for row in rows))
        config.write_text(json.dumps({
            "source": f"http://127.0.0.1:{source_port}",
            "target": f"http://127.0.0.1:{target_port}",
            "corpus": "cases.jsonl",
            "ignore_json_pointers": ["/request_id", "/timestamp"],
        }))
        with service([sys.executable, "-m", "uvicorn", "app.main:app", "--app-dir",
                      upstream, "--port", str(source_port), "--no-access-log"], source_port):
            subprocess.run([*command, "baseline"], check=True)

        with service([args.target.resolve()], target_port, {"PORT": str(target_port)}):
            run = subprocess.run([*command, "verify"], text=True, capture_output=True)
            print(run.stdout)
            if run.returncode and run.stdout:
                for fingerprint in json.loads(run.stdout)["groups"]:
                    subprocess.run([*command, "reproduce", fingerprint], check=True)
            run.check_returncode()
            assert json.loads(run.stdout)["passed"] == len(rows)


if __name__ == "__main__":
    main()
