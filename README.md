# RustShift

[![CI](https://github.com/A3V1/rustShift/actions/workflows/ci.yml/badge.svg)](https://github.com/A3V1/rustShift/actions/workflows/ci.yml)

RustShift shows what would change for your API's clients after a release. Give it a request your app already makes. It compares the status, selected headers and response body, down to individual JSON fields. Your API can be written in any language.

[Install](#install) · [Check your own API](#check-your-own-api) · [Try the quick demo](#quick-demo) · [Watch the demo](assets/demo.gif) · [NetBox results](#netbox-case-study) · [Documentation](#documentation)

**[Open RustShift in your browser](https://a3v1.github.io/rustShift/)** or [download the standalone HTML file](https://a3v1.github.io/rustShift/offline.html) with **Download offline**. No installation or sign-in is required. Once **Offline ready** appears, you can reopen the demo and compare pasted JSON without a connection.

### Start in the browser

On your first visit, choose **Create Workspace** for your own APIs or **Try Demo** for an offline example. The demo runs three requests and deliberately fails one. **Exit demo** takes you back to the start screen. RustShift only reopens a workspace automatically if you previously saved or opened a snapshot.

![RustShift start screen with Create Workspace, Try Demo and quick comparisons](assets/browser-start.png)

For a quick check, **Compare JSON** and **Compare one request** work without creating a workspace. Try the two example JSON responses to see why a number and a string differ at `/stock`. The browser runs the same Rust comparator as the CLI through WebAssembly.

<details>
<summary>Preview the browser dashboard and the sample pagination failure</summary>

![The browser demo shows two passing requests and one failed request with the changed JSON paths and names](assets/browser-dashboard.png)

</details>

1. Choose **Create Workspace** or **Use your APIs** inside the demo. Enter the source and target HTTPS origins, such as `https://stable.example.com` and `https://candidate.example.com`. Both services must allow browser requests from `https://a3v1.github.io` through CORS. For local or private APIs and MCP, use the [local dashboard](#1-open-your-workspace).
2. Choose **Request builder**. Enter `/api/items/42`, click **+ Add request**, then add `/api/items/43` and click **Save request list**. You can also import JSONL, OpenAPI, Postman or HAR. The browser supports up to 50 requests per list and responses up to 512 KiB each.
3. Click **Capture baseline**, then **Verify target**. Use **Failures only** to narrow the table. Under **Regressions**, inspect the expected and observed values for each changed path.
4. To keep this setup, click the workspace name beside the folder icon, name your snapshot and select **Save snapshot**. It includes the API pair, requests, comparison rules, baseline and up to ten runs. Save again after changes. On reopening, RustShift restores the last snapshot you saved or opened without contacting your APIs.

On small screens, open **Menu** to find the workspace tools. To switch projects, select the workspace name and open a saved snapshot or choose **Back to start**. Unsaved changes are lost when you leave a workspace.

**Snapshots are optional and unencrypted.** They can include headers, query parameters and response bodies. Other pages on the same origin can access browser storage. Use test data, keep credentials out of saved snapshots and delete old snapshots from **Workspaces**. The downloaded file and hosted app have separate browser storage. Live requests require connectivity.

Use **Comparison rules** to ignore a changing field such as `/updated_at` or enter `{"/price":0.01}` to allow a difference of at most 0.01. **Exact** compares the response bytes, including whitespace. Run **Verify target** again after changing rules.

To import a copied command, open **Import cURL**, paste a single request such as `curl 'https://stable.example.com/api/items/42'`, and select **Load request**. Check the path, headers and body before adding it. RustShift skips the original host and common credential fields. It never runs the command. Shell expressions and file uploads are unsupported.

After the first online visit, supported browsers can install the app. Hosted updates are published from `main` by [GitHub Actions](https://github.com/A3V1/rustShift/actions/workflows/pages.yml). Reopen the site online to receive updates. Download a fresh copy to update a standalone HTML file.

## Check your own API

Suppose you're changing how your store calculates stock. The product page expects a number. Would it still work if the new API returned `"7"` instead of `7`? Start with the request that page makes. You can do this without adding RustShift to your application.

| What you have | How to use RustShift |
| --- | --- |
| Two versions running, such as a stable service and a branch on your laptop | [Open the dashboard](#1-open-your-workspace) and [compare one request](#2-compare-one-request). You can stop there for a quick check. |
| One API that you're about to change | [Save today's responses](#test-one-api-before-and-after-a-release), deploy the change, then check the same URL again. |
| A Postman collection or browser traffic export | [Turn existing requests into repeatable checks](#use-a-postman-collection-or-browser-recording). |
| No API ready yet | [Practice with the inventory example](#practice-with-the-inventory-example) to follow the screenshots, or [run a preloaded demo](#quick-demo). |

**Pick one request you know works.** Open your app, find a request that returns JSON in your browser's **Network** tab and note its method and full URL. You can also take those values from Postman or curl. Choose a record with the same test data on both versions.

> [!IMPORTANT]
> RustShift sends real requests. Start with a read-only route. Both services receive the same path, query, headers and body, including any test credentials you enter. Only use services you trust with those values. Keep request files, baselines and SQLite history private.

### 1. Open your workspace

[Install RustShift](#install) once. Then open a terminal in a folder where you keep your projects. Create a separate folder for this API's checks. You can replace `inventory-check` with a name like `orders-check`.

```sh
mkdir inventory-check
cd inventory-check
rustshift init
rustshift ui
```

If you already ran `rustshift init`, return to that folder and run only `rustshift ui`. Leave it running and open the address it prints, usually [http://127.0.0.1:8484](http://127.0.0.1:8484). Port `8484` serves the dashboard. Your APIs run separately.

On a fresh workspace, **No valid corpus loaded** and **Baseline needed** are expected. If both versions are running, [go straight to step 2](#2-compare-one-request).

![New workspace with Compare one request at the top right and Import JSONL under the default API endpoints](assets/inventory-workspace.png)

#### Test one API before and after a release

[Open a workspace](#1-open-your-workspace) and use the current version as your reference. For example, you might run version 1 on `http://localhost:5000` today and version 2 on that same port tomorrow.

1. **Before changing the code**, [set both endpoints](#3-save-your-api-endpoints) to `http://localhost:5000` or your own address. [Import your requests](#4-import-the-requests-you-want-to-repeat) and click **Capture baseline**. This saves the current responses.
2. **After the change**, run the updated API at the same address with the same test data. Reopen the same workspace and click **Verify target**. Keep the original baseline so you can see what changed.

For a brand-new API, first check that its responses are correct for your users. RustShift can then detect changes from that starting point.

#### Practice with the inventory example

To reproduce the screenshots, [open a workspace](#1-open-your-workspace), then open a second terminal in the downloaded `rustShift` folder containing `Cargo.toml` and run the following command.

```sh
cargo run --locked --example inventory
```

Leave this terminal running. It starts the current API on port `8100` and a replacement with a deliberate stock error on port `8200`. Open [item 42](http://127.0.0.1:8100/api/items/42) to check that the current API returns a lamp with seven in stock. Use the **Local inventory example** column in step 2.

### 2. Compare one request

Click **Compare one request**. The **source** gives the answers you trust. The **target** is the version you're testing. Both must be reachable from the machine running RustShift.

Suppose you usually look up an order with `curl "https://stable.example.com/v1/orders/123?include=items"`. Split the URL just after the host and optional port. The new deployment has a different host, but the rest of the request stays the same.

| Dashboard field | Local inventory example | Example orders service |
| --- | --- | --- |
| **Source URL** | `http://127.0.0.1:8100` | `https://stable.example.com` |
| **Target URL** | `http://127.0.0.1:8200` | `https://candidate.example.com` |
| **Method** | `GET` | `GET` |
| **Path and query** | `/api/items/42` | `/v1/orders/123?include=items` |

Replace the example values with your own addresses and route. Keep the full route, including any `/api` or `/v1` prefix and query string, in **Path and query**. Both versions must accept that same route. The `example.com` hosts are placeholders.

For a public `GET`, leave **Request options** empty. If you need a token or a body, expand the instructions below before sending the request.

<details>
<summary>Does your API need authentication or a JSON body?</summary>

Expand **Request options**. In **Headers (JSON)**, enter a JSON object with string values. Replace the example token with a test token accepted by both services.

```json
{"Authorization":"Bearer YOUR_TEST_TOKEN","Content-Type":"application/json"}
```

For a `GET`, leave **Request body** empty. If both APIs support a read-only search such as `POST /api/items/search`, choose `POST`, enter `/api/items/search` in **Path and query**, and paste the raw JSON below into **Request body**.

```json
{"name":"Lamp"}
```

Clear any headers or body you no longer need before trying a different request.

</details>

Click **Compare**. Read **Source response** and **Target response** side by side. Check that both returned the data you expected. Two identical `401` errors also count as a match.

![Compare one request showing HTTP 200 on both sides, with stock returned as a number on the source and a string on the target](assets/inventory-compare.png)

In the inventory example, both requests succeeded, but **Differences** shows `/stock` with **Expected** `7` and **Observed** `"7"`. A client expecting a number received a string. Try another path, such as `/api/items?limit=2&offset=2`, and click **Compare** again.

**You can stop here for a one-time check.** The form leaves your workspace URLs, request list, baseline and run history unchanged. To save the check for later, note your URLs and request details, click **Close** and continue below.

### 3. Save your API endpoints

Under **API endpoints**, check **Source API** and **Target API**. If both already match your services, [skip to step 4](#4-import-the-requests-you-want-to-repeat). Otherwise, find the file shown next to **Configuration** at the bottom of the dashboard. Stop the dashboard with **Ctrl+C** in its terminal and edit that file in your workspace.

In `rustshift.yaml`, set `source` and `target` to the two server addresses from step 2. For a before-and-after test, use the same address for both. Keep the other settings. The inventory example uses these values.

```yaml
source: http://127.0.0.1:8100
target: http://127.0.0.1:8200
```

<details>
<summary>Using rustshift.json from an older installation?</summary>

Keep that file and update its two addresses. This minimal example shows the JSON syntax. Preserve any other fields in your file.

```json
{
  "source": "http://127.0.0.1:8100",
  "target": "http://127.0.0.1:8200"
}
```

</details>

Save the file, run `rustshift ui` again from the same folder and reload the page. Confirm both addresses under **API endpoints**. **Refresh workspace** reads updated requests and results. Configuration changes require a restart.

### 4. Import the requests you want to repeat

**Build a list in the dashboard.** Click **+ Build request list**, choose the method, enter a path and click **+ Add request**. Repeat for each case. Expand **Request options** to add headers and a body. Review the draft, then click **Save request list**. Saving replaces the workspace list after confirmation. It sends no requests to your APIs.

| Starting point | Dashboard action |
| --- | --- |
| OpenAPI 3 JSON or YAML | Click **OpenAPI**, select a file and choose an operation. Replace path parameters like `{id}` with test values and supply any query parameters, headers and body before adding it. [Automated positive and negative case generation](docs/project-guide.md#prepare-a-request-corpus) uses the CLI. |
| Postman or HAR | Click **Postman / HAR** and select an export. Review the draft, remove unwanted requests and restore test credentials as needed. |
| AI assistant | Click **MCP setup** and copy the configuration into a compatible client. The client starts the MCP server and can call `verify`, `mismatches` and `reproduce`. |

![Building a list from an OpenAPI operation](assets/request-builder.png)

#### Use a JSONL file instead

The dashboard calls your list of requests the **Request corpus**. [Import an existing collection](#use-a-postman-collection-or-browser-recording) or create a UTF-8 text file named `requests.jsonl`. Pick a descriptive `id` and use the method and path from your request. Leave the server address out of this file.

For the orders example, the entire file can be one line.

```jsonl
{"id":"order-with-items","method":"GET","path":"/v1/orders/123?include=items"}
```

Choose cases your users care about. Can they see an existing item, get the right error for a missing item and browse the next page? Give each request a unique ID and its own line. Omit the surrounding array and commas between lines.

For the inventory example, use the [included inventory.jsonl](examples/inventory/inventory.jsonl) file directly. It contains these three requests.

```jsonl
{"id":"item-42","method":"GET","path":"/api/items/42"}
{"id":"missing-item","method":"GET","path":"/api/items/999999"}
{"id":"page-two","method":"GET","path":"/api/items?limit=2&offset=2"}
```

If authentication is required, include `"headers":{"Authorization":"Bearer YOUR_TEST_TOKEN"}` in each case that needs it. [See how to save a request body](docs/project-guide.md#prepare-a-request-corpus).

1. Under **API endpoints**, click **Import JSONL**. Select your `requests.jsonl` or, for the example, `examples/inventory/inventory.jsonl`.
2. Check the count under **Request corpus**. Expect **1 case** for the order or **3 cases** for inventory. RustShift saves a copy as `corpus.jsonl` in your workspace.
3. To update the list, edit your file and click **Replace JSONL**. Include every case you want to keep. If you edit `corpus.jsonl` directly, click **Refresh workspace**.

#### Use a Postman collection or browser recording

[Open a workspace](#1-open-your-workspace) and [set your endpoints](#3-save-your-api-endpoints). Export a Postman collection or save a browser network recording as a HAR file. Resolve URL variables first. Choose **Postman / HAR** to review the requests in the dashboard. To convert files in a terminal instead, run the matching command from your workspace.

| Input | Command |
| --- | --- |
| Postman collection | `rustshift import collection.postman_collection.json --output from-postman.jsonl` |
| Browser recording | `rustshift import session.har --output from-browser.jsonl` |

Review the generated file. RustShift removes the original hosts and common credential headers. Keep only routes for the API you're checking, remove unintended writes and supply test credentials where needed. In the dashboard, click **Import JSONL** and select the generated file. [See import limitations](docs/migration-tools.md#import-client-requests).

### 5. Capture the source and verify the target

1. For a new request list, click **Capture baseline** while the trusted version is running. RustShift sends every case to the **source** and saves the responses in `baseline.jsonl`. Wait for **Baseline ready**.
2. Start the new version if needed, then click **Verify target**. RustShift sends the same cases to the **target**, compares them with the saved responses and records a run in `rustshift.sqlite`. The source can be offline for this step.
3. Read **Latest verification**. If all cases pass, the target matched the source on the requests you tested. For the inventory example, **3 requests tested, 2 passed, 1 failed** means **66.7% behavior parity**. The missing item passes if both services return the same `404` response.

By default RustShift checks the HTTP status, `Content-Type` and body. JSON object key order and formatting can differ. Array order and value types matter.

### 6. Find a difference and confirm the fix

1. Under **Migration readiness**, check **Failures only**. Find the route with a failed case. Requests that differ only in query parameters share a row.
2. Under **Regressions**, click the group for the failing route, such as `GET /api/items/42`. Each group opens one representative failure. Expand **Saved request and responses** to see what RustShift sent and what each API returned.

   ![Recorded stock mismatch for item-42, with the saved request, source baseline, observed target and Reproduce request button](assets/inventory-regression.png)

3. Check the data first. If both versions read the same record, look at the code that builds the response. In this example the target needs to return a number for `stock`. To try the fix, press **Ctrl+C** in the inventory API terminal, leave the dashboard running, and restart the sample services with the fix enabled.

   ```sh
   cargo run --locked --example inventory -- --fixed
   ```

4. Click **Reproduce request** to retry just that request against the current target. Look for **The request now matches.** The saved run still shows the original failure.
5. Click **Verify target** again to save a new run. In this example, all three cases now pass.
6. Under **Run history**, click a run number to review it. Use **Export HTML** to download its report and **Refresh workspace** to return to current results.

**Keep the baseline fixed while debugging.** Capture a fresh baseline when you change the requests, switch sources or accept new source behavior. To continue another day, run `rustshift ui` in the same folder and click **Verify target**. Press **Ctrl+C** in each terminal when you finish.

<details>
<summary>Compare performance after the responses match</summary>

With two versions running, open **Benchmarks**, set **Repeats** to `1` and click **Run benchmark**. This sends the whole request list to both services again. Check that **Unexpected** is zero before comparing **Req/s** and **P95**. Use a larger, representative workload for [performance measurements](docs/project-guide.md#benchmark-both-services).

</details>

### Troubleshooting your dashboard

| What you see | What to do |
| --- | --- |
| `rustshift ui` reports `unrecognized subcommand` | [Update the CLI](#install), then return to the workspace and rerun only `rustshift ui`. |
| Port 8484 is busy | Stop the demo or run `rustshift ui --port 8485` and open the URL it prints. |
| An invalid URL or a failed request | Keep `/api/...` in **Path and query**. Check that both services are reachable from the computer running RustShift. |
| **Capture baseline** is disabled | Import at least one valid request. Hover over **No valid corpus loaded** for the file error. |
| **Verify target** is disabled | Confirm the source URL and case count, then capture a matching baseline. |
| Only timestamps or generated IDs differ | Check whether clients rely on those fields before [ignoring specific JSON fields](docs/project-guide.md#set-comparison-rules). |

<details>
<summary>Run the same checks from the terminal</summary>

From the workspace folder, capture the source once and verify the target. Skip the first command if you already captured the baseline in the dashboard.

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

If `item-42` fails, inspect the saved differences offline. After fixing the target, replay that request and rerun the full suite.

```sh
rustshift inspect --case item-42
rustshift reproduce --case item-42
rustshift verify
```

</details>

## Install

Already have `rustshift`? Run `rustshift --help`. If the list includes `ui`, [open a workspace](#1-open-your-workspace). Otherwise, follow these steps to install or update it. Rust and Git are used to build the tool. Your own API needs no Rust dependencies.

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

### 3. Install the command

From the downloaded project folder containing `Cargo.toml`, run the following commands. The first build needs internet access and can take several minutes.

```sh
cargo install --path . --locked --bin rustshift
rustshift --help
```

Check that the command list includes `ui` and `demo`. Older builds can show the same version number. If either command is missing, use `where.exe rustshift` on Windows or `which -a rustshift` on macOS and Linux to check which copy runs first.

Return to [your first check](#1-open-your-workspace) or [try the quick demo](#quick-demo).

## Quick demo

Both sample APIs report success (`HTTP 200`), but one returns the first page of results twice. One command starts both APIs and the dashboard with the requests, baseline and results already loaded.

Already [installed the CLI](#install)? Run `rustshift demo` from any folder. Otherwise, [get the tools](#1-get-the-tools), [download the project](#2-download-rustshift) and run the command below from the folder containing `Cargo.toml`.

```sh
cargo run --locked -- demo
```

The first Cargo build needs internet access and can take several minutes. Wait for these lines in the terminal.

```text
Temporary demo with one deliberate pagination regression. Stop with Ctrl+C.
RustShift UI: http://127.0.0.1:8484
```

**Leave the terminal running** and open [http://127.0.0.1:8484](http://127.0.0.1:8484) in your browser. Under **Latest verification**, look for **3 requests tested, 2 passed, 1 failed**. The failure is intentional. RustShift has already saved the source responses (the **baseline**) and checked the target against them.

### Find the bug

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

**Stop the demo** by pressing **Ctrl+C** in the terminal. Run the same command again for a fresh session. The demo uses temporary data and leaves your project files alone.

### Troubleshooting the demo

| What you see | What to do |
| --- | --- |
| `git` or `cargo` is missing | Reopen your terminal after [installing the tools](#1-get-the-tools) and retry the version checks. |
| Cargo cannot find `Cargo.toml` | Run `cd rustShift` from the folder where you downloaded the project. Run `dir` on Windows or `ls` on macOS or Linux to check for `Cargo.toml`. |
| A linker error mentions `link.exe` or `cc` | Follow the [Rust build tool instructions](https://doc.rust-lang.org/book/ch01-01-installation.html) for your system. Windows uses the Visual Studio C++ build tools, macOS uses `xcode-select --install`, and Ubuntu uses `sudo apt install build-essential`. |
| Port 8484 is already in use | Run `cargo run --locked -- demo --port 8485` and open [http://127.0.0.1:8485](http://127.0.0.1:8485). |
| The page won't open or says “Forbidden” | Keep the demo running and copy the exact `http://127.0.0.1:...` address printed after `RustShift UI` into your browser. |
| `rustshift demo` reports `unrecognized subcommand` | You may have an older version installed. Run `cargo run --locked -- demo` in the project folder to use the code you downloaded. |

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
