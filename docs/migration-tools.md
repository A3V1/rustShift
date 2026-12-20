# Migration tools

Start with `rustshift demo` for a self-contained example. For your own endpoints, [create a workspace](../README.md#check-your-own-api). The CLI, UI and MCP server use the same verification engine.

## Review a run

```sh
rustshift verify
rustshift history
rustshift report --run-id 1 --format terminal
rustshift report --run-id 1 --format html > run.html
rustshift report --run-id 1 --format junit > run.xml
```

Replace `1` with the run ID in the JSON output of `verify`. The alias `rustshift readiness` also accepts the report flags. JSON is the default. On Windows PowerShell 5.1, use a UTF-8 writer for redirected HTML or XML. The browser's **Export HTML** link also downloads UTF-8.

- **Readiness** groups requests by HTTP method and exact path. Query variations share a row. A row passes when every tested case matches, including any expected errors. Filter by method, route, target status and failure type. The counts describe the whole matching row.
- **Changes** compare failing case IDs with the most recent run that used identical corpus and baseline files, origins, comparison rules, concurrency, timeout and body limit. Changing the contents of either file, even its line endings, starts a new comparison series. A case that continues to fail under a different fingerprint remains an ongoing failure.
- **Timings** show nearest-rank p95 values across pairs with responses on both sides. Speedup divides the saved source p95 by the current target p95 and only appears for passing endpoints. A single sample has a p95 equal to itself. Run `benchmark --require-parity` for a controlled timing comparison.
- **History** lists the most recent 50 runs across all versions. Click a run to inspect it. The dashboard hides stale results from the current workspace and labels past runs. CLI reports can still read the last saved run offline, including after a corpus change. Use `--run-id` to avoid ambiguity.
- **Revision** comes from `RUSTSHIFT_REVISION` or `GITHUB_SHA` when set to a hexadecimal revision of 7 to 64 characters. The revision is a label and can change between comparable runs.

During verification the browser polls progress. **Cancel verification** drops outstanding requests and discards the unfinished run. Requests that have already reached a service can still take effect. Committed runs and the baseline are retained.

Configuration version 1 accepts existing JSON and YAML files without a version field. A new baseline records its source origin. Older baseline rows without an origin remain readable. The additive SQLite migration preserves existing results. Legacy runs lack per-endpoint metadata and passing case IDs, so JUnit export requires a new verification.

## Import client requests

```sh
rustshift import session.har --output from-browser.jsonl
rustshift import collection.postman_collection.json --output from-postman.jsonl
```

Import reads a HAR log or nested Postman collection without sending any requests. It discards origins, common credential headers and transport headers. It supports HTTP(S) URLs and raw text bodies. Resolve Postman variables before export. Scripts, authentication flows, binary uploads and multipart reconstruction are outside this importer. Review the JSONL, replace masked placeholders with test values, remove unsafe writes and select the file via `corpus` in your config. An existing output file is protected from replacement.

## Compare a sequence

Save the following as `steps.json` and use two disposable API instances that each expose these routes. If IDs are generated independently, add `/id` to `ignore_json_pointers` for this scenario.

```json
[
  {
    "request": {"id":"create","method":"POST","path":"/items","headers":{"content-type":"application/json"},"body":"{\"name\":\"sample\"}"},
    "extract": {"item":"/id"}
  },
  {"request":{"id":"detail","method":"GET","path":"/items/{{item}}"}}
]
```

`rustshift scenario steps.json` runs steps in sequence against both live APIs. Each side extracts its own JSON pointer values and substitutes them in later paths, headers or text bodies. Use simple identifiers containing letters, digits, underscores or hyphens. The command prints per-step differences. It does not save a baseline, reset test data or roll back writes.

## Reduce a failure

```sh
rustshift minimize --case page-two --max-trials 32
```

Both services must be running. The command checks the original fingerprint, then greedily removes query parameters and top-level JSON object fields. It keeps a change only when the same fingerprint recurs. Each trial sends one request to each API. The limit includes the original trial and can range from 1 to 256. This can find a smaller example without proving a global minimum. The original corpus stays unchanged. Redacted requests are excluded. Methods other than GET and HEAD require `--allow-writes` and should only be repeated on resettable fixtures.

## Shadow read-only requests

Start both services. Use the proxy with an explicitly chosen public test route.

```sh
rustshift shadow --port 8485 --path /items --query limit --query offset --sample 10
```

Send a GET to `http://127.0.0.1:8485/items?limit=20&offset=40`. The proxy accepts GET and HEAD on exact allowed paths. Repeat `--path` for more routes. It streams the source response back to the caller. A deterministic sample of eligible requests also goes to the target after the source body finishes. The default sample is 100 percent. Use `--sample 0` to disable mirroring.

- Only explicitly allowed query keys can be mirrored. Extra keys make a request source-only. The proxy forwards the client's authorization and cookies to the source only. Target requests copy Accept, Accept-Language and Accept-Encoding. Set `RUSTSHIFT_SHADOW_AUTHORIZATION` to a separate full test authorization header for the target if needed.
- The proxy prints JSON lines with path, sample index, match status and difference categories. Shadow requests do not update verification history. The target's output never goes to the client.
- The proxy skips oversized responses and samples above the concurrency limit. Use finite, uncompressed, bodyless reads on a trusted local test machine. Avoid routes that change state or expose personal data. The loopback proxy has no user authentication.

## What gets masked

New baselines, new failure captures, quick comparisons and new replay recordings replace common credentials with deterministic digest markers. The [field list](../src/redact.rs) includes authorization, cookies, API keys, token fields, passwords and client secrets. Matching ignores name case and treats hyphens as underscores. The scrubber handles matching headers, request query keys and nested JSON fields. A masked response retains a digest of its original bytes for exact comparison. A sanitized cassette replays the masked values. The original upstream response still goes to the caller while recording.

The raw corpus, existing files, case IDs, route segments, custom header names, free text, non-JSON payloads, compressed content and SSE data can still contain sensitive information. Repeated markers reveal equality. Keep all artifacts private and use synthetic data. Normal verification sends the original request to each service. To reproduce a masked request, retain the matching original corpus. Review imports before saving or sending them.

## CI and packaging

The [composite action](../action.yml) builds the CLI using Cargo and uses Python to read the completed run ID. Run it on a runner with stable Rust, Python and a running target. This example assumes RustShift is checked out at the repository root.

```yaml
- uses: actions/checkout@v4
- uses: ./
  with:
    config: checks/rustshift.yaml
    report: rustshift-junit.xml
- uses: actions/upload-artifact@v4
  if: always()
  with:
    name: verification
    path: rustshift-junit.xml
```

The action preserves exit codes. Verification returns 0 for full parity, 1 for recorded differences including target transport failures, and 2 for setup or execution errors. A report reads saved evidence and returns 0 on successful export. Benchmark differences affect the exit code with `--require-parity`.

```sh
docker build -t rustshift:local .
docker run --rm rustshift:local --version
docker run --rm --user "$(id -u):$(id -g)" -v "$PWD:/workspace" rustshift:local verify
```

The last example uses a POSIX shell. Mount a writable test workspace. Use origins reachable from inside the container. The runtime image contains the Rust executable. The optional Python generator still needs a checkout and Python dependencies.

The manual [package workflow](../.github/workflows/package.yml) produces native artifacts for Windows, Linux and macOS, plus a Docker archive. It does not publish releases or push an image to a registry.

## Scale tests

```sh
cargo build --release --locked --bin rustshift --example rust-api --example transport
python -m pip install -r tools/requirements-profile.txt
python tools/scale.py target/release/rustshift target/release/examples/rust-api --transport target/release/examples/transport
```

Add `.exe` to the three executable paths on Windows. The script starts one local Axum fixture, verifies 10,000 and 100,000 identical reads with unique case IDs and writes `target/scale.json`. The transport control uses the same client and capture pipeline without comparing baselines or writing history. The process timings include startup. CPU time and resident memory are sampled every 20 ms. Results depend on machine load and payload size.

The [stress workflow](../.github/workflows/stress.yml) also exercises randomized JSON and SSE inputs. To reproduce only those tests in PowerShell, run `$env:PROPTEST_CASES="20000"` and `cargo test --locked --test properties`.

### Local scale results

On 20 December 2026 the release build verified all requests at both sizes on Windows with an AMD Ryzen 7 6800H. The [raw measurements](../tools/results/scale-2026-12-20.json) include baseline capture and a separate benchmark run. The table compares end-to-end `verify` time with the transport control.

| Cases | Verify seconds | Cases/s | Sampled CPU seconds | Sampled peak RSS MiB | Control seconds | Extra seconds |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 10,000 | 0.76 | 13,098 | 1.83 | 12.70 | 0.40 | 0.37 |
| 100,000 | 7.88 | 12,684 | 20.44 | 19.49 | 3.71 | 4.18 |

Both processes warmed up once before the measurements. Each row represents one run with 16 concurrent requests to `GET /digest?text=test` on loopback. Extra time is the difference between unrounded wall times. It includes baseline processing, comparison and history storage. CPU time sums work across threads and can exceed wall time. The memory samples cover the client process alone and can miss brief peaks.

Streaming limits the number of responses in flight. Case IDs and timing statistics still grow with request count. These small, identical responses and an all-passing corpus describe a favorable workload. Larger bodies, many failures or remote services can change both throughput and memory use.

## Test the dashboard

Install `tests/requirements-browser.txt` and run `python -m playwright install chromium`. After a debug build, run `python tests/browser.py target/debug/rustshift`. Use `--browser` for a locally installed Chromium executable. Add `--gif assets/demo.gif` to refresh the walkthrough from live screenshots.
