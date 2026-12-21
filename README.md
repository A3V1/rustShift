# RustShift

[![CI](https://github.com/A3V1/rustShift/actions/workflows/ci.yml/badge.svg)](https://github.com/A3V1/rustShift/actions/workflows/ci.yml)

RustShift checks whether two versions of an API give the same answers. It saves responses from the original API (the **source**), sends the same requests to the new API (the **target**), and shows the differences in your browser.

[Watch the demo](assets/demo.gif) · [Run it locally](#quick-demo) · [Install the CLI](#install) · [Check your own API](#check-your-own-api) · [NetBox results](#netbox-case-study) · [Documentation](#documentation)

## Quick demo

Both sample APIs report success (`HTTP 200`), but one returns the first page of results twice. You'll see how to catch that bug in your browser. One command starts both APIs and the dashboard. No Python, Docker, or configuration files are needed.

Already have Rust and this project? [Skip to step 3](#3-start-the-demo).

### 1. Get the tools

- Install [Git](https://git-scm.com/install/) to download the project.
- Install [Rust](https://rust-lang.org/tools/install/) using the default stable option. It includes Cargo, the tool that builds and runs RustShift. On Windows, install the Visual Studio C++ build tools if prompted.

Open a new **PowerShell** window on Windows or **Terminal** on macOS or Linux. Run each line below and check that both print a version number.

```sh
git --version
cargo --version
```

### 2. Download RustShift

Run these commands in the same window. The first downloads the project. The second moves you into its folder.

```sh
git clone https://github.com/A3V1/rustShift.git
cd rustShift
```

### 3. Start the demo

Run this from the project folder, the one containing `Cargo.toml`. In VS Code, open that folder and select **Terminal → New Terminal**.

```sh
cargo run --locked -- demo
```

The first run needs internet access and can take several minutes while Cargo downloads and compiles the dependencies. Wait for these lines in the terminal.

```text
Temporary demo with one deliberate pagination regression. Stop with Ctrl+C.
RustShift UI: http://127.0.0.1:8484
```

**Leave the terminal running** and open [http://127.0.0.1:8484](http://127.0.0.1:8484) in your browser. Under **Latest verification**, look for **3 requests tested, 2 passed, 1 failed**. The failure is intentional. RustShift has already saved the source responses (the **baseline**) and checked the target against them.

### 4. Find the bug

1. Under **Migration readiness**, check **Failures only**. The remaining row, `GET /sites`, matched only one of two requests.
2. Under **Regressions**, click the `GET /sites` group. The failed request is `GET /sites?limit=2&offset=2`. It asks for two sites after skipping the first two.
3. Compare **Expected** and **Observed**. The target ignored `offset=2` and sent the first two sites again.

| Result on page 2 | Expected from source | Observed on target |
| --- | --- | --- |
| First site | London East | Amsterdam |
| Second site | London West | Delhi |

Click **Reproduce request** to try just the failing request again. Click **Verify target** at the top to repeat all three checks. **Run history** now shows both runs.

![RustShift demo showing a blocked endpoint, the two incorrect names, and verification history](assets/demo.gif)

**Try it yourself.** Click **Compare one request** at the top. Keep both URLs and the `GET` method. Enter `/sites?limit=2` in **Path and query** and click **Compare**. The responses match. Change the path to `/sites?limit=2&offset=2` and compare again to see the two different responses side by side.

**Stop the demo** by pressing **Ctrl+C** in the terminal. Run `cargo run --locked -- demo` again from the project folder for a fresh session. The demo uses temporary data and leaves your project files alone.

### Troubleshooting the demo

| What you see | What to do |
| --- | --- |
| `git` or `cargo` is missing | Reopen your terminal after [installing the tools](#1-get-the-tools) and retry the version checks. |
| Cargo cannot find `Cargo.toml` | Run `cd rustShift` from the folder where you downloaded the project. Run `dir` on Windows or `ls` on macOS or Linux to check for `Cargo.toml`. |
| A linker error mentions `link.exe` or `cc` | Follow the [Rust build tool instructions](https://doc.rust-lang.org/book/ch01-01-installation.html) for your system. Windows uses the Visual Studio C++ build tools, macOS uses `xcode-select --install`, and Ubuntu uses `sudo apt install build-essential`. |
| Port 8484 is already in use | Run `cargo run --locked -- demo --port 8485` and open [http://127.0.0.1:8485](http://127.0.0.1:8485). |
| The page won't open or says “Forbidden” | Keep the demo running and copy the exact `http://127.0.0.1:...` address printed after `RustShift UI` into your browser. |
| `rustshift demo` reports `unrecognized subcommand` | You may have an older version installed. Run `cargo run --locked -- demo` in the project folder to use the code you downloaded. |

## Install

This step is optional for the quick demo. To use the `rustshift` command from any folder, run these commands once from the [downloaded project folder](#2-download-rustshift).

```sh
cargo install --path . --locked --bin rustshift
rustshift --version
```

You can now start the same demo with `rustshift demo`, [try the FastAPI and Axum example](#run-the-browser-demo), or check your own services below.

## Check your own API

Start both services with the same test data. After [installing RustShift](#install), run these commands from the project folder to create a separate folder for your checks.

```sh
cd ..
mkdir inventory-check
cd inventory-check
rustshift init
rustshift ui
```

Open [the dashboard](http://127.0.0.1:8484) and select **Compare one request**. Enter the two API addresses and a path such as `/items/42`, then click **Compare**. Press **Ctrl+C** to stop the dashboard before editing the config.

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

This optional second demo compares a Python API (FastAPI) with a Rust API (Axum). You'll start each service yourself and see **100 matching requests**. For the one-command example with a deliberate failure, use the [quick demo](#quick-demo).

Stop the quick demo with **Ctrl+C** to free port 8484. Complete the [installation](#install) and open the project folder containing `Cargo.toml`.

### 1. Build and prepare the demo

Install [Python 3.13](https://www.python.org/downloads/). In the first terminal, build the Rust example and create a folder for the demo's files.

```sh
cargo build --locked --example rust-api
mkdir target/demo
rustshift --config target/demo/rustshift.yaml init
```

Run the block for your system in that same terminal. It creates a [virtual environment](docs/project-guide.md#set-up-rust-and-python) for the Python packages and generates 100 requests. The commands use the environment's Python directly, so you can skip activation.

**Windows PowerShell**

```powershell
py -3.13 -m venv .venv
.\.venv\Scripts\python.exe -m pip install -r examples/python-api/requirements.txt -r tools/corpus_generator/requirements.txt
rustshift --config target/demo/rustshift.yaml generate --count 100 --seed 0 --python .\.venv\Scripts\python.exe
```

If Windows can't find `py -3.13` and `python --version` shows 3.13, use `python -m venv .venv` for the first line.

**macOS and Linux**

```sh
python3.13 -m venv .venv
./.venv/bin/python -m pip install -r examples/python-api/requirements.txt -r tools/corpus_generator/requirements.txt
rustshift --config target/demo/rustshift.yaml generate --count 100 --seed 0 --python ./.venv/bin/python
```

On later runs, skip straight to step 2 to reuse the same requests. Running `generate` again replaces the demo request file.

### 2. Start each process in its own terminal

Keep all three terminals open. Start each command in the project folder containing `Cargo.toml`. Choose the first command for your operating system.

| Terminal | Command |
| --- | --- |
| 1. FastAPI source (Windows PowerShell) | `.\.venv\Scripts\python.exe examples/python-api/app.py` |
| 1. FastAPI source (macOS or Linux) | `./.venv/bin/python examples/python-api/app.py` |
| 2. Axum target | `cargo run --locked --example rust-api` |
| 3. RustShift dashboard | `rustshift --config target/demo/rustshift.yaml ui` |

<details>
<summary>Port 8000 or 3000 already in use?</summary>

If the Python API can't start on port 8000, change `source` in `target/demo/rustshift.yaml` to `http://127.0.0.1:8001`. In terminal 1, run `$env:PORT = '8001'` in PowerShell or `export PORT=8001` on macOS or Linux. Retry the Python command.

For a conflict on port 3000, use the same steps with `target`, port `3001`, and terminal 2. Restart the dashboard after editing the file.

</details>

Open [the dashboard](http://127.0.0.1:8484). Click **Capture baseline** to record the Python responses. Once it finishes, click **Verify target** to check the Rust responses. Expect **100 passed, 0 failed**. Next, [introduce a deliberate bug](docs/project-guide.md#practice-with-a-deliberate-digest-bug) and reproduce it. Press **Ctrl+C** in each terminal when you're done.

<details>
<summary>Prefer an automated demo in one terminal?</summary>

After installing the Python packages, run `cargo build --locked --bin rustshift --example rust-api`. The smoke test starts both services, detects a regression, verifies the fix and writes a benchmark report.

**Windows PowerShell**

```powershell
.\.venv\Scripts\python.exe tests/smoke.py target/debug/rustshift.exe target/debug/examples/rust-api.exe --benchmark-output target/demo-benchmark.json
```

**Linux and macOS**

```sh
./.venv/bin/python tests/smoke.py target/debug/rustshift target/debug/examples/rust-api --benchmark-output target/demo-benchmark.json
```

</details>

## NetBox case study

We ported the site list and detail endpoints from NetBox 4.4.10 to Rust. The first full-response check passed **7 of 18 cases**. RustShift exposed differences in coordinate types, blank time zones, nested counts and tag fields. After correcting the port, **18 of 18 passed** against the same baseline.

<details>
<summary>See the pagination failure in the NetBox dashboard results</summary>

When the Rust port ignored the pagination offset, both APIs returned HTTP 200. RustShift showed which records a client would get twice.

```diff
  GET /api/dcim/sites/?fields=id,name,slug,status&limit=2&offset=2&ordering=name
  HTTP 200 OK

- /results/0/name   "London East"
+ /results/0/name   "Amsterdam"
- /results/1/name   "London West"
+ /results/1/name   "Delhi"
```

![RustShift dashboard showing 17 of 18 cases passing and the expected and observed fields for the failed pagination request](assets/rustshift-workspace.png)

</details>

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
