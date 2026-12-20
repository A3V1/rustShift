# RustShift

[![CI](https://github.com/A3V1/rustShift/actions/workflows/ci.yml/badge.svg)](https://github.com/A3V1/rustShift/actions/workflows/ci.yml)

**Catch API regressions before you switch traffic.**

RustShift records responses from your current HTTP API, replays the same requests against its replacement, and shows what changed. Debug a Python-to-Rust migration in the dashboard or check any two HTTP services in CI.

[Install](#install) · [Check your own API](#check-your-own-api) · [Try the demo](#quick-demo) · [NetBox results](#netbox-case-study) · [Documentation](#documentation)

## Both APIs returned 200. One served the wrong page.

In the NetBox demo, the Rust port ignored the pagination offset. RustShift showed exactly which records a client would get twice.

```diff
  GET /api/dcim/sites/?fields=id,name,slug,status&limit=2&offset=2&ordering=name
  HTTP 200 OK

- /results/0/name   "London East"
+ /results/0/name   "Amsterdam"
- /results/1/name   "London West"
+ /results/1/name   "Delhi"
```

<details>
<summary>See the saved failure in the RustShift dashboard</summary>

![RustShift dashboard showing 17 of 18 cases passing and the expected and observed fields for the failed pagination request](assets/rustshift-workspace.png)

</details>

## Install

You need Git and stable Rust. The CLI and local dashboard share one executable. No Python or Docker is required to check your own APIs.

```sh
git clone https://github.com/A3V1/rustShift.git
cd rustShift
cargo install --path . --locked --bin rustshift
rustshift --version
```

## Quick demo

Run `rustshift demo` from any directory. Open the printed loopback URL, choose **Failures only**, then select the regression under **Regressions**. The second page returns the first two sites. Try **Reproduce request**, then **Verify target** and open a previous run from **Run history**. This demo runs two temporary APIs and keeps your project files separate.

![RustShift demo showing a blocked endpoint, the two incorrect names, and verification history](assets/demo.gif)

[Try the FastAPI and Axum example](#run-the-browser-demo) · [Explore the migration tools](docs/migration-tools.md)

## Check your own API

Start with two services using the same test data. From the cloned repository, create a separate workspace.

```sh
cd ..
mkdir inventory-check
cd inventory-check
rustshift init
rustshift ui
```

Open [the dashboard](http://127.0.0.1:8484) and select **Compare one request**. Enter both API origins and a path, then click **Compare**. Press Ctrl+C to stop the dashboard before editing the config.

### Turn the comparison into a repeatable test

In `rustshift.yaml`, set the existing service as `source` and the replacement as `target`.

```yaml
source: http://127.0.0.1:8000
target: http://127.0.0.1:3000
```

Create `corpus.jsonl` beside the config. Use your own routes, one request per line with a unique ID.

```jsonl
{"id":"item-42","method":"GET","path":"/items/42"}
{"id":"missing-item","method":"GET","path":"/items/999999"}
{"id":"page-two","method":"GET","path":"/items?limit=2&offset=2"}
```

From `inventory-check`, capture the source responses and verify the target.

```sh
rustshift baseline
rustshift verify
rustshift report --format terminal
```

```mermaid
flowchart LR
    A[Request file] --> B[Source API]
    A --> C[Target API]
    B --> D[Saved baseline]
    D --> E{Compare}
    C --> E
    E --> F[Pass or saved differences]
```

RustShift compares HTTP status, content type and body. JSON key order and whitespace can differ. A matching `404` passes.

**Keep the baseline fixed while debugging.** If `page-two` fails, inspect the saved differences offline. After fixing the target, replay that request and rerun the full suite.

```sh
rustshift inspect --case page-two
rustshift reproduce --case page-two
rustshift verify
```

Recapture the baseline when you change the requests or accept new source behavior.

> [!IMPORTANT]
> RustShift sends real requests and forwards the same request headers to both services. Start with read-only cases and test credentials. Request files, baselines, SQLite history and replay recordings can contain sensitive data. Keep them out of version control.

## Use in CI

Give the job a reviewed `baseline.jsonl`, the matching `corpus.jsonl` and the config. The source can stay offline. From the workspace directory, run `rustshift verify`. Exit code `0` means verification passed, `1` means at least one mismatch, and `2` means the command could not complete. Target timeouts count as mismatches.

```sh
rustshift history
rustshift report --format terminal
rustshift report --format html > readiness.html
rustshift report --format junit > rustshift.xml
```

The report shows parity per endpoint, source and target p95 latency, and changes since the previous comparable run. Use the run ID from `verify` with `report --run-id` when jobs share a database. See [CI and packaging](docs/migration-tools.md#ci-and-packaging) for the GitHub Action and Docker commands.

For performance checks, start both services and run a repeatable workload.

```sh
rustshift benchmark --repeats 3 --require-parity
```

RustShift reports requests per second, mean latency, P50, P95 and P99. It alternates service order between repeats and fails the command if a measured response differs from the baseline.

## Run the browser demo

Try the bundled FastAPI and Axum services from the repository root after [installation](#install).

### 1. Build and prepare the demo

Use Python 3.13 in a [virtual environment](docs/project-guide.md#set-up-rust-and-python). Keep it active for installation, request generation and the Python server.

```sh
python -m pip install -r examples/python-api/requirements.txt -r tools/corpus_generator/requirements.txt
cargo build --locked --example rust-api
mkdir target/demo
rustshift --config target/demo/rustshift.yaml init
rustshift --config target/demo/rustshift.yaml generate --count 100 --seed 0
```

Skip `mkdir` and `init` on later runs. Generating requests replaces the demo request file.

### 2. Start each process in its own terminal

| Process | Command from the repository root |
| --- | --- |
| FastAPI source | `python examples/python-api/app.py` |
| Axum target | `cargo run --locked --example rust-api` |
| RustShift dashboard | `rustshift --config target/demo/rustshift.yaml ui` |

Open [the dashboard](http://127.0.0.1:8484). Click **Capture baseline**, then **Verify target**. Expect **100 passed, 0 failed**. Next, [introduce a deliberate bug](docs/project-guide.md#practice-with-a-deliberate-digest-bug) and reproduce it.

<details>
<summary>Prefer an automated demo in one terminal?</summary>

After installing the Python packages, run `cargo build --locked --bin rustshift --example rust-api`. The smoke test starts both services, detects a regression, verifies the fix and writes a benchmark report.

**Windows PowerShell**

```powershell
python tests/smoke.py target/debug/rustshift.exe target/debug/examples/rust-api.exe --benchmark-output target/demo-benchmark.json
```

**Linux and macOS**

```sh
python tests/smoke.py target/debug/rustshift target/debug/examples/rust-api --benchmark-output target/demo-benchmark.json
```

</details>

## NetBox case study

We ported the site list and detail endpoints from NetBox 4.4.10 to Rust. The first full-response check passed **7 of 18 cases**. RustShift exposed differences in coordinate types, blank time zones, nested counts and tag fields. After correcting the port, **18 of 18 passed** against the same baseline.

| Experiment | Result |
| --- | --- |
| Deliberately ignore the page offset | 17/18 passed. Only `sites-next` failed. |
| Restore pagination | 18/18 passed |
| Compare performance at concurrency 1 and 8 | 6,480 timed responses matched, including 360 expected 404s |

The [extended experiment](docs/netbox-case-study.md#extended-experiment) matched **27/27** cases on **10,000 sites** and detected **4/4** deliberately introduced regressions, including an invalid token being accepted.

The [10,000-site benchmark](docs/netbox-benchmark.md#larger-inventory) matched all **2,880** timed responses. At eight requests in flight, median throughput was 7.15 requests/s for NetBox and 120.89 for the two-route Rust port.

The original benchmark compares the full NetBox application with a specialized two-route port on six synthetic sites. Its results describe that workload. They don't isolate the effect of changing languages.

[Run the migration demo](docs/netbox-case-study.md) · [Review the benchmark](docs/netbox-benchmark.md) · [Inspect the raw results](examples/netbox/results/2026-12-13.json)

## Documentation

| Task | Guide |
| --- | --- |
| Review readiness, import Postman or HAR files, exercise scenarios and shadow requests | [Migration tools](docs/migration-tools.md) |
| Profile RustShift with 10,000 and 100,000 requests | [Scale tests](docs/migration-tools.md#scale-tests) · [Measured overhead](docs/migration-tools.md#local-scale-results) |
| Send headers and bodies or generate cases from OpenAPI | [Request files](docs/project-guide.md#prepare-a-request-corpus) |
| Ignore volatile fields or set numeric tolerances | [Comparison rules](docs/project-guide.md#set-comparison-rules) |
| Record and replay upstream dependencies | [HTTP replay](docs/project-guide.md#record-and-replay-upstream-http) |
| Connect an AI assistant | [MCP setup](docs/project-guide.md#connect-an-mcp-client) |
| Explore the Calculator migration and finite SSE tests | [Case studies](docs/case-study.md) |
| Fix startup, port or configuration problems | [Troubleshooting](docs/project-guide.md#troubleshooting) |
| Understand the code and project history | [Implementation map](docs/project-guide.md#implementation-map) · [Project journal](docs/project-journal.md) |

## License

[MIT](LICENSE)
