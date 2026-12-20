# RustShift case studies and measurements

These walkthroughs answer two questions. First, do the same requests produce matching behavior in the two services? Second, how do latency, throughput, CPU time, and memory compare on the tested workload? The correctness check comes first because a fast error response can otherwise make the target appear faster.

For a database-backed example, see how the [NetBox migration](netbox-case-study.md#extended-experiment) caught four deliberate regressions and compare the [two services on 10,000 sites](netbox-benchmark.md#larger-inventory). To measure the cost of running RustShift itself, see the [10,000 and 100,000 request tests](migration-tools.md#local-scale-results).

## Before running an experiment

1. **Open a terminal in the RustShift repository root.** It contains `Cargo.toml` and `README.md`. Relative paths in the commands start from there.
2. **Prepare Rust, Cargo, and a Python 3.13 environment.** Follow the [Rust and Python setup](project-guide.md#set-up-rust-and-python). The Python helper starts the services and invokes the RustShift executable. It uses its own interpreter for the Python API and corpus generator.
3. **Choose an experiment.** Start with Calculator to see a port verified against a pinned upstream service. Continue with the digest demo to learn about HTTP errors, streaming, and timing.

The commands below use PowerShell and the guide's `.venv` on Windows. On Linux or macOS, use `./.venv/bin/python` for the interpreter, forward slashes in executable paths, and omit `.exe`.

## Calculator API migration

The scoped port matched **34 of 34 requests** with seed 2026. The Axum port covers `GET /operations` and `POST /calculate` for finite JSON numeric operands. The corpus exercises all seven operations, including signed remainder, floor division, division by zero, domain errors, and overflow. The comparison ignores timestamps and request UUIDs. History, rate limiting, middleware, and validation outside the numeric scope were outside the evaluation.

The upstream reference is a pinned in-memory revision that runs without an external database. Its README lists the MIT license. [Pinned Calculator API revision](https://github.com/TyagiAkanksha/Calculator_API/tree/9c960ad433a75dace54528e153973664ce416359)

### Reproduce the Calculator check

1. **Build the verifier and Calculator port.** Cargo writes the verifier to `target/debug/rustshift.exe` and the Axum port to `target/debug/examples/calculator-api.exe`. This experiment checks behavior, so the debug build is sufficient.

   ```powershell
   cargo build --locked --bin rustshift --example calculator-api
   ```

2. **Get the exact Python reference.** Clone it once if you need a checkout. The pinned commit fixes the API version for future runs, even if the upstream default branch changes. `checkout --detach` selects that precise commit in the new checkout.

   ```powershell
   git clone https://github.com/TyagiAkanksha/Calculator_API.git target/calculator-upstream
   git -C target/calculator-upstream checkout --detach 9c960ad433a75dace54528e153973664ce416359
   git -C target/calculator-upstream rev-parse HEAD
   ```

   The last command should print the long commit ID shown above. If you already have that revision checked out, pass its directory to the test. Git is also necessary because the test checks the reference revision before running.
3. **Run the Python test driver.** Its three positional arguments identify the verifier, the Axum target, and the Python checkout.

   ```powershell
   .\.venv\Scripts\python.exe tests/calculator.py target/debug/rustshift.exe target/debug/examples/calculator-api.exe target/calculator-upstream --seed 2026
   ```

4. **Read the summary.** Expect `Captured 34 cases` and a JSON report with `total: 34`, `passed: 34`, and an empty `groups` object. A populated `groups` object identifies mismatch patterns. The driver tries to reproduce saved failures before returning a failing exit code.

### Follow what the driver does

1. It checks the Git revision and generates a repeatable set of requests. The corpus includes an operations listing and calculation requests. For example, floor division of `-5` by `3` gives `-2`. A port that rounds toward zero would give `-1`, so negative inputs help expose an arithmetic difference that positive inputs can miss.
2. It creates a temporary config, corpus, and database under `target`, then chooses local ports. This keeps the experiment separate from any workspace you already have open.
3. It starts the pinned FastAPI app and captures the baseline. After capture it stops the source. The saved responses are enough for verification.
4. It starts the Rust port and verifies the saved requests. The config ignores `/request_id` and `/timestamp`, since those values vary between executions. The operation results, response status, and remaining checked fields still matter.
5. It prints results and cleans up the temporary workspace and child services. Read the terminal output for this experiment. The driver does not leave a persistent verification database at the repository root.

Follow the fixture creation in the [Calculator test driver](../tests/calculator.py), the route handlers in the [Axum Calculator port](../examples/calculator-api/main.rs), and the baseline comparison in [the Rust workflow](../src/workflow.rs).

## REST and SSE evaluation

The bundled digest API matched **20,000 of 20,000 requests** with held-out seed 2718. The workload includes bounded SHA-256 computation, expected HTTP 400 responses, and a finite SSE endpoint. A separate seed-zero development corpus caught a deliberately added extra hash round. Reproducing the failure reported a difference at `/sha256`.

### Repeat the correctness and timing run

1. **Try the short run first.** This checks your Python dependencies, the debug binaries from the [beginner setup](project-guide.md#set-up-rust-and-python), and the smoke runner. It uses 100 held-out cases by default.

   ```powershell
   cargo build --locked --bin rustshift --example rust-api
   .\.venv\Scripts\python.exe tests/smoke.py target/debug/rustshift.exe target/debug/examples/rust-api.exe
   ```

   It should finish with a summary showing 100 passed cases. The script deliberately encounters a failed verification earlier and checks that RustShift pinpoints the failure. It handles that expected exit code internally.
2. **Build optimized binaries for measurement.** The `--release` flag uses Cargo's release build profile, which compiles with optimizations. The executable paths now start with `target/release`.

   ```powershell
   cargo build --locked --release --bin rustshift --example rust-api
   ```

3. **Run the full workload.** `--count 20000` sets the number of requests in the held-out corpus. Seed 2718 gives a repeatable mix separate from the seed-zero development inputs. `--benchmark-output` tells the runner to save timing results after it verifies the corrected target.

   ```powershell
   .\.venv\Scripts\python.exe tests/smoke.py target/release/rustshift.exe target/release/examples/rust-api.exe --count 20000 --seed 2718 --benchmark-output target/demo-benchmark.json
   ```

4. **Inspect the recorded timings.** Expect a final verification with 20,000 passed cases and six benchmark rows, one per service for each of three repeats. In PowerShell, read the JSON and display the basic fields.

   ```powershell
   $rows = Get-Content .\target\demo-benchmark.json -Raw | ConvertFrom-Json
   $rows | Format-Table service, repeat, requests_per_second, transport_errors, unexpected_responses
   ```

   Confirm that each row has zero unexpected responses. Expected HTTP 400 responses are part of the workload and count toward parity when they match the baseline.

### Follow what the smoke runner checks

1. It captures a small seed-zero baseline and starts Axum with the deliberate extra-round bug. It verifies that the failure appears in `/sha256` when a saved case is reproduced. The run also exercises MCP and compares benchmark exit codes when parity is required.
2. It records responses from the local upstream proxy, including an SSE stream. Later it verifies that replay returns the recorded bytes and that the proxy reports a miss for an uncaptured request.
3. It generates a held-out corpus, captures a fresh baseline, and starts the corrected target. This tests a separate set of requests while showing that the original failure remains inspectable by run ID.
4. With a benchmark output path, it measures both APIs and checks parity in every measured repeat. The JSON file remains in `target` after the runner removes its temporary workspace.

The [smoke runner](../tests/smoke.py) contains these checks. The [project guide](project-guide.md#inspect-and-reproduce-a-regression) lets you reproduce the digest failure by hand.

### Historical timing results

The table contains medians of three local runs per service on a shared Windows host. FastAPI and release-built Axum each ran with one worker. RustShift used loopback, concurrency of eight, and the same 20,000-case workload. Access logging was disabled, and the processes used native host scheduling.

| Metric | FastAPI | Axum release |
| --- | ---: | ---: |
| Requests per second | 1,244 | 29,524 |
| p50 full-response latency | 6,121 µs | 208 µs |
| p95 full-response latency | 8,257 µs | 331 µs |
| p99 full-response latency | 9,998 µs | 423 µs |
| p50 time to first complete SSE event | 4,021 µs | 182 µs |
| Transport errors per run | 0 | 0 |
| Unexpected responses per run | 0 | 0 |
| Expected non-2xx responses per run | 3,250 | 3,250 |

These figures describe the digest workload on that host. The SSE metric measures time from request start to the first complete event. Parity describes the tested corpus. The controlled Docker comparison and an evaluation of AI-assisted migrations with and without RustShift are still outstanding.

### Interpret the results

| Metric | How to read it |
| --- | --- |
| Requests per second | Completed request attempts divided by elapsed batch time. Check failures alongside throughput because a fast response can still be incorrect. |
| p50, p95, and p99 latency | p50 is the median. p95 and p99 show increasingly slow parts of the request distribution. Lower values indicate faster completion for those groups of requests. |
| First SSE event | Time to a complete event, which can arrive before the rest of the streaming response. Compare it with full-response latency to see how quickly the client starts receiving useful data. |
| Transport errors | Requests that never produced a usable capture, for example because of a connection failure, timeout, or response size limit. |
| Unexpected responses | Any difference from the baseline, including transport errors. |
| Expected non-2xx responses | HTTP responses such as the demo's deliberate 400 errors that agree with the reference. Their presence helps confirm that both services handled the error workload. |

Save the raw rows with the case seed, count, concurrency, build profile, and host setup when reporting your own measurement. Those details give another reader the conditions needed to repeat it.

## Repeat performance measurements

### Equal container limits and external load

1. **Prepare the load-test tools.** This optional exercise uses Docker with Compose and a separate `k6` executable. Run `docker compose version` and `k6 version` to see whether those commands are available.
2. **Run both services under the same limits.** Stop any manually started demo APIs on ports 8000 and 3000. Run this command from the repository root and leave the terminal open. Compose builds the containers and gives each service one CPU and 256 MiB of memory, which controls two variables that could otherwise affect the comparison. [Compose configuration](../compose.yaml)

   ```powershell
   docker compose up --build
   ```

3. **Prepare and verify one shared corpus.** In another terminal, create the directory and config for the load test. Run `init` once for this directory. The default config points to the same loopback ports exposed by Compose. Using a dedicated directory keeps its results separate from the browser tutorial.

   ```powershell
   New-Item -ItemType Directory -Force .\target\load-study | Out-Null
   $config = '.\target\load-study\rustshift.yaml'
   $cli = '.\target\release\rustshift.exe'
   & $cli --config $config init
   & $cli --config $config generate --count 100 --seed 2718 --python .\.venv\Scripts\python.exe
   & $cli --config $config baseline
   & $cli --config $config verify
   ```

   Use the release build from the timing walkthrough. Check that verification passes before moving to the load test. A common corpus fixes the operations and inputs sent to each version.
4. **Run k6 against one service at a time.** A virtual user is a worker that can make requests concurrently with the other workers. Keep the count and request file fixed and switch only the origin between these two runs.

   ```powershell
   $corpus = (Resolve-Path .\target\load-study\corpus.jsonl).Path
   k6 run -e "CORPUS=$corpus" -e ORIGIN=http://127.0.0.1:8000 -e VUS=8 tools/load.js
   k6 run -e "CORPUS=$corpus" -e ORIGIN=http://127.0.0.1:3000 -e VUS=8 tools/load.js
   ```

5. **Read the iteration counts and cross-check parity.** The load script checks that every case was attempted and received an HTTP response. It treats statuses 200–499 as expected for k6's HTTP failure metric. Check RustShift's parity-gated benchmark for response equivalence across the workload.

   ```powershell
   & $cli --config $config benchmark --repeats 3 --require-parity
   ```

   When finished, use **Ctrl+C** in the Compose terminal or run `docker compose stop` to stop these services. The [load script](../tools/load.js) contains the k6 iteration and status rules.

A local k6 smoke run at eight virtual users completed all 100 iterations on each service with zero failed HTTP requests.

### CPU time and memory

1. **Install the profiler dependencies in the same environment.** The profiler uses psutil to read operating-system process counters.

   ```powershell
   .\.venv\Scripts\python.exe -m pip install -r tools/requirements-profile.txt
   ```

2. **Build and run the release demo with profiling enabled.** Reuse the release build from the timing section or build it below. The smoke runner starts one process per API and passes each process ID to the profiler. Each service is measured separately.

   ```powershell
   cargo build --locked --release --bin rustshift --example rust-api
   .\.venv\Scripts\python.exe tests/smoke.py target/release/rustshift.exe target/release/examples/rust-api.exe --count 3000 --profile-output target/demo-profile.json
   ```

3. **Open the profile output.** `Get-Content .\target\demo-profile.json` prints a `source` section and a `target` section. The most relevant fields are `api_cpu_seconds`, `api_cpu_us_per_2xx`, and `api_sampled_peak_rss_bytes`. CPU seconds describe time spent executing on the CPU. RSS is resident set size, the portion of process memory currently resident in RAM. The profiler samples it about every 50 ms, so the largest sample is the reported peak.
4. **Keep the conditions comparable.** Run the profiler around the same request mix and repeat count for each service. Keep unrelated requests away from the measured process. Check the embedded benchmark rows for unexpected responses before drawing a conclusion from CPU or memory results. [Profiler implementation](../tools/profile.py)

In a separate historical run with 3,000 cases per repeat and three repeats, each service returned 7,635 successful HTTP responses. The other responses matched the expected errors.

| Metric | FastAPI | Axum release |
| --- | ---: | ---: |
| CPU time per HTTP 2xx response | 935 µs | 72 µs |
| Sampled API peak RSS | 51.1 MiB | 7.5 MiB |

CPU time per 2xx uses total API CPU time over the full workload as its numerator, including work to produce expected errors. The corpus and captured responses are held in memory, so vary corpus size and response size when measuring RustShift memory use.

### Comparator microbenchmark

Run this from the repository root after the Rust setup.

```powershell
cargo bench --locked --bench comparison
```

`cargo bench` runs a separate benchmark executable. The comparison benchmark builds in-memory response fixtures and uses Criterion to time the comparison code. There are three workload sizes so you can see how comparator throughput changes as the batch grows. The measurements isolate this part of RustShift and answer a different question from the HTTP benchmark, which includes the APIs and network stack. [Benchmark source](../benches/comparison.rs)

A local Criterion run measured approximately 383,000, 354,000, and 269,000 JSON comparisons per second at workloads of 100, 1,000, and 20,000 comparisons per iteration, respectively. In your own run, compare results from the same workload size and machine when evaluating a change to the comparator.
