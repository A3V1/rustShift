"""Run after a disposable 10,000-site NetBox migration."""
import json
from pathlib import Path
import subprocess as sp

HERE = Path(__file__).resolve().parent


def exercise(target, stop, cli):
    root = HERE / "target" / "extended"
    root.mkdir(exist_ok=True, parents=True)
    config = root / "rustshift.json"
    config.write_text(json.dumps(dict(source="http://127.0.0.1:18080", target="http://127.0.0.1:13000",
                                      concurrency=8, timeout_ms=60000)))
    cases = [json.loads(line) for line in (HERE / "corpus.jsonl").read_text().splitlines()]
    for offset in (20, 500, 5000, 9999, 10001):
        cases.append(dict(id=f"page-{offset}", method="GET",
                          path=f"/api/dcim/sites/?ordering=name&limit=5&offset={offset}&fields=id,name"))
    cases.extend([
        dict(id="regions", method="GET", path="/api/dcim/regions/?fields=id,name,slug"),
        dict(id="bad-status", method="GET", path="/api/dcim/sites/?status=invalid"),
        dict(id="invalid-token", method="GET", path="/api/dcim/sites/1/",
             headers={"authorization": "Token invalid-demo-token"}),
        dict(id="anonymous-write", method="POST", path="/api/dcim/sites/",
             headers={"content-type": "application/json"}, body="{}"),
    ])
    (root / "corpus.jsonl").write_text("".join(json.dumps(case) + "\n" for case in cases))
    command = [cli, "--config", config]
    sp.run([*command, "baseline"], check=True)
    expected_status = {"site-missing": 404, "bad-status": 400, "invalid-token": 403, "anonymous-write": 403}
    for line in (root / "baseline.jsonl").read_text().splitlines():
        row = json.loads(line)
        case = row["case"]["id"]
        response = row["response"]
        if response["status"] != expected_status.get(case, 200):
            raise RuntimeError(f"Unexpected reference status for {case}")
        if case == "sites-list" and json.loads(bytes(response["body"]))["count"] != 10000:
            raise RuntimeError("Missing synthetic data")
    result = {"sites": 10000, "cases": len(cases), "concurrency": 8, "mutations": []}
    for mutation, expected in [("0", None), ("1", "sites-next"), ("filter", "sites-planned"),
                               ("field", "site-west"), ("permission", "invalid-token"), ("0", None)]:
        process = target(mutation)
        try:
            run = sp.run([*command, "verify"], capture_output=True, text=True)
            if run.returncode not in (0, 1):
                raise RuntimeError(run.stderr)
            metrics = json.loads(run.stdout)
            print(mutation, metrics["passed"], "/", len(cases), flush=True)
            if expected is None:
                if run.returncode:
                    for fp in list(metrics["groups"])[:8]:
                        failed = json.loads(sp.check_output([*command, "inspect", fp]))
                        print(failed["baseline"]["case"]["id"], str(failed["differences"][:2])[:500])
                    return 1
            else:
                sp.run([*command, "inspect", "--case", expected], stdout=sp.DEVNULL, check=True)
                result["mutations"].append({"kind": "pagination" if mutation == "1" else mutation,
                                             "detected_by": expected, "failed": len(cases)-metrics["passed"]})
        finally:
            stop(process)
    (root / "mutations.json").write_text(json.dumps(result, indent=2) + "\n")
    return 0
