"""Run the Windows demo with an isolated fresh cluster, then stop all services."""
import argparse
import json
import os
from pathlib import Path
import secrets
import socket
import subprocess as sp
import sys
import tempfile
import time
from contextlib import ExitStack
from urllib.error import HTTPError
from urllib.request import urlopen

HERE = Path(__file__).resolve().parent
BUILD = HERE.parents[1] / "target"
PG = BUILD / "nb-pg/bin"
REDIS = BUILD / "nb-redis/tools/redis-server.exe"
MANAGE = [sys.executable, BUILD / "netbox-4.4.10/netbox/manage.py"]
CLI = [BUILD / "debug/rustshift.exe", "--config", HERE / "rustshift.json"]
RUST = HERE / "target/debug/netbox-sites.exe"


def wait_for(process, port):
    for _ in range(300):
        if process.poll() is not None:
            raise RuntimeError(f"Service on {port} exited with {process.returncode}")
        try:
            with socket.create_connection(("127.0.0.1", port), timeout=1):
                return
        except OSError:
            time.sleep(.2)
    raise TimeoutError(port)


def stop(process):
    if process.poll() is None:
        process.terminate()
        process.wait(timeout=15)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--ui", action="store_true", help="Keep services up for the dashboard")
    parser.add_argument("--regression", action="store_true", help="Also test a broken page offset and recovery")
    parser.add_argument("--docker", action="store_true", help="Run NetBox, PostgreSQL and Redis in Docker")
    parser.add_argument("--extended", action="store_true", help="Exercise 10,000 sites and run mutation checks")
    args = parser.parse_args()
    env = dict(os.environ, NETBOX_CONFIGURATION="demo_config", PYTHONPATH=str(HERE))
    env["NB_SITE_COUNT"] = "10000" if args.extended else "6"
    for key in ("NB_SECRET", "NB_DB_PASSWORD", "NB_REDIS_PASSWORD", "NB_READER_PASSWORD"):
        env[key] = secrets.token_hex(32)
    with ExitStack() as stack:
        work = Path(stack.enter_context(tempfile.TemporaryDirectory(dir=BUILD)))
        ports = [15432, 18080, 13000]
        if not args.docker:
            ports.append(16379)
        for port in ports:
            with socket.socket() as sock:
                sock.bind(("127.0.0.1", port))
        def start(command, port, **kwargs):
            proc = sp.Popen(command, cwd=work, **kwargs)
            stack.callback(stop, proc)
            wait_for(proc, port)
            return proc

        if args.docker:
            compose = ["docker", "compose", "-p", "rustshift-sites-" + secrets.token_hex(5),
                       "-f", HERE / "compose.yaml"]
            stack.callback(sp.run, [*compose, "down", "--volumes"], env=env, check=True)
            print("Starting NetBox and applying migrations. This can take several minutes.", flush=True)
            try:
                sp.run([*compose, "up", "-d", "--wait", "--wait-timeout", "600"], env=env, check=True)
            except sp.CalledProcessError:
                sp.run([*compose, "logs", "--tail", "30", "source"], env=env)
                raise
        else:
            pw = work / "password"
            pw.write_text(env["NB_DB_PASSWORD"])
            data = work / "db"
            sp.run([PG / "initdb.exe", "-D", data, "-U", "postgres", "--encoding=UTF8",
                    "--locale=C", "--auth=scram-sha-256", f"--pwfile={pw}"], check=True)
            pw.unlink()
            ctl = [PG / "pg_ctl.exe", "-D", data, "-w"]
            sp.run([*ctl, "-l", work / "postgres.log", "-o", "-h 127.0.0.1 -p 15432", "start"], check=True)
            stack.callback(sp.run, [*ctl, "-m", "fast", "stop"], check=True)

            config = work / "redis.conf"
            config.write_text("bind 127.0.0.1\nport 16379\nrequirepass " + env["NB_REDIS_PASSWORD"] + "\n")
            start([REDIS, config], 16379)
            print("Applying NetBox migrations to a fresh database. This can take several minutes.", flush=True)
            sp.run([*MANAGE, "migrate", "--noinput", "--verbosity", "0"], env=env, check=True)
            print("Seeding sites and creating a read-only database role.", flush=True)
            sp.run([*MANAGE, "shell", "-c", (HERE / "seed.py").read_text()], env=env, check=True)
            start([*MANAGE, "runserver", "127.0.0.1:18080", "--noreload"], 18080, env=env)
        reader = "postgres://sites_reader:" + env["NB_READER_PASSWORD"] + "@127.0.0.1:15432/postgres"
        def target(broken="0"):
            return start([RUST], 13000, env=dict(os.environ, DATABASE_URL=reader,
                                                NETBOX_DEMO_BUG="1" if broken is True else broken))

        if args.extended:
            from extended import exercise
            return exercise(target, stop, CLI[0])
        rust_process = target()
        cases = [json.loads(line) for line in (HERE / "corpus.jsonl").read_text().splitlines()]
        for case in cases:
            try:
                with urlopen("http://127.0.0.1:18080" + case["path"], timeout=30) as response:
                    body = json.load(response)
            except HTTPError as error:
                if error.code == 404 and case["id"] == "site-missing":
                    continue
                raise
            if case["id"] == "site-missing":
                raise RuntimeError("Expected an absent site")
            if "results" in body:
                expected = {"sites-active": 4, "sites-search": 2, "sites-empty": 0,
                            "sites-planned": 1, "sites-facility": 1}.get(case["id"], 6)
                if body["count"] != expected:
                    raise RuntimeError((case["id"], body))
            elif body["id"] != int(case["path"].split("?")[0].strip("/").split("/")[-1]):
                raise RuntimeError((case["id"], body))
            if case["id"] == "site-west" and (len(body) != 29 or body["prefix_count"] != 1):
                raise RuntimeError("Incomplete site detail or unexpected seed")
        sp.run([*CLI, "baseline"], check=True)
        result = sp.run([*CLI, "verify"])
        if args.regression and result.returncode == 0:
            stop(rust_process)
            broken = target(broken=True)
            trial = sp.run([*CLI, "verify"], stdout=sp.PIPE, text=True)
            print(trial.stdout, flush=True)
            report = json.loads(trial.stdout)
            if trial.returncode != 1 or report["passed"] != len(cases) - 1:
                raise RuntimeError("Expected exactly one failed case")
            failure = json.loads(sp.check_output([*CLI, "inspect", "--case", "sites-next"]))
            print("Deliberate regression:", failure["differences"], flush=True)
            stop(broken)
            target()
            result = sp.run([*CLI, "verify"])
        if args.ui:
            sp.run([*CLI, "ui"], check=True)
        return result.returncode


if __name__ == "__main__":
    sys.exit(main())
