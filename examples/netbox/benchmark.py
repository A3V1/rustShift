"""Run a parity-checked Docker benchmark from a fresh NetBox seed."""
from contextlib import ExitStack
import hashlib
import json
import os
from pathlib import Path
import secrets
import statistics
import subprocess as sp
import tempfile
import time
from urllib.request import urlopen
from report import OUTPUT, render

HERE = Path(__file__).resolve().parent
CLI = HERE.parents[1] / "target/release" / ("rustshift.exe" if os.name == "nt" else "rustshift")
CYCLES = int(os.getenv("RUSTSHIFT_CYCLES", "30"))
REPEATS = int(os.getenv("RUSTSHIFT_REPEATS", "3"))
SIZE = int(os.getenv("NB_SITE_COUNT", "6"))
if min(CYCLES, REPEATS) < 1 or not 6 <= SIZE <= 100000:
    raise ValueError("Invalid benchmark dimensions")
LEVELS = tuple(int(v) for v in os.getenv("RUSTSHIFT_LEVELS", "1,8").split(","))
if min(LEVELS) < 1 or len(LEVELS) != len(set(LEVELS)):
    raise ValueError("Concurrency levels must be distinct positive integers")
if SIZE != 6:
    OUTPUT = OUTPUT.with_name(f"benchmark-{SIZE}.json")

# One idle shell per container. Read Linux cgroup v2 counters on demand without
# starting another Docker CLI process for each sample.
OBSERVER = """
set -e
cd /sys/fs/cgroup
while read request; do
    while read key value; do
        if [ "$key" = usage_usec ]; then cpu=$value; break; fi
    done < cpu.stat
    while read key value; do
        if [ "$key" = anon ]; then anon=$value; break; fi
    done < memory.stat
    echo "$cpu $anon"
done
"""


def monitor(stack, container):
    proc = stack.enter_context(sp.Popen(
        ["docker", "exec", "-i", container, "sh", "-c", OBSERVER],
        stdin=sp.PIPE, stdout=sp.PIPE, text=True,
    ))

    def read():
        proc.stdin.write("sample\n")
        proc.stdin.flush()
        cpu, memory = map(int, proc.stdout.readline().split())
        return cpu, memory

    read()
    return read


def ready(url):
    for _ in range(300):
        try:
            with urlopen(url + "/api/dcim/sites/1/", timeout=5) as response:
                site = json.load(response)
            if site["name"] != "London West" or site["prefix_count"] != 1 or len(site) != 29:
                raise RuntimeError("Unexpected NetBox seed or incomplete response")
            return
        except OSError:
            time.sleep(2)
    raise TimeoutError(url)


def measure(cli, service, app, db):
    with tempfile.TemporaryFile() as output:
        db_start, _ = db()
        start_cpu, peak = app()
        start = time.perf_counter()
        with sp.Popen([*cli, "--service", service], stdout=output) as process:
            samples = 1
            while True:
                try:
                    process.wait(timeout=0.1)
                    break
                except sp.TimeoutExpired:
                    peak = max(peak, app()[1])
                    samples += 1
        end_cpu, memory = app()
        seconds = time.perf_counter() - start
        db_end, _ = db()
        output.seek(0)
        row, = json.load(output)
    if (process.returncode or row["unexpected_responses"] or row["transport_errors"]
            or row["non_success_statuses"] != CYCLES):
        raise RuntimeError(row)
    return dict(row, api_cpu_us_per_request=(end_cpu - start_cpu) / row["requests"],
                db_cpu_us_per_request=(db_end - db_start) / row["requests"],
                api_cpu_percent=(end_cpu - start_cpu) / (seconds * 10000),
                api_peak_anon_mib=max(peak, memory) / (1024 ** 2),
                resource_window_s=seconds, memory_samples=samples + 1)


