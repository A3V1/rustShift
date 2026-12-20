"""Exercise 10k/100k requests against a disposable local Axum fixture."""
import argparse
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import time

import psutil

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests"))
from smoke import service, free_port


def measured(command):
    cpu = peak = 0
    start = time.perf_counter()
    with tempfile.TemporaryFile() as output, subprocess.Popen(command, stdout=output) as cli:
        proc = psutil.Process(cli.pid)
        while cli.poll() is None:
            try:
                peak = max(peak, proc.memory_info().rss)
                sample = proc.cpu_times()
                cpu = sample.user + sample.system
            except psutil.NoSuchProcess:
                break
            time.sleep(.02)
        if cli.wait():
            raise RuntimeError(command)
        elapsed = time.perf_counter() - start
        output.seek(0)
        payload = output.read()
    return dict(seconds=elapsed, sampled_cpu_s=cpu, sampled_peak_rss_bytes=peak), payload


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cli", type=Path)
    parser.add_argument("api", type=Path)
    parser.add_argument("--transport", type=Path, help="Matching transport-only example for overhead measurements")
    parser.add_argument("--counts", type=int, nargs="+", default=[10000, 100000])
    parser.add_argument("--concurrency", type=int, default=16)
    parser.add_argument("--output", type=Path, default=ROOT / "target/scale.json")
    args = parser.parse_args()
    if min(args.counts) < 1 or args.concurrency < 1:
        parser.error("Counts and concurrency must be positive")
    port = free_port()
    results = []
    with tempfile.TemporaryDirectory(dir=ROOT / "target") as temp, service(
            [args.api.resolve()], port, {"PORT": str(port)}):
        work = Path(temp)
        config = work / "rustshift.json"
        origin = f"http://127.0.0.1:{port}"
        config.write_text(json.dumps(dict(source=origin, target=origin, concurrency=args.concurrency)))
        cli = [args.cli.resolve(), "--config", config]
        if args.transport:
            # Start both executables before sampling to reduce startup noise in short runs.
            (work / "corpus.jsonl").write_text(json.dumps(dict(id="warm", method="GET", path="/digest?text=test")))
            measured(cli + ["baseline"])
            measured(cli + ["verify"])
            measured([args.transport.resolve(), config])
        for count in args.counts:
            with (work / "corpus.jsonl").open("w") as out:
                for i in range(count):
                    print(json.dumps(dict(id=str(i), method="GET", path="/digest?text=test")), file=out)
            baseline, _ = measured(cli + ["baseline"])
            verify, report = measured(cli + ["verify"])
            assert json.loads(report)["passed"] == count
            bench, data = measured(cli + ["benchmark", "--service", "target", "--repeats", "1", "--require-parity"])
            row, = json.loads(data)
            result = dict(cases=count, concurrency=args.concurrency, baseline=baseline, verify=verify,
                          benchmark=bench, verifier_rps=count / verify["seconds"],
                          streaming_rps=row["requests_per_second"], latency_us=row["latency_us"])
            if args.transport:
                direct, _ = measured([args.transport.resolve(), config])
                result["transport"] = direct
                result["transport_rps"] = count / direct["seconds"]
                result["verification_extra_s"] = verify["seconds"] - direct["seconds"]
            print(json.dumps(result), flush=True)
            results.append(result)
            args.output.write_text(json.dumps(results, indent=2) + "\n")


if __name__ == "__main__":
    main()
