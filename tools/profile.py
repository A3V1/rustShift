"""Measure service CPU and sampled RSS during a local RustShift benchmark."""

import argparse
import json
import subprocess
from tempfile import TemporaryFile

import psutil


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", default="rustshift")
    parser.add_argument("--config", help="Config path passed to RustShift")
    parser.add_argument("--service", choices=["source", "target"], required=True)
    parser.add_argument("--pid", type=int, required=True, help="PID of the single-worker API")
    parser.add_argument("--repeats", type=int, default=3)
    args = parser.parse_args()

    api = psutil.Process(args.pid)
    before = api.cpu_times()
    api_peak = api.memory_info().rss
    cli_peak = 0

    with TemporaryFile(mode="w+b") as output:
        command = [args.cli]
        if args.config:
            command.extend(["--config", args.config])
        command.extend(["benchmark", "--service", args.service, "--repeats", str(args.repeats)])
        with subprocess.Popen(command, stdout=output) as client:
            client_metrics = psutil.Process(client.pid)
            while True:
                api_peak = max(api_peak, api.memory_info().rss)
                try:
                    cli_peak = max(cli_peak, client_metrics.memory_info().rss)
                except (psutil.NoSuchProcess, psutil.ZombieProcess):
                    pass
                try:
                    code = client.wait(timeout=0.05)
                except subprocess.TimeoutExpired:
                    continue
                if code:
                    raise subprocess.CalledProcessError(code, command)
                break

        after = api.cpu_times()
        output.seek(0)
        rows = json.load(output)

    cpu = after.user - before.user + after.system - before.system
    successes = sum(row["requests"] - row["transport_errors"] - row["non_success_statuses"]
                    for row in rows)
    print(json.dumps({
        "api_cpu_seconds": cpu,
        "api_cpu_us_per_2xx": cpu * 1e6 / successes if successes else None,
        "api_sampled_peak_rss_bytes": api_peak,
        "rustshift_sampled_peak_rss_bytes": cli_peak,
        "http_2xx": successes,
        "runs": rows,
    }, indent=2))


if __name__ == "__main__":
    main()