def summary(rows):
    result = []
    for level in LEVELS:
        for service in ("source", "target"):
            group = [r for r in rows if r["concurrency"] == level and r["service"] == service]
            metrics = {key: statistics.median(r[key] for r in group)
                       for key in ("requests_per_second", "api_cpu_us_per_request",
                                   "db_cpu_us_per_request", "api_cpu_percent", "api_peak_anon_mib")}
            for key in ("mean", "p50", "p95", "p99"):
                metrics[key + "_ms"] = statistics.median(r["latency_us"][key] for r in group) / 1000
            result.append(dict(concurrency=level, service=service, **metrics))
    return result


def benchmark(compose, env):
    source = json.loads((HERE / "rustshift.json").read_text())
    ready(source["source"])
    sp.run([*compose, "up", "-d", "target"], check=True, env=env)
    ready(source["target"])
    with ExitStack() as stack:
        tmp = Path(stack.enter_context(tempfile.TemporaryDirectory(dir=OUTPUT.parent)))
        config = tmp / "rustshift.json"
        corpus = (HERE / "corpus.jsonl").read_text(encoding="utf-8")
        cases = [json.loads(line) for line in corpus.splitlines()]
        # Repeat the same ordered requests in both runs with distinct RustShift case IDs.
        with (tmp / "corpus.jsonl").open("w") as f:
            for cycle in range(CYCLES):
                for case in cases:
                    print(json.dumps(dict(case, id=f"{cycle}-{case['id']}")), file=f)
        source.update(corpus="corpus.jsonl", baseline="baseline.jsonl", database="run.sqlite",
                      concurrency=max(LEVELS))
        config.write_text(json.dumps(source))
        cli = [CLI, "--config", config]
        sp.run([*cli, "baseline"], check=True)
        with (tmp / "baseline.jsonl").open(encoding="utf-8") as baseline:
            for line in baseline:
                row = json.loads(line)
                expected = 404 if row["case"]["id"].endswith("-site-missing") else 200
                if row["response"]["status"] != expected:
                    raise RuntimeError(f"Unexpected source response for {row['case']['id']}")
        sp.run([*cli, "verify"], check=True)
        observers = {}
        for name in ("source", "target", "db"):
            container = sp.check_output([*compose, "ps", "-q", name], env=env, text=True).strip()
            observers[name] = monitor(stack, container)
        rows = []
        command = [*cli, "benchmark", "--repeats", "1", "--require-parity"]
        for level in LEVELS:
            source["concurrency"] = level
            config.write_text(json.dumps(source))
            print(f"Warming up at concurrency {level}", flush=True)
            sp.run(command, check=True, stdout=sp.DEVNULL)
            for repeat in range(1, REPEATS + 1):
                order = ("source", "target") if repeat % 2 else ("target", "source")
                for service in order:
                    row = measure(command, service, observers[service], observers["db"])
                    row.update(repeat=repeat, concurrency=level)
                    rows.append(row)
                    print(f"{level=} {repeat=} {service}: {row['requests_per_second']:.1f} req/s", flush=True)
        result = dict(site_count=SIZE, corpus_sha256=hashlib.sha256(corpus.encode()).hexdigest(),
                      cycles=CYCLES, repeats=REPEATS, medians=summary(rows), runs=rows)
        OUTPUT.write_text(json.dumps(result, indent=2) + "\n")
        render(OUTPUT)
        print(OUTPUT)
        print(OUTPUT.with_suffix(".html"))


def main():
    if not CLI.is_file():
        raise SystemExit("Build the release RustShift CLI first")
    OUTPUT.parent.mkdir(exist_ok=True)
    env = os.environ.copy()
    for key in ("NB_SECRET", "NB_DB_PASSWORD", "NB_REDIS_PASSWORD", "NB_READER_PASSWORD"):
        env[key] = secrets.token_hex(32)
    compose = ["docker", "compose", "-p", "sites-bench-" + secrets.token_hex(5),
               "-f", HERE / "compose.yaml", "-f", HERE / "benchmark.yaml"]
    sp.run([*compose, "build", "target"], env=env, check=True)
    try:
        sp.run([*compose, "up", "-d", "source"], env=env, check=True)
        benchmark(compose, env)
    finally:
        sp.run([*compose, "down", "--volumes"], env=env, check=True)


if __name__ == "__main__":
    main()
