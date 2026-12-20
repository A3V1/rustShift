"""Generate a portable HTML comparison from a RustShift NetBox benchmark."""
import argparse
import json
from pathlib import Path

OUTPUT = Path(__file__).resolve().parent / "target" / "benchmark.json"
NAMES = {"source": "NetBox", "target": "Rust sites"}
HEADERS = ("Service", "Req/s", "Mean ms", "P50 ms", "P95 ms", "P99 ms",
           "API CPU %", "API ms/req", "DB ms/req", "Peak MiB")


def table(rows):
    header = "".join(f"<th>{name}</th>" for name in HEADERS)
    body = []
    for row in rows:
        latency = [row[f"{k}_ms"] if "latency_us" not in row else row["latency_us"][k] / 1000
                   for k in ("mean", "p50", "p95", "p99")]
        values = [row["requests_per_second"], *latency, row["api_cpu_percent"],
                  row["api_cpu_us_per_request"] / 1000, row["db_cpu_us_per_request"] / 1000,
                  row["api_peak_anon_mib"]]
        cells = "".join(f"<td>{value:,.2f}</td>" for value in values)
        label = NAMES[row["service"]]
        if "repeat" in row:
            label += f' #{int(row["repeat"])}'
        body.append(f"<tr><th>{label}</th>{cells}</tr>")
    return (f'<div class="scroll"><table><thead><tr>{header}</tr></thead>'
            f'<tbody>{"".join(body)}</tbody></table></div>')


def comparison(data, level):
    rows = [r for r in data["medians"] if r["concurrency"] == level]
    runs = [r for r in data["runs"] if r["concurrency"] == level]
    max_rate = max(r["requests_per_second"] for r in rows)
    bars = []
    for row in rows:
        rate = row["requests_per_second"]
        bars.append(f'<div class="bar {row["service"]}"><b>{NAMES[row["service"]]}</b>'
                    f'<div><i style="width:{100 * rate / max_rate:.3f}%"></i></div>'
                    f'<strong>{rate:,.1f}/s</strong></div>')
    return f"""
    <section>
      <h2>Concurrency {int(level)}</h2>
      <p>Median requests per second &middot; scale 0 to {max_rate:,.1f}</p>
      {''.join(bars)}
      {table(rows)}
      <details><summary>Show all {len(runs)} timed batches</summary>{table(runs)}</details>
    </section>"""


def render(path=OUTPUT):
    data = json.loads(path.read_text())
    total = sum(row["requests"] for row in data["runs"])
    if any(row["unexpected_responses"] or row["transport_errors"] for row in data["runs"]):
        raise ValueError("Resolve parity failures before comparing performance")
    sections = "".join(comparison(data, n) for n in sorted({r["concurrency"] for r in data["runs"]}))
    html = """<!doctype html>
<html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width">
<title>RustShift | NetBox sites benchmark</title>
<style>
body{font:16px/1.5 system-ui,sans-serif;color:#192744;background:#f2f5fa;margin:4vw auto;padding:0 3vw;max-width:1130px}
h1,h2,p{margin:.4em 0}h1{font-size:clamp(28px,4vw,48px);letter-spacing:-.04em}
section{background:white;border:1px solid #dae2ec;border-radius:16px;padding:2%;margin:22px 0}
p,footer{color:#455776}small,summary{color:#006856;font-weight:700}summary{cursor:pointer;padding:10px 0}
.bar{display:grid;grid-template-columns:86px 1fr 92px;align-items:center;margin:16px 0}
.bar div{background:#eff3f7;border-radius:6px}.bar i{display:block;background:#4262bf;height:18px;border-radius:6px}
.target i{background:#078575}strong{text-align:right}.scroll{overflow:auto}
table{border-collapse:collapse;width:100%;font-variant-numeric:tabular-nums;font-size:14px}
th,td{padding:10px 6px;border-bottom:1px solid #dfe6ef;text-align:right;white-space:nowrap}
th:first-child{text-align:left}thead{color:#405372;background:#f6f8fc}footer{font-size:14px}
</style><main><small>RUSTSHIFT &nbsp; / &nbsp; NETBOX 4.4.10</small><h1>Sites API benchmark</h1>"""
    html += f"""<p>All {total:,} timed responses matched, including expected 404s.
    Tables show medians across {int(data["repeats"])} batches per API at each concurrency.</p>
    {sections}</main><footer><p>Each API had one CPU and 1 GiB. The same 18 read-only cases
    ran against {int(data.get("site_count", 6)):,} sites. NetBox runs the full application. The Rust port implements the sites
    list and detail routes and builds responses in PostgreSQL. These results describe this workload only.</p>
    <p>CPU times are milliseconds per request. API CPU % is relative to one core.
    DB measures PostgreSQL separately. Peak MiB measures sampled anonymous API memory.
    Latencies cover the full HTTP response.</p></footer></html>"""
    path.with_suffix(".html").write_text(html, encoding="utf-8")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("results", type=Path, nargs="?", default=OUTPUT)
    args = parser.parse_args()
    render(args.results)
    print(args.results.with_suffix(".html"))
