# RustShift project guide

This guide assumes you are new to Rust. Start with the bundled demo to learn what each process does, then use the same workflow with your own APIs. The [README](../README.md#run-the-browser-demo) has the shorter quickstart.

1. [Set up Rust and Python](#set-up-rust-and-python)
2. [Run your first verification](#run-your-first-verification)
3. [Configure and test your own API](#configure-a-migration)
4. [Find and reproduce a regression](#inspect-and-reproduce-a-regression)
5. [Trace the Rust code](#trace-one-request-in-the-rust-code)
6. [Test a live public API](#test-a-live-public-api)
7. [Review the project journal](project-journal.md) and [NetBox migration plan](netbox-case-study.md)

## Test a live public API

Use [the public API example](../examples/public-api/) to check two live JSONPlaceholder responses against local expectations. Each verification makes two read-only GET requests. The comparison covers status and JSON values. Response headers are excluded.

From the repository root after building RustShift, run each command in its own PowerShell terminal. The reference server uses only Python's standard library.

```powershell
python .\examples\public-api\reference.py
```

```powershell
.\target\debug\rustshift.exe --config .\examples\public-api\rustshift.json ui
```

1. Open [RustShift](http://127.0.0.1:8484). Check that the source uses port 8766 and the target is JSONPlaceholder.
2. Click **Capture baseline** to save the two local responses. Click **Verify target** to fetch [todo 1](https://jsonplaceholder.typicode.com/todos/1) and [todo 2](https://jsonplaceholder.typicode.com/todos/2). Expect two passes if the service still returns the saved values.
3. In [the first expected response](../examples/public-api/expected/todos/1), change `"completed":false` to `"completed":true` and save. Capture again and verify again. Open the failed case and point to `/completed`. Both sides returned HTTP 200, but the test expected true and received false. This simulates a changed requirement locally.
4. Restore false, capture again and verify to return to two passes. For future checks against the same expectations, just click **Verify target**.

## Set up Rust and Python

Run the commands from the repository root, the directory containing `Cargo.toml`. The examples use Windows PowerShell. On Linux or macOS, use `./.venv/bin/python` for the Python interpreter and forward-slash executable paths without the `.exe` suffix.

### 1. Check your tools

```powershell
rustc --version
cargo --version
python --version
```

**Why this step matters.** `rustc` compiles Rust source into an executable. Cargo reads `Cargo.toml`, downloads libraries, invokes the compiler, and runs tests. Python 3.13 runs the reference API and the request generator.

If `rustc` or `cargo` is missing, install the stable Rust toolchain with Rustup. On Windows, follow the installer's prompts for any required build tools. Open a new terminal after installation so it picks up the updated path. [Rust installation instructions](https://rust-lang.org/tools/install/)

If another Python version appears, select a Python 3.13 build for your platform before creating the environment. On Windows, if the launcher already knows about Python 3.13, `py -3.13 -m venv .venv` can replace the first command in the next step. [Python downloads](https://www.python.org/downloads/)

### 2. Install the demo's Python dependencies

```powershell
python -m venv .venv
.\.venv\Scripts\python.exe -m pip install -r examples/python-api/requirements.txt -r tools/corpus_generator/requirements.txt
```

**Why this step matters.** The virtual environment keeps demo packages in this repository. FastAPI defines the Python routes, Uvicorn listens for HTTP requests, and Hypothesis generates the demo corpus. Calling the environment's Python by its full relative path makes package installation, API startup, and test execution use the same interpreter. A Python service of your own can run in its existing environment.

### 3. Build the Rust programs

```powershell
cargo build --locked --bin rustshift --example rust-api
```

**Why this step matters.** This builds two executables. `target/debug/rustshift.exe` is the verification tool and browser server. `target/debug/examples/rust-api.exe` is the replacement API used in the demo. The RustShift browser code ships inside the first executable. The `--locked` flag uses the dependency versions recorded in `Cargo.lock`, which helps two readers build with the same dependency set. Debug builds are suited to development and the first test. The performance walkthrough uses a release build with optimizations enabled.

To see RustShift's command list, run `cargo run --locked --bin rustshift -- --help`. The first `--` separates Cargo's arguments from the arguments passed to RustShift. Here `--locked` and `--bin rustshift` belong to Cargo, while `--help` goes to the RustShift executable.

## Run your first verification

### 1. Create a practice workspace and its requests

```powershell
New-Item -ItemType Directory -Force .\target\guide-demo | Out-Null
$config = '.\target\guide-demo\rustshift.yaml'
$cli = '.\target\debug\rustshift.exe'
& $cli --config $config init
& $cli --config $config generate --count 10 --seed 0 --python .\.venv\Scripts\python.exe
```

`init` creates the starting configuration. Run it once for this practice directory. `generate` writes ten requests into `target/guide-demo/corpus.jsonl`. The seed gives the generator a repeatable set of choices. Seed zero includes known edge cases such as an invalid round count and a two-round digest. The practice directory gives the walkthrough its own config, corpus, baseline, and database.

**Check your work.** Run `Get-Content .\target\guide-demo\corpus.jsonl -TotalCount 3`. Each line is a separate request. At this point you have described what to send. You will record the expected responses from the source in the next steps.

### 2. Start each program in a separate terminal

Keep each terminal open while its program is running. Run all three commands from the repository root.

| Terminal | Command | Why it runs |
| --- | --- | --- |
| 1. Source API | `.\.venv\Scripts\python.exe .\examples\python-api\app.py` | FastAPI serves the reference behavior at `127.0.0.1:8000`. |
| 2. Target API | `.\target\debug\examples\rust-api.exe` | Axum serves the Rust replacement at `127.0.0.1:3000`. |
| 3. Browser workspace | `.\target\debug\rustshift.exe --config .\target\guide-demo\rustshift.yaml ui` | RustShift shows the workflow and talks to both APIs from `127.0.0.1:8484`. |

**Why the terminals stay occupied.** A server waits for requests until it is stopped. In a fourth terminal you can check the two API processes directly. On Windows, `curl.exe` calls the actual curl executable even in shells that alias `curl` to a PowerShell command.

```powershell
curl.exe -i 'http://127.0.0.1:8000/digest?text=hello'
curl.exe -i 'http://127.0.0.1:3000/digest?text=hello'
```

Both should print HTTP 200 and a JSON object containing `sha256`. If the same demo API is already running on either port, reuse the process serving that port. If port 8484 is occupied, add `--port 8485` to the `ui` command and use its printed URL.

### 3. Capture the source, then verify the target

1. Open [the browser workspace](http://127.0.0.1:8484). Check that it lists ports 8000 and 3000 and shows 10 cases. Those values confirm the UI opened the practice config and found its corpus.
2. Click **Capture baseline**. RustShift sends all ten requests to Python and saves the responses in `target/guide-demo/baseline.jsonl`. This freezes the reference for later checks.
3. Click **Verify target**. RustShift sends the requests to Axum and compares each response to its saved reference. The bundled fixed target should show **10 passed**, **0 failed**, and **100% parity**. That percentage describes the ten requests in this run.
4. Look at the run number in **Latest verification**. RustShift saves the result under that number in `target/guide-demo/rustshift.sqlite`. The SQLite database is a local file.

The browser and CLI use the same files. Try reading that run in PowerShell with `$cli` and `$config` from the setup step.

```powershell
& $cli --config $config report --format terminal
```

The report reads the saved result. To perform another verification over HTTP, run `& $cli --config $config verify`. The new check gets its own run ID.

## How verification works

The **source** defines the reference behavior. The **target** is the replacement. A **corpus** lists requests with stable case IDs. RustShift sends the corpus to the source and saves each request with its response as a **baseline**. It then sends the same requests to the target and reports **parity**, the percentage of cases that match under the configured comparison rules.

```mermaid
flowchart LR
    UI["Browser workspace"] --> Engine["RustShift verifier"]
    CLI["CLI"] --> Engine
    MCP["Local MCP server"] --> Engine





    Corpus["JSONL request corpus"] --> Engine
    Engine -->|Capture| Source["Source API"]
    Engine -->|Verify| Target["Target API"]
    Engine --> Baseline["Saved source responses"]
    Baseline --> Engine
    Engine --> Results["SQLite run history"]
```

The bundled demo pairs a [FastAPI source](../examples/python-api/app.py) with an [Axum target](../examples/rust-api/main.rs). `GET /digest?text=abc&rounds=1` returns a SHA-256 digest as JSON. It accepts up to 256 UTF-8 bytes of input and 1–100 rounds. Invalid inputs in the demo corpus return HTTP 400. `GET /events?text=abc` sends a finite stream with an `input` event followed by a `digest` event. FastAPI exposes the schema at `/openapi.json` and interactive docs at `/docs`.

For example, the request `GET /digest?rounds=0` should return HTTP 400 from both implementations. It passes verification when the target returns the baseline's HTTP 400 and equivalent error JSON.

## Configure a migration

RustShift looks for `rustshift.yaml`, `rustshift.yml`, then `rustshift.json` in the current directory. `init` creates `rustshift.yaml` on a fresh project. Use `--config` to choose an explicit file. Relative paths for the corpus, baseline, and database resolve from that file's directory.

Commands below use `rustshift` as shorthand for the built executable. From the repository root you can substitute `cargo run --locked --bin rustshift --` for `rustshift`.

```sh
rustshift --config projects/my-api/rustshift.yaml verify
```

| Setting | Default | Purpose |
| --- | --- | --- |
| `source` | `http://127.0.0.1:8000` | Origin of the source service. Use an HTTP(S) scheme, hostname, and port here. Put route paths in the corpus. |
| `target` | `http://127.0.0.1:3000` | Origin of the replacement service. |
| `config_version` | `1` | Existing files without a version use version 1. Unsupported versions fail before sending requests. |
| `corpus` | `corpus.jsonl` | Request cases. |
| `baseline` | `baseline.jsonl` | Source responses and their corresponding requests. |
| `database` | `rustshift.sqlite` | Verification history and saved failures. |
| `concurrency` | `8` | Maximum number of in-flight requests. Use a lower value when your test service has a small worker pool or requests depend on each other. |
| `timeout_ms` | `10000` | Per-request timeout, including response capture. This bounds how long a hanging request can hold a slot. |
| `max_body_bytes` | `1048576` | Maximum captured response body size in bytes. This limits how much a large response can consume. The proxy applies this limit to upstream request and response bodies. |
| `headers` | `["content-type"]` | Response headers to compare. The replay proxy also uses these names for upstream request matching. |
| `json_comparison` | `structural` | Compare parsed JSON, or set `exact` for byte-for-byte JSON comparison. |
| `ignore_json_pointers` | `[]` | Exact JSON pointers to ignore during structural comparison. |
| `json_number_tolerances` | `{}` | Absolute numeric tolerances keyed by exact JSON pointer. |
| `checkpoint_header` | `null` | Optional response header with an instrumented checkpoint trace. |

For a stateful migration, initialize both services with equivalent test fixtures and use `concurrency: 1` when request order matters. Reset fixtures between runs or use a read-only corpus for repeated benchmarking. Baselines, corpora, SQLite results, and replay cassettes can contain copied headers and bodies. Review those artifacts before sharing them.

### Apply the workflow to a real API

To try a different pair in the browser, click **Compare one request**. Put the source and target origins in their URL fields, then enter the method and route, such as `GET /items/42`. Under **Request options**, you can provide a JSON object of request headers and a body. The two services must be reachable from the machine running RustShift. This quick check displays both responses and uses the workspace comparison rules, timeout and body size limit. Use the steps below when you want a saved baseline and run history for that migration.

1. **Choose the pair of deployments.** Use a current implementation as the source and the candidate as the target. Give both versions the same test data. For example, seed the same inventory records in both before testing an inventory API. This makes it possible to isolate code differences from differences in data.
2. **Create a separate project directory.** Run `New-Item -ItemType Directory -Force .\target\inventory-check` in PowerShell. Save the YAML below as `target/inventory-check/rustshift.yaml` and replace the example origins with yours. The new directory gives this migration its own artifacts.
3. **Select a small readable slice.** Put one successful request and one expected error in a JSONL file using the next section. Pick IDs from your fixtures. That gives you a quick check of both the normal contract and the way clients learn that a record is missing.
4. **Launch the project in the UI.** From the repository root, run `.\target\debug\rustshift.exe --config .\target\inventory-check\rustshift.yaml ui --port 8485`. Open the printed URL and choose **Import JSONL**. Check that the endpoints and the case count match what you intended to test.
5. **Capture and verify.** Capture the source baseline, then verify the target. Keep that baseline while fixing the target so each revision faces the same reference responses. Add cases from other routes after you can explain the results of this first slice.

```yaml
source: http://127.0.0.1:8100
target: http://127.0.0.1:8200
corpus: corpus.jsonl
baseline: baseline.jsonl
database: rustshift.sqlite
```

For an authenticated API, put a credential accepted by both test deployments in the relevant cases' request headers. The verifier sends the same header values to both. Read-only requests are a useful starting point because you can repeat them with the same service state.

## Prepare a request corpus

Write one JSON object per line. Each case requires a unique `id`, an HTTP `method`, and an origin-relative `path` that may include a query string. Include request `headers` when needed. Use either `body` for a UTF-8 string or `body_base64` for arbitrary bytes.

```jsonl
{"id":"get-42","method":"GET","path":"/items/42"}
{"id":"missing-item","method":"GET","path":"/items/999999"}
{"id":"create-dry-run","method":"POST","path":"/items?dry_run=true","headers":{"content-type":"application/json"},"body":"{\"name\":\"sample\"}"}
```

The first two lines are suitable for the initial read-only check after you select IDs from your own fixtures. The third line shows how a request with a body is represented. The backslashes escape the quotation marks in the JSON body so it can fit inside the outer JSON string. RustShift sends the decoded body as `{"name":"sample"}`. Include that case only if your application defines the route and implements its dry-run behavior.

Save this file at the configured corpus path, or import it through the browser workspace. A successful import replaces the corpus at that path. Capture a new baseline after changing the corpus or intentionally updating the reference behavior.

For a seeded demo corpus, run `rustshift generate --count 100 --seed 0` from the repository root. To generate requests for a single operation from a local OpenAPI document, install the optional generator dependencies and select the method and path.

```powershell
.\.venv\Scripts\python.exe -m pip install -r tools/corpus_generator/requirements-openapi.txt
.\target\debug\rustshift.exe --config .\target\inventory-check\rustshift.yaml generate --openapi openapi.json --method POST --path /items --count 100 --seed 7 --python .\.venv\Scripts\python.exe
```

Save the source schema as `openapi.json` in the repository root for this command. An OpenAPI document describes an API's routes and input shapes, which lets the generator produce inputs for the selected operation. Operations such as POST may change data, so use a resettable test environment before replaying generated inputs. OpenAPI mode treats `--count` as an upper bound. Add `--negative` to generate invalid inputs where the schema supports them. For multipart requests, supply a corpus by hand.

## Set comparison rules

RustShift compares status, the configured response headers, and the body. Status tells the client whether the request succeeded or encountered an error. Headers such as `content-type` tell it how to interpret the response. The body carries the application result. Structural JSON comparison ignores object key order, keeps array order significant, and distinguishes a missing field from a field set to `null`. The comparator uses bytes for body types other than JSON and SSE and for JSON bodies it cannot parse.

Use exact JSON pointers for response fields that vary across runs and for numeric values with an acceptable absolute difference.

```yaml
ignore_json_pointers:
  - /metadata/request_id
json_number_tolerances:
  /items/0/price: 0.01
```

Each slash moves one level through a JSON response. For example, `/items/0/price` selects the price of the first item. The request-ID rule is useful when each service generates its own identifier. The price rule allows an absolute difference of up to 0.01 when both values are numeric. Keep these rules specific so you still see meaningful changes in nearby fields. Choose `json_comparison: exact` for byte-for-byte JSON checks and leave both pointer rules empty. Restart the browser workspace after editing the config.

For server-sent events (SSE), RustShift compares decoded events in order, including names, IDs, data, and observed retry values. Use streams that complete within the configured timeout and body limit. The runner bounds in-flight requests and individual response bodies. It streams the files and retains IDs, timing samples and summary metrics. Pending responses are bounded by concurrency. Failed captures use temporary disk space until the run commits.

When the final response gives too little detail, instrument both services at the same points. Set `checkpoint_header: x-checkpoints` and have each service emit one JSON array of `[name, value]` pairs in that response header. For example, `[["validated",true],["rounds",2]]` records the validation outcome and selected round count. The report shows the first differing checkpoint or identifies a missing or malformed trace. Use that location to narrow down which part of the port to read first.

## Inspect and reproduce a regression

The workspace groups mismatches by fingerprint. It marks the latest verification as stale if the files or settings have changed. See [migration readiness](migration-tools.md#review-a-run) for history, comparisons and exports. Select a group to inspect its representative request, recorded differences, and saved responses. **Reproduce request** sends that saved request to the current target.

In the CLI, `report`, `mismatches`, `inspect`, and `reproduce` default to the latest run. Save the `run_id` from `verify` if you want to return to an older failure. Replace `1` and `case-42` with your run and case IDs.

```sh
rustshift report --run-id 1 --format terminal
rustshift mismatches --run-id 1
rustshift inspect --run-id 1 --case case-42
rustshift reproduce --run-id 1 --case case-42
```

Both failure commands also accept a full positional fingerprint in place of `--case`. `inspect` reads the saved evidence with both APIs offline. `reproduce` needs a reachable target. A request timeout or a response that exceeds the size limit appears as a transport mismatch.

### Practice with a deliberate digest bug

1. Complete the first verification with the fixed demo. Keep the baseline and the seed-zero corpus.
2. In the Axum terminal, press **Ctrl+C** to stop the target. Enable the demo flag and restart the executable. The flag causes the target to calculate one extra hash round when a request asks for two.

```powershell
$env:RUSTSHIFT_DEMO_BUG = '1'
.\target\debug\examples\rust-api.exe
```

3. Click **Verify target**. An orange number in **Failed** and a group under **Regressions** show where to look. Open the group and find the difference at `/sha256`. This is the field in the response that differs. The HTTP status can still match, so a status-only check would miss this regression.
4. Expand **Saved request and responses**. Note the method, path, and case ID. Click **Reproduce request** to send just that request and examine the current difference. A representative is enough to debug this group because the grouped cases have the same mismatch pattern.
5. In the Axum terminal, stop the target and clear the flag. Start the same executable again. The PowerShell variable affects that terminal's child processes.

```powershell
Remove-Item Env:RUSTSHIFT_DEMO_BUG
.\target\debug\examples\rust-api.exe
```

6. Click **Reproduce request** on the saved failure. The current response should match the baseline. Click **Verify target** to run all ten cases again. Inspecting the earlier verification still shows the recorded failure because every run has its own ID.

**What the CLI exit code tells you.** `verify` prints a JSON summary and exits with code `1` for behavioral mismatches. In PowerShell, run `$LASTEXITCODE` immediately after it to see that result. Open the report and examine the differences before deciding whether to fix the target or revise an intentionally changed API contract.

## Benchmark both services

```sh
rustshift benchmark --repeats 3 --require-parity
```

Benchmarks replay the same corpus against both services sequentially and alternate the service order between repeats. The JSON report includes requests per second, full-response latency, time to first response-body byte, time to the first complete SSE event when applicable, and error counts. Each timing summary includes the arithmetic mean and p50, p95 and p99 in microseconds. Request timings start just before sending the request. Throughput includes streaming the validated rows and comparing responses. Per-request latency ends after the HTTP body arrives. Results from the older batch runner have a different measurement boundary.

1. **Get a passing verification first.** The two variants should do equivalent work before you compare timings.
2. **Run a small benchmark in the UI.** Leave both APIs running, set **Repeats** to 1, and click **Run benchmark**. Expect one row per API. In the CLI example above, three repeats produce six rows.
3. **Read the result.** Check **Unexpected** first. A value greater than zero shows differences from the saved baseline or requests that failed in transit. Then compare requests per second and latency across the repeats. p95 is the latency at or below which about 95% of requests completed. p99 shows a slower part of the distribution. A dash in the SSE column means the run had no sample for that metric.
4. **Switch to a controlled measurement.** Use the release-built target, comparable resource limits, and the same corpus and concurrency. The small debug run helps you learn the workflow. The [case study](case-study.md#repeat-performance-measurements) walks through the release timing run, profiler, k6, and Criterion.

Pass `--service source` or `--service target` to measure one service. With `--require-parity`, RustShift prints the results and exits with code `1` when any measured response differs or fails in transit. A matching HTTP 400 counts as an expected response.

## Record and replay upstream HTTP

Point both implementations' upstream URLs at `http://127.0.0.1:4000`. Use a fresh cassette for a new recording if you want to refresh the upstream responses.

1. Start the proxy in recording mode. Replace port 9000 with the upstream service's origin.

   ```sh
   rustshift replay --cassette upstream.sqlite --upstream http://127.0.0.1:9000 --label source
   ```

2. Exercise the source, for example with `rustshift baseline`. Stop the proxy and restart it in replay mode.

   ```sh
   rustshift replay --cassette upstream.sqlite --label target
   ```

3. Exercise the target, for example with `rustshift verify`. Compare the outbound request counts.

   ```sh
   rustshift replay-diff --cassette upstream.sqlite
   ```

The cassette matches the method, path and query, body, and configured matching headers. Recording saves completed responses. Replay delivers saved chunks in order as soon as they can be sent. A replay miss returns HTTP 502. Counts accumulate per label, so use fresh labels for new comparisons and pass matching `--source-label` and `--target-label` values to `replay-diff`. The command exits with code `1` if the counts differ.

### Try a recording locally

This exercise uses the running Python digest API as an upstream service. It shows the proxy in isolation. With your own services, exercise the source and target so they make the outbound calls themselves.

1. **Start recording.** In a separate PowerShell terminal from the repository root, run the command below. The proxy listens on port 4000 and forwards previously unseen requests to the Python API on port 8000. Use a new cassette filename for a fresh exercise.

   ```powershell
   .\target\debug\rustshift.exe --config .\target\guide-demo\rustshift.yaml replay --cassette .\target\guide-demo\tutorial-upstream.sqlite --upstream http://127.0.0.1:8000 --label source
   ```

2. **Record one response.** From another terminal, make one request through the proxy and wait for the complete response. This gives the cassette a request key and a saved HTTP response.

   ```powershell
   curl.exe -i 'http://127.0.0.1:4000/digest?text=tutorial'
   ```

3. **Replay the same request.** Stop the proxy with **Ctrl+C** in its terminal and restart it with the same cassette and a new label. This invocation uses the saved responses.

   ```powershell
   .\target\debug\rustshift.exe --config .\target\guide-demo\rustshift.yaml replay --cassette .\target\guide-demo\tutorial-upstream.sqlite --label target
   ```

   Run the curl command from step 2 once. It should return HTTP 200 and the same digest.
4. **Compare the outbound counts.** Use another terminal or stop the proxy first. An empty JSON array means the two labeled sessions saw matching counts for every key.

   ```powershell
   .\target\debug\rustshift.exe --config .\target\guide-demo\rustshift.yaml replay-diff --cassette .\target\guide-demo\tutorial-upstream.sqlite
   ```

For a real migration this check can catch changes such as duplicate upstream calls even when the replacement returns the same public response. Run the dependency replay exercise separately from latency measurements. The replay proxy serves saved chunks as they become available and does not preserve the upstream service's time between chunks.

## Connect an MCP client

MCP lets a compatible client call RustShift tools. Use it after you have captured a baseline and verified that the project configuration works in the browser or terminal. Those same artifacts give the client a reference to check against.

1. Copy the absolute paths to the built executable and project configuration. In PowerShell, `Resolve-Path .\target\debug\rustshift.exe` and `Resolve-Path .\target\guide-demo\rustshift.yaml` show them. Absolute paths let the client start from its own working directory.
2. Add the following entry to the MCP client's configuration. Substitute your paths and include `.exe` on Windows. Forward slashes in a Windows path avoid JSON backslash escaping.

```json
{
  "mcpServers": {
    "rustshift": {
      "command": "/absolute/path/to/rustshift",
      "args": ["--config", "/absolute/path/to/rustshift.yaml", "mcp"]
    }
  }
}
```

3. Reload the client and check that it lists `verify`, `mismatches`, and `reproduce`. Start with `mismatches` to read the latest saved run. `verify` performs a fresh check against the configured target. `reproduce` sends a saved failing request using its fingerprint. The client starts RustShift in stdio mode and communicates through its input and output streams.

## Trace one request in the Rust code

Open the files in order and follow `GET /digest?rounds=0`. This example path returns HTTP 400 and passes verification when both implementations agree.

| Step | What to find and why it matters |
| --- | --- |
| 1. Learn what Cargo builds | [`Cargo.toml`](../Cargo.toml) declares the package, dependencies, and named examples. [`src/main.rs`](../src/main.rs) is the CLI binary entry point. [`src/lib.rs`](../src/lib.rs) declares the modules that hold the shared engine. The `rust-api` example has its own `main`, so it runs as a separate executable. |
| 2. Follow the CLI command | Find `Command::Verify` in [`src/main.rs`](../src/main.rs). An `enum` lists the command variants. Clap parses command-line text into one of those variants, and Rust's `match` selects the corresponding behavior. The browser uses the same verifier from [`src/ui.rs`](../src/ui.rs). |
| 3. Load the request | In [`src/config.rs`](../src/config.rs), `Config` describes the project settings and `Case` describes one request. A `struct` groups related fields with types. Serde turns YAML or JSON text into these Rust types. A field like `Option<String>` represents either a value or an absent setting. |
| 4. Start the verification | Find `verify` in [`src/workflow.rs`](../src/workflow.rs). It loads the corpus and the saved source responses, checks that the requests match, then streams target responses into the comparison and reporting stages. Functions returning `Result<T, E>` can return a value or an error. The `?` operator returns the error to the caller so the CLI can explain failures such as an unreadable baseline. |
| 5. Send the HTTP request | In [`src/workflow.rs`](../src/workflow.rs), `buffer_unordered` limits concurrent calls to [`capture`](../src/engine.rs). Each result travels with its own baseline row. `async` functions can yield while waiting for I/O, and `.await` waits for an asynchronous result. Tokio drives those waits and Reqwest sends the requests. Passing `&Config` and `&Case` borrows the existing values for reading. |
| 6. Read the Axum handler | In [`examples/rust-api/main.rs`](../examples/rust-api/main.rs), find the `digest` handler and the `/digest` route. `Query<Input>` extracts the query parameters. `rounds=0` fails the range check, and the handler constructs an HTTP 400 JSON response. The `let Some(count) = ... else` block separates the validated case from the early error response. |
| 7. Compare and save | [`src/compare.rs`](../src/compare.rs) compares status, headers, and bodies. A `trait` defines a shared interface for parts of the comparison. [`src/storage.rs`](../src/storage.rs) writes the run and any failure details together in a SQLite transaction, so a completed run and its evidence are saved as a unit. |

For an example of ownership, look at the successful branch of the digest handler. `let mut digest = input.text` moves the owned string into `digest`. Each round calls `hash(&digest)`, which borrows the string long enough to read it, then returns a new owned string that replaces it. The compiler checks where a value is owned and when borrowing is valid. [Axum digest handler](../examples/rust-api/main.rs)

Try a focused Rust unit test to see the comparison rules in action. It runs without starting either API process.

```powershell
cargo test --locked --lib json_comparison_respects_escaped_pointers
```

Open the test in [`src/compare.rs`](../src/compare.rs) and read its expected and actual JSON values. The test demonstrates how to check one rule in isolation. The [CLI smoke test](../tests/smoke.py) exercises the fuller workflow across both API processes.

## Troubleshooting

| Symptom | Check |
| --- | --- |
| The Axum terminal shows no prompt or older builds print nothing. | Keep it open. Visit the [digest endpoint](http://127.0.0.1:3000/digest?text=hello). A JSON response confirms the server is running. Current source builds print the bound address on startup. |
| Source or target requests fail to connect. | Check the configured ports and that both API processes are still running. For the demo, test the [Python digest](http://127.0.0.1:8000/digest?text=hello) and [Rust digest](http://127.0.0.1:3000/digest?text=hello) separately. |
| The browser workspace fails to bind port 8484. | Start it with `rustshift ui --port 8485` and open the printed `127.0.0.1` URL. Use the exact printed origin. |
| Python reports `No module named fastapi` or `No module named hypothesis`. | Check `python --version` and run the [dependency install](../README.md#1-build-and-prepare-the-demo) with that same Python 3.13 interpreter. If using an explicit executable, pass it to `generate` with `--python`. |
| `cargo install` reports Access is denied while replacing `rustshift.exe`. | Use `cargo run --locked --bin rustshift -- ui` from the repository root or run the binary in `target/debug`. |
| Windows cannot replace a binary in `target/debug` during a build. | Stop that running RustShift or Axum process with **Ctrl+C** in its terminal, then rebuild it. |
| The UI shows **Baseline needed**, or the CLI says the baseline and corpus differ. | Capture the baseline again using the current request corpus. Keep that capture while fixing the target. |
| The UI opens an unexpected project or shows stale endpoint URLs. | Start RustShift with an explicit `--config`. Restart the workspace after editing the config file. Use **Refresh workspace** after replacing a corpus or capturing a baseline from the CLI. |

## Implementation map

| Area | Files |
| --- | --- |
| CLI and browser workspace | [CLI entry point](../src/main.rs), [Axum workspace](../src/ui.rs), [HTML, CSS, and JavaScript](../src/ui/) |
| Verification and HTTP | [Workflow](../src/workflow.rs), [Tokio and Reqwest runner](../src/engine.rs), [JSON and SSE comparison](../src/compare.rs) |
| Configuration and storage | [YAML, JSON, and corpus validation](../src/config.rs), [SQLite run history](../src/storage.rs) |
| Migration readiness | [Streaming inputs](../src/data.rs), [reporting](../src/report.rs), [redaction](../src/redact.rs), [shadow proxy](../src/shadow.rs), [imports and scenarios](../src/extras.rs) |
| Integrations | [Upstream replay](../src/replay.rs), [MCP server](../src/mcp.rs), [Python generators](../tools/corpus_generator/) |
| Tests and experiments | [Browser-workspace integration test](../tests/ui.py), [CLI smoke test](../tests/smoke.py), [Calculator evaluation](../tests/calculator.py), [Criterion benchmark](../benches/comparison.rs), [CI workflow](../.github/workflows/ci.yml) |
